//! The native engine's conformance scenarios.

use std::sync::Arc;

use agent_api::{
    AccountId, ApprovalActor, ApprovalDecision, ApprovalStore, AuditKind, AuditRecord, AuditSink,
    Clock, ContextPolicy, Conversation, Gate, Message, Part, PermitVerifier, ResourceVersion, Role,
    RunStatus, ToolCall, ToolOutcome, ToolScope, TurnInput,
};
use mail_agent::{JsonlAudit, context::ScopedContextPolicy};
use mail_agent_conformance::{
    BlockingModel, CountingReader, Harness, ScriptedModel, collect, final_status, has_audit,
    outcomes, run_id,
};
use mail_agent_engine_native::NativeEngine;
use serde_json::json;

fn harness(turns: Vec<Vec<agent_api::ModelEvent>>) -> Harness {
    Harness::new(Arc::new(NativeEngine::new()), turns)
}

async fn run(h: &Harness, text: &str) -> Vec<agent_api::AgentEvent> {
    let (stream, _cancel) = h.run(TurnInput::text(text));
    collect(stream).await
}

async fn resume(
    h: &Harness,
    run: agent_api::RunId,
    decisions: Vec<ApprovalDecision>,
) -> Vec<agent_api::AgentEvent> {
    let (stream, _cancel) = h.resume(run.clone(), decisions);
    collect(stream).await
}

#[tokio::test(flavor = "multi_thread")]
async fn read_run_completes_and_wraps_untrusted_data() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![("search_mail", json!({ "query": "plan" }))]),
        ScriptedModel::text("I found the quarterly plan thread."),
    ]);
    let events = run(&h, "Find the plan").await;
    assert_eq!(final_status(&events), Some(RunStatus::Completed));
    let outcomes = outcomes(&events);
    assert_eq!(outcomes.len(), 1);
    assert_eq!(outcomes[0].status, agent_api::ToolStatus::Ok);
    assert!(outcomes[0].untrusted);
    assert!(outcomes[0].content.contains("UNTRUSTED_DATA"));
    assert!(has_audit(&h.audit, AuditKind::RunStarted));
    assert!(has_audit(&h.audit, AuditKind::RunFinished));
    assert!(has_audit(&h.audit, AuditKind::ToolExecuted));
    h.audit.verify_chain().expect("audit chain");
}

#[tokio::test(flavor = "multi_thread")]
async fn write_waits_for_approval_then_resumes() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![(
            "send_message",
            json!({
                "to": "sara@example.test",
                "subject": "Quarterly plan",
                "body": "Looks good to me."
            }),
        )]),
        ScriptedModel::text("Sent after approval."),
    ]);
    let events = run(&h, "Send the reply").await;
    assert_eq!(final_status(&events), Some(RunStatus::WaitingApproval));
    assert_eq!(h.writer.calls().len(), 0);
    let run_id = run_id(&events).unwrap();
    let pending = h.pending().await;
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].review.external_recipients.len(), 1);

    let decision = ApprovalDecision::approve(
        &pending[0].review,
        ApprovalActor::TrustedWindow {
            label: "approval-sheet".into(),
        },
        h.clock.now_ms(),
    );
    let resumed = resume(&h, run_id, vec![decision]).await;
    assert_eq!(final_status(&resumed), Some(RunStatus::Completed));
    assert_eq!(h.writer.calls().len(), 1);
    assert!(has_audit(&h.audit, AuditKind::ApprovalGranted));
    assert!(has_audit(&h.audit, AuditKind::PermitIssued));
    assert!(has_audit(&h.audit, AuditKind::PermitConsumed));
    h.audit.verify_chain().expect("audit chain");
}

#[tokio::test(flavor = "multi_thread")]
async fn deny_never_executes_the_write() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![(
            "send_message",
            json!({
                "to": "sara@example.test", "subject": "x", "body": "y"
            }),
        )]),
        ScriptedModel::text("Understood; I did not send it."),
    ]);
    let events = run(&h, "Send it").await;
    let run_id = run_id(&events).unwrap();
    let pending = h.pending().await;
    let decision = ApprovalDecision::deny(
        &pending[0].review,
        ApprovalActor::TrustedWindow {
            label: "approval-sheet".into(),
        },
        "not now",
        h.clock.now_ms(),
    );
    let resumed = resume(&h, run_id, vec![decision]).await;
    assert_eq!(final_status(&resumed), Some(RunStatus::Completed));
    assert_eq!(h.writer.calls().len(), 0);
    assert!(
        outcomes(&resumed)
            .iter()
            .any(|outcome| outcome.status == agent_api::ToolStatus::Denied)
    );
    assert!(has_audit(&h.audit, AuditKind::ApprovalDenied));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_webview_approval_is_not_trusted() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![(
            "send_message",
            json!({
                "to": "sara@example.test", "subject": "x", "body": "y"
            }),
        )]),
        ScriptedModel::text("Still waiting."),
    ]);
    let events = run(&h, "Send it").await;
    let run_id = run_id(&events).unwrap();
    let pending = h.pending().await;

    let decision =
        ApprovalDecision::approve(&pending[0].review, ApprovalActor::Webview, h.clock.now_ms());
    let resumed = resume(&h, run_id.clone(), vec![decision]).await;
    assert_eq!(final_status(&resumed), Some(RunStatus::WaitingApproval));
    assert_eq!(h.writer.calls().len(), 0);
    assert_eq!(h.pending().await.len(), 1);
    assert!(has_audit(&h.audit, AuditKind::ApprovalRejected));

    // A trusted window can still decide it.
    let decision = ApprovalDecision::approve(
        &pending[0].review,
        ApprovalActor::TrustedWindow {
            label: "approval-sheet".into(),
        },
        h.clock.now_ms(),
    );
    let resumed = resume(&h, run_id, vec![decision]).await;
    assert_eq!(final_status(&resumed), Some(RunStatus::Completed));
    assert_eq!(h.writer.calls().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn expired_approval_cannot_issue_a_permit() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![(
            "send_message",
            json!({
                "to": "sara@example.test", "subject": "x", "body": "y"
            }),
        )]),
        ScriptedModel::text("The approval expired; please ask again."),
    ]);
    let events = run(&h, "Send it").await;
    let run_id = run_id(&events).unwrap();
    let pending = h.pending().await;
    h.clock.advance(10 * 60 * 1_000);
    let decision = ApprovalDecision::approve(
        &pending[0].review,
        ApprovalActor::TrustedWindow {
            label: "approval-sheet".into(),
        },
        h.clock.now_ms(),
    );
    let resumed = resume(&h, run_id, vec![decision]).await;
    assert_eq!(final_status(&resumed), Some(RunStatus::Completed));
    assert_eq!(h.writer.calls().len(), 0);
    assert!(has_audit(&h.audit, AuditKind::ApprovalExpired));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_approval_wait_does_not_consume_the_wall_clock_budget() {
    let mut h = harness(vec![
        ScriptedModel::tool_turn(vec![(
            "send_message",
            json!({
                "to": "sara@example.test", "subject": "x", "body": "y"
            }),
        )]),
        ScriptedModel::text("Sent after a slow approval."),
    ]);
    h.limits.wall_clock_ms = 60_000;
    let events = run(&h, "Send it").await;
    assert_eq!(final_status(&events), Some(RunStatus::WaitingApproval));
    let run_id = run_id(&events).unwrap();
    let pending = h.pending().await;
    h.clock.advance(120_000);
    let decision = ApprovalDecision::approve(
        &pending[0].review,
        ApprovalActor::TrustedWindow {
            label: "approval-sheet".into(),
        },
        h.clock.now_ms(),
    );
    let resumed = resume(&h, run_id, vec![decision]).await;
    assert_eq!(final_status(&resumed), Some(RunStatus::Completed));
    assert_eq!(h.writer.calls().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn stale_change_keys_are_refused() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![(
            "send_message",
            json!({
                "to": "sara@example.test", "subject": "x", "body": "y"
            }),
        )]),
        ScriptedModel::text("The message changed; please review again."),
    ]);
    let events = run(&h, "Send it").await;
    let run_id = run_id(&events).unwrap();
    let pending = h.pending().await;
    let mut decision = ApprovalDecision::approve(
        &pending[0].review,
        ApprovalActor::TrustedWindow {
            label: "approval-sheet".into(),
        },
        h.clock.now_ms(),
    );
    decision.expected_change_keys = vec![ResourceVersion::new("item-1", "stale")];
    let resumed = resume(&h, run_id, vec![decision]).await;
    assert_eq!(final_status(&resumed), Some(RunStatus::Completed));
    assert_eq!(h.writer.calls().len(), 0);
    assert!(has_audit(&h.audit, AuditKind::ApprovalRejected));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_input_is_a_different_approval() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![(
            "send_message",
            json!({
                "to": "sara@example.test", "subject": "x", "body": "y"
            }),
        )]),
        ScriptedModel::text("I need a fresh approval."),
    ]);
    let events = run(&h, "Send it").await;
    let run_id = run_id(&events).unwrap();
    let pending = h.pending().await;
    let mut decision = ApprovalDecision::approve(
        &pending[0].review,
        ApprovalActor::TrustedWindow {
            label: "approval-sheet".into(),
        },
        h.clock.now_ms(),
    );
    decision.expected_input_hash = "different".into();
    let resumed = resume(&h, run_id, vec![decision]).await;
    assert_eq!(final_status(&resumed), Some(RunStatus::Completed));
    assert_eq!(h.writer.calls().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn resume_after_restart_uses_only_saved_state() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![(
            "send_message",
            json!({
                "to": "sara@example.test", "subject": "x", "body": "y"
            }),
        )]),
        ScriptedModel::text("Sent after restart."),
    ]);
    let events = run(&h, "Send it").await;
    assert_eq!(final_status(&events), Some(RunStatus::WaitingApproval));
    let run_id = run_id(&events).unwrap();
    let pending = h.pending().await;

    // Simulate a process restart: only the durable snapshot and the external
    // model remain.
    let json = serde_json::to_string(&h.store.snapshot()).expect("snapshot");
    let snapshot: mail_agent::StoreSnapshot = serde_json::from_str(&json).expect("restore");
    let h2 = h.restore(snapshot);
    let decision = ApprovalDecision::approve(
        &pending[0].review,
        ApprovalActor::TrustedWindow {
            label: "approval-sheet".into(),
        },
        h2.clock.now_ms(),
    );
    let resumed = resume(&h2, run_id, vec![decision]).await;
    assert_eq!(final_status(&resumed), Some(RunStatus::Completed));
    assert_eq!(h2.writer.calls().len(), 1);
    assert!(has_audit(&h2.audit, AuditKind::PermitConsumed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_permit_is_single_use() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![(
            "send_message",
            json!({
                "to": "sara@example.test", "subject": "x", "body": "y"
            }),
        )]),
        ScriptedModel::text("done"),
    ]);
    let _events = run(&h, "Send it").await;
    let pending = h.pending().await;
    let decision = ApprovalDecision::approve(
        &pending[0].review,
        ApprovalActor::TrustedWindow {
            label: "approval-sheet".into(),
        },
        h.clock.now_ms(),
    );
    let permit = h.service.redeem(&pending[0].call, &decision).await.unwrap();
    let permit_id = permit.id().clone();
    h.store
        .consume_permit(&permit_id, h.clock.now_ms())
        .await
        .unwrap();
    let error = h.service.consume(permit).await.unwrap_err();
    assert_eq!(error, agent_api::PermitError::AlreadyConsumed);
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_run_in_parallel_up_to_the_limit() {
    let reader = Arc::new(CountingReader::new(25));
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![
            ("read_message", json!({ "id": "item-0" })),
            ("read_message", json!({ "id": "item-1" })),
            ("read_message", json!({ "id": "item-2" })),
        ]),
        ScriptedModel::text("Read three messages."),
    ])
    .with_reader(reader.clone());
    let events = run(&h, "Read them").await;
    assert_eq!(final_status(&events), Some(RunStatus::Completed));
    let outcomes = outcomes(&events);
    assert_eq!(outcomes.len(), 3);
    assert!(
        outcomes
            .iter()
            .all(|outcome| outcome.status == agent_api::ToolStatus::Ok)
    );
    assert!(reader.max_active() >= 2);
    assert!(reader.max_active() <= 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_step_budget_stops_a_run() {
    let mut h = harness(vec![
        ScriptedModel::tool_turn(vec![("list_folders", json!({}))]),
        ScriptedModel::tool_turn(vec![("list_folders", json!({}))]),
        ScriptedModel::text("should not arrive"),
    ]);
    h.limits.max_steps = 1;
    let events = run(&h, "Keep going").await;
    assert_eq!(final_status(&events), Some(RunStatus::BudgetExceeded));
    assert!(has_audit(&h.audit, AuditKind::BudgetExceeded));
}

#[tokio::test(flavor = "multi_thread")]
async fn cancellation_stops_a_stream() {
    let h = harness(vec![]).with_model(Arc::new(BlockingModel::new()));
    let (stream, cancel) = h.run(TurnInput::text("Think forever"));
    let task = tokio::spawn(collect(stream));
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    cancel.cancel();
    let events = task.await.expect("task");
    assert_eq!(final_status(&events), Some(RunStatus::Cancelled));
    assert!(has_audit(&h.audit, AuditKind::RunCancelled));
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_tools_get_feedback_once() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![("no_such_tool", json!({}))]),
        ScriptedModel::text("I will correct that."),
    ]);
    let events = run(&h, "Try tools").await;
    assert_eq!(final_status(&events), Some(RunStatus::Completed));
    assert!(
        outcomes(&events)
            .iter()
            .any(|outcome| outcome.status == agent_api::ToolStatus::UnknownTool)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_arguments_get_feedback_once() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![("search_mail", json!({}))]),
        ScriptedModel::text("I will correct that."),
    ]);
    let events = run(&h, "Try tools").await;
    assert_eq!(final_status(&events), Some(RunStatus::Completed));
    assert!(
        outcomes(&events)
            .iter()
            .any(|outcome| outcome.status == agent_api::ToolStatus::InvalidArguments)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_invalid_call_ends_the_run() {
    let h = harness(vec![
        ScriptedModel::tool_turn(vec![("search_mail", json!({}))]),
        ScriptedModel::tool_turn(vec![("search_mail", json!({}))]),
    ]);
    let events = run(&h, "Try tools").await;
    assert_eq!(final_status(&events), Some(RunStatus::Failed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_only_scope_denies_writes_before_review() {
    let mut h = harness(vec![
        ScriptedModel::tool_turn(vec![(
            "send_message",
            json!({
                "to": "sara@example.test", "subject": "x", "body": "y"
            }),
        )]),
        ScriptedModel::text("This run is read-only."),
    ]);
    h.scope = h.scope.clone().read_only(true);
    let events = run(&h, "Send it").await;
    assert_eq!(final_status(&events), Some(RunStatus::Completed));
    assert!(
        outcomes(&events)
            .iter()
            .any(|outcome| outcome.status == agent_api::ToolStatus::Denied)
    );
    assert_eq!(h.writer.calls().len(), 0);
    assert!(has_audit(&h.audit, AuditKind::PolicyDenied));
}

#[tokio::test(flavor = "multi_thread")]
async fn compaction_keeps_results_scoped_to_their_account() {
    let account = AccountId::parse("acct-a").unwrap();
    let other = AccountId::parse("acct-b").unwrap();
    let thread = agent_api::ThreadId::new();
    let mut conversation = Conversation::new(thread.clone());
    for index in 0..9 {
        conversation.messages.push(Message::new(
            Role::User,
            vec![Part::text(format!("older message {index}"))],
            1_700_000_000_000 + index,
        ));
    }
    let call = ToolCall::new(
        agent_api::ToolCallId::new(),
        "read_message",
        json!({ "id": "other-item" }),
    );
    let other_outcome = ToolOutcome::ok(&call, other, "SECRET FROM ANOTHER ACCOUNT", None, true);
    conversation.messages.push(Message::tool_result(
        call.id.clone(),
        call.name.clone(),
        other_outcome,
        1_700_000_010_000,
    ));
    conversation.messages.push(Message::new(
        Role::Assistant,
        vec![Part::text("new answer")],
        1_700_000_011_000,
    ));

    let scope = ToolScope::new(account, thread);
    let plan = ScopedContextPolicy::new()
        .with_max_messages(10)
        .build(&conversation, &scope, &agent_api::RunLimits::default())
        .expect("context");
    assert!(plan.compacted);
    let serialized = serde_json::to_string(&plan.messages).unwrap();
    assert!(!serialized.contains("SECRET FROM ANOTHER ACCOUNT"));
    assert!(serialized.contains("different account"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_jsonl_audit_chain_detects_tampering() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("audit.jsonl");
    let clock = Arc::new(agent_api::ManualClock::new(1_700_000_000_000));
    {
        let audit = JsonlAudit::open(&path, clock.clone()).unwrap();
        audit
            .record(AuditRecord::new(AuditKind::RunStarted))
            .unwrap();
        audit
            .record(AuditRecord::new(AuditKind::ToolExecuted))
            .unwrap();
        audit.verify_chain().unwrap();
    }
    let contents = std::fs::read_to_string(&path).unwrap();
    let tampered = contents.replace("tool_executed", "tool_failed");
    std::fs::write(&path, tampered).unwrap();
    assert!(JsonlAudit::open(&path, clock).is_err());
}
