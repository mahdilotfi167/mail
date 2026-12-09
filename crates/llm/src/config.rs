//! Provider configuration shared by the OpenAI-compatible client.

use std::collections::BTreeMap;

/// How a provider is addressed and what it supports.
#[derive(Clone, Debug)]
pub struct OpenAiCompatConfig {
    /// Base URL, usually ending in `/v1`.
    pub base_url: String,
    /// Full endpoint override. When absent, `/chat/completions` is appended
    /// to `base_url`.
    pub endpoint: Option<String>,
    pub api_key: Option<String>,
    pub model: String,
    pub provider: String,
    pub context_window: u32,
    pub max_output_tokens: u32,
    pub supports_tools: bool,
    pub supports_reasoning: bool,
    pub supports_vision: bool,
    pub input_cost_per_million_micros: Option<u64>,
    pub output_cost_per_million_micros: Option<u64>,
    /// Extra headers, for gateways that require attribution or routing.
    pub headers: BTreeMap<String, String>,
    /// Ask OpenAI-compatible servers to include usage in the stream.
    pub include_usage: bool,
    /// Reported provider name used in logs; never a secret.
    pub display_name: String,
}

impl OpenAiCompatConfig {
    pub fn new(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            endpoint: None,
            api_key: None,
            model: model.into(),
            provider: "openai-compatible".into(),
            context_window: 128_000,
            max_output_tokens: 8_192,
            supports_tools: true,
            supports_reasoning: false,
            supports_vision: false,
            input_cost_per_million_micros: None,
            output_cost_per_million_micros: None,
            headers: BTreeMap::new(),
            include_usage: true,
            display_name: "OpenAI-compatible".into(),
        }
    }

    pub fn openrouter(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        let mut config = Self::new("https://openrouter.ai/api/v1", model);
        config.provider = "openrouter".into();
        config.display_name = "OpenRouter".into();
        config.api_key = Some(api_key.into());
        config.supports_reasoning = true;
        config
    }

    pub fn ollama(model: impl Into<String>) -> Self {
        let mut config = Self::new("http://127.0.0.1:11434/v1", model);
        config.provider = "ollama".into();
        config.display_name = "Ollama".into();
        config.api_key = None;
        config.max_output_tokens = 4_096;
        config.include_usage = false;
        config
    }

    pub fn lm_studio(model: impl Into<String>) -> Self {
        let mut config = Self::new("http://127.0.0.1:1234/v1", model);
        config.provider = "lmstudio".into();
        config.display_name = "LM Studio".into();
        config.api_key = None;
        config.include_usage = false;
        config
    }

    pub fn api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(name.into(), value.into());
        self
    }

    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    pub fn model_info(&self) -> agent_api::ModelInfo {
        agent_api::ModelInfo {
            id: self.model.clone(),
            provider: self.provider.clone(),
            context_window: self.context_window,
            max_output_tokens: self.max_output_tokens,
            supports_tools: self.supports_tools,
            supports_reasoning: self.supports_reasoning,
            supports_vision: self.supports_vision,
            input_cost_per_million_micros: self.input_cost_per_million_micros,
            output_cost_per_million_micros: self.output_cost_per_million_micros,
        }
    }

    pub fn chat_endpoint(&self) -> String {
        if let Some(endpoint) = &self.endpoint {
            return endpoint.clone();
        }
        let base = self.base_url.trim_end_matches('/');
        if base.ends_with("/chat/completions") {
            base.to_owned()
        } else {
            format!("{base}/chat/completions")
        }
    }
}
