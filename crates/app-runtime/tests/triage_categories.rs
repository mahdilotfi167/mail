use std::sync::Arc;

use mail_agent_app_runtime::Runtime;
use serde_json::{Value, json};

async fn connected_mock() -> (
    mock_exchange::MockServer,
    tempfile::TempDir,
    Runtime,
    String,
    String,
) {
    let server = mock_exchange::MockServer::start(mock_exchange::MockConfig {
        auth: mock_exchange::AuthMode::None,
        ..mock_exchange::MockConfig::default()
    })
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::open_with_secrets(
        dir.path().into(),
        Arc::new(mail_agent_secrets::MemoryStore::default()),
    )
    .unwrap();
    runtime
        .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
        .await
        .unwrap();
    let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
    let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap().to_owned();
    let inbox_id = bootstrap["folders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|folder| folder["kind"] == "inbox")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (server, dir, runtime, account_id, inbox_id)
}

#[tokio::test]
async fn categories_round_trip_through_the_mock_master_list() {
    let (server, _dir, runtime, account_id, inbox_id) = connected_mock().await;

    let listed = runtime
        .dispatch(json!({"op":"list_categories","accountId":account_id}))
        .await
        .unwrap();
    assert_eq!(listed["source"], "exchange");
    assert!(
        listed["categories"]
            .as_array()
            .unwrap()
            .iter()
            .any(|category| category["name"] == "Work" && category["color"] == "blue")
    );

    let created = runtime
        .dispatch(json!({
            "op":"save_category",
            "accountId":account_id,
            "name":"  Finance ",
            "color":"red",
            "description":"Invoices and reminders",
            "aiEnabled":true
        }))
        .await
        .unwrap();
    assert_eq!(created["category"]["name"], "Finance");
    assert_eq!(created["category"]["color"], "red");
    assert_eq!(created["category"]["source"], "exchange");

    let recolored = runtime
        .dispatch(json!({
            "op":"save_category",
            "accountId":account_id,
            "name":"Finance",
            "color":"teal",
            "description":"Invoices and reminders"
        }))
        .await
        .unwrap();
    assert_eq!(recolored["category"]["color"], "teal");
    assert_eq!(
        recolored["category"]["description"],
        "Invoices and reminders"
    );

    let listed = runtime
        .dispatch(json!({"op":"list_categories","accountId":account_id}))
        .await
        .unwrap();
    assert!(
        listed["categories"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|category| category["name"] == "Finance")
            .count()
            == 1
    );

    // A name with a separator is rejected before any write.
    assert!(
        runtime
            .dispatch(json!({
                "op":"save_category",
                "accountId":account_id,
                "name":"Bad, Name",
                "color":"red"
            }))
            .await
            .is_err()
    );

    // A Persian category name round-trips through EWS XmlData and a message.
    runtime
        .dispatch(json!({
            "op":"save_category",
            "accountId":account_id,
            "name":"پروژه",
            "color":"purple",
            "description":"کارهای پروژه"
        }))
        .await
        .unwrap();
    let list = runtime
        .dispatch(json!({
            "op":"list_conversations",
            "accountId":account_id,
            "folderId":inbox_id,
            "limit":1
        }))
        .await
        .unwrap();
    let conversation_id = list["items"][0]["id"].as_str().unwrap().to_owned();
    runtime
        .dispatch(json!({
            "op":"categorize_messages",
            "accountId":account_id,
            "ids":[conversation_id],
            "add":["پروژه","Finance"]
        }))
        .await
        .unwrap();
    let conversation = runtime
        .dispatch(json!({
            "op":"get_conversation",
            "accountId":account_id,
            "conversationId":conversation_id
        }))
        .await
        .unwrap();
    let tags = conversation["summary"]["categoryTags"].as_array().unwrap();
    assert!(tags.iter().any(|tag| tag["name"] == "پروژه"));
    assert!(
        tags.iter()
            .any(|tag| tag["name"] == "Finance" && tag["color"] == "teal")
    );

    // Cross-folder category listing returns the conversation once.
    let filtered = runtime
        .dispatch(json!({
            "op":"list_conversations",
            "accountId":account_id,
            "category":"Finance",
            "limit":50
        }))
        .await
        .unwrap();
    assert_eq!(
        filtered["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["id"] == conversation_id.as_str())
            .count(),
        1
    );

    runtime
        .dispatch(json!({"op":"delete_category","accountId":account_id,"name":"Finance"}))
        .await
        .unwrap();
    let listed = runtime
        .dispatch(json!({"op":"list_categories","accountId":account_id}))
        .await
        .unwrap();
    assert!(
        !listed["categories"]
            .as_array()
            .unwrap()
            .iter()
            .any(|category| category["name"] == "Finance")
    );
    assert!(
        listed["uncatalogued"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["name"] == "Finance")
    );

    drop(runtime);
    server.shutdown().await;
}

#[tokio::test]
async fn triage_model_requires_consent_and_settings_reject_the_model_key() {
    let (server, _dir, runtime, _account_id, _inbox_id) = connected_mock().await;
    let status = runtime
        .dispatch(json!({"op":"triage_status"}))
        .await
        .unwrap();
    assert_eq!(status["state"], "off");

    // update_settings cannot set the triage model.
    assert!(
        runtime
            .dispatch(json!({
                "op":"update_settings",
                "patch":{"triageModel":{"provider":"custom","model":"small"}}
            }))
            .await
            .is_err()
    );
    runtime
        .dispatch(json!({
            "op":"update_settings",
            "patch":{"triageDailyCap":300,"triageWaitingDays":3,"agentAutoContext":"open"}
        }))
        .await
        .unwrap();

    // Configure a loopback custom provider, reusing the saved profile.
    runtime
        .dispatch(json!({
            "op":"provider_save",
            "profile":{
                "kind":"custom",
                "baseUrl":"http://127.0.0.1:9/v1",
                "model":"small-model",
                "contextWindow":8192
            }
        }))
        .await
        .unwrap();
    assert!(
        runtime
            .dispatch(json!({
                "op":"triage_set_model",
                "provider":"custom",
                "model":"small-model",
                "contextWindow":8192
            }))
            .await
            .is_err(),
        "the call must carry consent for the host"
    );
    let turned_on = runtime
        .dispatch(json!({
            "op":"triage_set_model",
            "provider":"custom",
            "model":"small-model",
            "contextWindow":8192,
            "consentHost":"local"
        }))
        .await
        .unwrap();
    assert_eq!(turned_on["status"]["state"], "on");
    assert_eq!(turned_on["status"]["model"]["model"], "small-model");
    assert_eq!(turned_on["status"]["model"]["local"], true);

    // Changing to another model on the same host does not ask for consent again.
    let changed = runtime
        .dispatch(json!({
            "op":"triage_set_model",
            "provider":"custom",
            "model":"other-model",
            "contextWindow":8192
        }))
        .await
        .unwrap();
    assert_eq!(changed["status"]["state"], "on");

    let off = runtime
        .dispatch(json!({"op":"triage_set_model","provider":null}))
        .await
        .unwrap();
    assert_eq!(off["status"]["state"], "off");
    assert!(
        runtime
            .dispatch(json!({"op":"triage_run","accountId":"x","conversationId":"y"}))
            .await
            .is_err()
    );

    drop(runtime);
    server.shutdown().await;
}

#[tokio::test]
async fn agent_context_is_stored_with_refs_and_threads_survive_a_restart() {
    let server = mock_exchange::MockServer::start(mock_exchange::MockConfig {
        auth: mock_exchange::AuthMode::None,
        ..mock_exchange::MockConfig::default()
    })
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(mail_agent_secrets::MemoryStore::default());
    let runtime = Runtime::open_with_secrets(dir.path().into(), secrets.clone()).unwrap();
    runtime
        .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
        .await
        .unwrap();
    let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
    let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap().to_owned();
    let inbox_id = bootstrap["folders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|folder| folder["kind"] == "inbox")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let list = runtime
        .dispatch(json!({
            "op":"list_conversations",
            "accountId":account_id,
            "folderId":inbox_id,
            "limit":1
        }))
        .await
        .unwrap();
    let conversation_id = list["items"][0]["id"].as_str().unwrap().to_owned();
    let thread_id = runtime
        .dispatch(json!({"op":"agent_new_thread"}))
        .await
        .unwrap()["thread"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let sent = runtime
        .dispatch(json!({
            "op":"agent_send",
            "threadId":thread_id,
            "text":"Summarize this email.",
            "context":{
                "items":[{"kind":"conversation","id":conversation_id,"origin":"manual"}]
            }
        }))
        .await
        .unwrap();
    let user = sent["thread"]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["role"] == "user")
        .unwrap();
    assert!(
        user["parts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|part| part["type"] == "context" && part["items"][0]["state"] == "attached")
    );
    let refs = sent["thread"]["refs"].as_object().unwrap();
    assert!(
        refs.contains_key("m1"),
        "context refs are in the thread: {refs:?}"
    );
    assert_eq!(refs["m1"]["kind"], "mail");

    // A second runtime over the same data dir and keychain lists the chat in History.
    let restarted = Runtime::open_with_secrets(dir.path().into(), secrets).unwrap();
    restarted
        .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
        .await
        .unwrap();
    let threads = restarted
        .dispatch(json!({"op":"agent_threads"}))
        .await
        .unwrap();
    assert!(
        threads["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|thread| thread["id"] == thread_id.as_str())
    );
    let thread = restarted
        .dispatch(json!({"op":"agent_thread","threadId":thread_id}))
        .await
        .unwrap();
    assert!(thread["thread"]["refs"]["m1"]["kind"] == Value::String("mail".into()));

    drop(restarted);
    drop(runtime);
    server.shutdown().await;
}

async fn scripted_model_server(
    content: String,
) -> (
    String,
    Arc<std::sync::Mutex<Vec<String>>>,
    tokio::task::JoinHandle<()>,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
    let captured = requests.clone();
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let captured = captured.clone();
            let content = content.clone();
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buf = [0u8; 4096];
                let (end, length) = loop {
                    let Ok(n) = socket.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    request.extend_from_slice(&buf[..n]);
                    if let Some(end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                        let header = String::from_utf8_lossy(&request[..end]);
                        let length = header
                            .lines()
                            .filter_map(|line| line.split_once(':'))
                            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                            .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        break (end + 4, length);
                    }
                };
                while request.len() < end + length {
                    let Ok(n) = socket.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&buf[..n]);
                }
                captured
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&request[end..end + length]).into_owned());
                let chunk = serde_json::json!({
                    "choices": [{ "delta": { "content": content } }]
                });
                let usage = serde_json::json!({
                    "choices": [],
                    "usage": { "prompt_tokens": 120, "completion_tokens": 30 }
                });
                let body = format!("data: {chunk}\n\ndata: {usage}\n\ndata: [DONE]\n\n");
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    (format!("http://{address}/v1"), requests, handle)
}

#[tokio::test]
async fn triage_worker_calls_the_chosen_model_once_and_stores_a_validated_result() {
    let content = serde_json::json!({
        "view": "needs-reply",
        "reason": "Sara asks for an answer.",
        "summary": "Sara asks a question and expects a reply.",
        "actionNeeded": "Reply to Sara.",
        "categories": ["Finance", "Not offered"],
        "actions": [{"kind": "draft_reply", "hint": "Reply **soon** https://evil.test"}]
    })
    .to_string();
    let (base_url, requests, model_server) = scripted_model_server(content).await;
    let (server, _dir, runtime, account_id, inbox_id) = connected_mock().await;

    let list = runtime
        .dispatch(json!({
            "op":"list_conversations","accountId":account_id,"folderId":inbox_id,"limit":1
        }))
        .await
        .unwrap();
    let conversation_id = list["items"][0]["id"].as_str().unwrap().to_owned();
    runtime
        .dispatch(json!({
            "op":"save_category",
            "accountId":account_id,
            "name":"Finance",
            "color":"red",
            "description":"Invoices and payment reminders"
        }))
        .await
        .unwrap();

    runtime
        .dispatch(json!({
            "op":"provider_save",
            "profile":{
                "kind":"custom",
                "baseUrl":base_url,
                "model":"small-model",
                "contextWindow":8192
            }
        }))
        .await
        .unwrap();
    let status = runtime
        .dispatch(json!({
            "op":"triage_set_model",
            "provider":"custom",
            "model":"small-model",
            "contextWindow":8192,
            "consentHost":"local"
        }))
        .await
        .unwrap();
    assert_eq!(status["status"]["state"], "on");

    runtime
        .dispatch(json!({
            "op":"triage_run",
            "accountId":account_id,
            "conversationId":conversation_id,
            "forceSummary":true
        }))
        .await
        .unwrap();

    let mut ready = false;
    for _ in 0..100 {
        let conversation = runtime
            .dispatch(json!({
                "op":"get_conversation","accountId":account_id,"conversationId":conversation_id
            }))
            .await
            .unwrap();
        if conversation["triage"]["status"] == "ready" {
            assert_eq!(conversation["triage"]["view"], "needs-reply");
            assert_eq!(conversation["triage"]["model"], "small-model");
            assert_eq!(conversation["triage"]["summaryState"], "present");
            assert_eq!(conversation["triage"]["reason"], "Sara asks for an answer.");
            let categories = conversation["triage"]["categories"].as_array().unwrap();
            assert_eq!(categories.len(), 1, "only the offered category survives");
            assert_eq!(categories[0]["name"], "Finance");
            let action = &conversation["triage"]["actions"][0];
            assert_eq!(action["kind"], "draft_reply");
            assert_eq!(
                action["hint"], "Reply soon",
                "URL and markdown are stripped"
            );
            ready = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(ready, "the worker should store a ready result");

    // Smart views use the effective label across folders.
    let view_list = runtime
        .dispatch(json!({
            "op":"list_conversations","accountId":account_id,"smartView":"needs-reply","limit":50
        }))
        .await
        .unwrap();
    assert!(
        view_list["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == conversation_id.as_str())
    );

    // User override persists and can be cleared.
    let changed = runtime
        .dispatch(json!({"op":"triage_set_view","conversationId":conversation_id,"view":"fyi"}))
        .await
        .unwrap();
    assert_eq!(changed["triage"]["view"], "fyi");
    assert_eq!(changed["triage"]["viewSource"], "user");
    let cleared = runtime
        .dispatch(json!({"op":"triage_set_view","conversationId":conversation_id,"view":null}))
        .await
        .unwrap();
    assert_eq!(cleared["triage"]["view"], "needs-reply");

    // Mark done removes it from smart views until reopened.
    runtime
        .dispatch(json!({"op":"triage_mark_done","conversationId":conversation_id,"done":true}))
        .await
        .unwrap();
    let view_list = runtime
        .dispatch(json!({
            "op":"list_conversations","accountId":account_id,"smartView":"needs-reply","limit":50
        }))
        .await
        .unwrap();
    assert!(
        !view_list["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == conversation_id.as_str())
    );

    let usage = runtime
        .dispatch(json!({"op":"triage_status"}))
        .await
        .unwrap();
    assert_eq!(usage["today"]["calls"], 1);
    assert_eq!(usage["today"]["inputTokens"], 120);
    assert_eq!(usage["today"]["outputTokens"], 30);

    let captured = requests.lock().unwrap().clone();
    assert_eq!(captured.len(), 1, "one model call per conversation");
    let body: Value = serde_json::from_str(&captured[0]).unwrap();
    assert_eq!(body["model"], "small-model");
    assert_eq!(body["temperature"].as_f64(), Some(0.0));
    assert!(
        body.get("tools")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty)
    );
    let prompt = serde_json::to_string(&body["messages"]).unwrap();
    assert!(prompt.contains("UNTRUSTED_DATA"));
    assert!(
        captured[0].contains("summary") && captured[0].contains("needs-reply"),
        "forced summary widens the schema"
    );

    let cleared_all = runtime
        .dispatch(json!({"op":"triage_clear","accountId":account_id}))
        .await
        .unwrap();
    assert_eq!(cleared_all["cleared"], 1);
    let conversation = runtime
        .dispatch(json!({
            "op":"get_conversation","accountId":account_id,"conversationId":conversation_id
        }))
        .await
        .unwrap();
    assert_eq!(conversation["triage"]["status"], "off");

    model_server.abort();
    drop(runtime);
    server.shutdown().await;
}
