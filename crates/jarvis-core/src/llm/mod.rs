//! Provider-agnostic chat model abstraction with streaming and tool calling.

pub mod anthropic;
pub mod ollama;
pub mod openai;
mod sse;

use crate::config::{ProviderConfig, ProviderKind};
use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ImageData {
    /// e.g. `image/png`
    pub media_type: String,
    /// Base64 (standard alphabet, no data: prefix).
    pub data: String,
}

impl ImageData {
    pub fn data_url(&self) -> String {
        format!("data:{};base64,{}", self.media_type, self.data)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Part {
    Text {
        text: String,
    },
    Image {
        image: ImageData,
    },
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        id: String,
        name: String,
        content: String,
        #[serde(default)]
        is_error: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image: Option<ImageData>,
    },
    /// Provider-native block that must be echoed back byte for byte while a
    /// tool loop is running (e.g. Claude's signed `thinking` blocks).
    Native {
        block: Value,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Message {
    pub role: Role,
    pub parts: Vec<Part>,
}

impl Message {
    pub fn user_text(text: impl Into<String>) -> Self {
        Self { role: Role::User, parts: vec![Part::Text { text: text.into() }] }
    }

    pub fn assistant_text(text: impl Into<String>) -> Self {
        Self { role: Role::Assistant, parts: vec![Part::Text { text: text.into() }] }
    }

    /// Concatenated text parts.
    pub fn text(&self) -> String {
        self.parts
            .iter()
            .filter_map(|p| match p {
                Part::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn has_tool_results(&self) -> bool {
        self.parts.iter().any(|p| matches!(p, Part::ToolResult { .. }))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    /// JSON Schema for the arguments.
    pub schema: Value,
}

pub struct ChatRequest<'a> {
    pub system: &'a str,
    pub messages: &'a [Message],
    pub tools: &'a [ToolSpec],
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub input: Value,
}

#[derive(Debug, Clone, Default)]
pub struct Turn {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    /// The turn in its original block order, when the provider needs it echoed.
    pub parts: Vec<Part>,
    pub stop_reason: Option<String>,
}

/// Callback receiving streamed text fragments.
pub type DeltaFn<'a> = &'a (dyn Fn(&str) + Send + Sync);

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn id(&self) -> &str;
    fn model(&self) -> &str;
    /// Stream one assistant turn. Text deltas are pushed to `on_delta`.
    async fn chat(&self, req: &ChatRequest<'_>, on_delta: DeltaFn<'_>) -> Result<Turn>;
    async fn list_models(&self) -> Result<Vec<String>>;
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("jarvis/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .expect("http client")
}

/// Build a provider from its config entry.
pub fn build_provider(id: &str, cfg: &ProviderConfig, http: reqwest::Client) -> Arc<dyn LlmProvider> {
    match cfg.kind {
        ProviderKind::Anthropic => Arc::new(anthropic::Anthropic::new(id, cfg.clone(), http)),
        ProviderKind::OpenAi => Arc::new(openai::OpenAiCompat::new(id, cfg.clone(), http)),
        ProviderKind::Ollama => Arc::new(ollama::Ollama::new(id, cfg.clone(), http)),
    }
}

pub(crate) async fn check_status(resp: reqwest::Response) -> Result<reqwest::Response> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let body = resp.text().await.unwrap_or_default();
    let detail = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.get("error"))
                .or_else(|| v.get("message"))
                .map(|m| m.as_str().map(str::to_string).unwrap_or_else(|| m.to_string()))
        })
        .unwrap_or(body);
    anyhow::bail!("HTTP {status}: {}", crate::util::truncate(&detail, 600))
}

/// Merge consecutive messages with the same role (required by some APIs).
pub(crate) fn merged(messages: &[Message]) -> Vec<Message> {
    let mut out: Vec<Message> = Vec::with_capacity(messages.len());
    for m in messages {
        match out.last_mut() {
            Some(last) if last.role == m.role => last.parts.extend(m.parts.iter().cloned()),
            _ => out.push(m.clone()),
        }
    }
    out
}

pub(crate) fn parse_args(raw: &str) -> Value {
    if raw.trim().is_empty() {
        return Value::Object(Default::default());
    }
    serde_json::from_str(raw).unwrap_or_else(|_| serde_json::json!({ "_raw": raw }))
}
