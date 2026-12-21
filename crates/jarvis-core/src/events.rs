//! Events emitted by the agent to whichever front-end is attached (GUI, CLI, voice loop).

use crate::llm::ImageData;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};

#[derive(Debug)]
pub enum AgentEvent {
    TurnStarted,
    /// Streamed text fragment from the model.
    TextDelta(String),
    ToolStarted {
        name: String,
        args: Value,
    },
    ToolFinished {
        name: String,
        ok: bool,
        summary: String,
    },
    /// Image produced by a tool (e.g. a screenshot) to show in the UI.
    ToolImage {
        name: String,
        image: ImageData,
    },
    /// The final assistant text of the turn.
    TurnFinished {
        text: String,
    },
    Error(String),
    /// Something the user should hear even when idle (timers, protocol `say`).
    Announce(String),
    /// Informational status line.
    Status(String),
    /// A sensitive tool wants to run; reply `true` to allow.
    ConfirmRequest {
        tool: String,
        details: String,
        reply: oneshot::Sender<bool>,
    },
}

pub type EventTx = mpsc::UnboundedSender<AgentEvent>;
pub type EventRx = mpsc::UnboundedReceiver<AgentEvent>;

pub fn channel() -> (EventTx, EventRx) {
    mpsc::unbounded_channel()
}
