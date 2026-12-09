use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use crate::StoreError;

pub const DEFAULT_MAX_ATTEMPTS: u32 = 5;

/// Lifecycle of a durable outbox operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboxStatus {
    Pending,
    InFlight,
    AwaitingConflict,
    Failed,
    Done,
    Cancelled,
}

impl OutboxStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InFlight => "in_flight",
            Self::AwaitingConflict => "awaiting_conflict",
            Self::Failed => "failed",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }

    pub(crate) fn parse(value: &str) -> Result<Self, StoreError> {
        match value {
            "pending" => Ok(Self::Pending),
            "in_flight" => Ok(Self::InFlight),
            "awaiting_conflict" => Ok(Self::AwaitingConflict),
            "failed" => Ok(Self::Failed),
            "done" => Ok(Self::Done),
            "cancelled" => Ok(Self::Cancelled),
            other => Err(StoreError::InvalidState {
                kind: "outbox",
                value: other.to_string(),
            }),
        }
    }
}

/// A write to enqueue. `kind` is the EWS or app operation name; `payload` is the
/// serialized operation-specific data. The store treats both as opaque.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct OutboxDraft {
    /// Optional caller-supplied id. Generated with UUID v4 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub kind: String,
    pub payload: JsonValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_item_id: Option<String>,
    /// Optional unique key used to avoid enqueueing the same write twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dedupe_key: Option<String>,
    #[serde(default = "default_max_attempts")]
    pub max_attempts: u32,
    /// UNIX milliseconds; defaults to the `now` passed to `enqueue_outbox`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_before: Option<i64>,
}

fn default_max_attempts() -> u32 {
    DEFAULT_MAX_ATTEMPTS
}

impl OutboxDraft {
    pub fn new(kind: impl Into<String>, payload: JsonValue) -> Self {
        Self {
            id: None,
            kind: kind.into(),
            payload,
            target_item_id: None,
            dedupe_key: None,
            max_attempts: DEFAULT_MAX_ATTEMPTS,
            not_before: None,
        }
    }
}

/// A persisted outbox operation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct OutboxEntry {
    pub id: String,
    pub kind: String,
    pub payload: JsonValue,
    pub status: OutboxStatus,
    pub attempts: u32,
    pub max_attempts: u32,
    /// UNIX milliseconds.
    pub next_attempt_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dedupe_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_item_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<i64>,
}

/// Result of an enqueue: `created` is false when a dedupe key matched an
/// existing row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct EnqueueOutcome {
    pub entry: OutboxEntry,
    pub created: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictStatus {
    Open,
    Resolved,
}

impl ConflictStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Resolved => "resolved",
        }
    }

    pub(crate) fn parse(value: &str) -> Result<Self, StoreError> {
        match value {
            "open" => Ok(Self::Open),
            "resolved" => Ok(Self::Resolved),
            other => Err(StoreError::InvalidState {
                kind: "conflict",
                value: other.to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictResolution {
    KeepLocal,
    KeepRemote,
    Merged,
    Discarded,
}

impl ConflictResolution {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::KeepLocal => "keep_local",
            Self::KeepRemote => "keep_remote",
            Self::Merged => "merged",
            Self::Discarded => "discarded",
        }
    }

    pub(crate) fn parse(value: &str) -> Result<Self, StoreError> {
        match value {
            "keep_local" => Ok(Self::KeepLocal),
            "keep_remote" => Ok(Self::KeepRemote),
            "merged" => Ok(Self::Merged),
            "discarded" => Ok(Self::Discarded),
            other => Err(StoreError::InvalidState {
                kind: "conflict resolution",
                value: other.to_string(),
            }),
        }
    }
}

/// A change-key or server-state conflict to inspect before retrying a write.
///
/// `local_payload` and `remote_payload` are opaque JSON snapshots supplied by
/// the sync layer; the store does not interpret them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ConflictDraft {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outbox_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_change_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_change_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_change_key: Option<String>,
    pub local_payload: JsonValue,
    pub remote_payload: JsonValue,
}

impl ConflictDraft {
    pub fn new(
        kind: impl Into<String>,
        local_payload: JsonValue,
        remote_payload: JsonValue,
    ) -> Self {
        Self {
            id: None,
            outbox_id: None,
            item_id: None,
            kind: kind.into(),
            base_change_key: None,
            local_change_key: None,
            remote_change_key: None,
            local_payload,
            remote_payload,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ConflictRecord {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outbox_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_change_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_change_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_change_key: Option<String>,
    pub local_payload: JsonValue,
    pub remote_payload: JsonValue,
    pub status: ConflictStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<ConflictResolution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution_payload: Option<JsonValue>,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<i64>,
}
