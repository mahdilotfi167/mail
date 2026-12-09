//! Production Exchange sign-in boundary tests.
//!
//! These do not reach a real host. They cover the security rules around the
//! IPC metadata surface: HTTPS only, no password field, no activation without a
//! keychain credential, and the metadata-only endpoint suggestion.

use std::sync::Arc;

use mail_agent_app_runtime::Runtime;
use mail_agent_secrets::MemoryStore;
use mock_exchange::{AuthMode, MockConfig, MockServer};
use serde_json::json;

fn runtime() -> (tempfile::TempDir, Runtime) {
    let dir = tempfile::tempdir().unwrap();
    let runtime =
        Runtime::open_with_secrets(dir.path().into(), Arc::new(MemoryStore::default())).unwrap();
    (dir, runtime)
}

#[tokio::test]
async fn connect_exchange_rejects_plain_http_even_for_loopback() {
    let server = MockServer::start(MockConfig {
        auth: AuthMode::None,
        ..MockConfig::default()
    })
    .await
    .unwrap();
    let (_dir, runtime) = runtime();

    let error = runtime
        .dispatch(json!({
            "op": "connect_exchange",
            "endpoint": server.endpoint().as_str(),
            "username": "TESTDOMAIN\\testuser",
            "mailbox": "testuser@example.test"
        }))
        .await
        .unwrap_err();
    assert!(error.contains("HTTPS"), "unexpected error: {error}");

    let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
    assert_eq!(bootstrap["onboarding"]["complete"], false);
    assert!(bootstrap["accounts"].as_array().unwrap().is_empty());
    server.shutdown().await;
}

#[tokio::test]
async fn connect_exchange_rejects_a_password_field() {
    let (_dir, runtime) = runtime();

    let error = runtime
        .dispatch(json!({
            "op": "connect_exchange",
            "endpoint": "https://mail.example.test/EWS/Exchange.asmx",
            "username": "CORP\\alice",
            "mailbox": "alice@example.test",
            "password": "must-not-cross-ipc"
        }))
        .await
        .unwrap_err();
    assert!(!error.contains("must-not-cross-ipc"));

    let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
    assert_eq!(bootstrap["onboarding"]["complete"], false);
}

#[tokio::test]
async fn connect_exchange_without_a_keychain_secret_does_not_activate() {
    let (_dir, runtime) = runtime();

    let error = runtime
        .dispatch(json!({
            "op": "connect_exchange",
            "endpoint": "https://mail.example.test/EWS/Exchange.asmx",
            "username": "CORP\\alice",
            "mailbox": "alice@example.test"
        }))
        .await
        .unwrap_err();
    assert!(error.contains("/password"), "unexpected error: {error}");
    assert!(
        error.contains("mail-agent/ews"),
        "unexpected error: {error}"
    );

    let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
    assert_eq!(bootstrap["onboarding"]["complete"], false);
    assert!(bootstrap["accounts"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn endpoint_suggestion_is_metadata_only_and_not_autodiscover() {
    let (_dir, runtime) = runtime();

    for op in ["discover_exchange", "discover_account"] {
        let response = runtime
            .dispatch(json!({"op": op, "email": "alice@example.test"}))
            .await
            .unwrap();
        assert_eq!(response["ok"], true);
        assert_eq!(response["autodiscover"], false);
        assert_eq!(
            response["endpoint"],
            "https://example.test/EWS/Exchange.asmx"
        );
        assert_eq!(response["mailbox"], "alice@example.test");
    }

    let invalid = runtime
        .dispatch(json!({"op":"discover_exchange", "email":"alice"}))
        .await
        .unwrap();
    assert_eq!(invalid["ok"], false);
    assert!(
        invalid["error"]
            .as_str()
            .is_some_and(|error| !error.is_empty())
    );
}

#[tokio::test]
async fn saved_session_without_keychain_password_stays_on_onboarding() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("session.json"),
        r#"{"endpoint":"https://mail.example.test/EWS/Exchange.asmx","username":"CORP\\alice","domain":null,"mailbox":"alice@example.test"}"#,
    )
    .unwrap();
    let runtime =
        Runtime::open_with_secrets(dir.path().into(), Arc::new(MemoryStore::default())).unwrap();

    assert!(!runtime.restore_session().await.unwrap());
    let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
    assert_eq!(bootstrap["onboarding"]["complete"], false);
}

#[tokio::test]
async fn restore_without_a_saved_session_is_a_no_op() {
    let (_dir, runtime) = runtime();
    assert!(!runtime.restore_session().await.unwrap());
}

#[tokio::test]
async fn bootstrap_waits_for_a_pending_session_restore() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("session.json"),
        r#"{"endpoint":"https://mail.example.test/EWS/Exchange.asmx","username":"CORP\\alice","domain":null,"mailbox":"alice@example.test"}"#,
    )
    .unwrap();
    let runtime = std::sync::Arc::new(
        Runtime::open_with_secrets(dir.path().into(), Arc::new(MemoryStore::default())).unwrap(),
    );

    let waiter = {
        let runtime = runtime.clone();
        tokio::spawn(async move { runtime.dispatch(json!({"op":"bootstrap"})).await })
    };
    tokio::task::yield_now().await;
    assert!(!waiter.is_finished(), "bootstrap must wait for the restore");

    assert!(!runtime.restore_session().await.unwrap());
    let bootstrap = waiter.await.unwrap().unwrap();
    assert_eq!(bootstrap["onboarding"]["complete"], false);
}
