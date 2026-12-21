//! Tools ("action modules") the AI can call to act on the computer and the world.

mod desktop;
mod files;
mod memory_tools;
mod protocol;
mod system;
mod web;

pub use protocol::{find_protocol as protocol_lookup, run_protocol_actions};

use crate::config::Config;
use crate::events::EventTx;
use crate::llm::{ImageData, ToolSpec};
use crate::memory::MemoryStore;
use crate::telemetry::Telemetry;
use anyhow::Result;
use async_trait::async_trait;
use serde_json::Value;
use std::sync::{Arc, Mutex, RwLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    Safe,
    /// Requires confirmation in `Confirm` autonomy and is refused in `ReadOnly`.
    Sensitive,
}

#[derive(Debug, Clone, Default)]
pub struct ToolOutput {
    pub text: String,
    pub image: Option<ImageData>,
    pub is_error: bool,
}

impl ToolOutput {
    pub fn text(t: impl Into<String>) -> Self {
        Self { text: t.into(), ..Default::default() }
    }

    pub fn error(t: impl Into<String>) -> Self {
        Self { text: t.into(), is_error: true, ..Default::default() }
    }

    pub fn json(v: &impl serde::Serialize) -> Self {
        Self::text(serde_json::to_string_pretty(v).unwrap_or_default())
    }
}

/// Shared state handed to every tool invocation.
#[derive(Clone)]
pub struct ToolContext {
    pub config: Arc<RwLock<Config>>,
    pub memory: Arc<Mutex<MemoryStore>>,
    pub telemetry: Arc<Mutex<Telemetry>>,
    pub events: EventTx,
    pub http: reqwest::Client,
}

impl ToolContext {
    pub fn lang(&self) -> crate::i18n::Lang {
        self.config.read().map(|c| c.language).unwrap_or_default()
    }
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> String;
    fn description(&self) -> String;
    fn schema(&self) -> Value;
    fn risk(&self, _args: &Value) -> Risk {
        Risk::Safe
    }
    /// Human-readable description of what a call will do (for the confirm dialog).
    fn describe_call(&self, args: &Value) -> String {
        format!("{} {}", self.name(), serde_json::to_string_pretty(args).unwrap_or_default())
    }
    async fn call(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput>;
}

#[derive(Clone, Default)]
pub struct ToolRegistry {
    tools: Vec<Arc<dyn Tool>>,
}

impl ToolRegistry {
    /// All built-in tools.
    pub fn builtin() -> Self {
        let mut r = Self::default();
        system::register(&mut r);
        desktop::register(&mut r);
        web::register(&mut r);
        files::register(&mut r);
        memory_tools::register(&mut r);
        protocol::register(&mut r);
        r
    }

    pub fn add(&mut self, tool: Arc<dyn Tool>) {
        let name = tool.name();
        self.tools.retain(|t| t.name() != name);
        self.tools.push(tool);
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.iter().find(|t| t.name() == name).cloned()
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        self.tools.iter().map(|t| ToolSpec { name: t.name(), description: t.description(), schema: t.schema() }).collect()
    }

    pub fn names(&self) -> Vec<String> {
        self.tools.iter().map(|t| t.name()).collect()
    }

    pub fn len(&self) -> usize {
        self.tools.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }
}

// ---------- argument helpers ----------

pub(crate) fn arg_str(args: &Value, key: &str) -> Option<String> {
    match args.get(key)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub(crate) fn req_str(args: &Value, key: &str) -> Result<String> {
    arg_str(args, key).ok_or_else(|| anyhow::anyhow!("missing required argument `{key}`"))
}

pub(crate) fn arg_bool(args: &Value, key: &str) -> Option<bool> {
    match args.get(key)? {
        Value::Bool(b) => Some(*b),
        Value::String(s) => Some(matches!(s.as_str(), "true" | "yes" | "1")),
        _ => None,
    }
}

pub(crate) fn arg_f64(args: &Value, key: &str) -> Option<f64> {
    match args.get(key)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Shorthand for a JSON-schema object.
pub(crate) fn schema(props: Value, required: &[&str]) -> Value {
    serde_json::json!({ "type": "object", "properties": props, "required": required })
}
