//! Codex subscription transport. Production endpoints are not configurable.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::Duration,
};

use agent_api::{
    ChatModel, ChatRequest, FinishReason, LlmError, LlmErrorKind, ModelEvent, ModelInfo, Part,
    Role, ToolCall, ToolCallId,
};
use async_trait::async_trait;
use futures::{StreamExt, stream::BoxStream};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::{
    ConnectionReport, ModelSummary,
    auth::codex::{Sessions, authorize_again, permanently_rejected, protocol::*},
    http::{MAX_AUTH_BODY, MAX_METADATA_BODY, map_reqwest_error, map_status, read_bounded},
};

const MAX_EVENT: usize = 1024 * 1024;
const MAX_STREAM: usize = 16 * 1024 * 1024;

pub struct CodexModel {
    info: ModelInfo,
    sessions: Arc<Sessions>,
    login: String,
    client: reqwest::Client,
    backend: String,
}

impl CodexModel {
    pub fn new(id: String, sessions: Arc<Sessions>) -> Result<Self, LlmError> {
        Ok(Self {
            info: ModelInfo {
                id,
                provider: "codex".into(),
                supports_reasoning: true,
                ..ModelInfo::default()
            },
            login: sessions.login()?,
            sessions,
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .connect_timeout(Duration::from_secs(10))
                .read_timeout(Duration::from_secs(45))
                .timeout(Duration::from_secs(180))
                .build()
                .map_err(map_reqwest_error)?,
            backend: BACKEND.into(),
        })
    }

    /// Record the model's window from its catalog entry. Zero stays "unknown".
    pub fn with_context_window(mut self, window: Option<u32>) -> Self {
        self.info.context_window = window.unwrap_or(0);
        self
    }

    async fn authenticated(
        &self,
        request: impl Fn() -> reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, LlmError> {
        let mut access = self.sessions.access(&self.login, None).await?;
        let mut response = access
            .apply(request())
            .send()
            .await
            .map_err(map_reqwest_error)?;
        if response.status().as_u16() == 401 {
            drop(response);
            access = self.sessions.access(&self.login, Some(access)).await?;
            response = access
                .apply(request())
                .send()
                .await
                .map_err(map_reqwest_error)?;
            if response.status().as_u16() == 401 {
                if let Ok(body) = read_bounded(response, MAX_AUTH_BODY).await
                    && let Ok(value) = serde_json::from_slice(&body)
                    && permanently_rejected(&value)
                {
                    self.sessions.reject(&access).await?;
                }
                return Err(authorize_again());
            }
        }
        if !response.status().is_success() {
            return Err(map_status(response.status().as_u16()));
        }
        Ok(response)
    }

    fn headers(request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
            .header("originator", ORIGINATOR)
            .header("version", CLIENT_VERSION)
    }

    pub async fn list_models(&self) -> Result<Vec<ModelSummary>, LlmError> {
        let response = self
            .authenticated(|| {
                Self::headers(self.client.get(format!(
                    "{}/models?client_version={CLIENT_VERSION}",
                    self.backend
                )))
            })
            .await?;
        let body = read_bounded(response, MAX_METADATA_BODY).await?;
        let value: Value = serde_json::from_slice(&body).map_err(|_| invalid_stream())?;
        let models = catalog(&value);
        if models.is_empty() {
            return Err(LlmError::new(
                LlmErrorKind::Provider,
                "Codex returned no visible models. Your plan may not include them, or the backend may have changed.",
            ));
        }
        Ok(models)
    }

    pub async fn test_connection(&self) -> Result<ConnectionReport, LlmError> {
        crate::catalog::test_connection(self).await
    }
}

#[async_trait]
impl ChatModel for CodexModel {
    fn info(&self) -> &ModelInfo {
        &self.info
    }

    async fn stream(
        &self,
        request: ChatRequest,
        cancel: CancellationToken,
    ) -> Result<BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError> {
        let body = request_body(&self.info.id, &request);
        let response = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(cancelled()),
            response = self.authenticated(|| Self::headers(self.client.post(format!("{}/responses", self.backend)))
                .header("OpenAI-Beta", "responses=experimental").header("Accept", "text/event-stream").json(&body)) => response?,
        };
        Ok(Box::pin(async_stream::try_stream! {
            let mut chunks = response.bytes_stream();
            let mut frame = Frame::default();
            let mut decoder = Decoder::default();
            let mut total = 0usize;
            'response: loop {
                let chunk = tokio::select! {
                    biased;
                    _ = cancel.cancelled() => Err(cancelled()),
                    chunk = chunks.next() => chunk.ok_or_else(invalid_stream).and_then(|chunk| chunk.map_err(map_reqwest_error)),
                }?;
                total = total.saturating_add(chunk.len());
                if total > MAX_STREAM { Err(invalid_stream())?; }
                // Frame the bytes before UTF-8 decoding; network chunks can split
                // both a CRLF and a multi-byte character.
                for piece in chunk.split_inclusive(|byte| *byte == b'\n') {
                    if let Some(data) = frame.push(piece)? {
                        let event: Value = serde_json::from_slice(&data).map_err(|_| invalid_stream())?;
                        for item in decoder.event(&event)? {
                            let done = matches!(item, ModelEvent::Done { .. });
                            yield item;
                            if done { break 'response; }
                        }
                    }
                }
            }
        }))
    }
}

fn request_body(model: &str, request: &ChatRequest) -> Value {
    let mut instructions = request.system.clone().into_iter().collect::<Vec<_>>();
    let mut input = Vec::new();
    for msg in &request.messages {
        let role = match msg.role {
            Role::System => {
                instructions.extend(
                    msg.parts
                        .iter()
                        .filter_map(Part::as_text)
                        .map(str::to_owned),
                );
                continue;
            }
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::Tool => "tool",
        };
        let mut text = String::new();
        let flush = |input: &mut Vec<_>, text: &mut String| {
            if !text.is_empty() && role != "tool" {
                input.push(json!({"type":"message", "role":role, "content":[{
                    "type": if role == "assistant" {"output_text"} else {"input_text"},
                    "text": std::mem::take(text)
                }]}));
            }
        };
        for part in &msg.parts {
            match part {
                Part::Text { text: part } => text.push_str(part),
                Part::ToolCall(call) if msg.role == Role::Assistant => {
                    flush(&mut input, &mut text);
                    input.push(json!({"type":"function_call", "call_id":call.id.as_str(), "name":call.name, "arguments":call.arguments.to_string()}));
                }
                Part::ToolResult {
                    call_id, outcome, ..
                } if msg.role == Role::Tool => {
                    input.push(json!({"type":"function_call_output", "call_id":call_id.as_str(), "output":outcome.content}));
                }
                _ => {}
            }
        }
        flush(&mut input, &mut text);
    }
    let tools: Vec<_> = request.tools.iter().map(|tool| json!({
        "type":"function", "name":tool.name, "description":tool.description, "parameters":tool.input_schema, "strict":false,
    })).collect();
    let instructions = instructions.join("\n\n");
    json!({"model":model, "instructions":if instructions.trim().is_empty() { "You are a helpful assistant." } else { &instructions },
        "input":input, "tools":tools, "tool_choice":crate::openai_compat::tool_choice_name(request.tool_choice),
        "parallel_tool_calls":true, "store":false, "stream":true})
}

fn catalog(value: &Value) -> Vec<ModelSummary> {
    let clean = |s: &str| {
        s.chars()
            .filter(|c| !c.is_control())
            .take(500)
            .collect::<String>()
            .trim()
            .to_owned()
    };
    let mut seen = BTreeSet::new();
    value["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            if !matches!(item["visibility"].as_str(), None | Some("list")) {
                return None;
            }
            let id = item["slug"].as_str().or_else(|| item["id"].as_str())?;
            if id.trim() != id
                || id.is_empty()
                || id.len() > 200
                || id.chars().any(char::is_control)
                || !seen.insert(id)
            {
                return None;
            }
            Some(ModelSummary {
                id: id.into(),
                name: item["display_name"]
                    .as_str()
                    .map(clean)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| id.into()),
                description: item["description"]
                    .as_str()
                    .map(clean)
                    .filter(|s| !s.is_empty()),
                context_window: item["context_window"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok()),
                tools: item["supports_tools"].as_bool().unwrap_or(true),
            })
        })
        .take(500)
        .collect()
}

#[derive(Default)]
struct Frame {
    line: Vec<u8>,
    data: Vec<u8>,
}

impl Frame {
    fn push(&mut self, piece: &[u8]) -> Result<Option<Vec<u8>>, LlmError> {
        if self.line.len() + self.data.len() + piece.len() > MAX_EVENT {
            return Err(invalid_stream());
        }
        self.line.extend_from_slice(piece);
        if piece.last() != Some(&b'\n') {
            return Ok(None);
        }
        let line = self.line.strip_suffix(b"\n").expect("terminated line");
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let event = if line.is_empty() && !self.data.is_empty() {
            Some(std::mem::take(&mut self.data))
        } else {
            if let Some(data) = line.strip_prefix(b"data:") {
                if !self.data.is_empty() {
                    self.data.push(b'\n');
                }
                self.data
                    .extend_from_slice(data.strip_prefix(b" ").unwrap_or(data));
            }
            None
        };
        self.line.clear();
        Ok(event)
    }
}

struct Call {
    item: String,
    id: ToolCallId,
    name: String,
    args: String,
    ended: bool,
}

#[derive(Default)]
struct Decoder {
    calls: BTreeMap<u32, Call>,
}

impl Decoder {
    fn event(&mut self, event: &Value) -> Result<Vec<ModelEvent>, LlmError> {
        let str_at = |key| event[key].as_str().ok_or_else(invalid_stream);
        let index = || {
            event["output_index"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(invalid_stream)
        };
        let mut events = Vec::new();
        match str_at("type")? {
            "response.output_text.delta" => events.push(ModelEvent::TextDelta {
                text: str_at("delta")?.into(),
            }),
            "response.reasoning_summary_text.delta" => events.push(ModelEvent::ReasoningDelta {
                text: str_at("delta")?.into(),
            }),
            "response.output_item.added" | "response.output_item.done"
                if event["item"]["type"] == "function_call" =>
            {
                let idx = index()?;
                let item = &event["item"];
                let id = ToolCallId::parse(
                    item["call_id"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .ok_or_else(invalid_stream)?,
                );
                let item_id = item["id"].as_str().ok_or_else(invalid_stream)?;
                let name = item["name"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(invalid_stream)?;
                let done = event["type"] == "response.output_item.done";
                if !self.calls.contains_key(&idx) {
                    self.calls.insert(
                        idx,
                        Call {
                            item: item_id.into(),
                            id: id.clone(),
                            name: name.into(),
                            args: item["arguments"].as_str().unwrap_or_default().into(),
                            ended: false,
                        },
                    );
                    events.push(ModelEvent::ToolCallStart {
                        index: idx,
                        id: id.clone(),
                        name: name.into(),
                    });
                }
                let call = self.calls.get_mut(&idx).expect("announced call");
                if call.item != item_id || call.id != id || call.name != name || call.ended {
                    return Err(invalid_stream());
                }
                if done {
                    let args = item["arguments"].as_str().unwrap_or(&call.args);
                    let arguments =
                        serde_json::from_str(args).unwrap_or_else(|_| Value::String(args.into()));
                    call.ended = true;
                    events.push(ModelEvent::ToolCallEnd {
                        index: idx,
                        call: ToolCall::new(id, name, arguments),
                    });
                }
            }
            "response.function_call_arguments.delta" | "response.function_call_arguments.done" => {
                let idx = index()?;
                let call = self
                    .calls
                    .get_mut(&idx)
                    .filter(|call| {
                        !call.ended && Some(call.item.as_str()) == event["item_id"].as_str()
                    })
                    .ok_or_else(invalid_stream)?;
                if event["type"] == "response.function_call_arguments.done" {
                    call.args = str_at("arguments")?.into();
                } else {
                    let delta = str_at("delta")?;
                    call.args.push_str(delta);
                    events.push(ModelEvent::ToolCallArgs {
                        index: idx,
                        delta: delta.into(),
                    });
                }
                if call.args.len() > MAX_EVENT {
                    return Err(invalid_stream());
                }
            }
            kind @ ("response.completed" | "response.incomplete") => {
                if self.calls.values().any(|call| !call.ended) {
                    return Err(invalid_stream());
                }
                let usage = &event["response"]["usage"];
                if let (Some(input_tokens), Some(output_tokens)) = (
                    usage["input_tokens"].as_u64(),
                    usage["output_tokens"].as_u64(),
                ) {
                    events.push(ModelEvent::Usage {
                        input_tokens,
                        output_tokens,
                        cost_micros: 0,
                    });
                }
                let finish = if kind == "response.incomplete" {
                    match event["response"]["incomplete_details"]["reason"].as_str() {
                        Some("max_output_tokens") => FinishReason::Length,
                        Some("content_filter") => FinishReason::ContentFilter,
                        _ => return Err(invalid_stream()),
                    }
                } else if self.calls.is_empty() {
                    FinishReason::Stop
                } else {
                    FinishReason::ToolCalls
                };
                events.push(ModelEvent::Done { finish });
            }
            "response.failed" | "error" => {
                return Err(LlmError::new(
                    LlmErrorKind::Provider,
                    "Codex could not complete the response.",
                ));
            }
            _ => {}
        }
        Ok(events)
    }
}

fn invalid_stream() -> LlmError {
    LlmError::new(
        LlmErrorKind::Provider,
        "Codex returned an invalid or incomplete response.",
    )
}
fn cancelled() -> LlmError {
    LlmError::new(LlmErrorKind::Cancelled, "The request was cancelled.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth::codex::tests::{seed, sessions, token_response},
        mock_http::serve,
    };
    use agent_api::{ChatMessage, ToolOutcome};

    fn response() -> String {
        [
            json!({"type":"response.reasoning_summary_text.delta","delta":"Looking"}),
            json!({"type":"response.output_text.delta","delta":"سلام"}),
            json!({"type":"response.output_item.added","output_index":2,"item":{"type":"function_call","id":"fc_a","call_id":"call_a","name":"search","arguments":""}}),
            json!({"type":"response.output_item.added","output_index":3,"item":{"type":"function_call","id":"fc_b","call_id":"call_b","name":"list","arguments":""}}),
            json!({"type":"response.function_call_arguments.delta","output_index":2,"item_id":"fc_a","delta":"{\"a\":"}),
            json!({"type":"response.function_call_arguments.delta","output_index":3,"item_id":"fc_b","delta":"{}"}),
            json!({"type":"response.function_call_arguments.delta","output_index":2,"item_id":"fc_a","delta":"1}"}),
            json!({"type":"response.output_item.done","output_index":3,"item":{"type":"function_call","id":"fc_b","call_id":"call_b","name":"list","arguments":"{}"}}),
            json!({"type":"response.output_item.done","output_index":2,"item":{"type":"function_call","id":"fc_a","call_id":"call_a","name":"search","arguments":"{\"a\":1}"}}),
            json!({"type":"response.completed","response":{"usage":{"input_tokens":20,"output_tokens":9}}}),
        ].into_iter().map(|event| format!("data: {event}\r\n\r\n")).collect()
    }

    #[test]
    fn frames_utf8_and_crlf_even_when_every_byte_arrives_separately() {
        let mut frame = Frame::default();
        let frames: Vec<_> = response()
            .as_bytes()
            .iter()
            .filter_map(|b| frame.push(&[*b]).unwrap())
            .collect();
        assert_eq!(frames.len(), 10);
        let text: Value = serde_json::from_slice(&frames[1]).unwrap();
        assert_eq!(text["delta"], "سلام");
    }

    #[tokio::test]
    async fn uses_responses_contract_and_streams_parallel_calls_after_one_unauthorized_retry() {
        let (issuer, auth_requests) = serve(vec![(
            200,
            token_response("rotated-access", "rotated-refresh", 3600).to_string(),
        )])
        .await;
        let (backend, requests) = serve(vec![(401, "{}".into()), (200, response())]).await;
        let sessions = sessions(issuer);
        seed(&sessions, 3600).await;
        let mut model = CodexModel::new("model-test".into(), sessions).unwrap();
        model.backend = backend;
        let mut request = ChatRequest::new(vec![ChatMessage::user_text("hello")])
            .system("top-level instructions");
        request.temperature = Some(0.1);
        request.max_tokens = Some(64);
        let call = ToolCall::new(
            ToolCallId::parse("call_previous"),
            "search",
            json!({"query":"foo"}),
        );
        request.messages.push(ChatMessage::new(
            Role::Assistant,
            vec![Part::ToolCall(call.clone())],
        ));
        request.messages.push(ChatMessage::new(
            Role::Tool,
            vec![Part::ToolResult {
                call_id: call.id.clone(),
                name: call.name.clone(),
                outcome: ToolOutcome::ok(
                    &call,
                    agent_api::AccountId::parse("test-account").unwrap(),
                    "[]",
                    None,
                    false,
                ),
            }],
        ));
        let events: Vec<_> = model
            .stream(request, CancellationToken::new())
            .await
            .unwrap()
            .collect()
            .await;
        let events: Vec<_> = events.into_iter().collect::<Result<_, _>>().unwrap();
        assert!(events.contains(&ModelEvent::TextDelta {
            text: "سلام".into()
        }));
        assert!(events.contains(&ModelEvent::ReasoningDelta {
            text: "Looking".into()
        }));
        assert!(events.contains(&ModelEvent::ToolCallArgs {
            index: 2,
            delta: "1}".into()
        }));
        for (index, id, name, args) in [
            (2, "call_a", "search", json!({"a":1})),
            (3, "call_b", "list", json!({})),
        ] {
            assert!(events.contains(&ModelEvent::ToolCallEnd {
                index,
                call: ToolCall::new(ToolCallId::parse(id), name, args)
            }));
        }
        assert!(events.contains(&ModelEvent::Usage {
            input_tokens: 20,
            output_tokens: 9,
            cost_micros: 0
        }));
        assert_eq!(
            events.last(),
            Some(&ModelEvent::Done {
                finish: FinishReason::ToolCalls
            })
        );
        let requests = requests.await.unwrap();
        for (request, access) in requests.iter().zip(["old-access", "rotated-access"]) {
            let (headers, body) = request.split_once("\r\n\r\n").unwrap();
            assert!(headers.starts_with("POST /responses HTTP/1.1"));
            assert!(headers.contains(&format!("authorization: Bearer {access}")));
            assert!(headers.contains("chatgpt-account-id: test-account"));
            assert!(headers.contains("accept: text/event-stream"));
            assert!(!headers.contains("old-refresh"));
            let body: Value = serde_json::from_str(body).unwrap();
            assert_eq!(body["instructions"], "top-level instructions");
            assert_eq!(body["input"][1]["call_id"], "call_previous");
            assert_eq!(body["input"][2]["type"], "function_call_output");
            assert_eq!(body["input"][2]["output"], "[]");
            assert_eq!(body["store"], false);
            assert_eq!(body["stream"], true);
            assert!(body.get("temperature").is_none());
            assert!(body.get("max_output_tokens").is_none());
        }
        assert!(auth_requests.await.unwrap()[0].contains("refresh_token=old-refresh"));
    }

    #[tokio::test]
    async fn catalog_filters_hidden_models_and_stream_eof_is_not_success() {
        let (backend, requests) = serve(vec![
            (200, json!({"models":[{"slug":"shown","display_name":"Shown","visibility":"list"},{"slug":"hidden","visibility":"hide"}]}).to_string()),
            (200, "data: {\"type\":\"response.created\"}\n\n".into()),
        ]).await;
        let sessions = sessions("http://127.0.0.1:1".into());
        seed(&sessions, 3600).await;
        let mut model = CodexModel::new("shown".into(), sessions).unwrap();
        model.backend = backend;
        let catalog = model.list_models().await.unwrap();
        assert_eq!(
            catalog.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["shown"]
        );
        let mut stream = model
            .stream(ChatRequest::default(), CancellationToken::new())
            .await
            .unwrap();
        assert!(stream.next().await.unwrap().is_err());
        assert!(stream.next().await.is_none());
        assert!(
            requests.await.unwrap()[0]
                .starts_with(&format!("GET /models?client_version={CLIENT_VERSION} "))
        );
    }
}
