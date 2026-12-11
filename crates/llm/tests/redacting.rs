//! The redaction decorator must catch every model-facing string.

use std::sync::{Arc, Mutex};

use agent_api::{
    AccountId, ChatMessage, ChatModel, ChatRequest, LlmError, ModelEvent, ModelInfo, Part,
    ProviderBlob, Role, ToolCall, ToolCallId, ToolOutcome,
};
use async_trait::async_trait;
use futures::{StreamExt, stream::BoxStream};
use mail_agent_llm::RedactingModel;
use serde_json::json;
use tokio_util::sync::CancellationToken;

#[derive(Debug)]
struct RecordingModel {
    info: ModelInfo,
    seen: Arc<Mutex<Vec<ChatRequest>>>,
}

#[async_trait]
impl ChatModel for RecordingModel {
    fn info(&self) -> &ModelInfo {
        &self.info
    }

    async fn stream(
        &self,
        request: ChatRequest,
        _cancel: CancellationToken,
    ) -> Result<BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError> {
        self.seen.lock().unwrap().push(request);
        Ok(Box::pin(futures::stream::empty()))
    }
}

fn recorder() -> (RecordingModel, Arc<Mutex<Vec<ChatRequest>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    (
        RecordingModel {
            info: ModelInfo {
                id: "test-model".into(),
                provider: "test".into(),
                context_window: 8_192,
                max_output_tokens: 1_024,
                supports_tools: true,
                supports_reasoning: false,
                supports_vision: false,
                input_cost_per_million_micros: None,
                output_cost_per_million_micros: None,
            },
            seen: seen.clone(),
        },
        seen,
    )
}

fn seeded_request() -> ChatRequest {
    let call = ToolCall::new(
        ToolCallId::parse("call-1"),
        "search_mail",
        json!({
            "query": "https://example.test/?token=abc123",
            "nested": ["ghp_abcdefghijklmnopqrstuvwxyz1234"],
        }),
    );
    let mut request = ChatRequest::new(vec![
        ChatMessage::new(
            Role::User,
            vec![
                Part::text("The card is 4111 1111 1111 1111, password: hunter2"),
                Part::Provider(ProviderBlob {
                    provider: "test".into(),
                    version: 1,
                    data: b"password: opaque-secret".to_vec(),
                }),
            ],
        ),
        ChatMessage::new(
            Role::Assistant,
            vec![
                Part::Reasoning {
                    text: "checking the plan".into(),
                    signature: Some("password: signature-secret".into()),
                },
                Part::ToolCall(call.clone()),
            ],
        ),
        ChatMessage::new(
            Role::Tool,
            vec![Part::ToolResult {
                call_id: call.id.clone(),
                name: call.name.clone(),
                outcome: ToolOutcome::ok(
                    &call,
                    AccountId::parse("acct-a").unwrap(),
                    "-----BEGIN OPENSSH PRIVATE KEY-----\nMIIEowIBAAKCAQEA\n-----END OPENSSH PRIVATE KEY-----",
                    Some(json!({
                        "key": "AKIAIOSFODNN7EXAMPLE",
                        "password: structured-key-secret": 3,
                    })),
                    true,
                ),
            }],
        ),
    ]);
    request.system = Some("Key sk-abcdefghijklmnopqrstuvwxyz for the mailbox.".into());
    request
        .metadata
        .insert("trace".into(), "password: metadata-secret".into());
    request
}

async fn drain(model: &impl ChatModel, request: ChatRequest) {
    let mut stream = model
        .stream(request, CancellationToken::new())
        .await
        .expect("stream");
    while stream.next().await.is_some() {}
}

#[tokio::test]
async fn the_inner_model_never_sees_a_secret() {
    let (model, seen) = recorder();
    drain(&RedactingModel::new(model), seeded_request()).await;

    let requests = seen.lock().unwrap();
    let request = requests.first().expect("recorded request");
    let serialized = serde_json::to_string(request).unwrap();

    for secret in [
        "hunter2",
        "sk-abcdefghijklmnopqrstuvwxyz",
        "ghp_abcdefghijklmnopqrstuvwxyz1234",
        "AKIAIOSFODNN7EXAMPLE",
        "MIIEowIBAAKCAQEA",
        "4111 1111 1111 1111",
        "opaque-secret",
        "signature-secret",
        "metadata-secret",
        "structured-key-secret",
    ] {
        assert!(
            !serialized.contains(secret),
            "{secret} reached the inner model"
        );
    }
    assert!(serialized.contains("[hidden: password]"));
    assert!(serialized.contains("[hidden: token]"));
    assert!(serialized.contains("[hidden: private key]"));
    assert!(serialized.contains("[hidden: card number]"));
    assert!(serialized.contains("[hidden: credential]"));
    // Opaque provider parts are removed rather than sent uninspected.
    assert!(
        request
            .messages
            .iter()
            .flat_map(|message| &message.parts)
            .all(|part| !matches!(part, Part::Provider(_)))
    );
    assert_eq!(request.messages[2].parts.len(), 1);
}

#[tokio::test]
async fn disabled_passes_the_request_through_unchanged() {
    let (model, seen) = recorder();
    let original = seeded_request();
    drain(&RedactingModel::disabled(model), original.clone()).await;

    let requests = seen.lock().unwrap();
    assert_eq!(requests.first(), Some(&original));
}

#[tokio::test]
async fn one_redactor_spans_the_whole_request() {
    let (model, seen) = recorder();
    let request = ChatRequest::new(vec![
        ChatMessage::user_text("first password: alpha-one"),
        ChatMessage::user_text("second password: beta-two"),
        ChatMessage::user_text("again the first: password: alpha-one"),
    ]);
    drain(&RedactingModel::new(model), request).await;

    let requests = seen.lock().unwrap();
    let serialized = serde_json::to_string(&requests[0]).unwrap();
    assert!(serialized.contains("password: [hidden: password]"));
    assert!(serialized.contains("password: [hidden: password #2]"));
    assert!(!serialized.contains("alpha-one"));
    assert!(!serialized.contains("beta-two"));
}

#[tokio::test]
async fn info_and_enabled_state_delegate() {
    let (model, _seen) = recorder();
    let redacting = RedactingModel::new(model);
    assert!(redacting.enabled());
    assert_eq!(redacting.info().id, "test-model");
    assert!(!redacting.with_enabled(false).enabled());
}
