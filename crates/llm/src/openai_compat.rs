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

use crate::config::OpenAiCompatConfig;

/// The OpenAI-compatible model.
#[derive(Clone, Debug)]
pub struct OpenAiCompatModel {
    client: reqwest::Client,
    config: OpenAiCompatConfig,
    info: ModelInfo,
}

impl OpenAiCompatModel {
    pub fn new(config: OpenAiCompatConfig) -> Result<Self, LlmError> {
        let client = reqwest::Client::builder()
            .build()
            .map_err(|error| LlmError::new(LlmErrorKind::Network, error.to_string()))?;
        Self::with_client(config, client)
    }

    pub fn with_client(
        config: OpenAiCompatConfig,
        client: reqwest::Client,
    ) -> Result<Self, LlmError> {
        if config.model.trim().is_empty() {
            return Err(LlmError::new(
                LlmErrorKind::InvalidRequest,
                "a model id is required",
            ));
        }
        let info = config.model_info();
        Ok(Self {
            client,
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
            .post(self.config.chat_endpoint())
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
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let text = response
                .text()
                .await
                .unwrap_or_default()
                .chars()
                .take(2_000)
                .collect::<String>();
            return Err(map_status(status, &text));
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
        let response = self.send(request).await?;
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
                            Err(error) => {
                                yield Err(LlmError::new(
                                    LlmErrorKind::Provider,
                                    format!("invalid SSE payload: {error}"),
                                ));
                                return;
                            }
                        };
                        if let Some(error) = value.get("error") {
                            let message = error
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("the provider returned an error");
                            yield Err(LlmError::new(LlmErrorKind::Provider, message));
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
    if error.is_timeout() {
        return LlmError::new(LlmErrorKind::Timeout, error.to_string()).retryable();
    }
    if error.is_connect() {
        return LlmError::new(LlmErrorKind::Network, error.to_string()).retryable();
    }
    LlmError::new(LlmErrorKind::Network, error.to_string())
}

fn map_status(status: u16, body: &str) -> LlmError {
    let kind = match status {
        401 | 403 => LlmErrorKind::Authentication,
        408 | 504 => LlmErrorKind::Timeout,
        429 => LlmErrorKind::RateLimited,
        500..=599 => LlmErrorKind::Provider,
        400..=499 => LlmErrorKind::InvalidRequest,
        _ => LlmErrorKind::Other,
    };
    let mut error =
        LlmError::new(kind, format!("provider returned HTTP {status}: {body}")).status(status);
    if matches!(
        kind,
        LlmErrorKind::Timeout | LlmErrorKind::RateLimited | LlmErrorKind::Provider
    ) {
        error = error.retryable();
    }
    error
}
