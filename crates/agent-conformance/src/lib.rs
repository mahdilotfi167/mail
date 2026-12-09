//! Engine-independent conformance harness.
//!
//! It wires the real services (`mail-agent`) and a scripted model, then gives
//! tests a scoped runtime and a durable in-memory store. The same scenarios
//! run against any [`AgentEngine`], including a future third-party adapter.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use agent_api::{
    AgentEngine, AgentEvent, AgentEventKind, ApprovalDecision, ApprovalStore, AuditSink, ChatModel,
    ChatRequest, ConversationStore, FinishReason, LlmError, ManualClock, ModelEvent, ModelInfo,
    ReviewDraft, ReviewError, ReviewSource, RunContext, RunId, RunLimits, RunStatus, ToolCall,
    ToolCallId, ToolClass, ToolOutcome, ToolScope, ToolSpec, TurnInput,
};
use async_trait::async_trait;
use futures::{StreamExt, stream::BoxStream};
use mail_agent::authorization::StaticClassifier;
use mail_agent::{
    AuthorizationService, DefaultPolicy, MemoryAudit, MemoryStore, ScopedContextPolicy,
    ToolRegistry, WriteExecutor, read_tool_specs, testing::FixtureMail,
};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

/// A model whose turns are a fixed script.
pub struct ScriptedModel {
    info: ModelInfo,
    turns: Mutex<VecDeque<Vec<ModelEvent>>>,
    requests: Mutex<Vec<ChatRequest>>,
}

impl ScriptedModel {
    pub fn new(turns: Vec<Vec<ModelEvent>>) -> Self {
        Self {
            info: ModelInfo {
                id: "scripted".into(),
                provider: "conformance".into(),
                context_window: 128_000,
                max_output_tokens: 4_096,
                supports_tools: true,
                supports_reasoning: true,
                supports_vision: false,
                input_cost_per_million_micros: None,
                output_cost_per_million_micros: None,
            },
            turns: Mutex::new(turns.into()),
            requests: Mutex::new(Vec::new()),
        }
    }

    pub fn text(text: &str) -> Vec<ModelEvent> {
        vec![
            ModelEvent::TextDelta { text: text.into() },
            ModelEvent::Done {
                finish: FinishReason::Stop,
            },
        ]
    }

    pub fn tool_turn(calls: Vec<(&str, Value)>) -> Vec<ModelEvent> {
        let mut events = Vec::new();
        for (index, (name, arguments)) in calls.into_iter().enumerate() {
            let call = ToolCall::new(ToolCallId::new(), name, arguments);
            events.push(ModelEvent::ToolCallStart {
                index: index as u32,
                id: call.id.clone(),
                name: call.name.clone(),
            });
            events.push(ModelEvent::ToolCallArgs {
                index: index as u32,
                delta: call.arguments.to_string(),
            });
            events.push(ModelEvent::ToolCallEnd {
                index: index as u32,
                call,
            });
        }
        events.push(ModelEvent::Done {
            finish: FinishReason::ToolCalls,
        });
        events
    }

    pub fn requests(&self) -> Vec<ChatRequest> {
        self.requests.lock().expect("model lock").clone()
    }
}

#[async_trait]
impl ChatModel for ScriptedModel {
    fn info(&self) -> &ModelInfo {
        &self.info
    }

    async fn stream(
        &self,
        request: ChatRequest,
        _cancel: CancellationToken,
    ) -> Result<BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError> {
        self.requests.lock().expect("model lock").push(request);
        let turn = self
            .turns
            .lock()
            .expect("model lock")
            .pop_front()
            .unwrap_or_else(|| {
                vec![ModelEvent::Done {
                    finish: FinishReason::Stop,
                }]
            });
        Ok(Box::pin(futures::stream::iter(turn.into_iter().map(Ok))))
    }
}

/// A scripted model that yields one delta and then waits until cancelled.
pub struct BlockingModel {
    info: ModelInfo,
}

impl BlockingModel {
    pub fn new() -> Self {
        Self {
            info: ModelInfo::default(),
        }
    }
}

impl Default for BlockingModel {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ChatModel for BlockingModel {
    fn info(&self) -> &ModelInfo {
        &self.info
    }

    async fn stream(
        &self,
        _request: ChatRequest,
        _cancel: CancellationToken,
    ) -> Result<BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError> {
        let first = futures::stream::once(async {
            Ok(ModelEvent::TextDelta {
                text: "working".into(),
            })
        });
        Ok(Box::pin(first.chain(futures::stream::pending())))
    }
}

/// A fake write backend: it records the calls it receives.
pub struct FakeWrite {
    spec: ToolSpec,
    calls: Mutex<Vec<ToolCall>>,
}

impl FakeWrite {
    pub fn new() -> Self {
        Self {
            spec: ToolSpec {
                name: "send_message".into(),
                description: "Send a message after approval.".into(),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "to": { "type": "string" },
                        "subject": { "type": "string" },
                        "body": { "type": "string" }
                    },
                    "required": ["to", "subject", "body"],
                    "additionalProperties": false
                }),
                class: ToolClass::Write,
                egress: agent_api::Egress::None,
                untrusted_output: false,
            },
            calls: Mutex::new(Vec::new()),
        }
    }

    pub fn calls(&self) -> Vec<ToolCall> {
        self.calls.lock().expect("write lock").clone()
    }
}

impl Default for FakeWrite {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl WriteExecutor for FakeWrite {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![self.spec.clone()]
    }

    async fn execute(
        &self,
        call: &ToolCall,
        permit: &agent_api::ConsumedPermit,
        _cancel: CancellationToken,
    ) -> ToolOutcome {
        self.calls.lock().expect("write lock").push(call.clone());
        let mut outcome = ToolOutcome::ok(
            call,
            permit.claims().account.clone(),
            "{\"ok\":true}",
            Some(serde_json::json!({"ok": true})),
            false,
        );
        outcome.display = Some("Sent the message".into());
        outcome
    }
}

/// A review source that uses a fixed change-key set.
pub struct FixtureReviewSource {
    change_keys: Mutex<Vec<agent_api::ResourceVersion>>,
    stale: AtomicBool,
}

impl FixtureReviewSource {
    pub fn new() -> Self {
        Self {
            change_keys: Mutex::new(vec![agent_api::ResourceVersion::new("item-1", "ck-1")]),
            stale: AtomicBool::new(false),
        }
    }

    pub fn set_change_keys(&self, keys: Vec<agent_api::ResourceVersion>) {
        *self.change_keys.lock().expect("review lock") = keys;
    }

    pub fn set_stale(&self, stale: bool) {
        self.stale.store(stale, Ordering::SeqCst);
    }
}

impl Default for FixtureReviewSource {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ReviewSource for FixtureReviewSource {
    async fn prepare(
        &self,
        call: &ToolCall,
        _scope: &ToolScope,
    ) -> Result<ReviewDraft, ReviewError> {
        Ok(ReviewDraft {
            operation: call.name.clone(),
            title: format!("Approve {}", call.name),
            summary: "Review the exact recipients and body before sending.".into(),
            change_keys: self.change_keys.lock().expect("review lock").clone(),
            recipients: vec![agent_api::Recipient {
                address: call
                    .arguments
                    .get("to")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .into(),
                display_name: None,
                external: true,
            }],
            external_recipients: vec!["external recipient".into()],
            item_count: 1,
            diff: Some(agent_api::ReviewDiff {
                fields: vec!["body".into()],
                before: String::new(),
                after: call
                    .arguments
                    .get("body")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
            }),
            warnings: vec!["one recipient is outside the organisation".into()],
            risk: agent_api::RiskLevel::Medium,
            metadata: Default::default(),
        })
    }

    async fn revalidate(&self, _review: &agent_api::Review) -> Result<(), ReviewError> {
        if self.stale.load(Ordering::SeqCst) {
            Err(ReviewError::StaleChangeKey)
        } else {
            Ok(())
        }
    }
}

/// A reader wrapper that records maximum concurrency.
pub struct CountingReader {
    inner: FixtureMail,
    active: AtomicUsize,
    max_active: AtomicUsize,
    delay_ms: u64,
}

impl CountingReader {
    pub fn new(delay_ms: u64) -> Self {
        Self {
            inner: FixtureMail::sample(),
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
            delay_ms,
        }
    }

    pub fn max_active(&self) -> usize {
        self.max_active.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl mail_agent::MailReadProvider for CountingReader {
    async fn list_folders(
        &self,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<mail_agent::FolderSummary>, mail_agent::ReadError> {
        self.inner.list_folders(offset, limit).await
    }

    async fn list_messages(
        &self,
        folder: Option<&str>,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<mail_agent::MailSummary>, mail_agent::ReadError> {
        self.inner.list_messages(folder, offset, limit).await
    }

    async fn search_mail(
        &self,
        query: &str,
        limit: u32,
    ) -> Result<mail_agent::SearchResult, mail_agent::ReadError> {
        self.inner.search_mail(query, limit).await
    }

    async fn read_message(
        &self,
        id: &str,
    ) -> Result<Option<mail_agent::MailBody>, mail_agent::ReadError> {
        let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_active.fetch_max(active, Ordering::SeqCst);
        if self.delay_ms > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(self.delay_ms)).await;
        }
        let result = self.inner.read_message(id).await;
        self.active.fetch_sub(1, Ordering::SeqCst);
        result
    }

    async fn read_conversation(
        &self,
        id: &str,
    ) -> Result<Vec<mail_agent::MailBody>, mail_agent::ReadError> {
        self.inner.read_conversation(id).await
    }
}

/// The wired services for one scenario.
pub struct Harness {
    pub engine: Arc<dyn AgentEngine>,
    pub account: agent_api::AccountId,
    pub thread: agent_api::ThreadId,
    pub scope: ToolScope,
    pub store: Arc<MemoryStore>,
    pub audit: Arc<MemoryAudit>,
    pub clock: Arc<ManualClock>,
    pub reader: Arc<dyn mail_agent::MailReadProvider>,
    pub writer: Arc<FakeWrite>,
    pub reviews: Arc<FixtureReviewSource>,
    pub service: Arc<AuthorizationService>,
    pub tools: Arc<ToolRegistry>,
    pub model: Arc<dyn ChatModel>,
    pub limits: RunLimits,
}

impl Harness {
    pub fn new(engine: Arc<dyn AgentEngine>, turns: Vec<Vec<ModelEvent>>) -> Self {
        let account = agent_api::AccountId::parse("acct-a").expect("account");
        let thread = agent_api::ThreadId::new();
        let store = Arc::new(MemoryStore::new());
        let clock = Arc::new(ManualClock::new(1_700_000_000_000));
        let audit = Arc::new(MemoryAudit::new(clock.clone()));
        let reader: Arc<dyn mail_agent::MailReadProvider> = Arc::new(FixtureMail::sample());
        let writer = Arc::new(FakeWrite::new());
        let reviews = Arc::new(FixtureReviewSource::new());
        let model: Arc<dyn ChatModel> = Arc::new(ScriptedModel::new(turns));
        let scope = ToolScope::new(account.clone(), thread.clone());
        let service = build_service(
            store.clone(),
            reviews.clone(),
            writer.clone(),
            audit.clone(),
            clock.clone(),
        );
        let tools = Arc::new(
            ToolRegistry::new(
                scope.clone(),
                reader.clone(),
                service.clone(),
                audit.clone(),
            )
            .with_writer(writer.clone()),
        );
        Self {
            engine,
            account,
            thread,
            scope,
            store,
            audit,
            clock,
            reader,
            writer,
            reviews,
            service,
            tools,
            model,
            limits: RunLimits::default(),
        }
    }

    pub fn with_reader(mut self, reader: Arc<dyn mail_agent::MailReadProvider>) -> Self {
        self.reader = reader.clone();
        self.tools = Arc::new(
            ToolRegistry::new(
                self.scope.clone(),
                reader,
                self.service.clone(),
                self.audit.clone(),
            )
            .with_writer(self.writer.clone()),
        );
        self
    }

    pub fn with_model(mut self, model: Arc<dyn ChatModel>) -> Self {
        self.model = model;
        self
    }

    /// Rebuild the services over a restored store, keeping the model, mail
    /// data and clock. This simulates a process restart.
    pub fn restore(&self, snapshot: mail_agent::StoreSnapshot) -> Self {
        let store = Arc::new(MemoryStore::from_snapshot(snapshot));
        let audit = Arc::new(MemoryAudit::new(self.clock.clone()));
        let service = build_service(
            store.clone(),
            self.reviews.clone(),
            self.writer.clone(),
            audit.clone(),
            self.clock.clone(),
        );
        let tools = Arc::new(
            ToolRegistry::new(
                self.scope.clone(),
                self.reader.clone(),
                service.clone(),
                audit.clone(),
            )
            .with_writer(self.writer.clone()),
        );
        Self {
            engine: self.engine.clone(),
            account: self.account.clone(),
            thread: self.thread.clone(),
            scope: self.scope.clone(),
            store,
            audit,
            clock: self.clock.clone(),
            reader: self.reader.clone(),
            writer: self.writer.clone(),
            reviews: self.reviews.clone(),
            service,
            tools,
            model: self.model.clone(),
            limits: self.limits.clone(),
        }
    }

    pub fn context(&self, cancel: CancellationToken) -> RunContext {
        RunContext {
            thread: self.thread.clone(),
            scope: self.scope.clone(),
            store: self.store.clone(),
            tools: self.tools.clone(),
            gate: self.service.clone(),
            context: Arc::new(ScopedContextPolicy::new()),
            model: self.model.clone(),
            audit: self.audit.clone(),
            clock: self.clock.clone(),
            limits: self.limits.clone(),
            cancel,
        }
    }

    pub fn run(&self, input: TurnInput) -> (BoxStream<'static, AgentEvent>, CancellationToken) {
        let cancel = CancellationToken::new();
        let stream = self.engine.run(self.context(cancel.clone()), input);
        (stream, cancel)
    }

    pub fn resume(
        &self,
        run: RunId,
        decisions: Vec<ApprovalDecision>,
    ) -> (BoxStream<'static, AgentEvent>, CancellationToken) {
        let cancel = CancellationToken::new();
        let stream = self
            .engine
            .resume(self.context(cancel.clone()), run, decisions);
        (stream, cancel)
    }

    pub async fn pending(&self) -> Vec<agent_api::PendingApproval> {
        self.store
            .pending_approvals(&self.thread)
            .await
            .unwrap_or_default()
    }

    pub fn write_call() -> ToolCall {
        ToolCall::new(
            ToolCallId::new(),
            "send_message",
            serde_json::json!({
                "to": "sara@example.test",
                "subject": "Quarterly plan",
                "body": "Looks good to me."
            }),
        )
    }
}

pub fn build_service(
    store: Arc<dyn ApprovalStore>,
    reviews: Arc<FixtureReviewSource>,
    writer: Arc<FakeWrite>,
    audit: Arc<MemoryAudit>,
    clock: Arc<ManualClock>,
) -> Arc<AuthorizationService> {
    let mut specs = read_tool_specs();
    specs.extend(writer.specs());
    Arc::new(AuthorizationService::new(
        store,
        reviews,
        Arc::new(DefaultPolicy::default()),
        Arc::new(StaticClassifier::new(specs)),
        audit,
        clock,
    ))
}

/// Drain a stream of events.
pub async fn collect(mut stream: BoxStream<'static, AgentEvent>) -> Vec<AgentEvent> {
    let mut events = Vec::new();
    while let Some(event) = stream.next().await {
        events.push(event);
    }
    events
}

/// The final status from a drained run.
pub fn final_status(events: &[AgentEvent]) -> Option<RunStatus> {
    events.iter().rev().find_map(|event| match &event.kind {
        AgentEventKind::Finish { status } => Some(*status),
        _ => None,
    })
}

/// The run id from any event.
pub fn run_id(events: &[AgentEvent]) -> Option<RunId> {
    events.first().map(|event| event.run.clone())
}

/// The first pending review emitted by a run.
pub fn first_review(events: &[AgentEvent]) -> Option<&agent_api::Review> {
    events.iter().find_map(|event| match &event.kind {
        AgentEventKind::ApprovalRequired { review, .. } => Some(review.as_ref()),
        _ => None,
    })
}

/// Count tool outcomes by status.
pub fn outcomes(events: &[AgentEvent]) -> Vec<&ToolOutcome> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            AgentEventKind::ToolResult { outcome } => Some(outcome),
            _ => None,
        })
        .collect()
}

/// Assert an audit kind is present, with a helpful message.
pub fn has_audit(audit: &Arc<MemoryAudit>, kind: agent_api::AuditKind) -> bool {
    audit.kinds().contains(&kind)
}

/// A record helper used by tests.
pub fn audit_entries(audit: &Arc<MemoryAudit>) -> Vec<agent_api::AuditEntry> {
    audit.entries()
}

/// Apply an audit sink call from a test.
pub fn record_audit(sink: &dyn AuditSink, record: agent_api::AuditRecord) {
    sink.record(record).expect("audit");
}
