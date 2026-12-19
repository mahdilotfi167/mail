//! Engine-neutral agent contracts.
//!
//! This crate contains types and traits only. It has no provider, storage or
//! UI dependency, so the native engine, the services and a future third-party
//! engine adapter all speak the same vocabulary.

pub mod audit;
pub mod auth;
pub mod event;
pub mod ids;
pub mod message;
pub mod model;
pub mod run;
pub mod store;
pub mod tool;
pub mod traits;
pub mod validate;

pub use audit::{AuditEntry, AuditError, AuditKind, AuditRecord, AuditSink, NoopAudit};
pub use auth::{
    ApprovalActor, ApprovalDecision, ApprovalState, ApprovalStore, AuthorizationPolicy,
    ConsumedPermit, Decision, GateDecision, GateError, PendingApproval, Permit, PermitClaims,
    PermitError, PermitRecord, PermitVerifier, PolicyDecision, Recipient, ResourceVersion, Review,
    ReviewDiff, ReviewDraft, ReviewError, ReviewSource, RiskLevel,
};
pub use event::{AgentEvent, AgentEventKind, FinishReason, Usage};
pub use ids::{
    AccountId, ApprovalId, MessageId, PermitId, RunId, ThreadId, TimestampMs, ToolCallId,
};
pub use message::{
    ChatMessage, ContextItem, ContextKind, ContextOrigin, ContextPart, Message, Part, ProviderBlob,
    Role,
};
pub use model::{
    ChatModel, ChatRequest, LlmError, LlmErrorKind, ModelEvent, ModelInfo, ToolChoice,
};
pub use run::{Clock, ManualClock, RunLimits, RunState, RunStatus, SystemClock, TurnInput};
pub use store::{Conversation, ConversationStore, Effect, StoreError};
pub use tool::{Egress, ToolCall, ToolClass, ToolOutcome, ToolScope, ToolSpec, ToolStatus};
pub use traits::{
    AgentEngine, ContextError, ContextPlan, ContextPolicy, Gate, RunContext, Services, ToolHost,
};
pub use validate::validate_arguments;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Host-assigned citation refs (`m3`, `p1`, `e2`, `d1`). A new run continues
/// from the largest ref already present in the chat.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefTable {
    #[serde(default)]
    counters: std::collections::BTreeMap<String, u64>,
}

impl RefTable {
    pub fn from_refs<'a>(refs: impl IntoIterator<Item = &'a str>) -> Self {
        let mut table = Self::default();
        for item in refs {
            let mut chars = item.chars();
            let Some(prefix) = chars.next() else { continue };
            if !matches!(prefix, 'm' | 'p' | 'e' | 'd') {
                continue;
            }
            let Ok(number) = chars.as_str().parse::<u64>() else {
                continue;
            };
            let entry = table.counters.entry(prefix.to_string()).or_insert(0);
            *entry = (*entry).max(number);
        }
        table
    }

    pub fn next(&mut self, prefix: char) -> String {
        let entry = self.counters.entry(prefix.to_string()).or_insert(0);
        *entry += 1;
        format!("{prefix}{entry}")
    }

    pub fn max(&self, prefix: char) -> u64 {
        self.counters.get(&prefix.to_string()).copied().unwrap_or(0)
    }
}

/// A stable, key-order-independent JSON projection.
///
/// Two semantically equal tool inputs hash the same even if the model wrote
/// their object keys in a different order.
pub fn canonical_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let sorted: Map<String, Value> = map
                .iter()
                .map(|(key, value)| (key.clone(), canonical_json(value)))
                .collect::<std::collections::BTreeMap<_, _>>()
                .into_iter()
                .collect();
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical_json).collect()),
        other => other.clone(),
    }
}

/// Lowercase SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    hex::encode(digest)
}

/// The canonical hash that binds an approval and a permit to a tool call.
pub fn tool_call_input_hash(call: &ToolCall) -> String {
    let value = serde_json::json!({
        "tool": call.name,
        "arguments": canonical_json(&call.arguments),
    });
    sha256_hex(value.to_string().as_bytes())
}

/// Compare change-key sets after sorting.
pub fn same_change_keys(left: &[ResourceVersion], right: &[ResourceVersion]) -> bool {
    let mut left = left.to_vec();
    let mut right = right.to_vec();
    left.sort();
    right.sort();
    left == right
}
