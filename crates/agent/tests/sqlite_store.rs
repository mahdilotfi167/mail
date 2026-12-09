//! True-reopen tests for the encrypted agent store.

use std::path::Path;

use agent_api::{
    AccountId, ApprovalStore, ConversationStore, Effect, Message, PendingApproval, PermitId,
    PermitRecord, Recipient, ResourceVersion, Review, RiskLevel, RunId, RunState, StoreError,
    ThreadId, ToolCall, ToolCallId, tool_call_input_hash,
};
use mail_agent::{SqliteConversationStore, StoreKey};
use serde_json::json;

const KEY: &str = "correct horse battery staple";
const WRONG_KEY: &str = "not the key";

fn now() -> i64 {
    1_700_000_000_000
}

#[test]
fn store_is_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<SqliteConversationStore>();
}

fn review(thread: &ThreadId, call: &ToolCall) -> Review {
    let at = now();
    Review {
        approval_id: agent_api::ApprovalId::new(),
        account: AccountId::parse("acct-a").unwrap(),
        thread: thread.clone(),
        call_id: call.id.clone(),
        tool: call.name.clone(),
        operation: "send_message".into(),
        input_hash: tool_call_input_hash(call),
        title: "Send a reply to Sara".into(),
        summary: "TOP-SECRET-REVIEW".into(),
        change_keys: vec![ResourceVersion::new("item-1", "ck-1")],
        recipients: vec![Recipient {
            address: "sara@example.test".into(),
            display_name: None,
            external: true,
        }],
        external_recipients: vec!["sara@example.test".into()],
        item_count: 1,
        diff: None,
        warnings: vec!["external recipient".into()],
        risk: RiskLevel::Medium,
        prepared_at_ms: at,
        expires_at_ms: at + 300_000,
        metadata: Default::default(),
    }
}

fn permit(pending: &PendingApproval, at: i64) -> PermitRecord {
    PermitRecord {
        id: PermitId::new(),
        approval_id: pending.id.clone(),
        account: pending.review.account.clone(),
        thread: pending.thread.clone(),
        tool: pending.call.name.clone(),
        operation: pending.review.operation.clone(),
        input_hash: pending.input_hash.clone(),
        change_keys: pending.review.sorted_change_keys(),
        issued_at_ms: at,
        expires_at_ms: at + 60_000,
        consumed_at_ms: None,
        revoked_at_ms: None,
    }
}

fn assert_no_plaintext(dir: &Path, secrets: &[&str]) {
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

#[tokio::test]
async fn pending_approval_permit_and_messages_survive_reopen_encrypted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.db");
    let key = StoreKey::from_passphrase(KEY);
    let thread = ThreadId::new();
    let run = RunId::new();
    let call = ToolCall::new(
        ToolCallId::new(),
        "send_message",
        json!({
            "to": "sara@example.test",
            "subject": "TOP-SECRET-SUBJECT",
            "body": "TOP-SECRET-BODY"
        }),
    );
    let pending = PendingApproval::from_review(
        thread.clone(),
        run.clone(),
        call.clone(),
        review(&thread, &call),
        now(),
    );
    let permit_record = permit(&pending, now());
    let waiting_call = ToolCall::new(
        ToolCallId::new(),
        "send_message",
        json!({
            "to": "reza@example.test",
            "subject": "waiting",
            "body": "waiting for approval"
        }),
    );
    let waiting = PendingApproval::from_review(
        thread.clone(),
        run.clone(),
        waiting_call.clone(),
        review(&thread, &waiting_call),
        now(),
    );

    {
        let store = SqliteConversationStore::open(&path, &key).unwrap();
        assert!(!store.cipher_version().unwrap().is_empty());
        assert_eq!(store.schema_version().unwrap(), 1);

        let state = RunState::new(run.clone(), thread.clone(), now());
        store
            .apply(
                &thread,
                vec![
                    Effect::StartRun {
                        state: Box::new(state),
                    },
                    Effect::AppendMessage {
                        message: Box::new(Message::user_text("TOP-SECRET-CONVERSATION", now())),
                    },
                ],
            )
            .await
            .unwrap();
        store.put_pending(pending.clone()).await.unwrap();
        store.put_pending(waiting.clone()).await.unwrap();

        // The engine's saved projection can differ only in its request
        // timestamp; it must not overwrite or reject the gate's review.
        let mut projection = pending.clone();
        projection.requested_at_ms += 5;
        store
            .apply(
                &thread,
                vec![Effect::PutApproval {
                    approval: Box::new(projection),
                }],
            )
            .await
            .unwrap();

        let found = store
            .find_pending_for_call(&thread, &call.id, &pending.input_hash)
            .await
            .unwrap()
            .expect("pending by call");
        assert_eq!(found.id, pending.id);

        store
            .issue_permit(&pending.id, permit_record.clone(), now())
            .await
            .unwrap();
    }

    // Nothing sensitive may be readable on disk: the file is SQLCipher, not a
    // JSON or plaintext SQLite snapshot.
    assert_no_plaintext(
        dir.path(),
        &[
            "TOP-SECRET-REVIEW",
            "TOP-SECRET-CONVERSATION",
            "TOP-SECRET-SUBJECT",
            "TOP-SECRET-BODY",
            "sara@example.test",
        ],
    );

    assert!(
        SqliteConversationStore::open(&path, &StoreKey::from_passphrase(WRONG_KEY)).is_err(),
        "a wrong key must not open the database"
    );

    // First reopen: the pending approval, run and message are still there.
    {
        let store = SqliteConversationStore::open(&path, &key).unwrap();
        let conversation = store.load(&thread).await.unwrap();
        assert_eq!(conversation.messages.len(), 1);
        assert_eq!(conversation.messages[0].text(), "TOP-SECRET-CONVERSATION");
        assert_eq!(
            conversation.runs.get(&run).map(|state| state.status),
            Some(agent_api::RunStatus::Running)
        );

        let loaded = store.get_pending(&pending.id).await.unwrap().unwrap();
        assert_eq!(loaded.review.summary, "TOP-SECRET-REVIEW");
        assert_eq!(
            loaded.state,
            agent_api::ApprovalState::Approved {
                permit: permit_record.id.clone()
            }
        );
        let still_waiting = store.get_pending(&waiting.id).await.unwrap().unwrap();
        assert!(still_waiting.state.is_pending());
        assert_eq!(store.list_pending(&thread).await.unwrap().len(), 1);

        let consumed = store
            .consume_permit(&permit_record.id, now() + 1_000)
            .await
            .unwrap();
        assert_eq!(consumed.consumed_at_ms, Some(now() + 1_000));
        assert_eq!(
            store
                .consume_permit(&permit_record.id, now() + 2_000)
                .await
                .unwrap_err(),
            StoreError::AlreadyConsumed
        );
    }

    // Second reopen: the burn is durable; a replay still fails.
    {
        let store = SqliteConversationStore::open(&path, &key).unwrap();
        assert_eq!(
            store
                .consume_permit(&permit_record.id, now() + 3_000)
                .await
                .unwrap_err(),
            StoreError::AlreadyConsumed
        );
        let loaded = store.get_pending(&pending.id).await.unwrap().unwrap();
        assert!(matches!(
            loaded.state,
            agent_api::ApprovalState::Approved { .. }
        ));
    }
}

#[tokio::test]
async fn a_denied_decision_is_durable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.db");
    let key = StoreKey::from_passphrase(KEY);
    let thread = ThreadId::new();
    let call = ToolCall::new(
        ToolCallId::new(),
        "send_message",
        json!({ "to": "sara@example.test", "subject": "x", "body": "y" }),
    );
    let pending = PendingApproval::from_review(
        thread.clone(),
        RunId::new(),
        call.clone(),
        review(&thread, &call),
        now(),
    );
    {
        let store = SqliteConversationStore::open(&path, &key).unwrap();
        store.put_pending(pending.clone()).await.unwrap();
        store
            .resolve_pending(
                &pending.id,
                agent_api::ApprovalState::Denied {
                    reason: "not now".into(),
                },
                now() + 10,
            )
            .await
            .unwrap();
    }
    let store = SqliteConversationStore::open(&path, &key).unwrap();
    let loaded = store.get_pending(&pending.id).await.unwrap().unwrap();
    assert_eq!(
        loaded.state,
        agent_api::ApprovalState::Denied {
            reason: "not now".into()
        }
    );
    assert!(store.list_pending(&thread).await.unwrap().is_empty());
}
