//! The replaceable engine boundary and the services it may use.

use std::sync::Arc;

use async_trait::async_trait;
use futures::stream::BoxStream;
use thiserror::Error;
use tokio_util::sync::CancellationToken;

use crate::{
    audit::AuditSink,
    auth::{
        ApprovalDecision, ApprovalStore, GateDecision, GateError, Permit, PermitVerifier,
        ReviewSource,
    },
    event::AgentEvent,
    ids::RunId,
    message::{ChatMessage, Message},
    model::ChatModel,
    run::{Clock, RunLimits, TurnInput},
    store::ConversationStore,
    tool::{ToolCall, ToolOutcome, ToolScope, ToolSpec},
};

/// Everything an engine may use for one run.
pub struct RunContext {
    pub thread: crate::ids::ThreadId,
    /// The account and permissions of this run. `scope.thread` must equal
    /// `thread`; the app builds one scope per run.
    pub scope: ToolScope,
    pub store: Arc<dyn ConversationStore>,
    pub tools: Arc<dyn ToolHost>,
    pub gate: Arc<dyn Gate>,
    pub context: Arc<dyn ContextPolicy>,
    pub model: Arc<dyn ChatModel>,
    pub audit: Arc<dyn AuditSink>,
    pub clock: Arc<dyn Clock>,
    pub limits: RunLimits,
    pub cancel: CancellationToken,
}

/// An engine drives a run but owns nothing important.
pub trait AgentEngine: Send + Sync {
    fn id(&self) -> &'static str;

    fn run(&self, ctx: RunContext, input: TurnInput) -> BoxStream<'static, AgentEvent>;

    fn resume(
        &self,
        ctx: RunContext,
        run: RunId,
        decisions: Vec<ApprovalDecision>,
    ) -> BoxStream<'static, AgentEvent>;

    /// Ask the engine to drop any in-flight model request for `run`.
    fn cancel(&self, run: &RunId);
}

/// The only way an engine executes a tool.
#[async_trait]
pub trait ToolHost: Send + Sync {
    fn specs(&self, scope: &ToolScope) -> Vec<ToolSpec>;

    /// Writes without a valid permit must fail here, whatever the engine does.
    async fn execute(
        &self,
        call: &ToolCall,
        permit: Option<Permit>,
        cancel: CancellationToken,
    ) -> ToolOutcome;
}

/// Approvals, policies and permits.
#[async_trait]
pub trait Gate: Send + Sync {
    async fn check(&self, call: &ToolCall, scope: &ToolScope) -> GateDecision;

    /// Register a pending approval the engine just saved. Idempotent; called
    /// again after a restart before [`Gate::redeem`].
    async fn register_pending(
        &self,
        pending: &crate::auth::PendingApproval,
    ) -> Result<(), GateError> {
        let _ = pending;
        Ok(())
    }

    async fn redeem(
        &self,
        call: &ToolCall,
        decision: &ApprovalDecision,
    ) -> Result<Permit, GateError>;
}

/// The messages and prompt an inference step should use.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContextPlan {
    pub system: String,
    pub messages: Vec<ChatMessage>,
    /// True when older turns were summarized or elided.
    pub compacted: bool,
}

/// Context building failed.
#[derive(Debug, Error, Clone, Eq, PartialEq)]
pub enum ContextError {
    #[error("context could not be built: {0}")]
    Failed(String),
}

/// Prompt, compaction and account scoping.
pub trait ContextPolicy: Send + Sync {
    fn build(
        &self,
        conversation: &crate::store::Conversation,
        scope: &ToolScope,
        limits: &RunLimits,
    ) -> Result<ContextPlan, ContextError>;
}

/// Convenience bundle of the services that are commonly wired together.
pub struct Services {
    pub store: Arc<dyn ConversationStore>,
    pub approvals: Arc<dyn ApprovalStore>,
    pub tools: Arc<dyn ToolHost>,
    pub gate: Arc<dyn Gate>,
    pub context: Arc<dyn ContextPolicy>,
    pub audit: Arc<dyn AuditSink>,
    pub permits: Arc<dyn PermitVerifier>,
    pub reviews: Arc<dyn ReviewSource>,
    pub clock: Arc<dyn Clock>,
}

/// The messages a run starts from, exposed for adapters.
pub fn initial_messages(message: Message) -> Vec<Message> {
    vec![message]
}
