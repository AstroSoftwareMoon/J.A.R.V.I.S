//! OpenAI-compatible Chat Completions (OpenAI, Groq, Gemini, OpenRouter,
//! DeepSeek, Mistral, xAI, LM Studio, vLLM, llama.cpp server…).

use super::{check_status, sse, ChatRequest, DeltaFn, LlmProvider, Message, Part, Role, ToolCall, Turn};
use crate::config::ProviderConfig;
use anyhow::{Context, Result};
use async_trait::async_trait;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub struct OpenAiCompat {
    id: String,
    cfg: ProviderConfig,
    http: reqwest::Client,
}

impl OpenAiCompat {
    pub fn new(id: &str, cfg: ProviderConfig, http: reqwest::Client) -> Self {
        Self { id: id.to_string(), cfg, http }
    }

    fn base(&self) -> String {
        self.cfg.base_url.clone().unwrap_or_else(|| "https://api.openai.com/v1".into()).trim_end_matches('/').to_string()
    }

    fn request(&self, method: reqwest::Method, path: &str) -> Result<reqwest::RequestBuilder> {
        let mut rb = self.http.request(method, format!("{}{}", self.base(), path));
        match self.cfg.resolve_api_key() {
            Some(key) => rb = rb.bearer_auth(key),
            None if self.cfg.needs_key() => anyhow::bail!(
                "API key missing for provider '{}': set {} or api_key in config",
                self.id,
                self.cfg.api_key_env.as_deref().unwrap_or("?")
            ),
            None => {}
        }
        for (k, v) in &self.cfg.headers {
            rb = rb.header(k, v);
        }
        Ok(rb)
    }
}

pub(crate) fn to_wire_messages(system: &str, messages: &[Message]) -> Vec<Value> {
    let mut out = vec![json!({"role": "system", "content": system})];
    for m in messages {
        match m.role {
            Role::Assistant => {
                let text = m.text();
                let calls: Vec<Value> = m
                    .parts
                    .iter()
                    .filter_map(|p| match p {
                        Part::ToolUse { id, name, input } => Some(json!({
                            "id": id, "type": "function",
                            "function": {"name": name, "arguments": input.to_string()}
                        })),
                        _ => None,
                    })
                    .collect();
                let mut msg = json!({"role": "assistant", "content": if text.is_empty() { Value::Null } else { json!(text) }});
                if !calls.is_empty() {
                    msg["tool_calls"] = Value::Array(calls);
                }
                out.push(msg);
            }
            Role::User => {
                let mut content: Vec<Value> = Vec::new();
                let mut pending_images: Vec<Value> = Vec::new();
                for p in &m.parts {
                    match p {
                        Part::ToolResult { id, content: c, image, .. } => {
                            out.push(json!({"role": "tool", "tool_call_id": id, "content": c}));
                            if let Some(img) = image {
                                pending_images.push(json!({"type": "image_url", "image_url": {"url": img.data_url()}}));
                            }
                        }
                        Part::Text { text } if !text.is_empty() => content.push(json!({"type": "text", "text": text})),
                        Part::Image { image } => content.push(json!({"type": "image_url", "image_url": {"url": image.data_url()}})),
                        _ => {}
                    }
                }
                if !pending_images.is_empty() {
                    // Tool messages cannot carry images: forward them in a user turn.
                    let mut c = vec![json!({"type": "text", "text": "[image returned by the previous tool]"})];
                    c.extend(pending_images);
                    out.push(json!({"role": "user", "content": c}));
                }
                if !content.is_empty() {
                    let simple = content.len() == 1 && content[0]["type"] == "text";
                    let c = if simple { content[0]["text"].clone() } else { Value::Array(content) };
                    out.push(json!({"role": "user", "content": c}));
                }
            }
        }
    }
    out
}

#[derive(Default)]
struct PartialCall {
    id: String,
    name: String,
    args: String,
}

#[derive(Default)]
pub(crate) struct StreamState {
    calls: BTreeMap<u64, PartialCall>,
    pub turn: Turn,
    pub done: bool,
}

impl StreamState {
    pub fn handle(&mut self, ev: &Value, on_delta: DeltaFn<'_>) {
        let Some(choice) = ev["choices"].get(0) else { return };
        let delta = &choice["delta"];
        if let Some(t) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            self.turn.text.push_str(t);
            on_delta(t);
        }
        if let Some(calls) = delta["tool_calls"].as_array() {
            for (n, c) in calls.iter().enumerate() {
                let idx = c["index"].as_u64().unwrap_or(n as u64);
                let entry = self.calls.entry(idx).or_default();
                if let Some(id) = c["id"].as_str().filter(|s| !s.is_empty()) {
                    entry.id = id.to_string();
                }
                if let Some(name) = c.pointer("/function/name").and_then(Value::as_str) {
                    entry.name.push_str(name);
                }
                if let Some(a) = c.pointer("/function/arguments").and_then(Value::as_str) {
                    entry.args.push_str(a);
                }
            }
        }
        if let Some(r) = choice["finish_reason"].as_str() {
            self.turn.stop_reason = Some(r.to_string());
        }
    }

    pub fn finish(mut self) -> Turn {
        for (i, c) in std::mem::take(&mut self.calls) {
            let id = if c.id.is_empty() { format!("call_{i}") } else { c.id };
            self.turn.tool_calls.push(ToolCall { id, name: c.name, input: super::parse_args(&c.args) });
        }
        self.turn
    }
}

#[async_trait]
impl LlmProvider for OpenAiCompat {
    fn id(&self) -> &str {
        &self.id
    }

    fn model(&self) -> &str {
        &self.cfg.model
    }

    async fn chat(&self, req: &ChatRequest<'_>, on_delta: DeltaFn<'_>) -> Result<Turn> {
        let mut body = json!({
            "model": self.cfg.model,
            "messages": to_wire_messages(req.system, req.messages),
            "stream": true,
        });
        if !req.tools.is_empty() {
            body["tools"] = Value::Array(
                req.tools
                    .iter()
                    .map(
                        |t| json!({"type": "function", "function": {"name": t.name, "description": t.description, "parameters": t.schema}}),
                    )
                    .collect(),
            );
        }
        // Only send sampling knobs when explicitly configured: newer reasoning
        // models reject non-default values.
        if let Some(t) = self.cfg.temperature {
            body["temperature"] = json!(t);
        }
        let resp = self
            .request(reqwest::Method::POST, "/chat/completions")?
            .json(&body)
            .send()
            .await
            .with_context(|| format!("connecting to {}", self.base()))?;
        let resp = check_status(resp).await?;
        let mut state = StreamState::default();
        sse::for_each_line(resp, |line| {
            if let Some(data) = sse::sse_data(line) {
                if data == "[DONE]" {
                    state.done = true;
                    return Ok(false);
                }
                if let Ok(ev) = serde_json::from_str::<Value>(data) {
                    if let Some(err) = ev.get("error") {
                        anyhow::bail!("stream error: {}", err);
                    }
                    state.handle(&ev, on_delta);
                }
            }
            Ok(true)
        })
        .await?;
        Ok(state.finish())
    }

    async fn list_models(&self) -> Result<Vec<String>> {
        let resp = self.request(reqwest::Method::GET, "/models")?.send().await?;
        let v: Value = check_status(resp).await?.json().await?;
        let mut models: Vec<String> =
            v["data"].as_array().map(|a| a.iter().filter_map(|m| m["id"].as_str().map(str::to_string)).collect()).unwrap_or_default();
        models.sort();
        Ok(models)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accumulates_streamed_tool_calls() {
        let chunks = [
            r#"{"choices":[{"delta":{"role":"assistant","content":"Un momento"}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"system_status","arguments":""}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"processes\":"}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"true}"}}]}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
        ];
        let mut st = StreamState::default();
        for c in chunks {
            st.handle(&serde_json::from_str(c).unwrap(), &|_| {});
        }
        let turn = st.finish();
        assert_eq!(turn.text, "Un momento");
        assert_eq!(turn.tool_calls[0].id, "call_a");
        assert_eq!(turn.tool_calls[0].input["processes"], true);
        assert_eq!(turn.stop_reason.as_deref(), Some("tool_calls"));
    }

    #[test]
    fn tool_results_become_tool_messages() {
        let msgs = vec![Message {
            role: Role::User,
            parts: vec![Part::ToolResult { id: "c1".into(), name: "x".into(), content: "ok".into(), is_error: false, image: None }],
        }];
        let wire = to_wire_messages("sys", &msgs);
        assert_eq!(wire[1]["role"], "tool");
        assert_eq!(wire[1]["tool_call_id"], "c1");
    }
}
