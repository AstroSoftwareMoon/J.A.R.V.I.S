//! Minimal Model Context Protocol client (stdio transport). Lets J.A.R.V.I.S.
//! use any MCP server (filesystem, GitHub, Home Assistant, browsers, databases…)
//! as extra tools.

use crate::config::McpServerConfig;
use crate::tools::{Risk, Tool, ToolContext, ToolOutput};
use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::{oneshot, Mutex};

const PROTOCOL_VERSION: &str = "2025-06-18";

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>;

pub struct McpClient {
    pub name: String,
    pub trusted: bool,
    stdin: Mutex<ChildStdin>,
    pending: Pending,
    next_id: AtomicU64,
    _child: Mutex<Child>,
}

#[derive(Debug, Clone)]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

impl McpClient {
    pub async fn spawn(cfg: &McpServerConfig) -> Result<Arc<Self>> {
        let mut cmd = tokio::process::Command::new(&cfg.command);
        cmd.args(&cfg.args).envs(&cfg.env).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().with_context(|| format!("starting MCP server `{}`", cfg.name))?;
        let stdin = child.stdin.take().ok_or_else(|| anyhow!("no stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| anyhow!("no stdout"))?;
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));

        let p = pending.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
                let Some(id) = msg.get("id").and_then(Value::as_u64) else { continue };
                if msg.get("method").is_some() {
                    continue; // server→client request: not supported, ignore
                }
                if let Some(tx) = p.lock().await.remove(&id) {
                    let res = match msg.get("error") {
                        Some(e) => Err(anyhow!("MCP error: {}", e.get("message").and_then(Value::as_str).unwrap_or("unknown"))),
                        None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                    };
                    let _ = tx.send(res);
                }
            }
            // Server exited: fail everything still waiting.
            for (_, tx) in p.lock().await.drain() {
                let _ = tx.send(Err(anyhow!("MCP server closed")));
            }
        });

        let client = Arc::new(Self {
            name: cfg.name.clone(),
            trusted: cfg.trusted,
            stdin: Mutex::new(stdin),
            pending,
            next_id: AtomicU64::new(1),
            _child: Mutex::new(child),
        });
        client
            .request(
                "initialize",
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": {"name": "jarvis", "version": env!("CARGO_PKG_VERSION")}
                }),
            )
            .await?;
        client.notify("notifications/initialized", json!({})).await?;
        Ok(client)
    }

    async fn write(&self, msg: &Value) -> Result<()> {
        let mut s = serde_json::to_string(msg)?;
        s.push('\n');
        let mut stdin = self.stdin.lock().await;
        stdin.write_all(s.as_bytes()).await?;
        stdin.flush().await?;
        Ok(())
    }

    async fn notify(&self, method: &str, params: Value) -> Result<()> {
        self.write(&json!({"jsonrpc": "2.0", "method": method, "params": params})).await
    }

    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).await?;
        match tokio::time::timeout(Duration::from_secs(120), rx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => Err(anyhow!("MCP server `{}` dropped the request", self.name)),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(anyhow!("MCP request `{method}` timed out"))
            }
        }
    }

    pub async fn list_tools(&self) -> Result<Vec<McpToolInfo>> {
        let mut out = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let params = match &cursor {
                Some(c) => json!({"cursor": c}),
                None => json!({}),
            };
            let res = self.request("tools/list", params).await?;
            for t in res["tools"].as_array().cloned().unwrap_or_default() {
                out.push(McpToolInfo {
                    name: t["name"].as_str().unwrap_or("").to_string(),
                    description: t["description"].as_str().unwrap_or("").to_string(),
                    schema: t.get("inputSchema").cloned().unwrap_or_else(|| json!({"type": "object", "properties": {}})),
                });
            }
            cursor = res["nextCursor"].as_str().map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        Ok(out)
    }

    pub async fn call_tool(&self, name: &str, args: Value) -> Result<ToolOutput> {
        let res = self.request("tools/call", json!({"name": name, "arguments": args})).await?;
        let mut text = Vec::new();
        let mut image = None;
        for c in res["content"].as_array().cloned().unwrap_or_default() {
            match c["type"].as_str() {
                Some("text") => text.push(c["text"].as_str().unwrap_or("").to_string()),
                Some("image") if image.is_none() => {
                    image = Some(crate::llm::ImageData {
                        media_type: c["mimeType"].as_str().unwrap_or("image/png").to_string(),
                        data: c["data"].as_str().unwrap_or("").to_string(),
                    })
                }
                Some("resource") => text.push(c["resource"]["text"].as_str().unwrap_or("").to_string()),
                _ => {}
            }
        }
        if let Some(sc) = res.get("structuredContent").filter(|_| text.is_empty()) {
            text.push(sc.to_string());
        }
        Ok(ToolOutput { text: crate::util::truncate(&text.join("\n"), 20_000), image, is_error: res["isError"].as_bool().unwrap_or(false) })
    }
}

/// An MCP tool exposed to the model as `<server>__<tool>`.
pub struct McpTool {
    client: Arc<McpClient>,
    info: McpToolInfo,
    exposed: String,
}

impl McpTool {
    pub fn new(client: Arc<McpClient>, info: McpToolInfo) -> Self {
        let clean =
            |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect::<String>();
        let mut exposed = format!("{}__{}", clean(&client.name), clean(&info.name));
        exposed.truncate(64);
        Self { client, info, exposed }
    }
}

#[async_trait]
impl Tool for McpTool {
    fn name(&self) -> String {
        self.exposed.clone()
    }
    fn description(&self) -> String {
        format!("[MCP:{}] {}", self.client.name, self.info.description)
    }
    fn schema(&self) -> Value {
        self.info.schema.clone()
    }
    fn risk(&self, _args: &Value) -> Risk {
        if self.client.trusted {
            Risk::Safe
        } else {
            Risk::Sensitive
        }
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        self.client.call_tool(&self.info.name, args).await
    }
}
