//! The agent loop: model ⇄ tools, with confirmations, memory and persistence.

use crate::config::{Autonomy, Config};
use crate::events::{AgentEvent, EventTx};
use crate::llm::{self, ChatRequest, ImageData, LlmProvider, Message, Part, Role, ToolCall};
use crate::mcp::{McpClient, McpTool};
use crate::memory::MemoryStore;
use crate::prompts::{self, PromptContext};
use crate::telemetry::Telemetry;
use crate::tools::{self, Risk, ToolContext, ToolOutput, ToolRegistry};
use crate::util;
use anyhow::{anyhow, Result};
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::oneshot;

const MAX_HISTORY: usize = 60;

pub struct Agent {
    config: Arc<RwLock<Config>>,
    provider: Arc<dyn LlmProvider>,
    tools: ToolRegistry,
    ctx: ToolContext,
    history: Vec<Message>,
    /// When true the persona keeps replies short and markdown-free for TTS.
    pub voice_mode: bool,
    mcp: Vec<Arc<McpClient>>,
}

impl Agent {
    /// Build the agent, restore history and start configured MCP servers.
    pub async fn new(config: Config, events: EventTx) -> Result<Self> {
        let http = llm::http_client();
        let memory = MemoryStore::load(crate::config::data_dir());
        let history = memory.load_history();
        let provider = Self::make_provider(&config, http.clone())?;
        let voice_mode = config.voice.speak_replies;
        let mcp_cfgs = config.mcp_servers.clone();
        let config = Arc::new(RwLock::new(config));
        let ctx = ToolContext {
            config: config.clone(),
            memory: Arc::new(Mutex::new(memory)),
            telemetry: Arc::new(Mutex::new(Telemetry::new())),
            events: events.clone(),
            http,
        };
        let mut agent = Self { config, provider, tools: ToolRegistry::builtin(), ctx, history, voice_mode, mcp: Vec::new() };
        agent.repair_history();

        for server in mcp_cfgs.into_iter().filter(|s| s.enabled) {
            match McpClient::spawn(&server).await {
                Ok(client) => match client.list_tools().await {
                    Ok(list) => {
                        let n = list.len();
                        for info in list {
                            agent.tools.add(Arc::new(McpTool::new(client.clone(), info)));
                        }
                        agent.mcp.push(client);
                        let _ = events.send(AgentEvent::Status(format!("MCP '{}': {n} tools", server.name)));
                    }
                    Err(e) => {
                        let _ = events.send(AgentEvent::Status(format!("MCP '{}' tools/list failed: {e}", server.name)));
                    }
                },
                Err(e) => {
                    let _ = events.send(AgentEvent::Status(format!("MCP '{}' failed to start: {e}", server.name)));
                }
            }
        }
        Ok(agent)
    }

    fn make_provider(config: &Config, http: reqwest::Client) -> Result<Arc<dyn LlmProvider>> {
        let id = &config.active_provider;
        let pc =
            config.providers.get(id).or_else(|| config.providers.values().next()).ok_or_else(|| anyhow!("no AI providers configured"))?;
        Ok(llm::build_provider(id, pc, http))
    }

    pub fn config(&self) -> Config {
        self.config.read().unwrap().clone()
    }

    pub fn config_handle(&self) -> Arc<RwLock<Config>> {
        self.config.clone()
    }

    pub fn memory(&self) -> Arc<Mutex<MemoryStore>> {
        self.ctx.memory.clone()
    }

    pub fn telemetry(&self) -> Arc<Mutex<Telemetry>> {
        self.ctx.telemetry.clone()
    }

    pub fn events(&self) -> EventTx {
        self.ctx.events.clone()
    }

    /// Replace the configuration (rebuilds the model provider).
    pub fn apply_config(&mut self, cfg: Config) -> Result<()> {
        self.provider = Self::make_provider(&cfg, self.ctx.http.clone())?;
        *self.config.write().unwrap() = cfg;
        Ok(())
    }

    pub fn set_provider(&mut self, id: &str) -> Result<()> {
        let mut cfg = self.config();
        if !cfg.providers.contains_key(id) {
            anyhow::bail!("unknown provider `{id}`. Available: {}", cfg.providers.keys().cloned().collect::<Vec<_>>().join(", "));
        }
        cfg.active_provider = id.to_string();
        self.apply_config(cfg)
    }

    pub fn set_model(&mut self, model: &str) -> Result<()> {
        let mut cfg = self.config();
        let id = cfg.active_provider.clone();
        if let Some(p) = cfg.providers.get_mut(&id) {
            p.model = model.to_string();
        }
        self.apply_config(cfg)
    }

    pub fn set_language(&mut self, lang: crate::i18n::Lang) {
        self.config.write().unwrap().language = lang;
    }

    pub fn provider_id(&self) -> String {
        self.provider.id().to_string()
    }

    pub fn provider_label(&self) -> String {
        self.config.read().unwrap().provider_label(self.provider.id())
    }

    pub fn tool_names(&self) -> Vec<String> {
        self.tools.names()
    }

    pub fn history(&self) -> &[Message] {
        &self.history
    }

    pub fn clear(&mut self) {
        self.history.clear();
        self.ctx.memory.lock().unwrap().save_history(&self.history);
    }

    pub async fn list_models(&self, provider_id: &str) -> Result<Vec<String>> {
        let cfg = self.config();
        let pc = cfg.providers.get(provider_id).ok_or_else(|| anyhow!("unknown provider"))?;
        llm::build_provider(provider_id, pc, self.ctx.http.clone()).list_models().await
    }

    fn system_prompt(&self) -> String {
        let cfg = self.config.read().unwrap();
        let memories = self.ctx.memory.lock().unwrap().prompt_block(40);
        prompts::system_prompt(&PromptContext {
            config: &cfg,
            memories,
            tool_names: self.tools.names(),
            voice_mode: self.voice_mode,
            provider_label: cfg.provider_label(self.provider.id()),
        })
    }

    /// If a previous turn was interrupted between a tool call and its result,
    /// add synthetic results so the conversation stays valid for the APIs.
    fn repair_history(&mut self) {
        let Some(last) = self.history.last() else { return };
        if last.role != Role::Assistant {
            return;
        }
        let results: Vec<Part> = last
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::ToolUse { id, name, .. } => Some(Part::ToolResult {
                    id: id.clone(),
                    name: name.clone(),
                    content: "cancelled by the user".into(),
                    is_error: true,
                    image: None,
                }),
                _ => None,
            })
            .collect();
        if !results.is_empty() {
            self.history.push(Message { role: Role::User, parts: results });
        }
    }

    fn trim_history(&mut self) {
        if self.history.len() <= MAX_HISTORY {
            return;
        }
        let mut cut = self.history.len() - MAX_HISTORY;
        // Advance to a plain user message so tool_use/tool_result pairs stay intact.
        while cut < self.history.len() {
            let m = &self.history[cut];
            if m.role == Role::User && !m.has_tool_results() {
                break;
            }
            cut += 1;
        }
        self.history.drain(..cut);
    }

    fn drop_native_blocks(&mut self) {
        for m in &mut self.history {
            m.parts.retain(|p| !matches!(p, Part::Native { .. }));
        }
        self.history.retain(|m| !m.parts.is_empty());
    }

    fn emit(&self, ev: AgentEvent) {
        let _ = self.ctx.events.send(ev);
    }

    /// Send a user message and run the full tool loop. Returns the final text.
    pub async fn send(&mut self, text: &str, images: Vec<ImageData>) -> Result<String> {
        self.repair_history();
        let mut parts = Vec::new();
        if !text.trim().is_empty() {
            parts.push(Part::Text { text: text.to_string() });
        }
        for image in images {
            parts.push(Part::Image { image });
        }
        if parts.is_empty() {
            anyhow::bail!("empty message");
        }
        // Signed thinking blocks are only valid inside the turn that produced
        // them (the system prompt changes between turns), so drop old ones.
        self.drop_native_blocks();
        let turn_start = self.history.len();
        self.history.push(Message { role: Role::User, parts });
        self.emit(AgentEvent::TurnStarted);

        let result = self.run_loop().await;
        if result.is_err() {
            // Never keep a half-finished turn: it could poison later requests.
            self.history.truncate(turn_start);
        }
        self.drop_native_blocks();
        self.trim_history();
        self.ctx.memory.lock().unwrap().save_history(&self.history);
        match result {
            Ok(text) => {
                self.emit(AgentEvent::TurnFinished { text: text.clone() });
                Ok(text)
            }
            Err(e) => {
                self.emit(AgentEvent::Error(format!("{e:#}")));
                Err(e)
            }
        }
    }

    async fn run_loop(&mut self) -> Result<String> {
        let max_iter = self.config.read().unwrap().max_tool_iterations.max(1);
        let mut final_text = String::new();
        // Frozen for the whole turn: keeps prompt caching and thinking blocks valid.
        let system = self.system_prompt();
        let specs = self.tools.specs();
        for _ in 0..max_iter {
            let events = self.ctx.events.clone();
            if !final_text.is_empty() {
                let _ = events.send(AgentEvent::TextDelta("\n\n".into()));
            }
            let on_delta = move |t: &str| {
                let _ = events.send(AgentEvent::TextDelta(t.to_string()));
            };
            let req = ChatRequest { system: &system, messages: &self.history, tools: &specs };
            let turn = self.provider.chat(&req, &on_delta).await?;

            let stop = turn.stop_reason.as_deref().unwrap_or("");
            let lang = self.config.read().unwrap().language;
            if matches!(stop, "refusal" | "content_filter") {
                anyhow::bail!(match lang {
                    crate::i18n::Lang::Es => "El modelo ha rechazado esta petición. Reformúlela o cambie de proveedor.",
                    crate::i18n::Lang::En => "The model declined this request. Rephrase it or switch provider.",
                });
            }
            let truncated = matches!(stop, "max_tokens" | "length");

            if !turn.text.trim().is_empty() {
                if !final_text.is_empty() {
                    final_text.push_str("\n\n");
                }
                final_text.push_str(turn.text.trim());
            }
            let mut parts = turn.parts;
            if parts.is_empty() {
                if !turn.text.trim().is_empty() {
                    parts.push(Part::Text { text: turn.text.clone() });
                }
                for c in &turn.tool_calls {
                    parts.push(Part::ToolUse { id: c.id.clone(), name: c.name.clone(), input: c.input.clone() });
                }
            }
            if truncated {
                // A cut-off tool call may have incomplete arguments: never run it.
                parts.retain(|p| !matches!(p, Part::ToolUse { .. }));
            }
            if !parts.iter().any(|p| matches!(p, Part::Text { .. } | Part::ToolUse { .. })) {
                parts.push(Part::Text { text: "…".into() });
            }
            self.history.push(Message { role: Role::Assistant, parts });

            if truncated {
                let note = match lang {
                    crate::i18n::Lang::Es => "\n\n(Respuesta cortada: aumente max_tokens en Ajustes.)",
                    crate::i18n::Lang::En => "\n\n(Reply cut off: raise max_tokens in Settings.)",
                };
                self.emit(AgentEvent::TextDelta(note.into()));
                return Ok(final_text);
            }
            if turn.tool_calls.is_empty() {
                return Ok(final_text);
            }
            let mut results = Vec::new();
            for call in &turn.tool_calls {
                results.push(self.execute(call).await);
            }
            self.history.push(Message { role: Role::User, parts: results });
        }
        let note = match self.config.read().unwrap().language {
            crate::i18n::Lang::Es => "He alcanzado el límite de acciones encadenadas para esta petición.",
            crate::i18n::Lang::En => "I have reached the limit of chained actions for this request.",
        };
        let _ = self.ctx.events.send(AgentEvent::TextDelta(format!("\n\n{note}")));
        self.history.push(Message::assistant_text(note));
        final_text.push_str("\n\n");
        final_text.push_str(note);
        Ok(final_text)
    }

    async fn execute(&self, call: &ToolCall) -> Part {
        let result = |out: ToolOutput| Part::ToolResult {
            id: call.id.clone(),
            name: call.name.clone(),
            content: out.text,
            is_error: out.is_error,
            image: out.image,
        };
        let Some(tool) = self.tools.get(&call.name) else {
            return result(ToolOutput::error(format!("unknown tool `{}`", call.name)));
        };
        if tool.risk(&call.input) == Risk::Sensitive {
            let autonomy = self.config.read().unwrap().autonomy;
            match autonomy {
                Autonomy::Auto => {}
                Autonomy::ReadOnly => {
                    return result(ToolOutput::error("refused: J.A.R.V.I.S. is in read-only mode"));
                }
                Autonomy::Confirm => {
                    let (tx, rx) = oneshot::channel();
                    self.emit(AgentEvent::ConfirmRequest { tool: call.name.clone(), details: tool.describe_call(&call.input), reply: tx });
                    let allowed = rx.await.unwrap_or(false);
                    if !allowed {
                        self.emit(AgentEvent::ToolFinished { name: call.name.clone(), ok: false, summary: "denied".into() });
                        return result(ToolOutput::error("the user denied this action"));
                    }
                }
            }
        }
        self.emit(AgentEvent::ToolStarted { name: call.name.clone(), args: call.input.clone() });
        let out = match tool.call(call.input.clone(), &self.ctx).await {
            Ok(o) => o,
            Err(e) => ToolOutput::error(format!("{e:#}")),
        };
        self.emit(AgentEvent::ToolFinished {
            name: call.name.clone(),
            ok: !out.is_error,
            summary: util::truncate(&out.text.split_whitespace().collect::<Vec<_>>().join(" "), 160),
        });
        result(out)
    }

    /// Run a protocol directly (UI buttons). AI follow-up steps are sent as a message.
    pub async fn run_protocol(&mut self, name: &str) -> Result<String> {
        let protocol = {
            let cfg = self.config.read().unwrap();
            tools::protocol_lookup(&cfg.protocols, name).cloned()
        }
        .ok_or_else(|| anyhow!("protocol `{name}` not found"))?;
        self.emit(AgentEvent::Status(format!("Protocol: {}", protocol.name)));
        let (log, asks) = tools::run_protocol_actions(&protocol, &self.ctx.events).await;
        if asks.is_empty() {
            return Ok(log.join("\n"));
        }
        let prompt = format!(
            "[Protocol '{}' was triggered. Steps already executed: {}]\nNow carry out: {}",
            protocol.name,
            if log.is_empty() { "none".to_string() } else { log.join("; ") },
            asks.join(" Then: ")
        );
        self.send(&prompt, Vec::new()).await
    }
}
