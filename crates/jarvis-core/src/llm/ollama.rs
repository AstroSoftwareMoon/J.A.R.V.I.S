//! Native Ollama `/api/chat` with streaming, tools and vision (local models).

use super::{check_status, sse, ChatRequest, DeltaFn, LlmProvider, Message, Part, Role, ToolCall, Turn};
use crate::config::ProviderConfig;
use anyhow::{Context, Result};
use async_trait::async_trait;
use serde_json::{json, Value};

pub struct Ollama {
    id: String,
    cfg: ProviderConfig,
    http: reqwest::Client,
}

impl Ollama {
    pub fn new(id: &str, cfg: ProviderConfig, http: reqwest::Client) -> Self {
        Self { id: id.to_string(), cfg, http }
    }

    fn base(&self) -> String {
        self.cfg.base_url.clone().unwrap_or_else(|| "http://localhost:11434".into()).trim_end_matches('/').to_string()
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let mut rb = self.http.request(method, format!("{}{}", self.base(), path));
        if let Some(k) = self.cfg.resolve_api_key() {
            rb = rb.bearer_auth(k);
        }
        for (k, v) in &self.cfg.headers {
            rb = rb.header(k, v);
        }
        rb
    }
}

pub(crate) fn to_wire_messages(system: &str, messages: &[Message]) -> Vec<Value> {
    let mut out = vec![json!({"role": "system", "content": system})];
    for m in messages {
        match m.role {
            Role::Assistant => {
                let calls: Vec<Value> = m
                    .parts
                    .iter()
                    .filter_map(|p| match p {
                        Part::ToolUse { name, input, .. } => Some(json!({"function": {"name": name, "arguments": input}})),
                        _ => None,
                    })
                    .collect();
                let mut msg = json!({"role": "assistant", "content": m.text()});
                if !calls.is_empty() {
                    msg["tool_calls"] = Value::Array(calls);
                }
                out.push(msg);
            }
            Role::User => {
                let mut text = Vec::new();
                let mut images = Vec::new();
                for p in &m.parts {
                    match p {
                        Part::ToolResult { name, content, image, .. } => {
                            let mut msg = json!({"role": "tool", "content": content, "tool_name": name});
                            if let Some(img) = image {
                                msg["images"] = json!([img.data]);
                            }
                            out.push(msg);
                        }
                        Part::Text { text: t } => text.push(t.clone()),
                        Part::Image { image } => images.push(json!(image.data)),
                        _ => {}
                    }
                }
                if !text.is_empty() || !images.is_empty() {
                    let mut msg = json!({"role": "user", "content": text.join("\n")});
                    if !images.is_empty() {
                        msg["images"] = Value::Array(images);
                    }
                    out.push(msg);
                }
            }
        }
    }
    out
}

#[async_trait]
impl LlmProvider for Ollama {
    fn id(&self) -> &str {
        &self.id
    }

    fn model(&self) -> &str {
        &self.cfg.model
    }

    async fn chat(&self, req: &ChatRequest<'_>, on_delta: DeltaFn<'_>) -> Result<Turn> {
        let mut options = json!({ "num_ctx": self.cfg.context_window.unwrap_or(8192) });
        if let Some(t) = self.cfg.temperature {
            options["temperature"] = json!(t);
        }
        let mut body = json!({
            "model": self.cfg.model,
            "messages": to_wire_messages(req.system, req.messages),
            "stream": true,
            "options": options,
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
        let resp = self
            .request(reqwest::Method::POST, "/api/chat")
            .json(&body)
            .send()
            .await
            .with_context(|| format!("cannot reach Ollama at {} — is `ollama serve` running?", self.base()))?;
        let resp = check_status(resp).await?;
        let mut turn = Turn::default();
        let mut n = 0usize;
        sse::for_each_line(resp, |line| {
            if line.trim().is_empty() {
                return Ok(true);
            }
            let ev: Value = match serde_json::from_str(line) {
                Ok(v) => v,
                Err(_) => return Ok(true),
            };
            if let Some(err) = ev["error"].as_str() {
                anyhow::bail!("Ollama: {err}");
            }
            if let Some(t) = ev.pointer("/message/content").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                turn.text.push_str(t);
                on_delta(t);
            }
            if let Some(calls) = ev.pointer("/message/tool_calls").and_then(Value::as_array) {
                for c in calls {
                    let name = c.pointer("/function/name").and_then(Value::as_str).unwrap_or("").to_string();
                    let input = match c.pointer("/function/arguments") {
                        Some(Value::String(s)) => super::parse_args(s),
                        Some(v) => v.clone(),
                        None => json!({}),
                    };
                    n += 1;
                    turn.tool_calls.push(ToolCall { id: format!("ollama_call_{n}"), name, input });
                }
            }
            if ev["done"].as_bool() == Some(true) {
                turn.stop_reason = ev["done_reason"].as_str().map(str::to_string);
                return Ok(false);
            }
            Ok(true)
        })
        .await?;
        Ok(turn)
    }

    async fn list_models(&self) -> Result<Vec<String>> {
        let resp = self.request(reqwest::Method::GET, "/api/tags").send().await?;
        let v: Value = check_status(resp).await?.json().await?;
        Ok(v["models"].as_array().map(|a| a.iter().filter_map(|m| m["name"].as_str().map(str::to_string)).collect()).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::ImageData;

    #[test]
    fn images_and_tools_map_to_ollama_format() {
        let msgs = vec![
            Message {
                role: Role::User,
                parts: vec![
                    Part::Text { text: "¿Qué ves?".into() },
                    Part::Image { image: ImageData { media_type: "image/png".into(), data: "AAAA".into() } },
                ],
            },
            Message { role: Role::Assistant, parts: vec![Part::ToolUse { id: "1".into(), name: "screenshot".into(), input: json!({}) }] },
        ];
        let wire = to_wire_messages("sys", &msgs);
        assert_eq!(wire[1]["images"][0], "AAAA");
        assert_eq!(wire[2]["tool_calls"][0]["function"]["name"], "screenshot");
    }
}
