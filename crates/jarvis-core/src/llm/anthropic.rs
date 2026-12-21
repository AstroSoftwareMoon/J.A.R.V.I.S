//! Anthropic Messages API (Claude) with streaming + native tool use + vision.

use super::{check_status, merged, sse, ChatRequest, DeltaFn, LlmProvider, Message, Part, Role, ToolCall, Turn};
use crate::config::ProviderConfig;
use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const DEFAULT_BASE: &str = "https://api.anthropic.com";
const API_VERSION: &str = "2023-06-01";

pub struct Anthropic {
    id: String,
    cfg: ProviderConfig,
    http: reqwest::Client,
}

impl Anthropic {
    pub fn new(id: &str, cfg: ProviderConfig, http: reqwest::Client) -> Self {
        Self { id: id.to_string(), cfg, http }
    }

    fn base(&self) -> String {
        self.cfg.base_url.clone().unwrap_or_else(|| DEFAULT_BASE.into()).trim_end_matches('/').to_string()
    }

    fn request(&self, method: reqwest::Method, path: &str) -> Result<reqwest::RequestBuilder> {
        let key = self.cfg.resolve_api_key().ok_or_else(|| {
            anyhow!(
                "Anthropic API key missing: set {} or api_key in config",
                self.cfg.api_key_env.as_deref().unwrap_or("ANTHROPIC_API_KEY")
            )
        })?;
        let mut rb =
            self.http.request(method, format!("{}{}", self.base(), path)).header("x-api-key", key).header("anthropic-version", API_VERSION);
        for (k, v) in &self.cfg.headers {
            rb = rb.header(k, v);
        }
        Ok(rb)
    }
}

pub(crate) fn to_wire_messages(messages: &[Message]) -> Vec<Value> {
    merged(messages)
        .iter()
        .filter_map(|m| {
            let content: Vec<Value> = m
                .parts
                .iter()
                .filter_map(|p| match p {
                    Part::Text { text } if text.trim().is_empty() => None,
                    Part::Text { text } => Some(json!({"type": "text", "text": text})),
                    Part::Image { image } => Some(json!({
                        "type": "image",
                        "source": {"type": "base64", "media_type": image.media_type, "data": image.data}
                    })),
                    Part::Native { block } => Some(block.clone()),
                    Part::ToolUse { id, name, input } => Some(json!({"type": "tool_use", "id": id, "name": name, "input": input})),
                    Part::ToolResult { id, content, is_error, image, .. } => {
                        let mut blocks = vec![json!({"type": "text", "text": if content.is_empty() { "(empty)" } else { content }})];
                        if let Some(img) = image {
                            blocks.push(json!({
                                "type": "image",
                                "source": {"type": "base64", "media_type": img.media_type, "data": img.data}
                            }));
                        }
                        Some(json!({"type": "tool_result", "tool_use_id": id, "content": blocks, "is_error": is_error}))
                    }
                })
                .collect();
            if content.is_empty() {
                return None;
            }
            let role = match m.role {
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            Some(json!({"role": role, "content": content}))
        })
        .collect()
}

#[derive(Default)]
struct Block {
    kind: String,
    /// The block exactly as announced, completed with its deltas.
    raw: Value,
    json: String,
}

fn append(raw: &mut Value, key: &str, more: &str) {
    let mut s = raw[key].as_str().unwrap_or("").to_string();
    s.push_str(more);
    raw[key] = Value::String(s);
}

/// Incremental parser for the Anthropic event stream.
#[derive(Default)]
pub(crate) struct StreamState {
    blocks: BTreeMap<u64, Block>,
    pub turn: Turn,
    pub done: bool,
}

impl StreamState {
    pub fn handle(&mut self, ev: &Value, on_delta: DeltaFn<'_>) -> Result<()> {
        let idx = ev.get("index").and_then(Value::as_u64).unwrap_or(0);
        match ev.get("type").and_then(Value::as_str).unwrap_or("") {
            "content_block_start" => {
                let raw = ev["content_block"].clone();
                let kind = raw["type"].as_str().unwrap_or("").to_string();
                if kind == "text" {
                    if let Some(t) = raw["text"].as_str().filter(|t| !t.is_empty()) {
                        self.turn.text.push_str(t);
                        on_delta(t);
                    }
                }
                self.blocks.insert(idx, Block { kind, raw, json: String::new() });
            }
            "content_block_delta" => {
                let d = &ev["delta"];
                let Some(b) = self.blocks.get_mut(&idx) else { return Ok(()) };
                match d["type"].as_str().unwrap_or("") {
                    "text_delta" => {
                        if let Some(t) = d["text"].as_str() {
                            append(&mut b.raw, "text", t);
                            self.turn.text.push_str(t);
                            on_delta(t);
                        }
                    }
                    "input_json_delta" => b.json.push_str(d["partial_json"].as_str().unwrap_or("")),
                    "thinking_delta" => append(&mut b.raw, "thinking", d["thinking"].as_str().unwrap_or("")),
                    "signature_delta" => append(&mut b.raw, "signature", d["signature"].as_str().unwrap_or("")),
                    _ => {}
                }
            }
            "content_block_stop" => {
                if let Some(b) = self.blocks.remove(&idx) {
                    match b.kind.as_str() {
                        "tool_use" => {
                            let id = b.raw["id"].as_str().unwrap_or("").to_string();
                            let name = b.raw["name"].as_str().unwrap_or("").to_string();
                            let input = super::parse_args(&b.json);
                            self.turn.parts.push(Part::ToolUse { id: id.clone(), name: name.clone(), input: input.clone() });
                            self.turn.tool_calls.push(ToolCall { id, name, input });
                        }
                        "text" => self.turn.parts.push(Part::Text { text: b.raw["text"].as_str().unwrap_or("").to_string() }),
                        "thinking" | "redacted_thinking" => self.turn.parts.push(Part::Native { block: b.raw }),
                        _ => {}
                    }
                }
            }
            "message_delta" => {
                if let Some(r) = ev.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    self.turn.stop_reason = Some(r.to_string());
                }
            }
            "message_stop" => self.done = true,
            "error" => {
                let msg = ev.pointer("/error/message").and_then(Value::as_str).unwrap_or("unknown error");
                anyhow::bail!("Anthropic stream error: {msg}");
            }
            _ => {}
        }
        Ok(())
    }
}

#[async_trait]
impl LlmProvider for Anthropic {
    fn id(&self) -> &str {
        &self.id
    }

    fn model(&self) -> &str {
        &self.cfg.model
    }

    async fn chat(&self, req: &ChatRequest<'_>, on_delta: DeltaFn<'_>) -> Result<Turn> {
        let mut body = json!({
            "model": self.cfg.model,
            "max_tokens": self.cfg.max_tokens,
            "system": req.system,
            "messages": to_wire_messages(req.messages),
            "stream": true,
            // Reuse the unchanged prefix (tools, system, history) between steps.
            "cache_control": {"type": "ephemeral"},
        });
        if !req.tools.is_empty() {
            body["tools"] = Value::Array(
                req.tools.iter().map(|t| json!({"name": t.name, "description": t.description, "input_schema": t.schema})).collect(),
            );
        }
        // Current Claude models reject sampling parameters: depth is controlled
        // with `effort` instead.
        if let Some(e) = self.cfg.effort.as_deref().filter(|e| !e.is_empty()) {
            body["output_config"] = json!({ "effort": e });
        }
        let resp = self.request(reqwest::Method::POST, "/v1/messages")?.json(&body).send().await.context("connecting to Anthropic")?;
        let resp = check_status(resp).await?;
        let mut state = StreamState::default();
        sse::for_each_line(resp, |line| {
            if let Some(data) = sse::sse_data(line) {
                if let Ok(ev) = serde_json::from_str::<Value>(data) {
                    state.handle(&ev, on_delta)?;
                }
            }
            Ok(!state.done)
        })
        .await?;
        Ok(state.turn)
    }

    async fn list_models(&self) -> Result<Vec<String>> {
        let resp = self.request(reqwest::Method::GET, "/v1/models?limit=100")?.send().await?;
        let v: Value = check_status(resp).await?.json().await?;
        Ok(v["data"].as_array().map(|a| a.iter().filter_map(|m| m["id"].as_str().map(str::to_string)).collect()).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn parses_text_and_tool_use_stream() {
        let events = [
            r#"{"type":"message_start","message":{"id":"m1"}}"#,
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Por supuesto, "}}"#,
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"señor."}}"#,
            r#"{"type":"content_block_stop","index":0}"#,
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"weather","input":{}}}"#,
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"loca"}}"#,
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"tion\":\"Madrid\"}"}}"#,
            r#"{"type":"content_block_stop","index":1}"#,
            r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"}}"#,
            r#"{"type":"message_stop"}"#,
        ];
        let seen = Mutex::new(String::new());
        let cb = |t: &str| seen.lock().unwrap().push_str(t);
        let mut st = StreamState::default();
        for e in events {
            st.handle(&serde_json::from_str(e).unwrap(), &cb).unwrap();
        }
        assert!(st.done);
        assert_eq!(st.turn.text, "Por supuesto, señor.");
        assert_eq!(*seen.lock().unwrap(), "Por supuesto, señor.");
        assert_eq!(st.turn.tool_calls.len(), 1);
        assert_eq!(st.turn.tool_calls[0].name, "weather");
        assert_eq!(st.turn.tool_calls[0].input["location"], "Madrid");
        assert_eq!(st.turn.stop_reason.as_deref(), Some("tool_use"));
    }

    #[test]
    fn thinking_blocks_are_echoed_unchanged_and_in_order() {
        let events = [
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}"#,
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig=="}}"#,
            r#"{"type":"content_block_stop","index":0}"#,
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"t1","name":"weather","input":{}}}"#,
            r#"{"type":"content_block_stop","index":1}"#,
        ];
        let mut st = StreamState::default();
        for e in events {
            st.handle(&serde_json::from_str(e).unwrap(), &|_| {}).unwrap();
        }
        let wire = to_wire_messages(&[Message { role: Role::Assistant, parts: st.turn.parts }]);
        assert_eq!(wire[0]["content"][0], json!({"type": "thinking", "thinking": "", "signature": "sig=="}));
        assert_eq!(wire[0]["content"][1]["type"], "tool_use");
    }

    #[test]
    fn wire_format_merges_roles_and_maps_tool_results() {
        let msgs = vec![
            Message::user_text("hola"),
            Message {
                role: Role::Assistant,
                parts: vec![Part::ToolUse { id: "t1".into(), name: "get_datetime".into(), input: json!({}) }],
            },
            Message {
                role: Role::User,
                parts: vec![Part::ToolResult {
                    id: "t1".into(),
                    name: "get_datetime".into(),
                    content: "12:00".into(),
                    is_error: false,
                    image: None,
                }],
            },
            Message::user_text("gracias"),
        ];
        let wire = to_wire_messages(&msgs);
        assert_eq!(wire.len(), 3);
        assert_eq!(wire[2]["content"][0]["type"], "tool_result");
        assert_eq!(wire[2]["content"][1]["text"], "gracias");
    }
}
