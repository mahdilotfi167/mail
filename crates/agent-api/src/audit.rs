//! Append-only audit vocabulary.
//!
//! Audit records carry identifiers and outcomes, never mail bodies, message
//! subjects, recipient addresses or change keys.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{AccountId, ApprovalId, PermitId, RunId, ThreadId, TimestampMs, ToolCallId};

/// What happened.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditKind {
    #[default]
    RunStarted,
    RunFinished,
    RunCancelled,
    BudgetExceeded,
    ApprovalRequested,
    ApprovalGranted,
    ApprovalDenied,
    ApprovalExpired,
    ApprovalRejected,
    PermitIssued,
    PermitConsumed,
    PermitRejected,
    ToolAllowed,
    ToolDenied,
    ToolExecuted,
    ToolFailed,
    PolicyDenied,
    InvalidToolCall,
}

impl AuditKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RunStarted => "run_started",
            Self::RunFinished => "run_finished",
            Self::RunCancelled => "run_cancelled",
            Self::BudgetExceeded => "budget_exceeded",
            Self::ApprovalRequested => "approval_requested",
            Self::ApprovalGranted => "approval_granted",
            Self::ApprovalDenied => "approval_denied",
            Self::ApprovalExpired => "approval_expired",
            Self::ApprovalRejected => "approval_rejected",
            Self::PermitIssued => "permit_issued",
            Self::PermitConsumed => "permit_consumed",
            Self::PermitRejected => "permit_rejected",
            Self::ToolAllowed => "tool_allowed",
            Self::ToolDenied => "tool_denied",
            Self::ToolExecuted => "tool_executed",
            Self::ToolFailed => "tool_failed",
            Self::PolicyDenied => "policy_denied",
            Self::InvalidToolCall => "invalid_tool_call",
        }
    }
}

/// A redacted audit record.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AuditRecord {
    pub kind: AuditKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<AccountId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<ThreadId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<RunId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<ApprovalId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permit: Option<PermitId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<ToolCallId>,
    #[serde(default)]
    pub detail: BTreeMap<String, String>,
}

impl AuditRecord {
    pub fn new(kind: AuditKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }

    pub fn account(mut self, account: AccountId) -> Self {
        self.account = Some(account);
        self
    }

    pub fn thread(mut self, thread: ThreadId) -> Self {
        self.thread = Some(thread);
        self
    }

    pub fn run(mut self, run: RunId) -> Self {
        self.run = Some(run);
        self
    }

    pub fn approval(mut self, approval: ApprovalId) -> Self {
        self.approval = Some(approval);
        self
    }

    pub fn permit(mut self, permit: PermitId) -> Self {
        self.permit = Some(permit);
        self
    }

    pub fn call(mut self, call: ToolCallId) -> Self {
        self.call = Some(call);
        self
    }

    pub fn detail(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.detail.insert(key.into(), value.into());
        self
    }
}

/// One hash-chained audit entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AuditEntry {
    pub seq: u64,
    pub at_ms: TimestampMs,
    pub record: AuditRecord,
    pub prev_hash: String,
    pub hash: String,
}

/// Where audit entries go.
pub trait AuditSink: Send + Sync {
    fn record(&self, record: AuditRecord) -> Result<(), AuditError>;
}

/// An audit write failed.
#[derive(Debug, Error, Clone, Eq, PartialEq)]
pub enum AuditError {
    #[error("audit log is unavailable: {0}")]
    Unavailable(String),
    #[error("audit chain is broken at entry {0}")]
    BrokenChain(u64),
}

/// A no-op sink for contexts that do not audit (focused unit tests).
pub struct NoopAudit;

impl AuditSink for NoopAudit {
    fn record(&self, _record: AuditRecord) -> Result<(), AuditError> {
        Ok(())
    }
}
