//! UI controller for the assistant: threads, turns, approvals and activity.
//!
//! This is the app-runtime side of the desktop agent contract. It owns no
//! provider, no mailbox and no durable state of its own; everything goes
//! through the injected agent crates:
//!
//! - the engine (`AgentEngine`, normally `NativeEngine`) runs turns and
//!   resumes paused runs;
//! - `ConversationStore` is the source of truth for chat history and runs;
//! - `ApprovalStore` is the authoritative approval/permit store;
//! - `MailReadProvider` supplies local-first reads;
//! - [`DraftSink`] is the approved write hook, wrapped by
//!   [`DraftWriteExecutor`] so a write can only run with a consumed permit;
//! - `AuditSink` records approvals and tool activity.
//!
//! The controller never claims a write happened. `agent_send` returns the
//! saved thread snapshot and, when the engine yielded, the pending approval.
//! Only [`AgentService::approval_decide`] builds a trusted-window decision;
//! the engine redeems it and emits the actual tool result.
//!
//! # Interface for the runtime wiring
//!
//! ```text
//! let service = AgentService::new(AgentServiceConfig::new(
//!     engine,                 // Arc<dyn AgentEngine>
//!     model,                  // Arc<dyn ChatModel>
//!     store,                  // Arc<dyn ConversationStore>
//!     approvals,              // Arc<dyn ApprovalStore>, same durable object as store
//!     reads,                  // Arc<dyn MailReadProvider>
//!     draft_sink,             // Arc<dyn DraftSink> (MailboxDraftSink)
//!     threads,                // Arc<dyn ThreadDirectory>
//!     account,                // AccountId
//!     audit,                  // Arc<dyn AuditSink>
//!     clock,                  // Arc<dyn Clock>
//! ));
//!
//! // Dispatch mapping:
//! // agent_threads          -> service.threads().await
//! // agent_thread           -> service.thread(&thread_id).await
//! // agent_new_thread       -> service.new_thread().await
//! // agent_send             -> service.send(request).await
//! // agent_stop             -> service.stop(&thread_id).await
//! // activity_list          -> service.activity(query).await
//! // approval_list          -> service.approval_list().await
//! // approval_decide        -> service.approval_decide(request).await   (trusted window only)
//! ```
//!
//! [`ThreadDirectory`] is the one piece the durable store must add: the
//! `ConversationStore` trait can load a known thread, but the UI also needs to
//! list threads and to find approvals before resuming. Implement it over a
//! small `threads(id, created_at)` table in the durable store, or back it with
//! the same transaction as thread creation. Without it, `agent_threads` and
//! approval aggregation cannot be complete. The durable store must also
//! implement the current `ApprovalStore` including `find_pending_for_call`.
//!
//! # Fixture mode
//!
//! [`FixtureModel`] is a deterministic local model with no network and no
//! mailbox access. It is for tests and browser/desktop fixture mode only. A
//! real local provider is injected through `ChatModel`, so this module does not
//! depend on `mail-agent-llm`.
//!
//! The controller requires `futures` (for `BoxStream`/`StreamExt`); the engine
//! and model crates are supplied by the runtime so this file does not need
//! their direct dependencies.

use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    fmt,
    sync::{Arc, Mutex, RwLock},
};

use agent_api::{
    AccountId, AgentEngine, AgentEvent, AgentEventKind, ApprovalId, ApprovalStore, AuditSink,
    ChatModel, ChatRequest, Clock, ContextKind, ContextOrigin, ContextPart, ContextPolicy,
    Conversation, ConversationStore, FinishReason, Gate, LlmError, ModelEvent, ModelInfo, Part,
    PendingApproval, RefTable, Role, RunContext, RunId, RunLimits, StoreError, ThreadId,
    TimestampMs, ToolCall, ToolCallId, ToolOutcome, ToolScope, ToolStatus, TurnInput,
};
use async_trait::async_trait;
use futures::{StreamExt, stream::BoxStream};
use mail_agent::{
    AuthorizationService, DefaultPolicy, MailReadProvider, ScopedContextPolicy, WriteExecutor,
    authorization::StaticClassifier, read_tool_specs,
};
use mail_agent_llm::RedactionStats;
use mail_agent_sanitize::secrets::RedactionCounts;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::agent_bridge::{
    self, ApprovalDecisionRequest, ApprovalDecisionResultView, DRAFT_TOOL, DraftReviewSource,
    DraftSink, DraftWriteExecutor, EVENT_TOOL, EventReviewSource, EventSink, PendingApprovalsView,
    RULE_TOOL, ReviewRegistry, RuleBackend, RuleReviewSource, UiApproval, UiDecisionStatus,
};

/// A single user turn larger than this is rejected before the engine starts.
const MAX_TURN_CHARS: usize = 20_000;
/// Activity is a bounded overview, not an export.
const MAX_ACTIVITY: usize = 200;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// A user-ready controller failure.
///
/// Internal store details never cross this boundary. The command layer should
/// return [`fmt::Display`] as the Tauri `Err(String)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentServiceError {
    InvalidRequest(String),
    Busy,
    ApprovalPending,
    NotFound,
    Unavailable,
    RunFailed,
}

impl fmt::Display for AgentServiceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequest(message) => formatter.write_str(message),
            Self::Busy => formatter.write_str("The assistant is already running in this chat."),
            Self::ApprovalPending => {
                formatter.write_str("Finish the pending approval before starting another turn.")
            }
            Self::NotFound => formatter.write_str("This chat could not be found."),
            Self::Unavailable => formatter.write_str("The assistant history is unavailable."),
            Self::RunFailed => formatter.write_str("The assistant could not complete this turn."),
        }
    }
}

impl std::error::Error for AgentServiceError {}

impl From<StoreError> for AgentServiceError {
    fn from(_: StoreError) -> Self {
        Self::Unavailable
    }
}

// ---------------------------------------------------------------------------
// Thread directory
// ---------------------------------------------------------------------------

/// The durable thread list the UI needs in addition to conversation rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadRecord {
    pub id: ThreadId,
    pub created_at_ms: TimestampMs,
}

/// Lists and registers chat threads.
///
/// The agent store can load a thread by id but cannot enumerate them. The
/// durable implementation should use a `threads(id, created_at)` table and
/// register a row in the same transaction that first writes a conversation.
#[async_trait]
pub trait ThreadDirectory: Send + Sync {
    async fn list(&self) -> Result<Vec<ThreadRecord>, StoreError>;
    async fn get(&self, thread: &ThreadId) -> Result<Option<ThreadRecord>, StoreError>;
    async fn register(&self, record: ThreadRecord) -> Result<(), StoreError>;
}

/// In-memory [`ThreadDirectory`] for fixture mode and tests.
#[derive(Debug, Default)]
pub struct MemoryThreadDirectory {
    inner: Mutex<BTreeMap<ThreadId, TimestampMs>>,
}

impl MemoryThreadDirectory {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, BTreeMap<ThreadId, TimestampMs>>, StoreError> {
        self.inner
            .lock()
            .map_err(|_| StoreError::Other("thread index unavailable".to_owned()))
    }
}

#[async_trait]
impl ThreadDirectory for MemoryThreadDirectory {
    async fn list(&self) -> Result<Vec<ThreadRecord>, StoreError> {
        let inner = self.lock()?;
        Ok(inner
            .iter()
            .map(|(id, created_at_ms)| ThreadRecord {
                id: id.clone(),
                created_at_ms: *created_at_ms,
            })
            .collect())
    }

    async fn get(&self, thread: &ThreadId) -> Result<Option<ThreadRecord>, StoreError> {
        let inner = self.lock()?;
        Ok(inner.get(thread).map(|created_at_ms| ThreadRecord {
            id: thread.clone(),
            created_at_ms: *created_at_ms,
        }))
    }

    async fn register(&self, record: ThreadRecord) -> Result<(), StoreError> {
        let mut inner = self.lock()?;
        inner.entry(record.id).or_insert(record.created_at_ms);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// UI contract shapes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolLineStatus {
    Running,
    Completed,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolField {
    pub label: String,
    pub value: String,
}

/// One tool row in the chat transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolLine {
    pub id: String,
    pub name: String,
    pub label: String,
    pub summary: String,
    pub status: ToolLineStatus,
    pub input: Vec<ToolField>,
    pub output: Vec<ToolField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One attached context chip stored on a user message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextChip {
    #[serde(rename = "ref")]
    pub ref_id: String,
    pub kind: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sublabel: Option<String>,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
}

/// The desktop `AgentPart` union.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum AgentPart {
    Text { text: String },
    Reasoning { text: String, duration_ms: u64 },
    Tool { tool: ToolLine },
    Approval { approval_id: String },
    Context { items: Vec<ContextChip> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentMessage {
    pub id: String,
    pub role: AgentRole,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub parts: Vec<AgentPart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentThread {
    pub id: String,
    pub title: String,
    pub updated_at: String,
    pub messages: Vec<AgentMessage>,
    #[serde(default)]
    pub refs: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<ThreadUsage>,
}

/// How much of the model's context a thread uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadUsage {
    /// Tokens in the last model request plus its answer.
    pub used: u64,
    /// The model's window, when known. Never guessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<u32>,
    /// True when `used` is a size estimate rather than a provider count, as for
    /// a chat reopened after a restart.
    pub estimated: bool,
}

// ---------------------------------------------------------------------------
// Live events
// ---------------------------------------------------------------------------

/// One display-safe step of a running turn, forwarded while it runs.
///
/// The stored thread stays the source of truth: the UI replaces its live draft
/// with it when the turn ends, so a missed event cannot leave stale text.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum LiveEvent {
    Text {
        message_id: String,
        delta: String,
    },
    Reasoning {
        message_id: String,
        delta: String,
    },
    /// Adds or updates one tool row: it starts as "running", gains its input
    /// when the arguments are complete, then ends with a result.
    Tool {
        message_id: String,
        tool: ToolLine,
    },
    Approval {
        message_id: String,
        approval_id: String,
    },
    Usage {
        context_tokens: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        context_window: Option<u32>,
    },
    Finish {
        status: agent_api::RunStatus,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveEnvelope {
    pub thread_id: String,
    pub run_id: String,
    pub seq: u64,
    #[serde(flatten)]
    pub event: LiveEvent,
}

/// Receives live events. The desktop shell implements it with a webview event.
pub trait LiveSink: Send + Sync {
    fn emit(&self, envelope: LiveEnvelope);
}

/// A swappable sink shared by every agent the runtime builds.
#[derive(Default)]
pub struct LiveRelay {
    sink: RwLock<Option<Arc<dyn LiveSink>>>,
}

impl LiveRelay {
    pub fn set(&self, sink: Arc<dyn LiveSink>) {
        if let Ok(mut slot) = self.sink.write() {
            *slot = Some(sink);
        }
    }

    fn current(&self) -> Option<Arc<dyn LiveSink>> {
        self.sink.read().ok().and_then(|slot| slot.clone())
    }
}

/// Per-run bookkeeping that turns engine events into live events.
#[derive(Default)]
struct LiveState {
    calls: HashMap<ToolCallId, ToolCall>,
    names: HashMap<ToolCallId, String>,
    messages: HashMap<ToolCallId, String>,
    args: HashMap<ToolCallId, String>,
    args_shown: HashSet<ToolCallId>,
    last_message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentThreadsResponse {
    pub threads: Vec<AgentThread>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentThreadResponse {
    pub thread: AgentThread,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentContextRef {
    pub kind: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSendOrigin {
    #[serde(rename = "type")]
    pub origin_type: String,
    #[serde(default)]
    pub conversation_id: String,
    #[serde(default)]
    pub action_id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AgentSendContext {
    /// Legacy alias kept while the UI migrates to `items`.
    #[serde(default)]
    pub message_ids: Vec<String>,
    #[serde(default)]
    pub items: Vec<AgentContextRef>,
    #[serde(default)]
    pub origin: Option<AgentSendOrigin>,
}

/// Resolves attached context refs into a stored, budgeted snapshot. The runtime
/// implements this over the local store, EWS bodies, calendar and people.
#[async_trait]
pub trait ContextResolver: Send + Sync {
    async fn resolve(
        &self,
        items: &[AgentContextRef],
        origin: Option<&AgentSendOrigin>,
        existing_refs: &BTreeMap<String, Value>,
    ) -> ContextPart;
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentSendRequest {
    #[serde(default)]
    pub thread_id: Option<String>,
    pub text: String,
    #[serde(default)]
    pub context: Option<AgentSendContext>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSendResponse {
    pub thread: AgentThread,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_approval: Option<UiApproval>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redactions: Option<RedactionView>,
}

/// Display-safe counts for the "N secrets hidden" line.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionView {
    pub hidden: usize,
    #[serde(default)]
    pub by_category: BTreeMap<String, usize>,
}

impl From<RedactionCounts> for RedactionView {
    fn from(counts: RedactionCounts) -> Self {
        Self {
            hidden: counts.total(),
            by_category: counts
                .iter()
                .map(|(category, count)| (category.label().to_owned(), count))
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStopResponse {
    pub stopped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActivityDecision {
    Approved,
    Policy,
    Denied,
    Failed,
}

impl ActivityDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::Policy => "policy",
            Self::Denied => "denied",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    pub id: String,
    pub at: String,
    pub source: String,
    pub action: String,
    pub target: String,
    pub decision: ActivityDecision,
    pub result: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityResponse {
    pub entries: Vec<ActivityEntry>,
}

/// Optional filters from `activity_list`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActivityQuery {
    pub source: Option<String>,
    pub decision: Option<String>,
}

impl ActivityQuery {
    fn matches(&self, entry: &ActivityEntry) -> bool {
        if let Some(source) = self.source.as_deref() {
            let source = source.trim();
            if !source.is_empty() && !entry.source.to_lowercase().contains(&source.to_lowercase()) {
                return false;
            }
        }
        if let Some(decision) = self.decision.as_deref() {
            let decision = decision.trim();
            if !decision.is_empty() && entry.decision.as_str() != decision {
                return false;
            }
        }
        true
    }
}

// ---------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------

/// All dependencies of the controller. `engine` and `model` are injected so
/// the app chooses the engine and provider; `draft_sink` is the approved write
/// hook. The store object may implement both conversation and approval traits.
pub struct AgentServiceConfig {
    pub engine: Arc<dyn AgentEngine>,
    pub model: Arc<dyn ChatModel>,
    pub store: Arc<dyn ConversationStore>,
    pub approvals: Arc<dyn ApprovalStore>,
    pub reads: Arc<dyn MailReadProvider>,
    pub draft_sink: Arc<dyn DraftSink>,
    pub threads: Arc<dyn ThreadDirectory>,
    pub account: AccountId,
    pub audit: Arc<dyn AuditSink>,
    pub clock: Arc<dyn Clock>,
    pub limits: RunLimits,
    pub context: Option<Arc<dyn ContextPolicy>>,
    pub account_email: Option<String>,
    pub approval_actor_label: String,
    pub redaction_stats: Option<Arc<RedactionStats>>,
    pub live: Option<Arc<LiveRelay>>,
    pub context_resolver: Option<Arc<dyn ContextResolver>>,
    pub event_sink: Option<Arc<dyn EventSink>>,
    pub rule_backend: Option<Arc<dyn RuleBackend>>,
}

impl AgentServiceConfig {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        engine: Arc<dyn AgentEngine>,
        model: Arc<dyn ChatModel>,
        store: Arc<dyn ConversationStore>,
        approvals: Arc<dyn ApprovalStore>,
        reads: Arc<dyn MailReadProvider>,
        draft_sink: Arc<dyn DraftSink>,
        threads: Arc<dyn ThreadDirectory>,
        account: AccountId,
        audit: Arc<dyn AuditSink>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            engine,
            model,
            store,
            approvals,
            reads,
            draft_sink,
            threads,
            account,
            audit,
            clock,
            limits: RunLimits::default(),
            context: None,
            account_email: None,
            approval_actor_label: "approval-window".to_owned(),
            redaction_stats: None,
            live: None,
            context_resolver: None,
            event_sink: None,
            rule_backend: None,
        }
    }
}

struct ActiveRunState {
    marker: RunId,
    token: CancellationToken,
}

struct ActiveRun<'a> {
    active: &'a Mutex<HashMap<ThreadId, ActiveRunState>>,
    thread: ThreadId,
    marker: RunId,
    token: CancellationToken,
}

impl ActiveRun<'_> {
    fn token(&self) -> CancellationToken {
        self.token.clone()
    }
}

impl Drop for ActiveRun<'_> {
    fn drop(&mut self) {
        if let Ok(mut active) = self.active.lock()
            && active
                .get(&self.thread)
                .is_some_and(|state| state.marker == self.marker)
        {
            active.remove(&self.thread);
        }
    }
}

/// The complete UI controller for one signed-in account.
pub struct AgentService {
    engine: Arc<dyn AgentEngine>,
    /// The current provider. A running turn keeps the `Arc` it started with.
    model: RwLock<Arc<dyn ChatModel>>,
    store: Arc<dyn ConversationStore>,
    approvals: Arc<dyn ApprovalStore>,
    threads: Arc<dyn ThreadDirectory>,
    gate: Arc<AuthorizationService>,
    reads: Arc<dyn MailReadProvider>,
    writer: Arc<DraftWriteExecutor>,
    audit: Arc<dyn AuditSink>,
    clock: Arc<dyn Clock>,
    account: AccountId,
    limits: RunLimits,
    context: Arc<dyn ContextPolicy>,
    approval_actor_label: String,
    redaction_stats: Option<Arc<RedactionStats>>,
    live: Arc<LiveRelay>,
    context_resolver: Option<Arc<dyn ContextResolver>>,
    /// Tokens in the last model request and answer, per thread.
    context_used: Mutex<HashMap<ThreadId, u64>>,
    active: Mutex<HashMap<ThreadId, ActiveRunState>>,
    demo_models: Mutex<HashMap<ThreadId, Arc<dyn ChatModel>>>,
}

impl AgentService {
    pub fn new(config: AgentServiceConfig) -> Self {
        let AgentServiceConfig {
            engine,
            model,
            store,
            approvals,
            reads,
            draft_sink,
            threads,
            account,
            audit,
            clock,
            limits,
            context,
            account_email,
            approval_actor_label,
            redaction_stats,
            live,
            context_resolver,
            event_sink,
            rule_backend,
        } = config;

        let mut reviews = ReviewRegistry::new().with(
            DRAFT_TOOL,
            Arc::new(DraftReviewSource::new(account_email.clone()))
                as Arc<dyn agent_api::ReviewSource>,
        );
        reviews = reviews.with(
            EVENT_TOOL,
            Arc::new(EventReviewSource::new(account_email)) as Arc<dyn agent_api::ReviewSource>,
        );
        if let Some(backend) = rule_backend.clone() {
            reviews = reviews.with(
                RULE_TOOL,
                Arc::new(RuleReviewSource::new(backend)) as Arc<dyn agent_api::ReviewSource>,
            );
        }
        let reviews: Arc<dyn agent_api::ReviewSource> = Arc::new(reviews);
        let mut writer = DraftWriteExecutor::new(account.clone(), draft_sink);
        if let Some(sink) = event_sink {
            writer = writer.with_event_sink(sink);
        }
        if let Some(backend) = rule_backend {
            writer = writer.with_rule_backend(backend);
        }
        let writer = Arc::new(writer);
        let specs = read_tool_specs().into_iter().chain(writer.specs());
        let gate = Arc::new(AuthorizationService::new(
            approvals.clone(),
            reviews,
            Arc::new(DefaultPolicy::default()),
            Arc::new(StaticClassifier::new(specs)),
            audit.clone(),
            clock.clone(),
        ));

        Self {
            engine,
            model: RwLock::new(model),
            store,
            approvals,
            threads,
            gate,
            reads,
            writer,
            audit,
            clock,
            account,
            limits,
            context: context.unwrap_or_else(|| Arc::new(ScopedContextPolicy::new())),
            approval_actor_label,
            redaction_stats,
            live: live.unwrap_or_default(),
            context_resolver,
            context_used: Mutex::new(HashMap::new()),
            active: Mutex::new(HashMap::new()),
            demo_models: Mutex::new(HashMap::new()),
        }
    }

    /// A safe, deterministic local fixture model. It never reads mail, calls a
    /// tool or uses the network. Do not use it as a production provider.
    pub fn fixture_model() -> Arc<dyn ChatModel> {
        Arc::new(FixtureModel::safe())
    }

    // ------------------------------------------------------------------
    // Threads
    // ------------------------------------------------------------------

    pub async fn threads(&self) -> Result<AgentThreadsResponse, AgentServiceError> {
        let mut entries = Vec::new();
        for record in self.threads.list().await? {
            let conversation = self.conversation(&record.id).await?;
            let pending = self.pending_for_thread(&record.id).await?;
            let updated = thread_updated_ms(&conversation, &pending, record.created_at_ms);
            entries.push((
                updated,
                self.view(&record.id, &conversation, record.created_at_ms, &pending),
            ));
        }
        entries.sort_by_key(|left| std::cmp::Reverse(left.0));
        Ok(AgentThreadsResponse {
            threads: entries.into_iter().map(|(_, thread)| thread).collect(),
        })
    }

    pub async fn thread(&self, thread_id: &str) -> Result<AgentThreadResponse, AgentServiceError> {
        let thread = parse_thread_id(thread_id)?;
        let Some(record) = self.threads.get(&thread).await? else {
            return Err(AgentServiceError::NotFound);
        };
        let conversation = self.conversation(&thread).await?;
        let pending = self.pending_for_thread(&thread).await?;
        Ok(AgentThreadResponse {
            thread: self.view(&thread, &conversation, record.created_at_ms, &pending),
        })
    }

    pub async fn new_thread(&self) -> Result<AgentThreadResponse, AgentServiceError> {
        let now = self.clock.now_ms();
        let thread = ThreadId::new();
        self.threads
            .register(ThreadRecord {
                id: thread.clone(),
                created_at_ms: now,
            })
            .await?;
        Ok(AgentThreadResponse {
            thread: AgentThread {
                id: thread.to_string(),
                title: "New chat".to_owned(),
                updated_at: iso(now),
                messages: Vec::new(),
                refs: BTreeMap::new(),
                usage: self.usage_for(&thread, &Conversation::new(thread.clone())),
            },
        })
    }

    // ------------------------------------------------------------------
    // Turns
    // ------------------------------------------------------------------

    pub async fn send(
        &self,
        request: AgentSendRequest,
    ) -> Result<AgentSendResponse, AgentServiceError> {
        self.send_with_model(request, self.current_model()?, false)
            .await
    }

    /// Hot-swap the provider. A turn that already started keeps its old
    /// `Arc<dyn ChatModel>`; the next turn uses `model`.
    pub fn set_model(&self, model: Arc<dyn ChatModel>) -> Result<(), AgentServiceError> {
        let mut current = self
            .model
            .write()
            .map_err(|_| AgentServiceError::Unavailable)?;
        *current = model;
        Ok(())
    }

    fn current_model(&self) -> Result<Arc<dyn ChatModel>, AgentServiceError> {
        self.model
            .read()
            .map(|model| model.clone())
            .map_err(|_| AgentServiceError::Unavailable)
    }

    /// Fixture-only deterministic draft demo.
    ///
    /// It asks the engine to save one synthetic draft with a synthetic
    /// recipient and content, then yields for the trusted approval window. It
    /// never sends and never decides the approval itself.
    pub async fn send_fixture_draft(
        &self,
        thread_id: Option<String>,
    ) -> Result<AgentSendResponse, AgentServiceError> {
        let request = AgentSendRequest {
            thread_id,
            text: FIXTURE_DRAFT_PROMPT.to_owned(),
            context: None,
        };
        self.send_with_model(request, Arc::new(FixtureModel::draft_demo()), true)
            .await
    }

    async fn send_with_model(
        &self,
        request: AgentSendRequest,
        model: Arc<dyn ChatModel>,
        fixture_demo: bool,
    ) -> Result<AgentSendResponse, AgentServiceError> {
        let AgentSendRequest {
            thread_id,
            text,
            context,
        } = request;
        let text = text.trim();
        if text.is_empty() {
            return Err(AgentServiceError::InvalidRequest(
                "Write a message first.".to_owned(),
            ));
        }
        if text.chars().count() > MAX_TURN_CHARS {
            return Err(AgentServiceError::InvalidRequest(
                "This message is too long.".to_owned(),
            ));
        }

        let now = self.clock.now_ms();
        let thread = match thread_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(id) => ThreadId::parse(id),
            None => ThreadId::new(),
        };
        let created_at_ms = match self.threads.get(&thread).await? {
            Some(record) => record.created_at_ms,
            None => {
                self.threads
                    .register(ThreadRecord {
                        id: thread.clone(),
                        created_at_ms: now,
                    })
                    .await?;
                now
            }
        };

        if !self.pending_for_thread(&thread).await?.is_empty() {
            return Err(AgentServiceError::ApprovalPending);
        }

        let mut metadata = BTreeMap::new();
        if let Some(context) = context.as_ref()
            && !context.message_ids.is_empty()
        {
            metadata.insert(
                "context.messageIds".to_owned(),
                context.message_ids.join(","),
            );
        }

        // Resolve attached context into a stored snapshot before the run.
        let mut seed_refs = self.thread_refs(&thread).await;
        let mut context_part = None;
        if let Some(context) = context {
            let mut items = context.items;
            for id in context.message_ids {
                if !items.iter().any(|item| item.id == id) {
                    items.push(AgentContextRef {
                        kind: "conversation".to_owned(),
                        id,
                        origin: None,
                    });
                }
            }
            if let Some(origin) = context.origin.as_ref()
                && !origin.conversation_id.trim().is_empty()
                && !items
                    .iter()
                    .any(|item| item.kind == "conversation" && item.id == origin.conversation_id)
            {
                items.push(AgentContextRef {
                    kind: "conversation".to_owned(),
                    id: origin.conversation_id.clone(),
                    origin: Some("triage".to_owned()),
                });
            }
            if !items.is_empty() || context.origin.is_some() {
                if let Some(resolver) = &self.context_resolver {
                    let part = resolver
                        .resolve(&items, context.origin.as_ref(), &seed_refs)
                        .await;
                    for (key, value) in &part.refs {
                        seed_refs.insert(key.clone(), value.clone());
                    }
                    context_part = Some(part);
                } else if let Some(origin) = context.origin.as_ref() {
                    context_part = Some(ContextPart {
                        items: Vec::new(),
                        rendered: "No context resolver is configured.".to_owned(),
                        origin: Some(ContextOrigin {
                            kind: origin.origin_type.clone(),
                            conversation_id: origin.conversation_id.clone(),
                            action_kind: origin.kind.clone(),
                            hint: origin.hint.clone(),
                        }),
                        refs: BTreeMap::new(),
                    });
                }
            }
        }

        if let Some(stats) = &self.redaction_stats {
            stats.reset();
        }
        let run = self.begin(&thread)?;
        if fixture_demo {
            self.set_demo_model(&thread, model.clone())?;
        } else {
            self.clear_demo_model(&thread);
        }
        let ref_table = RefTable::from_refs(seed_refs.keys().map(String::as_str));
        let ctx = self.run_context(&thread, run.token(), model, ref_table);
        let events = self
            .forward(
                &thread,
                self.engine.run(
                    ctx,
                    TurnInput {
                        text: text.to_owned(),
                        metadata,
                        context: context_part,
                    },
                ),
            )
            .await;
        drop(run);
        let redactions = self
            .redaction_stats
            .as_ref()
            .map(|stats| RedactionView::from(stats.snapshot()))
            .filter(|view| view.hidden > 0);

        let conversation = match self.conversation(&thread).await {
            Ok(conversation) => conversation,
            Err(error) => {
                if fixture_demo {
                    self.clear_demo_model(&thread);
                }
                return Err(error);
            }
        };
        if conversation.messages.is_empty() && events_have_error(&events) {
            if fixture_demo {
                self.clear_demo_model(&thread);
            }
            return Err(AgentServiceError::RunFailed);
        }
        let pending = match self.pending_for_thread(&thread).await {
            Ok(pending) => pending,
            Err(error) => {
                if fixture_demo {
                    self.clear_demo_model(&thread);
                }
                return Err(error);
            }
        };
        if fixture_demo && pending.is_empty() {
            self.clear_demo_model(&thread);
        }
        Ok(AgentSendResponse {
            thread: self.view(&thread, &conversation, created_at_ms, &pending),
            pending_approval: pending.first().map(agent_bridge::approval_view),
            redactions,
        })
    }

    /// Ask the active run in `thread_id` to stop. A run waiting for approval is
    /// not active; deny the approval instead, which resumes and resolves it.
    pub async fn stop(&self, thread_id: &str) -> Result<AgentStopResponse, AgentServiceError> {
        let thread = parse_thread_id(thread_id)?;
        let mut active = self
            .active
            .lock()
            .map_err(|_| AgentServiceError::Unavailable)?;
        let Some(state) = active.remove(&thread) else {
            return Ok(AgentStopResponse { stopped: false });
        };
        state.token.cancel();
        Ok(AgentStopResponse { stopped: true })
    }

    // ------------------------------------------------------------------
    // Activity
    // ------------------------------------------------------------------

    pub async fn activity(
        &self,
        query: ActivityQuery,
    ) -> Result<ActivityResponse, AgentServiceError> {
        let mut entries = Vec::new();
        for record in self.threads.list().await? {
            let conversation = self.conversation(&record.id).await?;
            let title = thread_title(&conversation);
            entries.extend(activity_entries(&record.id, &title, &conversation));
        }
        entries.retain(|entry| query.matches(entry));
        entries.sort_by(|left, right| right.at.cmp(&left.at));
        entries.truncate(MAX_ACTIVITY);
        Ok(ActivityResponse { entries })
    }

    // ------------------------------------------------------------------
    // Approvals
    // ------------------------------------------------------------------

    pub async fn approval_list(&self) -> Result<PendingApprovalsView, AgentServiceError> {
        self.pending_view().await
    }

    /// The trusted approval window's decision path.
    ///
    /// This always builds an [`agent_api::ApprovalActor::TrustedWindow`]
    /// decision. Never expose it to the main webview. It never redeems the
    /// permit itself; `AgentEngine::resume` does that, so the reported status
    /// means "the decision was accepted for resume", not "the draft was saved".
    pub async fn approval_decide(
        &self,
        request: ApprovalDecisionRequest,
    ) -> Result<ApprovalDecisionResultView, AgentServiceError> {
        let id = request.approval_id.trim();
        if id.is_empty() {
            return self.stale_result().await;
        }
        let Some(pending) = self
            .approvals
            .get_pending(&ApprovalId::parse(id.to_owned()))
            .await?
        else {
            return self.stale_result().await;
        };
        if pending.state.is_resolved() {
            return self.stale_result().await;
        }

        let call_id = pending.call.id.clone();
        let thread = pending.thread.clone();
        let plan = agent_bridge::decision_plan_for(
            pending,
            request.decision,
            &self.approval_actor_label,
            self.clock.now_ms(),
        );
        let planned_status = plan.status;
        let run_id = plan.run;
        let decision = plan.decision;

        let run = match self.begin(&thread) {
            Ok(run) => run,
            Err(AgentServiceError::Busy) => return self.stale_result().await,
            Err(error) => return Err(error),
        };
        let seed_refs = self.thread_refs(&thread).await;
        let ref_table = RefTable::from_refs(seed_refs.keys().map(String::as_str));
        let ctx = self.run_context(&thread, run.token(), self.model_for(&thread)?, ref_table);
        let events = self
            .forward(&thread, self.engine.resume(ctx, run_id, vec![decision]))
            .await;
        drop(run);

        let status = if planned_status == UiDecisionStatus::Approved {
            decision_outcome(&call_id, &events)
        } else {
            planned_status
        };
        let next = self.pending_view().await?;
        if self.pending_for_thread(&thread).await?.is_empty() {
            self.clear_demo_model(&thread);
        }
        Ok(ApprovalDecisionResultView {
            status,
            approval: next.approval.clone(),
            next,
        })
    }

    async fn stale_result(&self) -> Result<ApprovalDecisionResultView, AgentServiceError> {
        let next = self.pending_view().await?;
        Ok(ApprovalDecisionResultView {
            status: UiDecisionStatus::Stale,
            approval: next.approval.clone(),
            next,
        })
    }

    async fn pending_view(&self) -> Result<PendingApprovalsView, AgentServiceError> {
        let pending = self.all_pending().await?;
        Ok(agent_bridge::pending_approvals_view(&pending))
    }

    async fn all_pending(&self) -> Result<Vec<PendingApproval>, AgentServiceError> {
        let mut pending = Vec::new();
        for record in self.threads.list().await? {
            pending.extend(self.approvals.list_pending(&record.id).await?);
        }
        pending.sort_by_key(|approval| approval.requested_at_ms);
        Ok(pending)
    }

    async fn pending_for_thread(
        &self,
        thread: &ThreadId,
    ) -> Result<Vec<PendingApproval>, AgentServiceError> {
        let mut pending = self.approvals.list_pending(thread).await?;
        pending.sort_by_key(|approval| approval.requested_at_ms);
        Ok(pending)
    }

    // ------------------------------------------------------------------
    // Internals
    // ------------------------------------------------------------------

    async fn conversation(&self, thread: &ThreadId) -> Result<Conversation, AgentServiceError> {
        match self.store.load(thread).await {
            Ok(conversation) => Ok(conversation),
            Err(StoreError::NotFound) => Ok(Conversation::new(thread.clone())),
            Err(_) => Err(AgentServiceError::Unavailable),
        }
    }

    fn view(
        &self,
        thread: &ThreadId,
        conversation: &Conversation,
        fallback_ms: TimestampMs,
        pending: &[PendingApproval],
    ) -> AgentThread {
        let mut view = thread_view(thread, conversation, fallback_ms, pending);
        view.usage = self.usage_for(thread, conversation);
        view
    }

    fn context_window(&self) -> Option<u32> {
        self.current_model()
            .ok()
            .map(|model| model.info().context_window)
            .filter(|window| *window > 0)
    }

    fn usage_for(&self, thread: &ThreadId, conversation: &Conversation) -> Option<ThreadUsage> {
        let known = self
            .context_used
            .lock()
            .ok()
            .and_then(|used| used.get(thread).copied());
        let (used, estimated) = match known {
            Some(used) => (used, false),
            None => (
                estimate_tokens(conversation),
                !conversation.messages.is_empty(),
            ),
        };
        Some(ThreadUsage {
            used,
            window: self.context_window(),
            estimated,
        })
    }

    /// Drive an engine stream to its end, relaying each step as it happens.
    async fn forward(
        &self,
        thread: &ThreadId,
        mut stream: BoxStream<'static, AgentEvent>,
    ) -> Vec<AgentEvent> {
        let mut state = LiveState::default();
        let mut events = Vec::new();
        while let Some(event) = stream.next().await {
            self.relay(thread, &event, &mut state);
            events.push(event);
        }
        events
    }

    fn relay(&self, thread: &ThreadId, event: &AgentEvent, state: &mut LiveState) {
        if let AgentEventKind::Usage { usage } = &event.kind
            && let Ok(mut used) = self.context_used.lock()
        {
            used.insert(thread.clone(), usage.input_tokens + usage.output_tokens);
        }
        let Some(sink) = self.live.current() else {
            return;
        };
        let window = self.context_window();
        for live in live_events(&event.kind, state, window) {
            sink.emit(LiveEnvelope {
                thread_id: thread.to_string(),
                run_id: event.run.to_string(),
                seq: event.seq,
                event: live,
            });
        }
    }

    fn begin(&self, thread: &ThreadId) -> Result<ActiveRun<'_>, AgentServiceError> {
        let marker = RunId::new();
        let token = CancellationToken::new();
        {
            let mut active = self
                .active
                .lock()
                .map_err(|_| AgentServiceError::Unavailable)?;
            match active.entry(thread.clone()) {
                std::collections::hash_map::Entry::Occupied(_) => {
                    return Err(AgentServiceError::Busy);
                }
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(ActiveRunState {
                        marker: marker.clone(),
                        token: token.clone(),
                    });
                }
            }
        }
        Ok(ActiveRun {
            active: &self.active,
            thread: thread.clone(),
            marker,
            token,
        })
    }

    async fn thread_refs(&self, thread: &ThreadId) -> BTreeMap<String, Value> {
        match self.store.load(thread).await {
            Ok(conversation) => thread_refs(&conversation),
            Err(_) => BTreeMap::new(),
        }
    }

    fn run_context(
        &self,
        thread: &ThreadId,
        cancel: CancellationToken,
        model: Arc<dyn ChatModel>,
        refs: RefTable,
    ) -> RunContext {
        let scope = ToolScope::new(self.account.clone(), thread.clone());
        let permits: Arc<dyn agent_api::PermitVerifier> = self.gate.clone();
        let writer: Arc<dyn WriteExecutor> = self.writer.clone();
        let tools = Arc::new(agent_bridge::build_registry_with_refs(
            scope.clone(),
            self.reads.clone(),
            Some(writer),
            permits,
            self.audit.clone(),
            refs,
        ));
        let gate: Arc<dyn Gate> = self.gate.clone();
        RunContext {
            thread: thread.clone(),
            scope,
            store: self.store.clone(),
            tools,
            gate,
            context: self.context.clone(),
            model,
            audit: self.audit.clone(),
            clock: self.clock.clone(),
            limits: self.limits.clone(),
            cancel,
        }
    }

    fn set_demo_model(
        &self,
        thread: &ThreadId,
        model: Arc<dyn ChatModel>,
    ) -> Result<(), AgentServiceError> {
        self.demo_models
            .lock()
            .map_err(|_| AgentServiceError::Unavailable)?
            .insert(thread.clone(), model);
        Ok(())
    }

    fn clear_demo_model(&self, thread: &ThreadId) {
        if let Ok(mut models) = self.demo_models.lock() {
            models.remove(thread);
        }
    }

    fn model_for(&self, thread: &ThreadId) -> Result<Arc<dyn ChatModel>, AgentServiceError> {
        if let Some(model) = self
            .demo_models
            .lock()
            .ok()
            .and_then(|models| models.get(thread).cloned())
        {
            return Ok(model);
        }
        self.current_model()
    }
}

/// A rough size for a stored chat. Used only until a provider reports usage.
fn estimate_tokens(conversation: &Conversation) -> u64 {
    let mut chars = 0usize;
    for message in &conversation.messages {
        for part in &message.parts {
            chars += match part {
                Part::Text { text } => text.chars().count(),
                Part::ToolCall(call) => call.arguments.to_string().chars().count(),
                Part::ToolResult { outcome, .. } => outcome.content.chars().count(),
                Part::Context(context) => context.rendered.chars().count(),
                _ => 0,
            };
        }
    }
    (chars as u64).div_ceil(4)
}

fn live_events(
    kind: &AgentEventKind,
    state: &mut LiveState,
    window: Option<u32>,
) -> Vec<LiveEvent> {
    let running = |id: &ToolCallId, name: &str| ToolLine {
        id: id.to_string(),
        name: name.to_owned(),
        label: tool_label(name).to_owned(),
        summary: "Running".to_owned(),
        status: ToolLineStatus::Running,
        input: Vec::new(),
        output: Vec::new(),
        error: None,
    };
    match kind {
        AgentEventKind::TextDelta { message_id, delta } => {
            state.last_message = message_id.to_string();
            vec![LiveEvent::Text {
                message_id: message_id.to_string(),
                delta: delta.clone(),
            }]
        }
        AgentEventKind::ReasoningDelta { message_id, delta } => {
            state.last_message = message_id.to_string();
            vec![LiveEvent::Reasoning {
                message_id: message_id.to_string(),
                delta: delta.clone(),
            }]
        }
        AgentEventKind::ToolCallStarted {
            message_id,
            call_id,
            name,
        } => {
            state.last_message = message_id.to_string();
            state
                .messages
                .insert(call_id.clone(), message_id.to_string());
            state.names.insert(call_id.clone(), name.clone());
            vec![LiveEvent::Tool {
                message_id: message_id.to_string(),
                tool: running(call_id, name),
            }]
        }
        AgentEventKind::ToolCallArgs { call_id, delta } => {
            let arguments = state.args.entry(call_id.clone()).or_default();
            if arguments.len() < 64 * 1024 {
                arguments.push_str(delta);
            }
            // Only complete JSON is shown, never a half-written value.
            let Some(name) = state.names.get(call_id).cloned() else {
                return Vec::new();
            };
            let Ok(parsed) = serde_json::from_str::<Value>(arguments) else {
                return Vec::new();
            };
            if !parsed.is_object() || !state.args_shown.insert(call_id.clone()) {
                return Vec::new();
            }
            let call = ToolCall::new(call_id.clone(), name, parsed);
            let message_id = message_of(state, call_id);
            vec![LiveEvent::Tool {
                message_id,
                tool: tool_line(&call, None, false),
            }]
        }
        AgentEventKind::ToolCall { call } => {
            state.calls.insert(call.id.clone(), call.clone());
            let message_id = message_of(state, &call.id);
            vec![LiveEvent::Tool {
                message_id,
                tool: tool_line(call, None, false),
            }]
        }
        AgentEventKind::ToolResult { outcome } => {
            let call = state
                .calls
                .get(&outcome.call_id)
                .cloned()
                .unwrap_or_else(|| {
                    ToolCall::new(outcome.call_id.clone(), outcome.name.clone(), Value::Null)
                });
            let message_id = message_of(state, &outcome.call_id);
            vec![LiveEvent::Tool {
                message_id,
                tool: tool_line(&call, Some(outcome), false),
            }]
        }
        AgentEventKind::ApprovalRequired { approval, .. } => {
            let message_id = message_of(state, &approval.call.id);
            vec![
                LiveEvent::Tool {
                    message_id: message_id.clone(),
                    tool: tool_line(&approval.call, None, true),
                },
                LiveEvent::Approval {
                    message_id,
                    approval_id: approval.id.to_string(),
                },
            ]
        }
        AgentEventKind::Usage { usage } => vec![LiveEvent::Usage {
            context_tokens: usage.input_tokens + usage.output_tokens,
            context_window: window,
        }],
        AgentEventKind::Finish { status } => vec![LiveEvent::Finish { status: *status }],
        AgentEventKind::Error { message, .. } => vec![LiveEvent::Error {
            message: truncate(message, 300),
        }],
        AgentEventKind::RunStatus { .. } => Vec::new(),
    }
}

fn message_of(state: &LiveState, call: &ToolCallId) -> String {
    state
        .messages
        .get(call)
        .cloned()
        .unwrap_or_else(|| state.last_message.clone())
}

fn events_have_error(events: &[AgentEvent]) -> bool {
    events
        .iter()
        .any(|event| matches!(event.kind, AgentEventKind::Error { .. }))
}

fn decision_outcome(call_id: &ToolCallId, events: &[AgentEvent]) -> UiDecisionStatus {
    for event in events {
        if let AgentEventKind::ToolResult { outcome } = &event.kind
            && &outcome.call_id == call_id
        {
            return match outcome.status {
                // The permit was issued and the executor ran. A write that then
                // failed is a tool result, not a stale approval.
                ToolStatus::Ok | ToolStatus::Error => UiDecisionStatus::Approved,
                // The gate refused to issue the permit (stale review or input).
                ToolStatus::Denied => UiDecisionStatus::Stale,
                _ => UiDecisionStatus::Stale,
            };
        }
    }
    UiDecisionStatus::Stale
}

fn parse_thread_id(value: &str) -> Result<ThreadId, AgentServiceError> {
    let value = value.trim();
    if value.is_empty() {
        Err(AgentServiceError::NotFound)
    } else {
        Ok(ThreadId::parse(value))
    }
}

fn iso(millis: TimestampMs) -> String {
    agent_bridge::iso8601_from_unix_millis(millis)
}

fn truncate(value: &str, limit: usize) -> String {
    let mut chars = value.chars();
    let mut truncated: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        truncated.push('…');
    }
    truncated
}

// ---------------------------------------------------------------------------
// Conversation to UI
// ---------------------------------------------------------------------------

fn thread_title(conversation: &Conversation) -> String {
    let text = conversation
        .messages
        .iter()
        .find(|message| message.role == Role::User)
        .and_then(|message| message.parts.iter().find_map(Part::as_text))
        .unwrap_or_default();
    let first_line = text.lines().next().unwrap_or_default().trim();
    if first_line.is_empty() {
        "New chat".to_owned()
    } else {
        truncate(first_line, 80)
    }
}

fn thread_updated_ms(
    conversation: &Conversation,
    pending: &[PendingApproval],
    fallback_ms: TimestampMs,
) -> TimestampMs {
    conversation
        .messages
        .iter()
        .map(|message| message.created_at_ms)
        .chain(pending.iter().map(|approval| approval.requested_at_ms))
        .max()
        .unwrap_or(fallback_ms)
}

fn thread_view(
    thread: &ThreadId,
    conversation: &Conversation,
    fallback_ms: TimestampMs,
    pending: &[PendingApproval],
) -> AgentThread {
    let mut pending = pending.to_vec();
    pending.sort_by_key(|approval| approval.requested_at_ms);
    let messages = conversation_to_messages(conversation, &pending);
    let updated = thread_updated_ms(conversation, &pending, fallback_ms);
    AgentThread {
        id: thread.to_string(),
        title: thread_title(conversation),
        updated_at: iso(updated),
        messages,
        refs: thread_refs(conversation),
        usage: None,
    }
}

fn context_kind_name(kind: ContextKind) -> &'static str {
    match kind {
        ContextKind::Conversation => "conversation",
        ContextKind::Message => "message",
        ContextKind::Person => "person",
        ContextKind::Event => "event",
        ContextKind::Attachment => "attachment",
    }
}

/// Display-safe refs carried by stored tool results and context parts.
pub(crate) fn thread_refs(conversation: &Conversation) -> BTreeMap<String, Value> {
    let mut refs = BTreeMap::new();
    let mut collect = |value: &Value| match value {
        Value::Object(map) => {
            for (key, info) in map {
                if key.len() > 1
                    && key.starts_with(['m', 'p', 'e', 'd'])
                    && key[1..].chars().all(|c| c.is_ascii_digit())
                {
                    refs.insert(key.clone(), info.clone());
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                if let Some(ref_id) = item.get("ref").and_then(Value::as_str) {
                    let mut info = item.clone();
                    if let Some(object) = info.as_object_mut() {
                        object.remove("ref");
                    }
                    refs.insert(ref_id.to_owned(), info);
                }
            }
        }
        _ => {}
    };
    for message in &conversation.messages {
        for part in &message.parts {
            match part {
                Part::Context(context) => {
                    if !context.refs.is_empty() {
                        collect(&Value::Object(
                            context
                                .refs
                                .iter()
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect(),
                        ));
                    }
                }
                Part::ToolResult { outcome, .. } => {
                    if let Some(structured) = &outcome.structured
                        && let Some(value) = structured.get("refs")
                    {
                        collect(value);
                    }
                }
                _ => {}
            }
        }
    }
    refs
}

fn conversation_to_messages(
    conversation: &Conversation,
    pending: &[PendingApproval],
) -> Vec<AgentMessage> {
    let mut results: HashMap<ToolCallId, &ToolOutcome> = HashMap::new();
    for message in &conversation.messages {
        for part in &message.parts {
            if let Part::ToolResult {
                call_id, outcome, ..
            } = part
            {
                results.insert(call_id.clone(), outcome);
            }
        }
    }

    let mut pending_by_call: HashMap<ToolCallId, String> = HashMap::new();
    for approval in pending {
        pending_by_call.insert(approval.call.id.clone(), approval.id.to_string());
    }
    let mut attached: HashSet<ToolCallId> = HashSet::new();
    let mut messages = Vec::new();

    for message in &conversation.messages {
        match message.role {
            Role::User => {
                let text = message.text();
                let mut parts = if text.is_empty() {
                    Vec::new()
                } else {
                    vec![AgentPart::Text { text: text.clone() }]
                };
                for part in &message.parts {
                    if let Part::Context(context) = part {
                        let chips = context
                            .items
                            .iter()
                            .map(|item| ContextChip {
                                ref_id: item.ref_id.clone(),
                                kind: context_kind_name(item.kind).to_owned(),
                                label: item.label.clone(),
                                sublabel: None,
                                state: item.state.clone(),
                                tokens: item.tokens,
                            })
                            .collect::<Vec<_>>();
                        if !chips.is_empty() {
                            parts.push(AgentPart::Context { items: chips });
                        }
                    }
                }
                messages.push(AgentMessage {
                    id: message.id.to_string(),
                    role: AgentRole::User,
                    created_at: iso(message.created_at_ms),
                    text: (!text.is_empty()).then_some(text),
                    parts,
                });
            }
            Role::Assistant => {
                let mut parts = Vec::new();
                for part in &message.parts {
                    match part {
                        Part::Text { text } if !text.is_empty() => {
                            parts.push(AgentPart::Text { text: text.clone() });
                        }
                        Part::Reasoning { text, .. } if !text.is_empty() => {
                            // The stored message has no reasoning duration; the UI
                            // treats zero as "not timed".
                            parts.push(AgentPart::Reasoning {
                                text: text.clone(),
                                duration_ms: 0,
                            });
                        }
                        Part::ToolCall(call) => {
                            let outcome = results.get(&call.id).copied();
                            let waiting = pending_by_call.contains_key(&call.id);
                            parts.push(AgentPart::Tool {
                                tool: tool_line(call, outcome, waiting),
                            });
                            if let Some(approval_id) = pending_by_call.get(&call.id) {
                                attached.insert(call.id.clone());
                                parts.push(AgentPart::Approval {
                                    approval_id: approval_id.clone(),
                                });
                            }
                        }
                        _ => {}
                    }
                }
                let text = message.text();
                messages.push(AgentMessage {
                    id: message.id.to_string(),
                    role: AgentRole::Assistant,
                    created_at: iso(message.created_at_ms),
                    text: (!text.is_empty()).then_some(text),
                    parts,
                });
            }
            Role::Tool | Role::System => {}
        }
    }

    // A pending approval whose call was not found in an assistant message still
    // has to be visible to the approved window entry point.
    for approval in pending {
        if attached.contains(&approval.call.id) {
            continue;
        }
        messages.push(AgentMessage {
            id: approval.id.to_string(),
            role: AgentRole::Assistant,
            created_at: iso(approval.requested_at_ms),
            text: None,
            parts: vec![AgentPart::Approval {
                approval_id: approval.id.to_string(),
            }],
        });
    }
    messages
}

fn tool_line(call: &ToolCall, outcome: Option<&ToolOutcome>, waiting: bool) -> ToolLine {
    let status = match outcome {
        None => ToolLineStatus::Running,
        Some(outcome) if outcome.status == ToolStatus::Ok => ToolLineStatus::Completed,
        Some(_) => ToolLineStatus::Error,
    };
    let summary = match outcome {
        Some(outcome) => outcome
            .display
            .clone()
            .unwrap_or_else(|| status_label(&outcome.status).to_owned()),
        None if waiting => "Waiting for approval".to_owned(),
        None => "Running".to_owned(),
    };
    ToolLine {
        id: call.id.to_string(),
        name: call.name.clone(),
        label: tool_label(&call.name).to_owned(),
        summary,
        status,
        input: tool_input_rows(&call.arguments),
        output: outcome.map(tool_output_rows).unwrap_or_default(),
        error: outcome.and_then(tool_error),
    }
}

fn tool_input_rows(arguments: &Value) -> Vec<ToolField> {
    let Some(object) = arguments.as_object() else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (key, value) in object {
        if is_private_argument(key) {
            continue;
        }
        let value = display_argument(value);
        if !value.is_empty() {
            rows.push(ToolField {
                label: key.clone(),
                value,
            });
        }
    }
    rows
}

fn is_private_argument(key: &str) -> bool {
    matches!(
        key,
        "body" | "id" | "changeKey" | "change_key" | "password" | "token" | "authorization"
    )
}

fn display_argument(value: &Value) -> String {
    match value {
        Value::String(value) => truncate(value.trim(), 120),
        Value::Array(items) => format!("{} item(s)", items.len()),
        Value::Object(_) => "…".to_owned(),
        Value::Null => String::new(),
        other => truncate(&other.to_string(), 120),
    }
}

fn tool_output_rows(outcome: &ToolOutcome) -> Vec<ToolField> {
    vec![ToolField {
        label: "Result".to_owned(),
        value: outcome
            .display
            .clone()
            .unwrap_or_else(|| status_label(&outcome.status).to_owned()),
    }]
}

fn tool_error(outcome: &ToolOutcome) -> Option<String> {
    if outcome.status == ToolStatus::Ok || outcome.untrusted {
        return None;
    }
    let message = truncate(outcome.content.trim(), 200);
    (!message.is_empty()).then_some(message)
}

fn status_label(status: &ToolStatus) -> &'static str {
    match status {
        ToolStatus::Ok => "Completed",
        ToolStatus::Error => "Failed",
        ToolStatus::Denied => "Denied",
        ToolStatus::InvalidArguments => "Invalid request",
        ToolStatus::UnknownTool => "Unknown tool",
        ToolStatus::UnsupportedTool => "Not supported",
        ToolStatus::Cancelled => "Cancelled",
    }
}

fn tool_label(name: &str) -> &str {
    match name {
        "list_calendar_events" => "List calendar events",
        "find_people" => "Find people",
        "create_event" => "Create calendar event",
        "create_inbox_rule" => "Create inbox rule",
        "list_folders" => "List folders",
        "list_messages" => "List messages",
        "search_mail" => "Search mail",
        "read_message" => "Read message",
        "read_conversation" => "Read conversation",
        "save_draft" => "Save draft",
        other => other,
    }
}

// ---------------------------------------------------------------------------
// Activity from saved tool results
// ---------------------------------------------------------------------------

fn activity_entries(
    thread: &ThreadId,
    title: &str,
    conversation: &Conversation,
) -> Vec<ActivityEntry> {
    let mut calls: HashMap<ToolCallId, &ToolCall> = HashMap::new();
    for message in &conversation.messages {
        for part in &message.parts {
            if let Part::ToolCall(call) = part {
                calls.insert(call.id.clone(), call);
            }
        }
    }

    let mut entries = Vec::new();
    for message in &conversation.messages {
        if message.role != Role::Tool {
            continue;
        }
        for part in &message.parts {
            let Part::ToolResult {
                call_id,
                name,
                outcome,
            } = part
            else {
                continue;
            };
            let args = calls.get(call_id).map(|call| &call.arguments);
            entries.push(ActivityEntry {
                id: format!("{thread}:{call_id}"),
                at: iso(message.created_at_ms),
                source: format!("Chat “{title}”"),
                action: tool_label(name).to_owned(),
                target: activity_target(name, args),
                decision: activity_decision(name, &outcome.status),
                result: activity_result(outcome),
                input: activity_input(name, args),
            });
        }
    }
    entries
}

fn activity_target(name: &str, args: Option<&Value>) -> String {
    let object = args.and_then(Value::as_object);
    let text = |key: &str| {
        object
            .and_then(|map| map.get(key))
            .and_then(Value::as_str)
            .map(|value| truncate(value.trim(), 120))
            .filter(|value| !value.is_empty())
    };
    match name {
        "save_draft" => text("subject").unwrap_or_else(|| "Draft".to_owned()),
        "search_mail" => text("query").unwrap_or_else(|| "Mail search".to_owned()),
        "list_messages" => text("folder").unwrap_or_else(|| "Inbox".to_owned()),
        "read_message" => "One message".to_owned(),
        "read_conversation" => "One conversation".to_owned(),
        "list_folders" => "Folders".to_owned(),
        other => tool_label(other).to_owned(),
    }
}

fn activity_input(name: &str, args: Option<&Value>) -> Option<String> {
    let object = args?.as_object()?;
    match name {
        "save_draft" => {
            let recipients = ["to", "cc", "bcc"]
                .iter()
                .filter_map(|key| object.get(*key))
                .filter_map(Value::as_array)
                .map(Vec::len)
                .sum::<usize>();
            let subject = object
                .get("subject")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Some(format!(
                "Recipients: {recipients}; Subject: {}",
                truncate(subject.trim(), 80)
            ))
        }
        "search_mail" => object
            .get("query")
            .and_then(Value::as_str)
            .map(|query| format!("Query: {}", truncate(query.trim(), 80))),
        "list_messages" => object
            .get("folder")
            .and_then(Value::as_str)
            .map(|folder| format!("Folder: {}", truncate(folder.trim(), 80))),
        _ => None,
    }
}

fn activity_decision(name: &str, status: &ToolStatus) -> ActivityDecision {
    match status {
        ToolStatus::Ok if name == DRAFT_TOOL => ActivityDecision::Approved,
        ToolStatus::Ok => ActivityDecision::Policy,
        ToolStatus::Denied => ActivityDecision::Denied,
        ToolStatus::InvalidArguments | ToolStatus::UnknownTool => ActivityDecision::Policy,
        ToolStatus::Error | ToolStatus::UnsupportedTool | ToolStatus::Cancelled => {
            ActivityDecision::Failed
        }
    }
}

fn activity_result(outcome: &ToolOutcome) -> String {
    outcome
        .display
        .clone()
        .unwrap_or_else(|| status_label(&outcome.status).to_owned())
}

// ---------------------------------------------------------------------------
// Safe fixture model
// ---------------------------------------------------------------------------

const FIXTURE_REPLY: &str = "The local fixture assistant is active. It has no provider and no \
                             mailbox access, so it cannot read mail or change anything. Configure \
                             a provider or a local model to use the assistant.";

/// Synthetic subject for the explicit Mock Exchange approval demo.
pub const FIXTURE_DRAFT_SUBJECT: &str = "Mock Exchange synthetic draft";
/// Synthetic recipient for the explicit Mock Exchange approval demo.
pub const FIXTURE_DRAFT_RECIPIENT: &str = "demo.recipient@example.test";
/// Synthetic body for the explicit Mock Exchange approval demo.
pub const FIXTURE_DRAFT_BODY: &str =
    "This is a synthetic draft created by the Mock Exchange fixture. It is never sent.";
/// User-visible prompt that starts the explicit fixture draft demo.
pub const FIXTURE_DRAFT_PROMPT: &str = "Create the synthetic Mock Exchange draft demo.";

const FIXTURE_DRAFT_RESULT: &str = "The synthetic draft demo is complete. Check the approval \
                                    result in the transcript and the Drafts folder; the fixture \
                                    never sends mail.";

/// A deterministic local model for fixture mode and tests.
///
/// `safe()` never makes a network request and never emits a tool call. `scripted`
/// and `draft_demo()` are explicit fixture scenarios; they are still local
/// fixtures, not a provider.
pub struct FixtureModel {
    info: ModelInfo,
    turns: Mutex<VecDeque<Vec<ModelEvent>>>,
}

impl FixtureModel {
    pub fn safe() -> Self {
        Self {
            info: fixture_info(false),
            turns: Mutex::new(VecDeque::new()),
        }
    }

    pub fn scripted(turns: Vec<Vec<ModelEvent>>) -> Self {
        Self {
            info: fixture_info(true),
            turns: Mutex::new(turns.into()),
        }
    }

    /// The explicit approval demo: one `save_draft` call with synthetic content,
    /// then a neutral completion message after the approval is resolved.
    ///
    /// The draft tool is still subject to the same gate and permit path as any
    /// assistant write. The completion message deliberately does not claim the
    /// draft was saved, because the user may deny it.
    pub fn draft_demo() -> Self {
        let call = ToolCall::new(
            ToolCallId::new(),
            DRAFT_TOOL,
            json!({
                "to": [FIXTURE_DRAFT_RECIPIENT],
                "cc": [],
                "bcc": [],
                "subject": FIXTURE_DRAFT_SUBJECT,
                "body": FIXTURE_DRAFT_BODY,
            }),
        );
        let tool_call = vec![
            ModelEvent::ToolCallStart {
                index: 0,
                id: call.id.clone(),
                name: call.name.clone(),
            },
            ModelEvent::ToolCallArgs {
                index: 0,
                delta: call.arguments.to_string(),
            },
            ModelEvent::ToolCallEnd { index: 0, call },
            ModelEvent::Done {
                finish: FinishReason::ToolCalls,
            },
        ];
        let finish = vec![
            ModelEvent::TextDelta {
                text: FIXTURE_DRAFT_RESULT.to_owned(),
            },
            ModelEvent::Done {
                finish: FinishReason::Stop,
            },
        ];
        Self::scripted(vec![tool_call, finish])
    }
}

fn fixture_info(supports_tools: bool) -> ModelInfo {
    ModelInfo {
        id: if supports_tools {
            "fixture-scripted".to_owned()
        } else {
            "fixture-safe".to_owned()
        },
        provider: "fixture".to_owned(),
        context_window: 8_192,
        max_output_tokens: 1_024,
        supports_tools,
        supports_reasoning: false,
        supports_vision: false,
        input_cost_per_million_micros: None,
        output_cost_per_million_micros: None,
    }
}

#[async_trait]
impl ChatModel for FixtureModel {
    fn info(&self) -> &ModelInfo {
        &self.info
    }

    async fn stream(
        &self,
        _request: ChatRequest,
        _cancel: CancellationToken,
    ) -> Result<BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError> {
        let turn = self
            .turns
            .lock()
            .ok()
            .and_then(|mut turns| turns.pop_front());
        let events = turn.unwrap_or_else(|| {
            vec![
                ModelEvent::TextDelta {
                    text: FIXTURE_REPLY.to_owned(),
                },
                ModelEvent::Done {
                    finish: FinishReason::Stop,
                },
            ]
        });
        Ok(Box::pin(futures::stream::iter(events.into_iter().map(Ok))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_api::{
        AccountId, ApprovalStore, ConversationStore, ManualClock, Message, ModelInfo, ToolCall,
        ToolCallId,
    };
    use mail_agent::{MemoryAudit, MemoryStore, testing::FixtureMail};

    use crate::agent_bridge::{DraftSinkError, SavedDraft, UiDecision};

    struct NoopEngine;

    impl AgentEngine for NoopEngine {
        fn id(&self) -> &'static str {
            "noop"
        }

        fn run(&self, _ctx: RunContext, _input: TurnInput) -> BoxStream<'static, AgentEvent> {
            Box::pin(futures::stream::empty())
        }

        fn resume(
            &self,
            _ctx: RunContext,
            _run: RunId,
            _decisions: Vec<agent_api::ApprovalDecision>,
        ) -> BoxStream<'static, AgentEvent> {
            Box::pin(futures::stream::empty())
        }

        fn cancel(&self, _run: &RunId) {}
    }

    struct NoopSink;

    #[async_trait]
    impl DraftSink for NoopSink {
        async fn save_draft(
            &self,
            _account: &AccountId,
            _message: mail_agent_ews::NewMessage,
        ) -> Result<SavedDraft, DraftSinkError> {
            Err(DraftSinkError::definite("the fixture does not save drafts"))
        }
    }

    fn fixture_service() -> AgentService {
        let store = Arc::new(MemoryStore::new());
        let clock = Arc::new(ManualClock::new(1_700_000_000_000));
        let audit = Arc::new(MemoryAudit::new(clock.clone()));
        let conversations: Arc<dyn ConversationStore> = store.clone();
        let approvals: Arc<dyn ApprovalStore> = store;
        let audit_sink: Arc<dyn AuditSink> = audit;
        let clock_ref: Arc<dyn Clock> = clock;
        let reads: Arc<dyn MailReadProvider> = Arc::new(FixtureMail::sample());
        let draft_sink: Arc<dyn DraftSink> = Arc::new(NoopSink);
        let threads: Arc<dyn ThreadDirectory> = Arc::new(MemoryThreadDirectory::new());

        AgentService::new(AgentServiceConfig::new(
            Arc::new(NoopEngine),
            AgentService::fixture_model(),
            conversations,
            approvals,
            reads,
            draft_sink,
            threads,
            AccountId::parse("acct-a").expect("account"),
            audit_sink,
            clock_ref,
        ))
    }

    fn sample_conversation() -> (Conversation, ToolCall) {
        let call_id = ToolCallId::new();
        let call = ToolCall::new(
            call_id.clone(),
            DRAFT_TOOL,
            serde_json::json!({
                "to": ["sara@example.com"],
                "subject": "Hello",
                "body": "Body"
            }),
        );
        let mut conversation = Conversation::new(ThreadId::parse("t1"));
        conversation
            .messages
            .push(Message::user_text("Draft a reply", 1_000));
        conversation.messages.push(Message::assistant(
            vec![Part::text("Here is a draft."), Part::ToolCall(call.clone())],
            2_000,
        ));
        let mut outcome = ToolOutcome::ok(
            &call,
            AccountId::parse("acct-a").expect("account"),
            "{}",
            None,
            false,
        );
        outcome.display = Some("Saved a draft (not sent)".to_owned());
        conversation
            .messages
            .push(Message::tool_result(call_id, DRAFT_TOOL, outcome, 3_000));
        (conversation, call)
    }

    struct Recorder(Mutex<Vec<LiveEnvelope>>);

    impl Recorder {
        fn events(&self) -> Vec<LiveEvent> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .map(|envelope| envelope.event.clone())
                .collect()
        }
    }

    impl LiveSink for Recorder {
        fn emit(&self, envelope: LiveEnvelope) {
            self.0.lock().unwrap().push(envelope);
        }
    }

    /// A model that yields only what the test sends, when the test sends it.
    struct GatedModel {
        info: ModelInfo,
        rx: Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<ModelEvent>>>,
    }

    #[async_trait]
    impl ChatModel for GatedModel {
        fn info(&self) -> &ModelInfo {
            &self.info
        }

        async fn stream(
            &self,
            _request: ChatRequest,
            _cancel: CancellationToken,
        ) -> Result<BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError> {
            let rx = self.rx.lock().unwrap().take().expect("one turn");
            Ok(Box::pin(futures::stream::unfold(rx, |mut rx| async move {
                rx.recv().await.map(|event| (Ok(event), rx))
            })))
        }
    }

    fn streaming_service(model: Arc<dyn ChatModel>, sink: Arc<Recorder>) -> AgentService {
        let store = Arc::new(MemoryStore::new());
        let clock = Arc::new(ManualClock::new(1_700_000_000_000));
        let audit = Arc::new(MemoryAudit::new(clock.clone()));
        let conversations: Arc<dyn ConversationStore> = store.clone();
        let approvals: Arc<dyn ApprovalStore> = store;
        let audit_sink: Arc<dyn AuditSink> = audit;
        let clock_ref: Arc<dyn Clock> = clock;
        let reads: Arc<dyn MailReadProvider> = Arc::new(FixtureMail::sample());
        let draft_sink: Arc<dyn DraftSink> = Arc::new(NoopSink);
        let threads: Arc<dyn ThreadDirectory> = Arc::new(MemoryThreadDirectory::new());
        let live = Arc::new(LiveRelay::default());
        live.set(sink);
        let mut config = AgentServiceConfig::new(
            Arc::new(mail_agent_engine_native::NativeEngine::new()),
            model,
            conversations,
            approvals,
            reads,
            draft_sink,
            threads,
            AccountId::parse("acct-a").expect("account"),
            audit_sink,
            clock_ref,
        );
        config.live = Some(live);
        AgentService::new(config)
    }

    fn gated(
        window: u32,
    ) -> (
        Arc<GatedModel>,
        tokio::sync::mpsc::UnboundedSender<ModelEvent>,
    ) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let model = Arc::new(GatedModel {
            info: ModelInfo {
                context_window: window,
                ..fixture_info(true)
            },
            rx: Mutex::new(Some(rx)),
        });
        (model, tx)
    }

    async fn wait_for(sink: &Recorder, wanted: impl Fn(&[LiveEvent]) -> bool) {
        for _ in 0..200 {
            if wanted(&sink.events()) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("expected live events never arrived: {:?}", sink.events());
    }

    fn text_of(events: &[LiveEvent]) -> String {
        events
            .iter()
            .filter_map(|event| match event {
                LiveEvent::Text { delta, .. } => Some(delta.as_str()),
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn text_reaches_the_sink_while_the_model_is_still_running() {
        let sink = Arc::new(Recorder(Mutex::new(Vec::new())));
        let (model, tx) = gated(8_192);
        let service = streaming_service(model, sink.clone());
        let request = AgentSendRequest {
            thread_id: None,
            text: "Hello".to_owned(),
            context: None,
        };
        let driver = async {
            tx.send(ModelEvent::TextDelta { text: "Hel".into() })
                .unwrap();
            wait_for(&sink, |events| text_of(events) == "Hel").await;
            // The model has not finished, so the turn is still open.
            assert!(
                !sink
                    .events()
                    .iter()
                    .any(|e| matches!(e, LiveEvent::Finish { .. })),
                "nothing may finish before the model does"
            );
            tx.send(ModelEvent::TextDelta { text: "lo".into() })
                .unwrap();
            tx.send(ModelEvent::Done {
                finish: FinishReason::Stop,
            })
            .unwrap();
        };
        let (response, ()) = tokio::join!(service.send(request), driver);
        let response = response.unwrap();
        assert_eq!(text_of(&sink.events()), "Hello");
        assert!(sink.events().iter().any(|e| matches!(
            e,
            LiveEvent::Finish {
                status: agent_api::RunStatus::Completed
            }
        )));
        let assistant = response.thread.messages.last().unwrap();
        assert!(assistant.parts.iter().any(|part| matches!(
            part, AgentPart::Text { text } if text == "Hello"
        )));
    }

    #[tokio::test]
    async fn every_event_is_tagged_with_its_thread_and_counts_up() {
        let sink = Arc::new(Recorder(Mutex::new(Vec::new())));
        let (model, tx) = gated(8_192);
        let service = streaming_service(model, sink.clone());
        tx.send(ModelEvent::TextDelta { text: "a".into() }).unwrap();
        tx.send(ModelEvent::TextDelta { text: "b".into() }).unwrap();
        tx.send(ModelEvent::Done {
            finish: FinishReason::Stop,
        })
        .unwrap();
        let response = service
            .send(AgentSendRequest {
                thread_id: None,
                text: "Hi".to_owned(),
                context: None,
            })
            .await
            .unwrap();
        let envelopes = sink.0.lock().unwrap().clone();
        assert!(!envelopes.is_empty());
        assert!(envelopes.iter().all(|e| e.thread_id == response.thread.id));
        let seqs: Vec<u64> = envelopes.iter().map(|e| e.seq).collect();
        assert!(seqs.windows(2).all(|pair| pair[0] < pair[1]), "{seqs:?}");
    }

    #[tokio::test]
    async fn stopping_a_streaming_turn_ends_it_cleanly() {
        let sink = Arc::new(Recorder(Mutex::new(Vec::new())));
        let (model, tx) = gated(8_192);
        let service = streaming_service(model, sink.clone());
        let thread = ThreadId::new().to_string();
        let request = AgentSendRequest {
            thread_id: Some(thread.clone()),
            text: "Hello".to_owned(),
            context: None,
        };
        let driver = async {
            tx.send(ModelEvent::TextDelta { text: "Par".into() })
                .unwrap();
            wait_for(&sink, |events| text_of(events) == "Par").await;
            assert!(service.stop(&thread).await.unwrap().stopped);
        };
        let (response, ()) = tokio::join!(service.send(request), driver);
        assert!(response.is_ok());
        assert!(sink.events().iter().any(|e| matches!(
            e,
            LiveEvent::Finish {
                status: agent_api::RunStatus::Cancelled
            }
        )));
    }

    #[tokio::test]
    async fn usage_comes_from_the_provider_and_names_the_window() {
        let sink = Arc::new(Recorder(Mutex::new(Vec::new())));
        let (model, tx) = gated(50_000);
        let service = streaming_service(model, sink.clone());
        tx.send(ModelEvent::TextDelta { text: "ok".into() })
            .unwrap();
        tx.send(ModelEvent::Usage {
            input_tokens: 1_200,
            output_tokens: 300,
            cost_micros: 0,
        })
        .unwrap();
        tx.send(ModelEvent::Done {
            finish: FinishReason::Stop,
        })
        .unwrap();
        let response = service
            .send(AgentSendRequest {
                thread_id: None,
                text: "Hi".to_owned(),
                context: None,
            })
            .await
            .unwrap();
        let usage = response.thread.usage.expect("usage");
        assert_eq!(usage.used, 1_500);
        assert_eq!(usage.window, Some(50_000));
        assert!(!usage.estimated);
        assert!(sink.events().contains(&LiveEvent::Usage {
            context_tokens: 1_500,
            context_window: Some(50_000),
        }));
        let reread = service.thread(&response.thread.id).await.unwrap().thread;
        assert_eq!(reread.usage.unwrap().used, 1_500);
    }

    #[tokio::test]
    async fn an_unknown_window_is_reported_as_unknown_not_guessed() {
        let sink = Arc::new(Recorder(Mutex::new(Vec::new())));
        let (model, tx) = gated(0);
        let service = streaming_service(model, sink);
        tx.send(ModelEvent::Done {
            finish: FinishReason::Stop,
        })
        .unwrap();
        let response = service
            .send(AgentSendRequest {
                thread_id: None,
                text: "Hi".to_owned(),
                context: None,
            })
            .await
            .unwrap();
        assert_eq!(response.thread.usage.unwrap().window, None);
    }

    #[tokio::test]
    async fn a_chat_reopened_without_provider_counts_is_marked_as_an_estimate() {
        let service = fixture_service();
        let (conversation, _) = sample_conversation();
        let usage = service
            .usage_for(&ThreadId::parse("t1"), &conversation)
            .unwrap();
        assert!(usage.estimated);
        assert!(usage.used > 0);
        let empty = service
            .usage_for(
                &ThreadId::parse("t2"),
                &Conversation::new(ThreadId::parse("t2")),
            )
            .unwrap();
        assert_eq!((empty.used, empty.estimated), (0, false));
    }

    #[test]
    fn a_tool_row_runs_then_gains_its_input_then_its_result() {
        let message = agent_api::MessageId::new();
        let id = ToolCallId::new();
        let mut state = LiveState::default();
        let started = live_events(
            &AgentEventKind::ToolCallStarted {
                message_id: message.clone(),
                call_id: id.clone(),
                name: "search_mail".into(),
            },
            &mut state,
            None,
        );
        let LiveEvent::Tool { tool, message_id } = &started[0] else {
            panic!()
        };
        assert_eq!(message_id, &message.to_string());
        assert_eq!(tool.status, ToolLineStatus::Running);
        assert!(tool.input.is_empty());

        // Half a JSON object is not shown.
        let partial = live_events(
            &AgentEventKind::ToolCallArgs {
                call_id: id.clone(),
                delta: "{\"query\":\"inv".into(),
            },
            &mut state,
            None,
        );
        assert!(partial.is_empty());
        let complete = live_events(
            &AgentEventKind::ToolCallArgs {
                call_id: id.clone(),
                delta: "oice\"}".into(),
            },
            &mut state,
            None,
        );
        let LiveEvent::Tool { tool, .. } = &complete[0] else {
            panic!()
        };
        assert_eq!(tool.input[0].label, "query");
        assert_eq!(tool.input[0].value, "invoice");

        let call = ToolCall::new(id.clone(), "search_mail", json!({"query": "invoice"}));
        let outcome = ToolOutcome::ok(
            &call,
            AccountId::parse("acct-a").unwrap(),
            "{}",
            None,
            false,
        );
        live_events(
            &AgentEventKind::ToolCall { call: call.clone() },
            &mut state,
            None,
        );
        let done = live_events(&AgentEventKind::ToolResult { outcome }, &mut state, None);
        let LiveEvent::Tool { tool, message_id } = &done[0] else {
            panic!()
        };
        assert_eq!(tool.status, ToolLineStatus::Completed);
        assert_eq!(tool.input[0].value, "invoice");
        assert_eq!(
            message_id,
            &message.to_string(),
            "the result stays on its message"
        );
    }

    #[test]
    fn live_tool_input_hides_the_same_private_fields_as_a_saved_chat() {
        let id = ToolCallId::new();
        let mut state = LiveState::default();
        live_events(
            &AgentEventKind::ToolCallStarted {
                message_id: agent_api::MessageId::new(),
                call_id: id.clone(),
                name: DRAFT_TOOL.into(),
            },
            &mut state,
            None,
        );
        let shown = live_events(
            &AgentEventKind::ToolCallArgs {
                call_id: id,
                delta: json!({"subject": "Hi", "body": "private words", "token": "t"}).to_string(),
            },
            &mut state,
            None,
        );
        let LiveEvent::Tool { tool, .. } = &shown[0] else {
            panic!()
        };
        let labels: Vec<&str> = tool.input.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["subject"]);
        assert!(!format!("{shown:?}").contains("private words"));
    }

    #[tokio::test]
    async fn safe_fixture_model_replies_without_tools() {
        let model = FixtureModel::safe();
        let mut stream = model
            .stream(ChatRequest::new(Vec::new()), CancellationToken::new())
            .await
            .expect("fixture stream");
        let mut text = String::new();
        while let Some(event) = stream.next().await {
            match event.expect("fixture event") {
                ModelEvent::TextDelta { text: delta } => text.push_str(&delta),
                ModelEvent::Done { .. } => {}
                other => panic!("fixture should not emit {other:?}"),
            }
        }
        assert!(text.contains("fixture"));
        assert!(!text.contains("Draft"));
    }

    #[tokio::test]
    async fn memory_thread_directory_round_trips() {
        let directory = MemoryThreadDirectory::new();
        let thread = ThreadId::parse("t1");
        assert!(directory.get(&thread).await.unwrap().is_none());
        directory
            .register(ThreadRecord {
                id: thread.clone(),
                created_at_ms: 42,
            })
            .await
            .unwrap();
        assert_eq!(directory.list().await.unwrap().len(), 1);
        assert_eq!(
            directory.get(&thread).await.unwrap().unwrap().created_at_ms,
            42
        );
    }

    #[tokio::test]
    async fn service_lists_a_new_thread_and_has_no_pending_work() {
        let service = fixture_service();
        let created = service.new_thread().await.unwrap().thread;
        assert_eq!(created.title, "New chat");
        assert!(created.messages.is_empty());

        let listed = service.threads().await.unwrap().threads;
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, created.id);

        let loaded = service.thread(&created.id).await.unwrap().thread;
        assert_eq!(loaded.id, created.id);

        assert_eq!(service.approval_list().await.unwrap().pending_count, 0);
        assert!(
            service
                .activity(ActivityQuery::default())
                .await
                .unwrap()
                .entries
                .is_empty()
        );
        assert!(!service.stop(&created.id).await.unwrap().stopped);
    }

    #[tokio::test]
    async fn empty_turn_is_rejected_before_starting_a_run() {
        let service = fixture_service();
        let error = service
            .send(AgentSendRequest {
                thread_id: None,
                text: "   ".to_owned(),
                context: None,
            })
            .await
            .unwrap_err();
        assert_eq!(
            error,
            AgentServiceError::InvalidRequest("Write a message first.".to_owned())
        );
    }

    #[tokio::test]
    async fn missing_approval_is_reported_as_stale() {
        let service = fixture_service();
        let result = service
            .approval_decide(ApprovalDecisionRequest {
                approval_id: "missing".to_owned(),
                decision: UiDecision::Approve,
            })
            .await
            .unwrap();
        assert_eq!(result.status, UiDecisionStatus::Stale);
        assert_eq!(result.next.pending_count, 0);
    }

    #[tokio::test]
    async fn thread_view_keeps_text_and_tool_results() {
        let (conversation, _) = sample_conversation();
        let thread = ThreadId::parse("t1");
        let view = thread_view(&thread, &conversation, 0, &[]);
        assert_eq!(view.title, "Draft a reply");
        assert_eq!(view.messages.len(), 2);
        let assistant = &view.messages[1];
        assert_eq!(assistant.role, AgentRole::Assistant);
        assert!(assistant.parts.iter().any(|part| matches!(
            part,
            AgentPart::Tool { tool }
                if tool.name == DRAFT_TOOL
                    && tool.status == ToolLineStatus::Completed
                    && tool.summary == "Saved a draft (not sent)"
        )));
    }

    #[tokio::test]
    async fn activity_uses_saved_tool_results() {
        let (conversation, _) = sample_conversation();
        let entries = activity_entries(&ThreadId::parse("t1"), "Draft a reply", &conversation);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].action, "Save draft");
        assert_eq!(entries[0].decision, ActivityDecision::Approved);
        assert_eq!(entries[0].target, "Hello");
        assert_eq!(entries[0].result, "Saved a draft (not sent)");
        assert_eq!(
            entries[0].input.as_deref(),
            Some("Recipients: 1; Subject: Hello")
        );
    }

    #[test]
    fn model_info_is_marked_as_a_fixture() {
        let info: ModelInfo = FixtureModel::safe().info().clone();
        assert_eq!(info.provider, "fixture");
        assert_eq!(info.id, "fixture-safe");
        assert!(!info.supports_tools);
    }
}
