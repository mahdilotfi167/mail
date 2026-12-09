//! True-reopen durability through the real native engine.

use std::sync::Arc;

use agent_api::{
    AccountId, AgentEngine, ApprovalActor, ApprovalDecision, ChatModel, Clock, ConversationStore,
    ManualClock, RunLimits, RunStatus, ThreadId, ToolScope, TurnInput,
};
use mail_agent::{
    ScopedContextPolicy, SqliteConversationStore, StoreKey, ToolRegistry, testing::FixtureMail,
};
use mail_agent_conformance::{
    FakeWrite, FixtureReviewSource, ScriptedModel, build_service, collect, final_status, run_id,
};
use mail_agent_engine_native::NativeEngine;
use serde_json::json;

fn assert_no_plaintext(dir: &std::path::Path, secrets: &[&str]) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_file() {
            continue;
        }
        let bytes = std::fs::read(entry.path()).unwrap();
        for secret in secrets {
            let needle = secret.as_bytes();
            assert!(
                !bytes.windows(needle.len()).any(|window| window == needle),
                "plaintext `{secret}` found in {}",
                entry.path().display()
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn engine_resumes_a_pending_approval_after_true_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.db");
    let key = StoreKey::from_passphrase("engine reopen key");
    let account = AccountId::parse("acct-a").unwrap();
    let thread = ThreadId::new();
    let clock = Arc::new(ManualClock::new(1_700_000_000_000));
    let reader: Arc<dyn mail_agent::MailReadProvider> = Arc::new(FixtureMail::sample());
    let writer = Arc::new(FakeWrite::new());
    let reviews = Arc::new(FixtureReviewSource::new());
    let model: Arc<dyn ChatModel> = Arc::new(ScriptedModel::new(vec![
        ScriptedModel::tool_turn(vec![(
            "send_message",
            json!({
                "to": "sara@example.test",
                "subject": "reopen",
                "body": "TOP-SECRET-ENGINE-BODY"
            }),
        )]),
        ScriptedModel::text("Sent after reopen."),
    ]));
    let scope = ToolScope::new(account.clone(), thread.clone());
    let limits = RunLimits::default();
    let run;

    {
        let concrete = Arc::new(SqliteConversationStore::open(&path, &key).unwrap());
        let store: Arc<dyn ConversationStore> = concrete.clone();
        let audit = Arc::new(mail_agent::MemoryAudit::new(clock.clone()));
        let service = build_service(
            concrete.clone(),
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
        let ctx = agent_api::RunContext {
            thread: thread.clone(),
            scope: scope.clone(),
            store,
            tools,
            gate: service,
            context: Arc::new(ScopedContextPolicy::new()),
            model: model.clone(),
            audit,
            clock: clock.clone(),
            limits: limits.clone(),
            cancel: tokio_util::sync::CancellationToken::new(),
        };
        let events =
            collect(NativeEngine::new().run(ctx, TurnInput::text("TOP-SECRET-ENGINE-USER"))).await;
        assert_eq!(final_status(&events), Some(RunStatus::WaitingApproval));
        assert_eq!(writer.calls().len(), 0);
        run = run_id(&events).unwrap();
    }

    // The store connection is closed; the database is SQLCipher on disk.
    assert_no_plaintext(
        dir.path(),
        &[
            "TOP-SECRET-ENGINE-USER",
            "TOP-SECRET-ENGINE-BODY",
            "sara@example.test",
        ],
    );

    let concrete = Arc::new(SqliteConversationStore::open(&path, &key).unwrap());
    let pending = concrete.pending_approvals(&thread).await.unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].review.recipients[0].address, "sara@example.test");

    let audit = Arc::new(mail_agent::MemoryAudit::new(clock.clone()));
    let service = build_service(
        concrete.clone(),
        reviews,
        writer.clone(),
        audit.clone(),
        clock.clone(),
    );
    let tools = Arc::new(
        ToolRegistry::new(scope.clone(), reader, service.clone(), audit.clone())
            .with_writer(writer.clone()),
    );
    let ctx = agent_api::RunContext {
        thread: thread.clone(),
        scope,
        store: concrete.clone(),
        tools,
        gate: service,
        context: Arc::new(ScopedContextPolicy::new()),
        model,
        audit: audit.clone(),
        clock: clock.clone(),
        limits,
        cancel: tokio_util::sync::CancellationToken::new(),
    };
    let decision = ApprovalDecision::approve(
        &pending[0].review,
        ApprovalActor::TrustedWindow {
            label: "approval-sheet".into(),
        },
        clock.now_ms(),
    );
    let resumed = collect(NativeEngine::new().resume(ctx, run, vec![decision])).await;
    assert_eq!(final_status(&resumed), Some(RunStatus::Completed));
    assert_eq!(writer.calls().len(), 1);
    audit.verify_chain().unwrap();
}
