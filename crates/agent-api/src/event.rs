//! The single event vocabulary shared by the UI, IPC, audit and tests.

use serde::{Deserialize, Serialize};

use crate::{
    auth::{PendingApproval, Review},
    ids::{RunId, ToolCallId},
    run::RunStatus,
    tool::{ToolCall, ToolOutcome},
};

/// How a model turn ended.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    Stop,
    Length,
    ToolCalls,
    ContentFilter,
    Other(String),
}

/// Use is reported with every model turn.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_micros: u64,
}

/// One event of an agent run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentEvent {
    pub run: RunId,
    /// Monotonic within a run. A resumed run keeps counting.
    pub seq: u64,
    pub kind: AgentEventKind,
}

/// The event payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEventKind {
    RunStatus {
        status: RunStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    TextDelta {
        message_id: crate::ids::MessageId,
        delta: String,
    },
    ReasoningDelta {
        message_id: crate::ids::MessageId,
        delta: String,
    },
    ToolCallStarted {
        /// The assistant message this call belongs to, so a live view can place
        /// the call before the message is stored.
        message_id: crate::ids::MessageId,
        call_id: ToolCallId,
        name: String,
    },
    ToolCallArgs {
        call_id: ToolCallId,
        delta: String,
    },
    ToolCall {
        call: ToolCall,
    },
    ToolResult {
        outcome: ToolOutcome,
    },
    ApprovalRequired {
        approval: Box<PendingApproval>,
        review: Box<Review>,
    },
    Usage {
        usage: Usage,
    },
    Finish {
        status: RunStatus,
    },
    Error {
        code: String,
        message: String,
        #[serde(default)]
        retryable: bool,
    },
}

impl AgentEvent {
    pub fn new(run: RunId, seq: u64, kind: AgentEventKind) -> Self {
        Self { run, seq, kind }
    }

    pub fn text_delta(
        run: RunId,
        seq: u64,
        message_id: crate::ids::MessageId,
        delta: impl Into<String>,
    ) -> Self {
        Self::new(
            run,
            seq,
            AgentEventKind::TextDelta {
                message_id,
                delta: delta.into(),
            },
        )
    }
}
