//! A [`ChatModel`] decorator that hides secrets before a request leaves.
//!
//! Every model call goes through [`ChatModel::stream`], so wrapping the model
//! once is enough to cover chat turns, summaries, titles and tool results. The
//! decorator never restores hidden text in the model's answer: secrets do not
//! come back, and the model has nothing to leak.
//!
//! The detectors are a finite, best-effort set, not a proof that every secret
//! is gone. Unsupported secret shapes can still reach the provider. Opaque
//! provider parts are removed from the outgoing request, because their bytes
//! cannot be inspected safely and the contract marks them optional.
//! Structured JSON keys and values, reasoning signatures and metadata values
//! are redacted too.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use agent_api::{ChatModel, ChatRequest, LlmError, ModelEvent, ModelInfo, Part};
use async_trait::async_trait;
use futures::stream::BoxStream;
use mail_agent_sanitize::secrets::{RedactionCounts, SecretRedactor};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

/// The last non-empty redaction result, shared with the app runtime.
///
/// It is deliberately coarse: the model decorator does not know a thread id.
/// The runtime resets it before a turn and reads it after the turn completes.
#[derive(Clone, Debug, Default)]
pub struct RedactionStats {
    counts: Arc<Mutex<RedactionCounts>>,
}

impl RedactionStats {
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear the previous turn's result.
    pub fn reset(&self) {
        if let Ok(mut counts) = self.counts.lock() {
            *counts = RedactionCounts::default();
        }
    }

    /// Record a result. An empty second pass must not erase a real count from
    /// the inner provider decorator, and several model calls in one turn add
    /// up because the runtime resets before the turn starts.
    pub fn record(&self, counts: RedactionCounts) {
        if counts.is_empty() {
            return;
        }
        if let Ok(mut current) = self.counts.lock() {
            current.merge(&counts);
        }
    }

    /// The latest recorded result.
    pub fn snapshot(&self) -> RedactionCounts {
        self.counts
            .lock()
            .map(|counts| counts.clone())
            .unwrap_or_default()
    }
}

/// Hides secrets in every outgoing request, then calls the inner model.
pub struct RedactingModel<M: ChatModel> {
    inner: M,
    enabled: bool,
    enabled_flag: Option<Arc<AtomicBool>>,
    stats: Option<Arc<RedactionStats>>,
}

impl<M: ChatModel> RedactingModel<M> {
    /// Wrap `inner` with secret hiding enabled.
    pub fn new(inner: M) -> Self {
        Self {
            inner,
            enabled: true,
            enabled_flag: None,
            stats: None,
        }
    }

    /// Wrap `inner` with secret hiding disabled, for the explicit opt-out.
    pub fn disabled(inner: M) -> Self {
        Self {
            inner,
            enabled: false,
            enabled_flag: None,
            stats: None,
        }
    }

    /// Set whether outgoing text is redacted.
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self.enabled_flag = None;
        self
    }

    /// Follow a runtime switch, so an existing model sees setting changes.
    pub fn with_enabled_flag(mut self, flag: Arc<AtomicBool>) -> Self {
        self.enabled_flag = Some(flag);
        self
    }

    /// Record counts for the runtime's "N secrets hidden" line.
    pub fn with_stats(mut self, stats: Arc<RedactionStats>) -> Self {
        self.stats = Some(stats);
        self
    }

    /// Whether outgoing text is redacted.
    pub fn enabled(&self) -> bool {
        self.enabled_flag
            .as_ref()
            .map(|flag| flag.load(Ordering::Relaxed))
            .unwrap_or(self.enabled)
    }

    /// The wrapped model.
    pub fn inner(&self) -> &M {
        &self.inner
    }

    /// Unwrap the model, dropping the redaction layer.
    pub fn into_inner(self) -> M {
        self.inner
    }
}

#[async_trait]
impl<M: ChatModel> ChatModel for RedactingModel<M> {
    fn info(&self) -> &ModelInfo {
        self.inner.info()
    }

    async fn stream(
        &self,
        mut request: ChatRequest,
        cancel: CancellationToken,
    ) -> Result<BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError> {
        if self.enabled() {
            let mut redactor = SecretRedactor::new();
            redact_request(&mut request, &mut redactor);
            if let Some(stats) = &self.stats {
                stats.record(redactor.counts().clone());
            }
        }
        self.inner.stream(request, cancel).await
    }
}

/// Rewrite every model-facing text field of `request` in place.
fn redact_request(request: &mut ChatRequest, redactor: &mut SecretRedactor) {
    if let Some(system) = request.system.as_mut() {
        let redacted = redactor.redact(system);
        *system = redacted;
    }
    for message in &mut request.messages {
        for part in &mut message.parts {
            match part {
                Part::Text { text } => {
                    let redacted = redactor.redact(text);
                    *text = redacted;
                }
                Part::Reasoning { text, signature } => {
                    let redacted = redactor.redact(text);
                    *text = redacted;
                    if let Some(signature) = signature.as_mut() {
                        let redacted = redactor.redact(signature);
                        *signature = redacted;
                    }
                }
                Part::ToolCall(call) => redact_value(&mut call.arguments, redactor),
                Part::ToolResult { outcome, .. } => {
                    let redacted = redactor.redact(&outcome.content);
                    outcome.content = redacted;
                    if let Some(structured) = outcome.structured.as_mut() {
                        redact_value(structured, redactor);
                    }
                    if let Some(display) = outcome.display.as_mut() {
                        let redacted = redactor.redact(display);
                        *display = redacted;
                    }
                }
                Part::Context(context) => {
                    let redacted = redactor.redact(&context.rendered);
                    context.rendered = redacted;
                    if let Some(origin) = context.origin.as_mut()
                        && let Some(hint) = origin.hint.as_mut()
                    {
                        let redacted = redactor.redact(hint);
                        *hint = redacted;
                    }
                    for item in &mut context.items {
                        let redacted = redactor.redact(&item.label);
                        item.label = redacted;
                    }
                }
                // An opaque provider blob cannot be inspected as text. The
                // contract says it is never required for correctness, so drop
                // it rather than send bytes that may retain a secret.
                Part::Provider(_) => {}
            }
        }
        // A provider blob is optional state, never a message.
        message
            .parts
            .retain(|part| !matches!(part, Part::Provider(_)));
    }
    for value in request.metadata.values_mut() {
        let redacted = redactor.redact(value);
        *value = redacted;
    }
}

fn redact_value(value: &mut Value, redactor: &mut SecretRedactor) {
    match value {
        Value::String(text) => {
            let redacted = redactor.redact(text);
            *text = redacted;
        }
        Value::Array(items) => {
            for item in items {
                redact_value(item, redactor);
            }
        }
        Value::Object(map) => {
            // A structured result is arbitrary JSON, so both a key and a value
            // can carry a secret. Rebuild the map to redact keys as well.
            let entries = std::mem::take(map);
            for (key, mut value) in entries {
                redact_value(&mut value, redactor);
                map.insert(redactor.redact(&key), value);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}
