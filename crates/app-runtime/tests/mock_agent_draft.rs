//! Runtime-level Mock Exchange approval demo.
//!
//! This test uses the public app-runtime boundary, not internal service
//! helpers: it starts the mock server, runs the explicit synthetic draft
//! scenario, and proves the write only happens after a trusted approval.

use mail_agent_app_runtime::{Runtime, agent_service};
use serde_json::{Value, json};

fn folder_id(bootstrap: &Value, kind: &str) -> String {
    bootstrap["folders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|folder| folder["kind"] == kind)
        .expect("standard folder exists")["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn folder_total(runtime: &Runtime, account_id: &str, folder_id: &str, query: &str) -> u64 {
    runtime
        .dispatch(json!({
            "op": "list_conversations",
            "accountId": account_id,
            "folderId": folder_id,
            "query": query
        }))
        .await
        .unwrap()["total"]
        .as_u64()
        .unwrap()
}

#[tokio::test]
async fn mock_exchange_draft_demo_needs_approval_and_saves_once() {
    use mock_exchange::{AuthMode, MockConfig, MockServer};

    let server = MockServer::start(MockConfig {
        auth: AuthMode::None,
        ..MockConfig::default()
    })
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::open_with_secrets(
        dir.path().into(),
        std::sync::Arc::new(mail_agent_secrets::MemoryStore::default()),
    )
    .unwrap();
    runtime
        .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
        .await
        .unwrap();

    let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
    assert_eq!(bootstrap["agent"]["mode"], "mock-exchange-safe-fixture");
    let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap().to_owned();
    let drafts_id = folder_id(&bootstrap, "drafts");
    let sent_id = folder_id(&bootstrap, "sent");
    let subject = agent_service::FIXTURE_DRAFT_SUBJECT;
    let writes_before = server.exchange().write_attempts();
    assert_eq!(
        folder_total(&runtime, &account_id, &drafts_id, subject).await,
        0
    );

    // Deny: the demo is visible, but nothing is written before the trusted
    // decision and nothing is written after a denial.
    let denied_thread = runtime
        .dispatch(json!({"op":"agent_new_thread"}))
        .await
        .unwrap()["thread"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let demo = runtime
        .dispatch(json!({"op":"agent_fixture_draft", "threadId": denied_thread}))
        .await
        .unwrap();
    assert_eq!(demo["pendingApproval"]["op"], "save_draft");
    assert_eq!(demo["pendingApproval"]["subject"], subject);
    assert_eq!(
        demo["thread"]["messages"][0]["text"],
        agent_service::FIXTURE_DRAFT_PROMPT
    );
    assert!(
        demo["thread"]["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|message| message["parts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|part| part["type"] == "approval"))
    );
    assert_eq!(server.exchange().write_attempts(), writes_before);
    assert_eq!(
        folder_total(&runtime, &account_id, &drafts_id, subject).await,
        0
    );

    let approvals = runtime.approval_list().await.unwrap();
    assert_eq!(approvals["pendingCount"], 1);
    let approval_id = approvals["approvals"][0]["id"].as_str().unwrap().to_owned();
    let denied = runtime
        .approval_decide(approval_id, "deny".to_owned())
        .await
        .unwrap();
    assert_eq!(denied["status"], "denied");
    assert_eq!(denied["next"]["pendingCount"], 0);
    assert_eq!(server.exchange().write_attempts(), writes_before);
    assert_eq!(
        folder_total(&runtime, &account_id, &drafts_id, subject).await,
        0
    );

    // Approve: exactly one SaveOnly write, visible in Drafts and absent from
    // Sent Items.
    let approved_thread = runtime
        .dispatch(json!({"op":"agent_new_thread"}))
        .await
        .unwrap()["thread"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let demo = runtime
        .dispatch(json!({"op":"agent_fixture_draft", "threadId": approved_thread}))
        .await
        .unwrap();
    assert_eq!(demo["pendingApproval"]["subject"], subject);
    assert_eq!(server.exchange().write_attempts(), writes_before);
    assert_eq!(
        folder_total(&runtime, &account_id, &drafts_id, subject).await,
        0
    );

    let approvals = runtime.approval_list().await.unwrap();
    assert_eq!(approvals["pendingCount"], 1);
    let approval_id = approvals["approvals"][0]["id"].as_str().unwrap().to_owned();
    let approved = runtime
        .approval_decide(approval_id, "approve".to_owned())
        .await
        .unwrap();
    assert_eq!(approved["status"], "approved");
    assert_eq!(approved["next"]["pendingCount"], 0);
    assert_eq!(server.exchange().write_attempts(), writes_before + 1);
    assert_eq!(
        folder_total(&runtime, &account_id, &drafts_id, subject).await,
        1
    );
    assert_eq!(
        folder_total(&runtime, &account_id, &sent_id, subject).await,
        0
    );

    let thread = runtime
        .dispatch(json!({"op":"agent_thread", "threadId": approved_thread}))
        .await
        .unwrap();
    assert!(
        thread["thread"]["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|message| message["parts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|part| part["type"] == "tool"
                    && part["tool"]["name"] == "save_draft"
                    && part["tool"]["status"] == "completed"))
    );
}
