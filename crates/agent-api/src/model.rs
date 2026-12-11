//! The provider boundary.
//!
//! These types are ours. `mail-agent-llm` converts them to and from Rig or a
//! direct HTTP client; no provider type appears outside that crate.

use std::collections::BTreeMap;

use crate::{
    event::FinishReason,
    ids::ToolCallId,
    message::{ChatMessage, Role},
    tool::{ToolCall, ToolSpec},
};
use async_trait::async_trait;
use futures::stream::BoxStream;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

/// What a model can do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub provider: String,
    pub context_window: u32,
    pub max_output_tokens: u32,
    pub supports_tools: bool,
    pub supports_reasoning: bool,
    pub supports_vision: bool,
    /// Cost in micro-dollars per million input tokens, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_million_micros: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_cost_per_million_micros: Option<u64>,
}

impl Default for ModelInfo {
    fn default() -> Self {
        Self {
            id: "unknown".into(),
            provider: "unknown".into(),
            context_window: 32_768,
            max_output_tokens: 4_096,
            supports_tools: true,
            supports_reasoning: false,
            supports_vision: false,
            input_cost_per_million_micros: None,
            output_cost_per_million_micros: None,
        }
    }
}

/// How firmly a tool must be used.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolChoice {
    #[default]
    Auto,
    None,
    Required,
}

/// One provider-neutral inference request.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChatRequest {
    pub system: Option<String>,
    pub messages: Vec<ChatMessage>,
    #[serde(default)]
    pub tools: Vec<ToolSpec>,
    #[serde(default)]
    pub tool_choice: ToolChoice,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

impl ChatRequest {
    pub fn new(messages: Vec<ChatMessage>) -> Self {
        Self {
            messages,
            ..Self::default()
        }
    }

    pub fn system(mut self, system: impl Into<String>) -> Self {
        self.system = Some(system.into());
        self
    }
}

/// One streamed model event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ModelEvent {
    TextDelta {
        text: String,
    },
    ReasoningDelta {
        text: String,
    },
    ToolCallStart {
        index: u32,
        id: ToolCallId,
        name: String,
    },
    ToolCallArgs {
        index: u32,
        delta: String,
    },
    /// The final, parsed call. Engines use this, never joined fragments.
    ToolCallEnd {
        index: u32,
        call: ToolCall,
    },
    Usage {
        input_tokens: u64,
        output_tokens: u64,
        #[serde(default)]
        cost_micros: u64,
    },
    Done {
        finish: FinishReason,
    },
}

/// A model-side failure.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LlmError {
    pub kind: LlmErrorKind,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(default)]
    pub retryable: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmErrorKind {
    Authentication,
    RateLimited,
    Timeout,
    Network,
    InvalidRequest,
    Provider,
    Cancelled,
    Other,
}

impl LlmError {
    pub fn new(kind: LlmErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            status: None,
            retryable: false,
        }
    }

    pub fn status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    pub fn retryable(mut self) -> Self {
        self.retryable = true;
        self
    }
}

impl std::fmt::Display for LlmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}

impl std::error::Error for LlmError {}

/// A provider client for a single streaming completion.
#[async_trait]
pub trait ChatModel: Send + Sync {
    fn info(&self) -> &ModelInfo;

    async fn stream(
        &self,
        request: ChatRequest,
        cancel: CancellationToken,
    ) -> Result<BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError>;
}

/// A shared model is itself a model.
///
/// This lets a decorator or a hot-swap slot hold `Arc<dyn ChatModel>` without
/// throwing away the trait, while a running turn keeps the `Arc` it started
/// with.
#[async_trait]
impl<T: ChatModel + ?Sized> ChatModel for std::sync::Arc<T> {
    fn info(&self) -> &ModelInfo {
        (**self).info()
    }

    async fn stream(
        &self,
        request: ChatRequest,
        cancel: CancellationToken,
    ) -> Result<BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError> {
        (**self).stream(request, cancel).await
    }
}

/// Whether a message role is sent as a separate system turn.
pub fn is_system_role(role: Role) -> bool {
    matches!(role, Role::System)
}

/// A small helper to build a tool result message.
pub fn tool_choice_name(choice: ToolChoice) -> &'static str {
    match choice {
        ToolChoice::Auto => "auto",
        ToolChoice::None => "none",
        ToolChoice::Required => "required",
    }
}
