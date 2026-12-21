//! # J.A.R.V.I.S. core
//!
//! Provider-agnostic AI agent with streaming, tool calling, long-term memory,
//! protocols (macros) and MCP support. Front-ends (GUI, CLI, voice) drive an
//! [`agent::Agent`] and listen to [`events::AgentEvent`]s.

pub mod agent;
pub mod config;
pub mod events;
pub mod i18n;
pub mod llm;
pub mod mcp;
pub mod media;
pub mod memory;
pub mod prompts;
pub mod telemetry;
pub mod tools;
pub mod util;

pub use agent::Agent;
pub use config::Config;
pub use events::AgentEvent;
pub use i18n::{tr, Lang};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
