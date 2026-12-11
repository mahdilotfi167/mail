use std::sync::Arc;
use std::time::{Duration, Instant};

use mail_agent_app_runtime::Runtime;
use mock_exchange::{AuthMode, MockConfig, MockServer};
use serde_json::{Value, json};
use tokio::time::sleep;

async fn open_runtime() -> (MockServer, tempfile::TempDir, Runtime) {
    let server = MockServer::start(MockConfig {
        auth: AuthMode::None,
        ..MockConfig::default()
    })
    .await
    .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let runtime = Runtime::open_with_secrets(
        directory.path().into(),
        Arc::new(mail_agent_secrets::MemoryStore::default()),
    )
    .unwrap();
    (server, directory, runtime)
}

async fn connect(runtime: &Runtime, server: &MockServer) -> (String, String) {
    let connected = runtime
        .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
        .await
        .unwrap();
    let inbox_id = connected["inboxId"].as_str().unwrap().to_owned();
    let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
    let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap().to_owned();
    (account_id, inbox_id)
}

async fn wait_for_subscription(server: &MockServer) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while server.exchange().subscriptions() == 0 {
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("streaming worker should subscribe to the mock");
}

async fn wait_for_subject(
    runtime: &Runtime,
    account_id: &str,
    inbox_id: &str,
    subject: &str,
    limit: Duration,
) -> Value {
    let started = Instant::now();
    loop {
        let page = runtime
            .dispatch(json!({
                "op": "list_conversations",
                "accountId": account_id,
                "folderId": inbox_id,
                "limit": 100
            }))
            .await
            .unwrap();
        let found = page["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["subject"] == subject));
        if found {
            return page;
        }
        assert!(
            started.elapsed() < limit,
            "message {subject:?} did not arrive within {limit:?}"
        );
        sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn streaming_delivery_wakes_the_scheduler_without_a_user_sync() {
    let (server, _directory, runtime) = open_runtime().await;
    server.exchange().stream_heartbeat(50);
    server.exchange().stream_timeout(10_000);
    let (account_id, inbox_id) = connect(&runtime, &server).await;
    wait_for_subscription(&server).await;

    server
        .exchange()
        .deliver_message("inbox", "Streamed arrival", "2026-12-11T09:00:00Z");

    let page = wait_for_subject(
        &runtime,
        &account_id,
        &inbox_id,
        "Streamed arrival",
        Duration::from_secs(3),
    )
    .await;
    assert!(
        page["items"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
    );
}

#[tokio::test]
async fn polling_fallback_delivers_when_streaming_is_rejected() {
    let (server, _directory, runtime) = open_runtime().await;
    server
        .exchange()
        .reject_subscribe("ErrorExceededSubscriptionCount");
    runtime
        .dispatch(json!({
            "op": "update_settings",
            "patch": {"syncInboxSeconds": 5, "syncBackgroundSeconds": 5}
        }))
        .await
        .unwrap();
    let (account_id, inbox_id) = connect(&runtime, &server).await;

    // The worker falls back; the polling loop must still deliver the message.
    assert_eq!(server.exchange().subscriptions(), 0);
    server
        .exchange()
        .deliver_message("inbox", "Polled arrival", "2026-12-11T09:05:00Z");

    wait_for_subject(
        &runtime,
        &account_id,
        &inbox_id,
        "Polled arrival",
        /*
         * Production keeps a 5 s floor. The jittered first poll is at most
         * ~5.75 s, so leave headroom for the sync instead of lowering the
         * production interval for a test.
         */
        Duration::from_secs(9),
    )
    .await;
}
