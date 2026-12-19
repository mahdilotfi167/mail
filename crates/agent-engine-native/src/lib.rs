//! The native agent loop.
//!
//! It is an ordered pipeline whose only durable state is the conversation
//! store. Each pass reloads the conversation, writes effects, and yields when
//! a write is waiting for approval. A new process can resume the same run.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
};

use agent_api::{
    AgentEngine, AgentEvent, AgentEventKind, ApprovalDecision, ApprovalState, AuditKind,
    AuditRecord, ChatRequest, Effect, GateDecision, GateError, Message, MessageId, ModelEvent,
    PendingApproval, Permit, RunContext, RunId, RunState, RunStatus, ToolCall, ToolCallId,
    ToolClass, ToolOutcome, ToolScope, ToolStatus, TurnInput, Usage, validate_arguments,
};
use futures::{StreamExt, stream::BoxStream, stream::FuturesUnordered};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Our loop. It holds no conversation state between runs.
#[derive(Clone, Default)]
pub struct NativeEngine {
    active: Arc<Mutex<HashMap<RunId, CancellationToken>>>,
}

impl NativeEngine {
    pub fn new() -> Self {
        Self::default()
    }

    fn start(
        &self,
        ctx: RunContext,
        run_id: RunId,
        start: Start,
    ) -> BoxStream<'static, AgentEvent> {
        let (tx, rx) = mpsc::channel(96);
        let Some(handle) = tokio::runtime::Handle::try_current().ok() else {
            let event = AgentEvent::new(
                run_id,
                1,
                AgentEventKind::Error {
                    code: "runtime".into(),
                    message: "the agent loop needs a Tokio runtime".into(),
                    retryable: false,
                },
            );
            return Box::pin(futures::stream::once(async move { event }));
        };
        self.active
            .lock()
            .expect("active run lock")
            .insert(run_id.clone(), ctx.cancel.clone());
        let guard = ActiveGuard::new(self.active.clone(), run_id.clone());
        handle.spawn(async move {
            drive(ctx, run_id, start, tx, guard).await;
        });
        let mut rx = rx;
        Box::pin(futures::stream::poll_fn(move |cx| rx.poll_recv(cx)))
    }
}

impl AgentEngine for NativeEngine {
    fn id(&self) -> &'static str {
        "native"
    }

    fn run(&self, ctx: RunContext, input: TurnInput) -> BoxStream<'static, AgentEvent> {
        let run_id = RunId::new();
        self.start(ctx, run_id, Start::Fresh(input))
    }

    fn resume(
        &self,
        ctx: RunContext,
        run: RunId,
        decisions: Vec<ApprovalDecision>,
    ) -> BoxStream<'static, AgentEvent> {
        self.start(ctx, run.clone(), Start::Resume { run, decisions })
    }

    fn cancel(&self, run: &RunId) {
        if let Some(token) = self.active.lock().expect("active run lock").get(run) {
            token.cancel();
        }
    }
}

enum Start {
    Fresh(TurnInput),
    Resume {
        run: RunId,
        decisions: Vec<ApprovalDecision>,
    },
}

async fn drive(
    ctx: RunContext,
    run_id: RunId,
    start: Start,
    tx: mpsc::Sender<AgentEvent>,
    _guard: ActiveGuard,
) {
    if ctx.scope.thread != ctx.thread {
        let _ = tx
            .send(AgentEvent::new(
                run_id,
                1,
                AgentEventKind::Error {
                    code: "scope".into(),
                    message: "the run scope does not match the thread".into(),
                    retryable: false,
                },
            ))
            .await;
        return;
    }
    let token = ctx.cancel.clone();
    let mut seq = 0u64;
    let mut scope = ctx.scope.clone();
    scope.run = Some(run_id.clone());

    macro_rules! send {
        ($kind:expr) => {{
            seq += 1;
            if tx
                .send(AgentEvent::new(run_id.clone(), seq, $kind))
                .await
                .is_err()
            {
                return;
            }
        }};
    }
    macro_rules! stop {
        ($status:expr, $error:expr) => {{
            let status: RunStatus = $status;
            let error: Option<String> = $error;
            let _ = ctx
                .store
                .apply(
                    &ctx.thread,
                    vec![Effect::SetRunStatus {
                        run: run_id.clone(),
                        status,
                        error: error.clone(),
                    }],
                )
                .await;
            if !status.is_waiting() {
                let kind = match status {
                    RunStatus::Cancelled => AuditKind::RunCancelled,
                    RunStatus::BudgetExceeded => AuditKind::BudgetExceeded,
                    _ => AuditKind::RunFinished,
                };
                let mut record = AuditRecord::new(kind)
                    .account(ctx.scope.account.clone())
                    .thread(ctx.thread.clone())
                    .run(run_id.clone())
                    .detail("status", format!("{status:?}"));
                if let Some(error) = &error {
                    record = record.detail("error", error.clone());
                }
                let _ = ctx.audit.record(record);
            }
            send!(AgentEventKind::RunStatus { status, error });
            send!(AgentEventKind::Finish { status });
            return;
        }};
    }
    macro_rules! fail {
        ($message:expr) => {{
            let message: String = $message.into();
            send!(AgentEventKind::Error {
                code: "engine".into(),
                message: message.clone(),
                retryable: false,
            });
            stop!(RunStatus::Failed, Some(message));
        }};
    }
    macro_rules! save_denial_or_fail {
        ($pending:expr, $outcome:expr, $state:expr) => {{
            if let Err(error) = save_denial(&ctx, $pending, $outcome, $state).await {
                fail!(error);
            }
        }};
    }

    let mut resumed = false;
    let mut run_state = match start {
        Start::Fresh(input) => {
            let now = ctx.clock.now_ms();
            let state = RunState::new(run_id.clone(), ctx.thread.clone(), now);
            let mut parts = vec![agent_api::Part::text(input.text)];
            if let Some(context) = input.context {
                parts.push(agent_api::Part::Context(context));
            }
            let message = Message::new(agent_api::Role::User, parts, now);
            if let Err(error) = ctx
                .store
                .apply(
                    &ctx.thread,
                    vec![
                        Effect::StartRun {
                            state: Box::new(state.clone()),
                        },
                        Effect::AppendMessage {
                            message: Box::new(message),
                        },
                    ],
                )
                .await
            {
                fail!(format!("the run could not be saved: {error}"));
            }
            let _ = ctx.audit.record(
                AuditRecord::new(AuditKind::RunStarted)
                    .account(ctx.scope.account.clone())
                    .thread(ctx.thread.clone())
                    .run(run_id.clone())
                    .detail("mode", "fresh"),
            );
            state
        }
        Start::Resume { run, decisions } => {
            resumed = true;
            let loaded = match ctx.store.run(&run).await {
                Ok(Some(state)) => state,
                Ok(None) => fail!("the run is not known"),
                Err(error) => fail!(format!("the run could not be loaded: {error}")),
            };
            if loaded.status != RunStatus::WaitingApproval {
                fail!("this run is not waiting for approval");
            }
            if let Err(error) = ctx
                .store
                .apply(
                    &ctx.thread,
                    vec![Effect::SetRunStatus {
                        run: run.clone(),
                        status: RunStatus::Running,
                        error: None,
                    }],
                )
                .await
            {
                fail!(format!("the run could not be resumed: {error}"));
            }
            let mut state = loaded;
            state.status = RunStatus::Running;
            let _ = ctx.audit.record(
                AuditRecord::new(AuditKind::RunStarted)
                    .account(ctx.scope.account.clone())
                    .thread(ctx.thread.clone())
                    .run(run_id.clone())
                    .detail("mode", "resume"),
            );

            let conversation = match ctx.store.load(&ctx.thread).await {
                Ok(conversation) => conversation,
                Err(error) => fail!(format!("the conversation could not be loaded: {error}")),
            };
            // The gate is the only issuer of permits; make it aware of
            // approvals saved by an earlier process.
            for pending in conversation.pending_for_run(&run_id).into_iter() {
                if let Err(error) = ctx.gate.register_pending(pending).await {
                    fail!(format!("the approval could not be restored: {error}"));
                }
            }

            let pending = conversation
                .pending_for_run(&run_id)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>();
            if pending.is_empty() {
                fail!("there is no approval to resume");
            }
            let mut decided = 0usize;
            for pending_approval in &pending {
                let Some(decision) = decisions
                    .iter()
                    .find(|decision| decision.approval_id == pending_approval.id)
                else {
                    continue;
                };
                decided += 1;
                match ctx.gate.redeem(&pending_approval.call, decision).await {
                    Ok(permit) => {
                        let permit_id = permit.id().clone();
                        let outcome = ctx
                            .tools
                            .execute(&pending_approval.call, Some(permit), token.clone())
                            .await;
                        let at = ctx.clock.now_ms();
                        let result = Message::tool_result(
                            pending_approval.call.id.clone(),
                            pending_approval.call.name.clone(),
                            outcome.clone(),
                            at,
                        );
                        if let Err(error) = ctx
                            .store
                            .apply(
                                &ctx.thread,
                                vec![
                                    Effect::AppendMessage {
                                        message: Box::new(result),
                                    },
                                    Effect::ResolveApproval {
                                        approval: pending_approval.id.clone(),
                                        state: ApprovalState::Approved { permit: permit_id },
                                        at_ms: at,
                                    },
                                ],
                            )
                            .await
                        {
                            fail!(format!("the approved call could not be saved: {error}"));
                        }
                        send!(AgentEventKind::ToolResult { outcome });
                    }
                    Err(GateError::Denied(reason)) => {
                        let outcome = ToolOutcome::denied(
                            &pending_approval.call,
                            ctx.scope.account.clone(),
                            reason.clone(),
                        );
                        save_denial_or_fail!(
                            pending_approval,
                            outcome.clone(),
                            ApprovalState::Denied { reason }
                        );
                        send!(AgentEventKind::ToolResult { outcome });
                    }
                    Err(GateError::Expired) => {
                        let outcome = ToolOutcome::denied(
                            &pending_approval.call,
                            ctx.scope.account.clone(),
                            "the approval expired before it was used",
                        );
                        save_denial_or_fail!(
                            pending_approval,
                            outcome.clone(),
                            ApprovalState::Expired
                        );
                        send!(AgentEventKind::ToolResult { outcome });
                    }
                    Err(GateError::StaleChangeKey) | Err(GateError::InputMismatch) => {
                        let reason = "the reviewed data changed; ask for a fresh review".to_owned();
                        let outcome = ToolOutcome::denied(
                            &pending_approval.call,
                            ctx.scope.account.clone(),
                            reason.clone(),
                        );
                        save_denial_or_fail!(
                            pending_approval,
                            outcome.clone(),
                            ApprovalState::Denied { reason }
                        );
                        send!(AgentEventKind::ToolResult { outcome });
                    }
                    Err(GateError::UntrustedActor) => {
                        // Leave the approval pending: a trusted window may
                        // still decide it.
                        let outcome = ToolOutcome::denied(
                            &pending_approval.call,
                            ctx.scope.account.clone(),
                            "only the trusted approval window may approve this call",
                        );
                        send!(AgentEventKind::ToolResult { outcome });
                    }
                    Err(GateError::AlreadyResolved) => {}
                    Err(error) => fail!(format!("the approval could not be redeemed: {error}")),
                }
            }
            if decided == 0 {
                fail!("no decision matches a pending approval");
            }

            let remaining = match ctx.store.pending_approvals(&ctx.thread).await {
                Ok(pending) => pending
                    .into_iter()
                    .filter(|pending| pending.run == run_id)
                    .collect::<Vec<_>>(),
                Err(error) => fail!(format!("pending approvals could not be loaded: {error}")),
            };
            if !remaining.is_empty() {
                for pending in &remaining {
                    send!(AgentEventKind::ApprovalRequired {
                        approval: Box::new(pending.clone()),
                        review: Box::new(pending.review.clone()),
                    });
                }
                stop!(RunStatus::WaitingApproval, None);
            }
            state
        }
    };

    let specs = ctx.tools.specs(&scope);
    // Waiting for a human is not thinking time. A resumed run gets a fresh
    // wall-clock window from the moment the decision arrives.
    let wall_clock_anchor = if resumed {
        ctx.clock.now_ms()
    } else {
        run_state.started_at_ms
    };
    loop {
        if token.is_cancelled() {
            stop!(RunStatus::Cancelled, None);
        }
        let now = ctx.clock.now_ms();
        if now.saturating_sub(wall_clock_anchor) as u64 > ctx.limits.wall_clock_ms {
            stop!(
                RunStatus::BudgetExceeded,
                Some("the run exceeded its wall-clock limit".into())
            );
        }
        let conversation = match ctx.store.load(&ctx.thread).await {
            Ok(conversation) => conversation,
            Err(error) => fail!(format!("the conversation could not be loaded: {error}")),
        };
        let plan = match ctx.context.build(&conversation, &scope, &ctx.limits) {
            Ok(plan) => plan,
            Err(error) => fail!(format!("the context could not be built: {error}")),
        };
        let assistant_id = MessageId::new();
        let mut request = ChatRequest::new(plan.messages);
        request.system = Some(plan.system);
        request.tools = specs.clone();
        request.max_tokens = Some(
            ctx.limits
                .max_output_tokens
                .min(ctx.model.info().max_output_tokens as u64)
                .min(u32::MAX as u64) as u32,
        );

        let mut stream = match ctx.model.stream(request, token.clone()).await {
            Ok(stream) => stream,
            Err(error) => {
                fail!(format!("the model call failed: {error}"));
            }
        };

        let mut text = String::new();
        let mut reasoning = String::new();
        let mut calls: BTreeMap<u32, CallAcc> = BTreeMap::new();
        let mut cancelled = false;
        let mut stream_error: Option<String> = None;
        loop {
            tokio::select! {
                _ = token.cancelled() => {
                    cancelled = true;
                    break;
                }
                item = stream.next() => {
                    match item {
                        None => break,
                        Some(Err(error)) => {
                            stream_error = Some(error.to_string());
                            break;
                        }
                        Some(Ok(event)) => match event {
                            ModelEvent::TextDelta { text: delta } => {
                                text.push_str(&delta);
                                send!(AgentEventKind::TextDelta {
                                    message_id: assistant_id.clone(),
                                    delta,
                                });
                            }
                            ModelEvent::ReasoningDelta { text: delta } => {
                                reasoning.push_str(&delta);
                                send!(AgentEventKind::ReasoningDelta {
                                    message_id: assistant_id.clone(),
                                    delta,
                                });
                            }
                            ModelEvent::ToolCallStart { index, id, name } => {
                                let entry = calls.entry(index).or_default();
                                entry.id = Some(id.clone());
                                entry.name = Some(name.clone());
                                send!(AgentEventKind::ToolCallStarted {
                                    message_id: assistant_id.clone(),
                                    call_id: id,
                                    name,
                                });
                            }
                            ModelEvent::ToolCallArgs { index, delta } => {
                                calls.entry(index).or_default().args.push_str(&delta);
                                if let Some(entry) = calls.get(&index)
                                    && let Some(id) = &entry.id
                                {
                                    let id = id.clone();
                                    send!(AgentEventKind::ToolCallArgs { call_id: id, delta });
                                }
                            }
                            ModelEvent::ToolCallEnd { index, call } => {
                                calls.entry(index).or_default().final_call = Some(call.clone());
                                send!(AgentEventKind::ToolCall { call });
                            }
                            ModelEvent::Usage { input_tokens, output_tokens, cost_micros } => {
                                run_state.input_tokens += input_tokens;
                                run_state.output_tokens += output_tokens;
                                run_state.cost_micros += cost_micros;
                                send!(AgentEventKind::Usage {
                                    usage: Usage { input_tokens, output_tokens, cost_micros },
                                });
                            }
                            ModelEvent::Done { .. } => break,
                        }
                    }
                }
            }
        }
        if cancelled {
            stop!(RunStatus::Cancelled, None);
        }
        if let Some(error) = stream_error {
            fail!(format!("the model stream failed: {error}"));
        }

        let mut tool_calls = Vec::new();
        for (index, entry) in calls {
            if let Some(call) = entry.final_call {
                tool_calls.push((index, call));
                continue;
            }
            let arguments = serde_json::from_str(&entry.args)
                .unwrap_or_else(|_| serde_json::Value::String(entry.args.clone()));
            let call = ToolCall::new(
                entry.id.unwrap_or_else(ToolCallId::new),
                entry.name.unwrap_or_default(),
                arguments,
            );
            send!(AgentEventKind::ToolCall { call: call.clone() });
            tool_calls.push((index, call));
        }
        tool_calls.sort_by_key(|(index, _)| *index);
        let tool_calls: Vec<ToolCall> = tool_calls.into_iter().map(|(_, call)| call).collect();

        let mut parts = Vec::new();
        if !reasoning.is_empty() {
            parts.push(agent_api::Part::reasoning(reasoning));
        }
        if !text.is_empty() {
            parts.push(agent_api::Part::text(text));
        }
        for call in &tool_calls {
            parts.push(agent_api::Part::ToolCall(call.clone()));
        }
        if !parts.is_empty() {
            let mut message = Message::assistant(parts, ctx.clock.now_ms());
            message.id = assistant_id;
            if let Err(error) = ctx
                .store
                .apply(
                    &ctx.thread,
                    vec![Effect::AppendMessage {
                        message: Box::new(message),
                    }],
                )
                .await
            {
                fail!(format!("the assistant message could not be saved: {error}"));
            }
        }

        run_state.steps += 1;
        run_state.tool_calls += tool_calls.len() as u32;
        run_state.updated_at_ms = ctx.clock.now_ms();
        if let Err(error) = save_usage(&ctx, &run_state).await {
            fail!(error);
        }
        if run_state.steps > ctx.limits.max_steps {
            stop!(
                RunStatus::BudgetExceeded,
                Some("the run exceeded its step limit".into())
            );
        }
        if run_state.tool_calls > ctx.limits.max_tool_calls {
            stop!(
                RunStatus::BudgetExceeded,
                Some("the run exceeded its tool-call limit".into())
            );
        }
        if run_state.input_tokens > ctx.limits.max_input_tokens
            || run_state.output_tokens > ctx.limits.max_output_tokens
        {
            stop!(
                RunStatus::BudgetExceeded,
                Some("the run exceeded its token budget".into())
            );
        }
        if ctx.limits.max_cost_micros > 0 && run_state.cost_micros > ctx.limits.max_cost_micros {
            stop!(
                RunStatus::BudgetExceeded,
                Some("the run exceeded its cost budget".into())
            );
        }
        if tool_calls.is_empty() {
            stop!(RunStatus::Completed, None);
        }

        let mut immediate_reads = Vec::new();
        let mut outcomes: Vec<ToolOutcome> = Vec::new();
        let mut approvals: Vec<PendingApproval> = Vec::new();
        let mut corrections = 0u32;
        for call in &tool_calls {
            let Some(spec) = specs.iter().find(|spec| spec.name == call.name) else {
                corrections += 1;
                outcomes.push(ToolOutcome::error(
                    call,
                    ctx.scope.account.clone(),
                    ToolStatus::UnknownTool,
                    format!("unknown tool `{}`", call.name),
                    false,
                ));
                continue;
            };
            if let Err(error) = validate_arguments(&spec.input_schema, &call.arguments) {
                corrections += 1;
                outcomes.push(ToolOutcome::error(
                    call,
                    ctx.scope.account.clone(),
                    ToolStatus::InvalidArguments,
                    format!("invalid arguments: {error}"),
                    false,
                ));
                continue;
            }
            if spec.class == ToolClass::Read && spec.egress == agent_api::Egress::None {
                immediate_reads.push(call.clone());
                continue;
            }
            match ctx.gate.check(call, &scope).await {
                GateDecision::Allow => {
                    // A write without a permit still fails in the host; never
                    // synthesize one here.
                    let outcome = ctx.tools.execute(call, None, token.clone()).await;
                    outcomes.push(outcome);
                }
                GateDecision::Deny { reason, .. } => {
                    outcomes.push(ToolOutcome::denied(call, ctx.scope.account.clone(), reason));
                }
                GateDecision::NeedsApproval(review) => {
                    let pending = PendingApproval::from_review(
                        ctx.thread.clone(),
                        run_id.clone(),
                        call.clone(),
                        *review,
                        ctx.clock.now_ms(),
                    );
                    if let Err(error) = ctx.gate.register_pending(&pending).await {
                        fail!(format!("the approval could not be registered: {error}"));
                    }
                    approvals.push(pending);
                }
            }
        }

        let mut read_futures = FuturesUnordered::new();
        for call in immediate_reads {
            let tools = ctx.tools.clone();
            let cancel = token.clone();
            read_futures.push(async move { tools.execute(&call, None, cancel).await });
        }
        while let Some(outcome) = read_futures.next().await {
            outcomes.push(outcome);
        }

        let at = ctx.clock.now_ms();
        let mut effects = Vec::new();
        for outcome in &outcomes {
            effects.push(Effect::AppendMessage {
                message: Box::new(Message::tool_result(
                    outcome.call_id.clone(),
                    outcome.name.clone(),
                    outcome.clone(),
                    at,
                )),
            });
        }
        for pending in &approvals {
            effects.push(Effect::PutApproval {
                approval: Box::new(pending.clone()),
            });
        }
        if let Err(error) = ctx.store.apply(&ctx.thread, effects).await {
            fail!(format!("the tool results could not be saved: {error}"));
        }
        for outcome in outcomes {
            send!(AgentEventKind::ToolResult { outcome });
        }
        if !approvals.is_empty() {
            for pending in &approvals {
                send!(AgentEventKind::ApprovalRequired {
                    approval: Box::new(pending.clone()),
                    review: Box::new(pending.review.clone()),
                });
            }
            stop!(RunStatus::WaitingApproval, None);
        }

        run_state.corrections += corrections;
        if let Err(error) = save_usage(&ctx, &run_state).await {
            fail!(error);
        }
        if run_state.corrections > ctx.limits.max_corrections {
            stop!(
                RunStatus::Failed,
                Some("the model kept calling tools with invalid arguments".into())
            );
        }
    }
}

#[derive(Default)]
struct CallAcc {
    id: Option<ToolCallId>,
    name: Option<String>,
    args: String,
    final_call: Option<ToolCall>,
}

struct ActiveGuard {
    active: Arc<Mutex<HashMap<RunId, CancellationToken>>>,
    run: RunId,
}

impl ActiveGuard {
    fn new(active: Arc<Mutex<HashMap<RunId, CancellationToken>>>, run: RunId) -> Self {
        Self { active, run }
    }
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.active
            .lock()
            .expect("active run lock")
            .remove(&self.run);
    }
}

async fn save_usage(ctx: &RunContext, run: &RunState) -> Result<(), String> {
    ctx.store
        .apply(
            &ctx.thread,
            vec![Effect::SetRunUsage {
                run: run.run.clone(),
                steps: run.steps,
                tool_calls: run.tool_calls,
                input_tokens: run.input_tokens,
                output_tokens: run.output_tokens,
                cost_micros: run.cost_micros,
                corrections: run.corrections,
            }],
        )
        .await
        .map_err(|error| format!("the run counters could not be saved: {error}"))
}

async fn save_denial(
    ctx: &RunContext,
    pending: &PendingApproval,
    outcome: ToolOutcome,
    state: ApprovalState,
) -> Result<(), String> {
    let at = ctx.clock.now_ms();
    let result = Message::tool_result(
        pending.call.id.clone(),
        pending.call.name.clone(),
        outcome,
        at,
    );
    ctx.store
        .apply(
            &ctx.thread,
            vec![
                Effect::AppendMessage {
                    message: Box::new(result),
                },
                Effect::ResolveApproval {
                    approval: pending.id.clone(),
                    state,
                    at_ms: at,
                },
            ],
        )
        .await
        .map_err(|error| format!("the denial could not be saved: {error}"))
}

/// A small helper for adapters that need to know whether a permit is for this
/// scope.
pub fn permit_matches_scope(permit: &Permit, scope: &ToolScope) -> bool {
    permit.claims().account == scope.account
}
