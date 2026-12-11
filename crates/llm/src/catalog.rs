//! Model catalog and connection probe for OpenAI-compatible providers.
//!
//! Both functions use the model's already-hardened HTTP client: redirects are
//! never followed, deadlines apply, and response bodies are bounded. Errors
//! carry a typed kind and a fixed message, never provider text or a key.

use std::time::Duration;

use agent_api::{
    ChatMessage, ChatModel, ChatRequest, Egress, LlmError, LlmErrorKind, ModelEvent, ToolChoice,
    ToolClass, ToolSpec,
};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::http::{MAX_METADATA_BODY, map_reqwest_error, read_bounded, reject_redirect};
use crate::openai_compat::OpenAiCompatModel;

/// The largest catalog we keep. A provider that returns more is truncated.
const MAX_MODELS: usize = 500;
/// A single display string from the provider.
const MAX_TEXT: usize = 500;
/// Bound the whole probe, including the streamed answer.
const PROBE_TIMEOUT: Duration = Duration::from_secs(45);

/// One display-safe catalog entry.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSummary {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,
    /// Whether the model advertises tool support. The agent needs tools.
    pub tools: bool,
}

/// What a successful connection probe observed.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionReport {
    pub answered: bool,
    pub called_tool: bool,
}

/// Load and normalize `GET {base}/models`.
pub(crate) async fn list_models(model: &OpenAiCompatModel) -> Result<Vec<ModelSummary>, LlmError> {
    let url = model.config().validated_models_endpoint()?;
    let request = model.client().get(url);
    let response = model
        .provider_headers(request)
        .send()
        .await
        .map_err(map_reqwest_error)?;
    let status = response.status();
    reject_redirect(status)?;
    if !status.is_success() {
        return Err(crate::http::map_status(status.as_u16()));
    }
    let body = read_bounded(response, MAX_METADATA_BODY).await?;
    let value: Value = serde_json::from_slice(&body).map_err(|_| {
        LlmError::new(
            LlmErrorKind::Provider,
            "the provider returned an invalid model catalog",
        )
    })?;
    Ok(normalize_models(&value, model))
}

fn normalize_models(value: &Value, model: &OpenAiCompatModel) -> Vec<ModelSummary> {
    let items = value
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| value.get("models").and_then(Value::as_array))
        .or_else(|| value.as_array());
    let Some(items) = items else {
        return Vec::new();
    };

    let openrouter = model.config().provider == "openrouter";
    let mut models = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for item in items {
        let Some(id) = item.get("id").and_then(Value::as_str) else {
            continue;
        };
        let id = clean_text(id, 200);
        if id.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .map(|name| clean_text(name, MAX_TEXT))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| id.clone());
        let description = item
            .get("description")
            .and_then(Value::as_str)
            .map(|description| clean_text(description, MAX_TEXT))
            .filter(|description| !description.is_empty());
        let context_window = item
            .get("context_length")
            .or_else(|| item.get("context_window"))
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok());
        let tools = if openrouter {
            // OpenRouter's `supported_parameters` is the only reliable signal.
            // A missing list cannot prove tool support, so it must not be
            // treated as capable just because the adapter supports tools.
            item.get("supported_parameters")
                .and_then(Value::as_array)
                .map(|parameters| {
                    parameters
                        .iter()
                        .any(|parameter| parameter.as_str() == Some("tools"))
                })
                .unwrap_or(false)
        } else {
            model.config().supports_tools
        };
        models.push(ModelSummary {
            id,
            name,
            description,
            context_window,
            tools,
        });
        if models.len() >= MAX_MODELS {
            break;
        }
    }

    // The agent needs tools. Keep non-tool models rather than hiding them, but
    // put usable ones first so the picker defaults to a working choice.
    models.sort_by(|left, right| {
        right.tools.cmp(&left.tools).then_with(|| {
            left.id
                .to_ascii_lowercase()
                .cmp(&right.id.to_ascii_lowercase())
        })
    });
    models
}

fn clean_text(value: &str, limit: usize) -> String {
    value
        .chars()
        .filter(|character| !character.is_control() || matches!(character, '\n' | '\t'))
        .take(limit)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Run a tiny generation and a required tool call.
///
/// The model must emit the requested tool call for this to pass; text is
/// optional. It confirms that the endpoint speaks its protocol, that streaming
/// works, and that tools are usable by the agent.
pub(crate) async fn test_connection(model: &dyn ChatModel) -> Result<ConnectionReport, LlmError> {
    let probe = ToolSpec {
        name: "mail_agent_probe".into(),
        description: "Confirm that tool calling works. Call it with ok set to true.".into(),
        input_schema: json!({
            "type": "object",
            "properties": { "ok": { "type": "boolean" } },
            "required": ["ok"]
        }),
        class: ToolClass::Read,
        egress: Egress::None,
        untrusted_output: false,
    };
    let mut request = ChatRequest::new(vec![ChatMessage::user_text(
        "Reply with a brief confirmation and call mail_agent_probe with ok=true.",
    )]);
    request.system = Some("This is a connection test. Keep it short.".into());
    request.tools = vec![probe];
    request.tool_choice = ToolChoice::Required;
    request.temperature = Some(0.0);
    request.max_tokens = Some(64);

    let cancel = CancellationToken::new();
    let outcome = tokio::time::timeout(PROBE_TIMEOUT, async {
        let mut stream = model.stream(request, cancel.clone()).await?;
        let mut report = ConnectionReport::default();
        loop {
            match stream.next().await {
                None => break,
                Some(Err(error)) => return Err(error),
                Some(Ok(event)) => match event {
                    ModelEvent::TextDelta { text } => {
                        if !text.trim().is_empty() {
                            report.answered = true;
                        }
                    }
                    ModelEvent::ToolCallEnd { .. } => report.called_tool = true,
                    _ => {}
                },
            }
        }
        Ok::<ConnectionReport, LlmError>(report)
    })
    .await;

    let report = match outcome {
        Ok(result) => result?,
        Err(_) => {
            return Err(LlmError::new(
                LlmErrorKind::Timeout,
                "the provider did not finish the connection test",
            )
            .retryable());
        }
    };
    // The probe forces a tool call, and a forced call usually has no prose
    // with it. The agent needs tools, so the call is the only requirement.
    if !report.called_tool {
        let message = if report.answered {
            "the model replied but did not call the test tool; choose a model that supports tools"
        } else {
            "the model returned an empty response and did not call the test tool"
        };
        return Err(LlmError::new(LlmErrorKind::Provider, message));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OpenAiCompatConfig;

    fn model(provider: String) -> OpenAiCompatModel {
        let mut config = OpenAiCompatConfig::new("https://example.test/v1", "test");
        config.provider = provider;
        OpenAiCompatModel::new(config).unwrap()
    }

    #[test]
    fn derives_the_models_endpoint_from_the_chat_endpoint() {
        let config = OpenAiCompatConfig::new("https://openrouter.ai/api/v1", "x");
        assert_eq!(
            config.models_endpoint(),
            "https://openrouter.ai/api/v1/models"
        );

        let config = OpenAiCompatConfig::new("http://127.0.0.1:11434/v1", "x").local_only();
        assert_eq!(config.models_endpoint(), "http://127.0.0.1:11434/v1/models");
    }

    #[test]
    fn normalizes_catalog_entries_and_sorts_tool_models_first() {
        let value = json!({
            "data": [
                { "id": "plain", "name": "Plain" },
                { "id": "tools", "name": "Tools", "context_length": 128000,
                  "supported_parameters": ["tools", "temperature"] }
            ]
        });
        let models = normalize_models(&value, &model("openrouter".into()));
        assert_eq!(models[0].id, "tools");
        assert!(models[0].tools);
        assert_eq!(models[0].context_window, Some(128000));
        assert_eq!(models[1].id, "plain");
        assert!(
            !models[1].tools,
            "a missing supported_parameters list is not proof of tool support"
        );
    }

    #[test]
    fn non_openrouter_models_use_the_config_capability() {
        let value = json!({ "data": [{ "id": "m" }] });
        let models = normalize_models(&value, &model("custom".into()));
        assert_eq!(models.len(), 1);
        assert!(models[0].tools);
    }

    struct Scripted {
        info: agent_api::ModelInfo,
        events: Vec<ModelEvent>,
    }

    #[async_trait::async_trait]
    impl ChatModel for Scripted {
        fn info(&self) -> &agent_api::ModelInfo {
            &self.info
        }

        async fn stream(
            &self,
            _request: ChatRequest,
            _cancel: CancellationToken,
        ) -> Result<futures::stream::BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError>
        {
            let events: Vec<_> = self.events.iter().cloned().map(Ok).collect();
            Ok(Box::pin(futures::stream::iter(events)))
        }
    }

    async fn probe(events: Vec<ModelEvent>) -> Result<ConnectionReport, LlmError> {
        test_connection(&Scripted {
            info: agent_api::ModelInfo::default(),
            events,
        })
        .await
    }

    fn tool_call() -> ModelEvent {
        ModelEvent::ToolCallEnd {
            index: 0,
            call: agent_api::ToolCall::new(
                agent_api::ToolCallId::parse("call_1"),
                "mail_agent_probe",
                json!({ "ok": true }),
            ),
        }
    }

    #[tokio::test]
    async fn a_forced_tool_call_without_prose_passes_the_probe() {
        let report = probe(vec![tool_call()]).await.unwrap();
        assert!(report.called_tool);
        assert!(!report.answered);
    }

    #[tokio::test]
    async fn a_reply_without_a_tool_call_names_the_missing_call() {
        let error = probe(vec![ModelEvent::TextDelta {
            text: "Sure.".into(),
        }])
        .await
        .unwrap_err();
        assert!(error.message.contains("did not call the test tool"));
        assert!(error.message.contains("replied"));
    }

    #[tokio::test]
    async fn an_empty_stream_is_reported_as_empty() {
        let error = probe(Vec::new()).await.unwrap_err();
        assert!(error.message.contains("empty response"));
    }
}
