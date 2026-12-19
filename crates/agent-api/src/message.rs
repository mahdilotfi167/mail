//! Provider-neutral conversation content.

use serde::{Deserialize, Serialize};

use crate::{
    ids::{MessageId, TimestampMs, ToolCallId},
    tool::{ToolCall, ToolOutcome},
};

/// Who produced a message.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

/// A provider blob we deliberately do not interpret.
///
/// Reasoning signatures and provider item ids are examples. If a provider
/// rejects a blob after an upgrade, the history is resent without it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProviderBlob {
    pub provider: String,
    pub version: u32,
    pub data: Vec<u8>,
}

/// What a context item points at.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextKind {
    Conversation,
    Message,
    Person,
    Event,
    Attachment,
}

/// One attached item as the user and the UI see it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextItem {
    #[serde(rename = "ref")]
    pub ref_id: String,
    pub kind: ContextKind,
    pub account: String,
    pub target_id: String,
    pub label: String,
    /// `attached`, `truncated` or `unavailable`.
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
}

/// Who added the context and which action started the chat.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextOrigin {
    pub kind: String,
    #[serde(default)]
    pub conversation_id: String,
    #[serde(default)]
    pub action_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// A stored snapshot of attached context. The rendered text is already
/// sanitized and budgeted; `ContextPolicy` turns it into an untrusted data
/// block before any provider sees it.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextPart {
    #[serde(default)]
    pub items: Vec<ContextItem>,
    #[serde(default)]
    pub rendered: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<ContextOrigin>,
    /// Display-safe ref metadata carried by this context snapshot, keyed by
    /// ref (`m3`, `p1`, `e2`, `d1`). Never contains change keys.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub refs: std::collections::BTreeMap<String, serde_json::Value>,
}

/// One part of a message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Part {
    Text {
        text: String,
    },
    Reasoning {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        signature: Option<String>,
    },
    ToolCall(ToolCall),
    ToolResult {
        call_id: ToolCallId,
        name: String,
        outcome: ToolOutcome,
    },
    Context(ContextPart),
    Provider(ProviderBlob),
}

impl Part {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text { text: text.into() }
    }

    pub fn reasoning(text: impl Into<String>) -> Self {
        Self::Reasoning {
            text: text.into(),
            signature: None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text { text } => Some(text),
            _ => None,
        }
    }

    pub fn as_tool_call(&self) -> Option<&ToolCall> {
        match self {
            Self::ToolCall(call) => Some(call),
            _ => None,
        }
    }
}

/// One stored chat message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub id: MessageId,
    pub role: Role,
    pub parts: Vec<Part>,
    pub created_at_ms: TimestampMs,
    /// Provider state to echo back, if any. Never required for correctness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<ProviderBlob>,
}

impl Message {
    pub fn new(role: Role, parts: Vec<Part>, created_at_ms: TimestampMs) -> Self {
        Self {
            id: MessageId::new(),
            role,
            parts,
            created_at_ms,
            provider: None,
        }
    }

    pub fn user_text(text: impl Into<String>, at_ms: TimestampMs) -> Self {
        Self::new(Role::User, vec![Part::text(text)], at_ms)
    }

    pub fn assistant(parts: Vec<Part>, at_ms: TimestampMs) -> Self {
        Self::new(Role::Assistant, parts, at_ms)
    }

    pub fn tool_result(
        call_id: ToolCallId,
        name: impl Into<String>,
        outcome: ToolOutcome,
        at_ms: TimestampMs,
    ) -> Self {
        Self::new(
            Role::Tool,
            vec![Part::ToolResult {
                call_id,
                name: name.into(),
                outcome,
            }],
            at_ms,
        )
    }

    pub fn text(&self) -> String {
        self.parts
            .iter()
            .filter_map(Part::as_text)
            .collect::<Vec<_>>()
            .join("")
    }

    pub fn tool_calls(&self) -> Vec<ToolCall> {
        self.parts
            .iter()
            .filter_map(Part::as_tool_call)
            .cloned()
            .collect()
    }

    pub fn has_tool_calls(&self) -> bool {
        self.parts
            .iter()
            .any(|part| matches!(part, Part::ToolCall(_)))
    }
}

/// A provider-neutral message sent to a model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub parts: Vec<Part>,
}

impl ChatMessage {
    pub fn new(role: Role, parts: Vec<Part>) -> Self {
        Self { role, parts }
    }

    pub fn user_text(text: impl Into<String>) -> Self {
        Self::new(Role::User, vec![Part::text(text)])
    }
}
