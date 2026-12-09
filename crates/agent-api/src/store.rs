//! The durable conversation contract.
//!
//! The store is the source of truth. An engine loads it at each step and
//! writes changes back as [`Effect`]s; nothing important lives in engine
//! memory. The SQLite implementation lives outside this crate; the
//! conformance suite uses the in-memory implementation from `mail-agent` and
//! round-trips its snapshot to prove restart safety.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    auth::{ApprovalState, PendingApproval},
    ids::{ApprovalId, RunId, ThreadId, TimestampMs},
    message::Message,
    run::{RunState, RunStatus},
};

/// A thread and everything needed to continue it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Conversation {
    pub thread: ThreadId,
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub runs: BTreeMap<RunId, RunState>,
    #[serde(default)]
    pub approvals: Vec<PendingApproval>,
}

impl Conversation {
    pub fn new(thread: ThreadId) -> Self {
        Self {
            thread,
            ..Self::default()
        }
    }

    pub fn run(&self, run: &RunId) -> Option<&RunState> {
        self.runs.get(run)
    }

    pub fn pending_for_run(&self, run: &RunId) -> Vec<&PendingApproval> {
        self.approvals
            .iter()
            .filter(|approval| &approval.run == run && approval.state.is_pending())
            .collect()
    }

    pub fn pending(&self) -> Vec<&PendingApproval> {
        self.approvals
            .iter()
            .filter(|approval| approval.state.is_pending())
            .collect()
    }
}

/// One atomic change written by an engine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "snake_case")]
pub enum Effect {
    StartRun {
        state: Box<RunState>,
    },
    AppendMessage {
        message: Box<Message>,
    },
    SetRunStatus {
        run: RunId,
        status: RunStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    SetRunUsage {
        run: RunId,
        steps: u32,
        tool_calls: u32,
        input_tokens: u64,
        output_tokens: u64,
        cost_micros: u64,
        corrections: u32,
    },
    PutApproval {
        approval: Box<PendingApproval>,
    },
    ResolveApproval {
        approval: ApprovalId,
        state: ApprovalState,
        at_ms: TimestampMs,
    },
}

/// A store failure.
#[derive(Debug, Error, Clone, Eq, PartialEq)]
pub enum StoreError {
    #[error("thread not found")]
    NotFound,
    #[error("the run is not known")]
    RunNotFound,
    #[error("the approval is not known")]
    ApprovalNotFound,
    #[error("the permit is not known")]
    PermitNotFound,
    #[error("the approval was already resolved")]
    AlreadyResolved,
    #[error("the permit was already consumed")]
    AlreadyConsumed,
    #[error("the permit expired")]
    Expired,
    #[error("store conflict: {0}")]
    Conflict(String),
    #[error("store I/O failed: {0}")]
    Io(String),
    #[error("store failed: {0}")]
    Other(String),
}

/// The source of truth for a thread.
#[async_trait]
pub trait ConversationStore: Send + Sync {
    async fn load(&self, thread: &ThreadId) -> Result<Conversation, StoreError>;

    /// Apply all effects atomically. Partial application is a bug.
    async fn apply(&self, thread: &ThreadId, effects: Vec<Effect>) -> Result<(), StoreError>;

    async fn pending_approvals(
        &self,
        thread: &ThreadId,
    ) -> Result<Vec<PendingApproval>, StoreError>;

    async fn run(&self, run: &RunId) -> Result<Option<RunState>, StoreError>;
}
