//! An OpenAI Chat Completions client.
//!
//! The same wire speaks OpenRouter, Ollama, LM Studio, vLLM and other
//! compatible servers through a base URL. It is deliberately our own small
//! implementation so the engine never sees a provider type.

use std::collections::BTreeMap;

use agent_api::{
    ChatMessage, ChatModel, ChatRequest, FinishReason, LlmError, LlmErrorKind, ModelEvent,
    ModelInfo, Part, Role, ToolCall, ToolCallId, ToolChoice, ToolSpec,
};
use async_trait::async_trait;
use futures::{StreamExt, stream::BoxStream};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::config::{OpenAiCompatConfig, redacted_url};

/// The OpenAI-compatible model.
#[derive(Clone)]
pub struct OpenAiCompatModel {
    client: reqwest::Client,
    endpoint: reqwest::Url,
    config: OpenAiCompatConfig,
    info: ModelInfo,
}

impl std::fmt::Debug for OpenAiCompatModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OpenAiCompatModel")
            .field("config", &self.config)
            // The parsed URL can carry a gateway key in its query.
            .field("endpoint", &redacted_url(self.endpoint.as_str()))
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

impl OpenAiCompatModel {
    /// Build a client from `config`.
    ///
    /// Redirects are never followed. In local-only mode the client also
    /// bypasses every proxy, so an on-device model cannot leak prompts through
    /// a system proxy.
    pub fn new(config: OpenAiCompatConfig) -> Result<Self, LlmError> {
        let mut builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(config.connect_timeout)
            .read_timeout(config.read_timeout);
        if config.local_only {
            builder = builder.no_proxy();
        }
        let client = builder.build().map_err(|_| {
            LlmError::new(
                LlmErrorKind::Network,
                "could not build the provider HTTP client",
            )
        })?;
        Self::build(config, client)
    }

    /// Inject a preconfigured HTTP client for a non-local provider.
    ///
    /// The caller owns the transport policy. The supplied client must not
    /// follow redirects; the adapter rejects redirect responses but cannot
    /// undo a redirect that a custom client already followed. Local-only
    /// configs are rejected here because the adapter cannot prove that an
    /// injected client bypasses proxies; use [`OpenAiCompatModel::new`].
    pub fn with_client(
        config: OpenAiCompatConfig,
        client: reqwest::Client,
    ) -> Result<Self, LlmError> {
        if config.local_only {
            return Err(LlmError::new(
                LlmErrorKind::InvalidRequest,
                "local-only mode requires the adapter-built HTTP client",
            ));
        }
        Self::build(config, client)
    }

    fn build(config: OpenAiCompatConfig, client: reqwest::Client) -> Result<Self, LlmError> {
        if config.model.trim().is_empty() {
            return Err(LlmError::new(
                LlmErrorKind::InvalidRequest,
                "a model id is required",
            ));
        }
        let endpoint = config.validated_endpoint()?;
        let info = config.model_info();
        Ok(Self {
            client,
            endpoint,
            config,
            info,
        })
    }

    pub fn config(&self) -> &OpenAiCompatConfig {
        &self.config
    }

    async fn send(&self, request: ChatRequest) -> Result<reqwest::Response, LlmError> {
        let body = build_body(&self.config, &request);
        let mut builder = self
            .client
            .post(self.endpoint.clone())
            .header("content-type", "application/json")
            .json(&body);
        if let Some(key) = &self.config.api_key
            && !key.is_empty()
        {
            builder = builder.header("authorization", format!("Bearer {key}"));
        }
        for (name, value) in &self.config.headers {
            builder = builder.header(name, value);
        }
        let response = builder.send().await.map_err(map_reqwest_error)?;
        let status = response.status();
        if status.is_redirection() {
            return Err(
                LlmError::new(LlmErrorKind::Other, "provider redirects are not followed")
                    .status(status.as_u16()),
            );
        }
        if !status.is_success() {
            // Never read or surface the provider body: it can contain the
            // prompt, the completion, account data or the request id.
            return Err(map_status(status.as_u16()));
        }
        Ok(response)
    }
}

#[async_trait]
impl ChatModel for OpenAiCompatModel {
    fn info(&self) -> &ModelInfo {
        &self.info
    }

    async fn stream(
        &self,
        request: ChatRequest,
        cancel: CancellationToken,
    ) -> Result<BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError> {
        if cancel.is_cancelled() {
            return Err(LlmError::new(
                LlmErrorKind::Cancelled,
                "the request was cancelled",
            ));
        }
        // Waiting for response headers must not ignore cancellation.
        let response = tokio::select! {
            _ = cancel.cancelled() => {
                return Err(LlmError::new(
                    LlmErrorKind::Cancelled,
                    "the request was cancelled",
                ));
            }
            response = self.send(request) => response?,
        };
        let stream = async_stream::stream! {
            let mut buffer = String::new();
            let chunks = response.bytes_stream();
            futures::pin_mut!(chunks);
            let mut calls: BTreeMap<u32, Acc> = BTreeMap::new();
            let mut finish: Option<FinishReason> = None;
            let mut sent_usage = false;

            loop {
                tokio::select! {
                    _ = cancel.cancelled() => {
                        yield Err(LlmError::new(LlmErrorKind::Cancelled, "the request was cancelled"));
                        return;
                    }
                    chunk = chunks.next() => {
                        match chunk {
                            None => break,
                            Some(Err(error)) => {
                                yield Err(map_reqwest_error(error));
                                return;
                            }
                            Some(Ok(bytes)) => {
                                buffer.push_str(&String::from_utf8_lossy(&bytes).replace("\r\n", "\n"));
                            }
                        }
                    }
                }

                while let Some(position) = buffer.find("\n\n") {
                    let event: String = buffer.drain(..position + 2).collect();
                    for line in event.lines() {
                        let Some(data) = line.strip_prefix("data:") else {
                            continue;
                        };
                        let data = data.trim();
                        if data.is_empty() {
                            continue;
                        }
                        if data == "[DONE]" {
                            for (index, acc) in calls.iter_mut() {
                                if acc.ended || acc.name.is_empty() {
                                    continue;
                                }
                                if !acc.started {
                                    let id = acc.id.clone().unwrap_or_else(ToolCallId::new);
                                    let name = acc.name.clone();
                                    acc.id = Some(id.clone());
                                    acc.started = true;
                                    yield Ok(ModelEvent::ToolCallStart { index: *index, id, name });
                                }
                                let arguments = serde_json::from_str(&acc.args)
                                    .unwrap_or_else(|_| Value::String(acc.args.clone()));
                                let call = ToolCall::new(
                                    acc.id.clone().unwrap_or_else(ToolCallId::new),
                                    acc.name.clone(),
                                    arguments,
                                );
                                acc.ended = true;
                                yield Ok(ModelEvent::ToolCallEnd { index: *index, call });
                            }
                            let finish = finish.take().unwrap_or(if calls.is_empty() {
                                FinishReason::Stop
                            } else {
                                FinishReason::ToolCalls
                            });
                            yield Ok(ModelEvent::Done { finish });
                            return;
                        }
                        let value: Value = match serde_json::from_str(data) {
                            Ok(value) => value,
                            Err(_) => {
                                yield Err(LlmError::new(
                                    LlmErrorKind::Provider,
                                    "provider returned a malformed stream",
                                ));
                                return;
                            }
                        };
                        if value.get("error").is_some() {
                            // The provider's error object is untrusted response
                            // data and may echo the prompt, so keep only a safe
                            // typed message.
                            yield Err(LlmError::new(
                                LlmErrorKind::Provider,
                                "the provider reported an error",
                            ));
                            return;
                        }
                        if !sent_usage
                            && let Some(usage) = value.get("usage").filter(|usage| !usage.is_null())
                        {
                            sent_usage = true;
                            yield Ok(ModelEvent::Usage {
                                input_tokens: usage
                                    .get("prompt_tokens")
                                    .or_else(|| usage.get("input_tokens"))
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0),
                                output_tokens: usage
                                    .get("completion_tokens")
                                    .or_else(|| usage.get("output_tokens"))
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0),
                                cost_micros: usage
                                    .get("cost")
                                    .or_else(|| usage.get("total_cost"))
                                    .and_then(Value::as_f64)
                                    .map(|cost| (cost * 1_000_000.0).round() as u64)
                                    .unwrap_or(0),
                            });
                        }
                        let Some(choices) = value.get("choices").and_then(Value::as_array) else {
                            continue;
                        };
                        for choice in choices {
                            let delta = choice.get("delta").unwrap_or(&Value::Null);
                            if let Some(text) = delta.get("content").and_then(text_value)
                                && !text.is_empty()
                            {
                                yield Ok(ModelEvent::TextDelta { text });
                            }
                            if let Some(text) = delta
                                .get("reasoning_content")
                                .or_else(|| delta.get("reasoning"))
                                .and_then(text_value)
                                && !text.is_empty()
                            {
                                yield Ok(ModelEvent::ReasoningDelta { text });
                            }
                            if let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) {
                                for tool_call in tool_calls {
                                    let index = tool_call
                                        .get("index")
                                        .and_then(Value::as_u64)
                                        .unwrap_or(0) as u32;
                                    let entry = calls.entry(index).or_default();
                                    if let Some(id) = tool_call.get("id").and_then(Value::as_str)
                                        && !id.is_empty()
                                    {
                                        entry.id = Some(ToolCallId::parse(id));
                                    }
                                    if let Some(name) = tool_call
                                        .get("function")
                                        .and_then(|function| function.get("name"))
                                        .and_then(Value::as_str)
                                        && !name.is_empty()
                                    {
                                        entry.name = name.to_owned();
                                    }
                                    if !entry.started && entry.id.is_some() && !entry.name.is_empty() {
                                        entry.started = true;
                                        yield Ok(ModelEvent::ToolCallStart {
                                            index,
                                            id: entry.id.clone().expect("id"),
                                            name: entry.name.clone(),
                                        });
                                    }
                                    if let Some(arguments) = tool_call
                                        .get("function")
                                        .and_then(|function| function.get("arguments"))
                                        .and_then(Value::as_str)
                                    {
                                        entry.args.push_str(arguments);
                                        if entry.started {
                                            yield Ok(ModelEvent::ToolCallArgs {
                                                index,
                                                delta: arguments.to_owned(),
                                            });
                                        }
                                    }
                                }
                            }
                            if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                                finish = Some(map_finish(reason));
                            }
                        }
                    }
                }
            }

            for (index, acc) in calls.iter_mut() {
                if acc.ended || acc.name.is_empty() {
                    continue;
                }
                if !acc.started {
                    let id = acc.id.clone().unwrap_or_else(ToolCallId::new);
                    let name = acc.name.clone();
                    acc.id = Some(id.clone());
                    acc.started = true;
                    yield Ok(ModelEvent::ToolCallStart { index: *index, id, name });
                }
                let arguments = serde_json::from_str(&acc.args)
                    .unwrap_or_else(|_| Value::String(acc.args.clone()));
                let call = ToolCall::new(
                    acc.id.clone().unwrap_or_else(ToolCallId::new),
                    acc.name.clone(),
                    arguments,
                );
                acc.ended = true;
                yield Ok(ModelEvent::ToolCallEnd { index: *index, call });
            }
            yield Ok(ModelEvent::Done {
                finish: finish.unwrap_or(if calls.is_empty() {
                    FinishReason::Stop
                } else {
                    FinishReason::ToolCalls
                }),
            });
        };
        Ok(Box::pin(stream))
    }
}

#[derive(Default)]
struct Acc {
    id: Option<ToolCallId>,
    name: String,
    args: String,
    started: bool,
    ended: bool,
}

fn build_body(config: &OpenAiCompatConfig, request: &ChatRequest) -> Value {
    let mut body = json!({
        "model": config.model,
        "stream": true,
        "messages": build_messages(request),
    });
    if !request.tools.is_empty() {
        body["tools"] = Value::Array(request.tools.iter().map(tool_value).collect());
        body["tool_choice"] = Value::String(tool_choice_name(request.tool_choice).to_owned());
    }
    if let Some(temperature) = request.temperature {
        body["temperature"] = json!(temperature);
    }
    if let Some(max_tokens) = request.max_tokens {
        body["max_tokens"] = json!(max_tokens);
    }
    if config.include_usage {
        body["stream_options"] = json!({ "include_usage": true });
    }
    body
}

fn tool_value(spec: &ToolSpec) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": spec.name,
            "description": spec.description,
            "parameters": spec.input_schema,
        }
    })
}

fn tool_choice_name(choice: ToolChoice) -> &'static str {
    match choice {
        ToolChoice::Auto => "auto",
        ToolChoice::None => "none",
        ToolChoice::Required => "required",
    }
}

fn build_messages(request: &ChatRequest) -> Vec<Value> {
    let mut messages = Vec::new();
    if let Some(system) = &request.system
        && !system.is_empty()
    {
        messages.push(json!({ "role": "system", "content": system }));
    }
    for message in &request.messages {
        append_message(&mut messages, message);
    }
    messages
}

fn append_message(messages: &mut Vec<Value>, message: &ChatMessage) {
    match message.role {
        Role::System => {
            let text = text_of(&message.parts);
            if !text.is_empty() {
                messages.push(json!({ "role": "system", "content": text }));
            }
        }
        Role::User => {
            let text = text_of(&message.parts);
            if !text.is_empty() {
                messages.push(json!({ "role": "user", "content": text }));
            }
            for part in &message.parts {
                if let Part::ToolResult {
                    call_id,
                    name,
                    outcome,
                } = part
                {
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": call_id.as_str(),
                        "name": name,
                        "content": outcome.content,
                    }));
                }
            }
        }
        Role::Tool => {
            for part in &message.parts {
                if let Part::ToolResult {
                    call_id,
                    name,
                    outcome,
                } = part
                {
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": call_id.as_str(),
                        "name": name,
                        "content": outcome.content,
                    }));
                }
            }
        }
        Role::Assistant => {
            let text = text_of(&message.parts);
            let calls: Vec<Value> = message
                .parts
                .iter()
                .filter_map(|part| match part {
                    Part::ToolCall(call) => Some(json!({
                        "id": call.id.as_str(),
                        "type": "function",
                        "function": {
                            "name": call.name,
                            "arguments": call.arguments.to_string(),
                        }
                    })),
                    _ => None,
                })
                .collect();
            if text.is_empty() && calls.is_empty() {
                return;
            }
            let mut value = json!({ "role": "assistant" });
            if !text.is_empty() {
                value["content"] = Value::String(text);
            } else {
                value["content"] = Value::Null;
            }
            if !calls.is_empty() {
                value["tool_calls"] = Value::Array(calls);
            }
            messages.push(value);
        }
    }
}

fn text_of(parts: &[Part]) -> String {
    parts
        .iter()
        .filter_map(|part| match part {
            Part::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("")
}

fn text_value(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Array(parts) => {
            let text = parts
                .iter()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("");
            (!text.is_empty()).then_some(text)
        }
        _ => None,
    }
}

fn map_finish(reason: &str) -> FinishReason {
    match reason {
        "stop" => FinishReason::Stop,
        "length" => FinishReason::Length,
        "tool_calls" | "function_call" => FinishReason::ToolCalls,
        "content_filter" => FinishReason::ContentFilter,
        other => FinishReason::Other(other.to_owned()),
    }
}

fn map_reqwest_error(error: reqwest::Error) -> LlmError {
    // `reqwest::Error` can include the request URL. The URL is validated and
    // carries no key, but a transport message is not useful to the caller, so
    // keep a stable message for the UI and logs.
    if error.is_timeout() {
        return LlmError::new(LlmErrorKind::Timeout, "the provider request timed out").retryable();
    }
    if error.is_connect() {
        return LlmError::new(LlmErrorKind::Network, "could not connect to the provider")
            .retryable();
    }
    LlmError::new(LlmErrorKind::Network, "the provider request failed")
}

fn map_status(status: u16) -> LlmError {
    let (kind, message) = match status {
        300..=399 => (LlmErrorKind::Other, "provider redirects are not followed"),
        401 | 403 => (
            LlmErrorKind::Authentication,
            "provider authentication failed",
        ),
        408 | 504 => (LlmErrorKind::Timeout, "the provider request timed out"),
        429 => (
            LlmErrorKind::RateLimited,
            "the provider rate limit was reached",
        ),
        500..=599 => (LlmErrorKind::Provider, "the provider request failed"),
        400..=499 => (
            LlmErrorKind::InvalidRequest,
            "the provider rejected the request",
        ),
        _ => (
            LlmErrorKind::Other,
            "the provider returned an unexpected status",
        ),
    };
    let mut error = LlmError::new(kind, message).status(status);
    if matches!(
        kind,
        LlmErrorKind::Timeout | LlmErrorKind::RateLimited | LlmErrorKind::Provider
    ) {
        error = error.retryable();
    }
    error
}
