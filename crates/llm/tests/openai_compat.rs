//! Recorded-stream tests for the OpenAI-compatible provider.

use std::time::Duration;

use agent_api::{
    ChatMessage, ChatModel, ChatRequest, FinishReason, Part, Role, ToolCall, ToolCallId, ToolSpec,
};
use futures::StreamExt;
use mail_agent_llm::{OpenAiCompatConfig, OpenAiCompatModel, RedactingModel};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::oneshot,
};
use tokio_util::sync::CancellationToken;

async fn serve(
    status: u16,
    chunks: Vec<(Duration, String)>,
) -> (std::net::SocketAddr, oneshot::Receiver<String>) {
    serve_with_headers(status, Vec::new(), chunks).await
}

async fn serve_with_headers(
    status: u16,
    extra_headers: Vec<(&str, String)>,
    chunks: Vec<(Duration, String)>,
) -> (std::net::SocketAddr, oneshot::Receiver<String>) {
    let extra_headers: Vec<(String, String)> = extra_headers
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = oneshot::channel();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = Vec::new();
        let mut temp = [0u8; 1024];
        let header_end = loop {
            let read = socket.read(&mut temp).await.unwrap();
            if read == 0 {
                break buffer.len();
            }
            buffer.extend_from_slice(&temp[..read]);
            if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                break position + 4;
            }
        };
        let headers = String::from_utf8_lossy(&buffer[..header_end]).to_string();
        let length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        while buffer.len() < header_end + length {
            let read = socket.read(&mut temp).await.unwrap();
            if read == 0 {
                break;
            }
            buffer.extend_from_slice(&temp[..read]);
        }
        let request = String::from_utf8_lossy(&buffer).to_string();
        let _ = tx.send(request);

        let reason = if status == 200 { "OK" } else { "Error" };
        let mut header = format!(
            "HTTP/1.1 {status} {reason}\r\ncontent-type: text/event-stream\r\nconnection: close\r\n"
        );
        for (name, value) in extra_headers {
            header.push_str(&format!("{name}: {value}\r\n"));
        }
        header.push_str("\r\n");
        socket.write_all(header.as_bytes()).await.unwrap();
        for (delay, chunk) in chunks {
            tokio::time::sleep(delay).await;
            let _ = socket.write_all(chunk.as_bytes()).await;
        }
        let _ = socket.shutdown().await;
    });
    (addr, rx)
}

async fn accept_without_response() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = [0u8; 1024];
        let _ = socket.read(&mut buffer).await;
        tokio::time::sleep(Duration::from_secs(30)).await;
    });
    addr
}

fn sse(value: serde_json::Value) -> String {
    format!("data: {value}\n\n")
}

fn model(addr: std::net::SocketAddr) -> OpenAiCompatModel {
    let config = OpenAiCompatConfig::new(format!("http://{addr}/v1"), "test-model")
        .api_key("test-key")
        .header("x-title", "mail-agent-test");
    OpenAiCompatModel::new(config).unwrap()
}

fn request() -> ChatRequest {
    let tool = ToolSpec {
        name: "search_mail".into(),
        description: "Search mail".into(),
        input_schema: json!({
            "type": "object",
            "properties": { "query": { "type": "string" } },
            "required": ["query"]
        }),
        class: agent_api::ToolClass::Read,
        egress: agent_api::Egress::None,
        untrusted_output: true,
    };
    let mut request = ChatRequest::new(vec![
        ChatMessage::user_text("Find the plan"),
        ChatMessage::new(
            Role::Assistant,
            vec![Part::ToolCall(ToolCall::new(
                ToolCallId::parse("call-old"),
                "search_mail",
                json!({ "query": "old" }),
            ))],
        ),
        ChatMessage::new(
            Role::Tool,
            vec![Part::ToolResult {
                call_id: ToolCallId::parse("call-old"),
                name: "search_mail".into(),
                outcome: agent_api::ToolOutcome::ok(
                    &ToolCall::new(ToolCallId::parse("call-old"), "search_mail", json!({})),
                    agent_api::AccountId::parse("acct-a").unwrap(),
                    "{\"hits\":[]}",
                    None,
                    true,
                ),
            }],
        ),
    ]);
    request.system = Some("You are a mail assistant.".into());
    request.tools = vec![tool];
    request.max_tokens = Some(256);
    request
}

#[tokio::test(flavor = "multi_thread")]
async fn streams_text_tool_calls_usage_and_request_headers() {
    let body = [
        sse(json!({"choices":[{"delta":{"content":"Hel"}}]})),
        sse(json!({"choices":[{"delta":{"content":"lo"}}]})),
        sse(json!({"choices":[{"delta":{"reasoning_content":"thinking"}}]})),
        sse(
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call-1","type":"function","function":{"name":"search_mail","arguments":"{\"query\":"}}]}}]}),
        ),
        sse(
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"plan\"}"}}]}}]}),
        ),
        sse(json!({"choices":[{"delta":{},"finish_reason":"tool_calls"}]})),
        sse(json!({"usage":{"prompt_tokens":10,"completion_tokens":5,"cost":0.0012}})),
        "data: [DONE]\n\n".to_string(),
    ];
    let (addr, request_rx) = serve(
        200,
        body.into_iter()
            .map(|chunk| (Duration::ZERO, chunk))
            .collect(),
    )
    .await;
    let model = model(addr);
    let mut events = Vec::new();
    let mut stream = model
        .stream(request(), CancellationToken::new())
        .await
        .unwrap();
    while let Some(event) = stream.next().await {
        events.push(event.unwrap());
    }

    assert!(events.iter().any(|event| matches!(
        event,
        agent_api::ModelEvent::TextDelta { text } if text == "Hel"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        agent_api::ModelEvent::ReasoningDelta { text } if text == "thinking"
    )));
    let call = events
        .iter()
        .find_map(|event| match event {
            agent_api::ModelEvent::ToolCallEnd { call, .. } => Some(call.clone()),
            _ => None,
        })
        .expect("tool call");
    assert_eq!(call.id.as_str(), "call-1");
    assert_eq!(call.name, "search_mail");
    assert_eq!(call.arguments, json!({ "query": "plan" }));
    assert!(events.iter().any(|event| matches!(
        event,
        agent_api::ModelEvent::Usage {
            input_tokens: 10,
            output_tokens: 5,
            cost_micros: 1200
        }
    )));
    assert!(matches!(
        events.last(),
        Some(agent_api::ModelEvent::Done {
            finish: FinishReason::ToolCalls
        })
    ));

    let captured = request_rx.await.unwrap();
    assert!(captured.starts_with("POST /v1/chat/completions"));
    assert!(captured.contains("authorization: Bearer test-key"));
    assert!(captured.contains("x-title: mail-agent-test"));
    assert!(captured.contains("\"role\":\"tool\""));
    assert!(captured.contains("\"tool_call_id\":\"call-old\""));
    assert!(captured.contains("\"tools\""));
    assert!(captured.contains("search_mail"));
}

#[tokio::test(flavor = "multi_thread")]
async fn redaction_happens_before_the_wire_body() {
    let (addr, request_rx) =
        serve(200, vec![(Duration::ZERO, "data: [DONE]\n\n".to_string())]).await;
    let mut request = request();
    request.system = Some("The mailbox password: hunter2".into());
    request.messages.push(ChatMessage::user_text(
        "Card 4111 1111 1111 1111 and token sk-abcdefghijklmnopqrstuvwxyz",
    ));
    let model = RedactingModel::new(model(addr));
    let mut stream = model
        .stream(request, CancellationToken::new())
        .await
        .unwrap();
    while stream.next().await.is_some() {}

    let captured = request_rx.await.unwrap();
    assert!(!captured.contains("hunter2"));
    assert!(!captured.contains("4111 1111 1111 1111"));
    assert!(!captured.contains("sk-abcdefghijklmnopqrstuvwxyz"));
    assert!(captured.contains("[hidden: password]"));
    assert!(captured.contains("[hidden: card number]"));
    assert!(captured.contains("[hidden: token]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn authentication_errors_are_typed() {
    let (addr, _rx) = serve(401, vec![(Duration::ZERO, "unauthorized".into())]).await;
    let model = model(addr);
    let error = match model.stream(request(), CancellationToken::new()).await {
        Ok(_) => panic!("the provider should reject the request"),
        Err(error) => error,
    };
    assert_eq!(error.kind, agent_api::LlmErrorKind::Authentication);
    assert_eq!(error.status, Some(401));
    assert!(!error.retryable);
}

#[tokio::test(flavor = "multi_thread")]
async fn redirects_are_not_followed() {
    let (addr, _rx) = serve_with_headers(
        302,
        vec![(
            "location",
            "http://127.0.0.1:9/v1/chat/completions".to_string(),
        )],
        Vec::new(),
    )
    .await;
    let model = model(addr);
    let error = match model.stream(request(), CancellationToken::new()).await {
        Ok(_) => panic!("a redirect must fail"),
        Err(error) => error,
    };
    assert_eq!(error.kind, agent_api::LlmErrorKind::Other);
    assert_eq!(error.status, Some(302));
    assert!(error.message.contains("redirect"));
}

#[tokio::test(flavor = "multi_thread")]
async fn provider_error_bodies_are_not_surfaced() {
    let secret = "PROMPT-DATA-THAT-MUST-NOT-ESCAPE";
    let (addr, _rx) = serve(500, vec![(Duration::ZERO, secret.to_string())]).await;
    let model = model(addr);
    let error = match model.stream(request(), CancellationToken::new()).await {
        Ok(_) => panic!("a 500 must fail"),
        Err(error) => error,
    };
    assert_eq!(error.kind, agent_api::LlmErrorKind::Provider);
    assert_eq!(error.status, Some(500));
    assert!(error.retryable);
    assert!(!error.message.contains(secret));
    assert!(!error.message.contains("PROMPT"));
}

#[test]
fn endpoint_validation_rejects_unsafe_urls() {
    for config in [
        OpenAiCompatConfig::new("http://example.test/v1", "test-model"),
        OpenAiCompatConfig::new("ftp://127.0.0.1/v1", "test-model"),
        OpenAiCompatConfig::new("file:///tmp/model", "test-model"),
        OpenAiCompatConfig::new("http://user:pass@127.0.0.1:1/v1", "test-model"),
    ] {
        assert!(
            config.validate().is_err(),
            "unsafe endpoint was accepted: {}",
            config.base_url
        );
    }

    assert!(
        OpenAiCompatConfig::new("https://example.test/v1", "test-model")
            .validate()
            .is_ok()
    );
    assert!(
        OpenAiCompatConfig::new("http://127.0.0.1:11434/v1", "test-model")
            .validate()
            .is_ok()
    );
}

#[test]
fn local_only_requires_a_loopback_endpoint() {
    for base_url in [
        "https://example.test/v1",
        "http://192.0.2.10/v1",
        "http://localhost.example.test/v1",
        "http://localhost:11434/v1",
        "http://127.0.0.1:11434/v1?api_key=secret",
    ] {
        assert!(
            OpenAiCompatConfig::local(base_url, "test-model")
                .validate()
                .is_err(),
            "a remote local-only endpoint was accepted: {base_url}"
        );
    }

    for base_url in [
        "http://127.0.0.1:11434/v1",
        "http://127.42.0.9:8080/v1",
        "http://[::1]:11434/v1",
        "https://127.0.0.1/v1",
    ] {
        OpenAiCompatConfig::local(base_url, "test-model")
            .validate()
            .unwrap_or_else(|_| panic!("a loopback endpoint was rejected: {base_url}"));
    }
}

#[test]
fn debug_redacts_key_and_header_values() {
    let config = OpenAiCompatConfig::new("https://example.test/v1", "test-model")
        .api_key("secret-api-key")
        .header("x-token", "secret-header-value");
    let debug = format!("{config:?}");
    assert!(!debug.contains("secret-api-key"));
    assert!(!debug.contains("secret-header-value"));
    assert!(debug.contains("x-token"));
    assert!(debug.contains("redacted"));

    let config =
        OpenAiCompatConfig::new("https://example.test/v1?api_key=secret-query", "test-model");
    let debug = format!("{config:?}");
    assert!(!debug.contains("secret-query"));
}

#[test]
fn local_only_rejects_an_injected_client() {
    let config = OpenAiCompatConfig::local("http://127.0.0.1:11434/v1", "test-model");
    let error = OpenAiCompatModel::with_client(config, reqwest::Client::new())
        .expect_err("an injected client cannot prove that proxies are disabled");
    assert_eq!(error.kind, agent_api::LlmErrorKind::InvalidRequest);
}

#[test]
fn model_debug_redacts_parsed_query() {
    let config =
        OpenAiCompatConfig::new("https://example.test/v1?api_key=secret-query", "test-model");
    let model = OpenAiCompatModel::new(config).unwrap();
    let debug = format!("{model:?}");
    assert!(!debug.contains("secret-query"));
    assert!(!debug.contains("api_key="));
    assert!(!debug.contains('?'));
}

#[test]
fn local_presets_are_local_only() {
    assert!(OpenAiCompatConfig::ollama("qwen3").local_only);
    assert!(OpenAiCompatConfig::lm_studio("local-model").local_only);
    assert!(OpenAiCompatConfig::local("http://127.0.0.1:8000/v1", "m").local_only);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_drops_the_stream_promptly() {
    let (addr, _rx) = serve(
        200,
        vec![(
            Duration::from_secs(5),
            sse(json!({"choices":[{"delta":{"content":"late"}}]})),
        )],
    )
    .await;
    let model = model(addr);
    let cancel = CancellationToken::new();
    let mut stream = model.stream(request(), cancel.clone()).await.unwrap();
    let task = tokio::spawn(async move {
        let mut events = Vec::new();
        while let Some(event) = stream.next().await {
            events.push(event);
        }
        events
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    cancel.cancel();
    let events = tokio::time::timeout(Duration::from_secs(2), task)
        .await
        .expect("cancel")
        .unwrap();
    assert!(events.iter().any(|event| matches!(
        event,
        Err(error) if error.kind == agent_api::LlmErrorKind::Cancelled
    )));
}

#[tokio::test(flavor = "multi_thread")]
async fn cancellation_stops_waiting_for_headers() {
    let addr = accept_without_response().await;
    let model = model(addr);
    let cancel = CancellationToken::new();
    let task_cancel = cancel.clone();
    let task = tokio::spawn(async move { model.stream(request(), task_cancel).await.map(|_| ()) });

    tokio::time::sleep(Duration::from_millis(50)).await;
    cancel.cancel();
    let result = match tokio::time::timeout(Duration::from_secs(2), task).await {
        Ok(joined) => joined.unwrap(),
        Err(_) => panic!("cancel did not abort the header wait"),
    };
    assert!(matches!(
        result,
        Err(error) if error.kind == agent_api::LlmErrorKind::Cancelled
    ));
}
