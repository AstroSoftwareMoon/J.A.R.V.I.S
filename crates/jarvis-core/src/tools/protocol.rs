//! Protocols: user-defined macros ("House Party Protocol", "Modo trabajo"…).

use super::*;
use crate::config::{Protocol, ProtocolAction};
use crate::events::AgentEvent;
use crate::util;
use serde_json::json;
use std::time::Duration;

pub(super) fn register(r: &mut ToolRegistry) {
    r.add(Arc::new(RunProtocol));
}

/// Execute the non-AI steps of a protocol. Returns a log plus the `Ask`
/// instructions that the AI should carry out next.
pub async fn run_protocol_actions(p: &Protocol, events: &EventTx) -> (Vec<String>, Vec<String>) {
    let mut log = Vec::new();
    let mut asks = Vec::new();
    for action in &p.actions {
        match action {
            ProtocolAction::Open { target } => match super::desktop::open_target(target).await {
                Ok(m) => log.push(m),
                Err(e) => log.push(format!("open {target} failed: {e}")),
            },
            ProtocolAction::Shell { command } => match util::run_shell(command, None, Duration::from_secs(120)).await {
                Ok(o) => log.push(format!("$ {command} → exit {:?} {}", o.code, o.combined(400))),
                Err(e) => log.push(format!("$ {command} failed: {e}")),
            },
            ProtocolAction::Say { text } => {
                let _ = events.send(AgentEvent::Announce(text.clone()));
                log.push(format!("said: {text}"));
            }
            ProtocolAction::Wait { ms } => tokio::time::sleep(Duration::from_millis(*ms)).await,
            ProtocolAction::Notify { title, body } => {
                let _ = super::desktop::notify(title, body).await;
                log.push(format!("notified: {title}"));
            }
            ProtocolAction::Ask { prompt } => asks.push(prompt.clone()),
        }
    }
    (log, asks)
}

pub fn find_protocol<'a>(protocols: &'a [Protocol], name: &str) -> Option<&'a Protocol> {
    let n = name.trim().to_lowercase();
    protocols
        .iter()
        .find(|p| p.name.to_lowercase() == n)
        .or_else(|| protocols.iter().find(|p| p.triggers.iter().any(|t| t.to_lowercase() == n)))
        .or_else(|| protocols.iter().find(|p| p.name.to_lowercase().contains(&n) || n.contains(&p.name.to_lowercase())))
}

struct RunProtocol;

fn has_shell(p: &Protocol) -> bool {
    p.actions.iter().any(|a| matches!(a, ProtocolAction::Shell { .. }))
}

#[async_trait]
impl Tool for RunProtocol {
    fn name(&self) -> String {
        "run_protocol".into()
    }
    fn description(&self) -> String {
        "Execute one of the user's configured protocols (named automation macros, listed in the system \
         prompt). Returns what was done and any follow-up instructions you must then carry out."
            .into()
    }
    fn schema(&self) -> Value {
        schema(json!({"name": {"type": "string", "description": "Protocol name"}}), &["name"])
    }
    fn risk(&self, _args: &Value) -> Risk {
        // Protocols are written by the user in their own config file, so running
        // them is not gated (read-only mode still blocks shell steps below).
        Risk::Safe
    }
    async fn call(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        let name = req_str(&args, "name")?;
        let protocol = {
            let cfg = ctx.config.read().unwrap();
            find_protocol(&cfg.protocols, &name).cloned()
        };
        let Some(p) = protocol else {
            let names: Vec<String> = ctx.config.read().unwrap().protocols.iter().map(|p| p.name.clone()).collect();
            return Ok(ToolOutput::error(format!("protocol `{name}` not found. Available: {}", names.join(", "))));
        };
        if has_shell(&p) && ctx.config.read().unwrap().autonomy == crate::config::Autonomy::ReadOnly {
            return Ok(ToolOutput::error("read-only mode: protocols with shell steps are disabled"));
        }
        let (log, asks) = run_protocol_actions(&p, &ctx.events).await;
        let mut text = format!("Protocol '{}' executed.\n{}", p.name, log.join("\n"));
        if !asks.is_empty() {
            text.push_str("\n\nNow carry out these follow-up steps with your tools:\n");
            for a in asks {
                text.push_str(&format!("- {a}\n"));
            }
        }
        Ok(ToolOutput::text(text))
    }
}
