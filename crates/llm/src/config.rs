//! Provider configuration shared by the OpenAI-compatible client.

use std::collections::BTreeMap;
use std::time::Duration;

use agent_api::{LlmError, LlmErrorKind};
use reqwest::Url;

/// How a provider is addressed and what it supports.
#[derive(Clone)]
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
    /// Refuse remote endpoints and bypass proxies. Use this for an on-device
    /// model so no prompt or completion can leave the machine.
    pub local_only: bool,
    /// Deadline for establishing the TCP/TLS connection.
    pub connect_timeout: Duration,
    /// Deadline for each read while streaming, reset after bytes arrive.
    pub read_timeout: Duration,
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
            local_only: false,
            connect_timeout: Duration::from_secs(10),
            read_timeout: Duration::from_secs(300),
        }
    }

    /// A local, on-device OpenAI-compatible server.
    ///
    /// The endpoint must be a loopback IP literal (`127.0.0.0/8` or `::1`),
    /// and the built client never uses a proxy. Hostnames are rejected in
    /// local-only mode so name resolution cannot point at a remote server.
    pub fn local(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        let mut config = Self::new(base_url, model);
        config.provider = "local".into();
        config.display_name = "Local model".into();
        config.local_only = true;
        config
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
        config.local_only = true;
        config
    }

    pub fn lm_studio(model: impl Into<String>) -> Self {
        let mut config = Self::new("http://127.0.0.1:1234/v1", model);
        config.provider = "lmstudio".into();
        config.display_name = "LM Studio".into();
        config.api_key = None;
        config.include_usage = false;
        config.local_only = true;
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

    /// Refuse anything but loopback and disable proxies.
    pub fn local_only(mut self) -> Self {
        self.local_only = true;
        self
    }

    /// Override the connect and per-read deadlines.
    pub fn timeouts(mut self, connect: Duration, read: Duration) -> Self {
        self.connect_timeout = connect;
        self.read_timeout = read;
        self
    }

    /// Check the endpoint before a client is built.
    ///
    /// `http` is accepted only for loopback hosts; remote providers must use
    /// `https`. Credentials in the URL and fragments are always rejected.
    pub fn validate(&self) -> Result<(), LlmError> {
        self.validated_endpoint().map(|_| ())
    }

    pub(crate) fn validated_endpoint(&self) -> Result<Url, LlmError> {
        self.validated_url(&self.chat_endpoint())
    }

    /// The model-catalog URL for this provider.
    ///
    /// It is derived from the chat base URL rather than stored separately, so
    /// a custom endpoint only has one URL to validate.
    pub fn models_endpoint(&self) -> String {
        let chat = self.chat_endpoint();
        let (path, suffix) = match chat.find(['?', '#']) {
            Some(index) => chat.split_at(index),
            None => (chat.as_str(), ""),
        };
        let base = path.strip_suffix("/chat/completions").unwrap_or(path);
        format!("{base}/models{suffix}")
    }

    pub(crate) fn validated_models_endpoint(&self) -> Result<Url, LlmError> {
        self.validated_url(&self.models_endpoint())
    }

    fn validated_url(&self, raw: &str) -> Result<Url, LlmError> {
        let url = Url::parse(raw).map_err(|_| invalid_endpoint())?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(invalid_endpoint_message(
                "the provider endpoint must use http or https",
            ));
        }
        if url.host().is_none() {
            return Err(invalid_endpoint_message(
                "the provider endpoint has no host",
            ));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(invalid_endpoint_message(
                "the provider endpoint must not contain credentials",
            ));
        }
        if url.fragment().is_some() {
            return Err(invalid_endpoint_message(
                "the provider endpoint must not contain a fragment",
            ));
        }
        if self.local_only && url.query().is_some() {
            return Err(invalid_endpoint_message(
                "local-only mode does not allow query parameters",
            ));
        }

        let loopback = is_loopback_host(&url);
        if self.local_only && !is_loopback_literal(&url) {
            return Err(invalid_endpoint_message(
                "local-only mode requires a loopback IP literal",
            ));
        }
        if !loopback && url.scheme() == "http" {
            return Err(invalid_endpoint_message(
                "a remote provider endpoint must use https",
            ));
        }
        Ok(url)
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
            return base.to_owned();
        }
        let (path, suffix) = match base.find(['?', '#']) {
            Some(index) => base.split_at(index),
            None => (base, ""),
        };
        format!("{path}/chat/completions{suffix}")
    }
}

impl std::fmt::Debug for OpenAiCompatConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OpenAiCompatConfig")
            .field("base_url", &redacted_url(&self.base_url))
            .field("endpoint", &self.endpoint.as_deref().map(redacted_url))
            .field("api_key", &self.api_key.as_ref().map(|_| "[redacted]"))
            .field("model", &self.model)
            .field("provider", &self.provider)
            .field("context_window", &self.context_window)
            .field("max_output_tokens", &self.max_output_tokens)
            .field("supports_tools", &self.supports_tools)
            .field("supports_reasoning", &self.supports_reasoning)
            .field("supports_vision", &self.supports_vision)
            .field(
                "input_cost_per_million_micros",
                &self.input_cost_per_million_micros,
            )
            .field(
                "output_cost_per_million_micros",
                &self.output_cost_per_million_micros,
            )
            // Header names are useful for debugging; values may be tokens.
            .field("headers", &self.headers.keys().collect::<Vec<_>>())
            .field("include_usage", &self.include_usage)
            .field("display_name", &self.display_name)
            .field("local_only", &self.local_only)
            .field("connect_timeout", &self.connect_timeout)
            .field("read_timeout", &self.read_timeout)
            .finish()
    }
}

fn is_loopback_host(url: &Url) -> bool {
    url.host_str()
        .is_some_and(|host| host.eq_ignore_ascii_case("localhost"))
        || is_loopback_literal(url)
}

/// Local-only mode refuses hostnames: only a literal loopback address can
/// prove that name resolution cannot redirect the request off the machine.
fn is_loopback_literal(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    host.trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<std::net::IpAddr>()
        .is_ok_and(|address| match address {
            std::net::IpAddr::V4(address) => address.is_loopback(),
            std::net::IpAddr::V6(address) => {
                address.is_loopback()
                    || address
                        .to_ipv4_mapped()
                        .is_some_and(|address| address.is_loopback())
            }
        })
}

pub(crate) fn redacted_url(raw: &str) -> String {
    match Url::parse(raw) {
        Ok(mut url) => {
            // Query parameters can carry gateway keys; never print them.
            url.set_query(None);
            url.set_fragment(None);
            url.to_string()
        }
        Err(_) => "<invalid URL>".to_owned(),
    }
}

fn invalid_endpoint() -> LlmError {
    invalid_endpoint_message("the provider endpoint is not a valid URL")
}

fn invalid_endpoint_message(message: &str) -> LlmError {
    LlmError::new(LlmErrorKind::InvalidRequest, message)
}
