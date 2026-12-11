//! Provider profiles, keychain-backed API keys and the hot-swappable model.
//!
//! Non-secret metadata lives in `providers.json`; API keys never do. Keys are
//! written through [`SecretStore`] and are never returned to the webview. The
//! selected profile builds a [`RedactingModel`], so every provider goes through
//! the same secret-hiding choke point.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, RwLock, atomic::AtomicBool},
};

use agent_api::ChatModel;
use mail_agent_llm::{
    OpenAiCompatConfig, OpenAiCompatModel, RedactingModel, RedactionStats,
    auth::{AuthError, LoopbackCallback, Pkce, openrouter, random_state},
};
use mail_agent_secrets::{SecretKey, SecretStore, SecretStoreExt};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;
use url::Url;

const PROVIDERS_FILE: &str = "providers.json";
const MAX_NAME: usize = 120;
const MAX_MODEL: usize = 200;
const MAX_BASE_URL: usize = 2048;
const MAX_KEY: usize = 4096;

/// The provider families the extension supported.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum ProviderKind {
    #[serde(rename = "codex")]
    Codex,
    #[serde(rename = "openrouter")]
    OpenRouter,
    #[serde(rename = "custom")]
    Custom,
}

impl ProviderKind {
    pub const ALL: [Self; 3] = [Self::Codex, Self::OpenRouter, Self::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Self::Codex => "OpenAI Codex",
            Self::OpenRouter => "OpenRouter",
            Self::Custom => "OpenAI-compatible",
        }
    }

    fn api_key_secret(self) -> Option<SecretKey> {
        match self {
            Self::Codex => None,
            Self::OpenRouter => Some(SecretKey::new("llm/openrouter", "default/api-key")),
            Self::Custom => Some(SecretKey::new("llm/custom", "default/api-key")),
        }
    }

    fn codex_session_secret(self) -> Option<SecretKey> {
        matches!(self, Self::Codex).then(|| SecretKey::new("llm/codex", "default/session"))
    }
}

/// Display status, matching the extension's pill vocabulary.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderStatus {
    NotConfigured,
    SignedOut,
    Pending,
    Connected,
    Error,
}

/// A saved, non-secret provider profile.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderProfile {
    pub kind: ProviderKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
}

/// A display-safe provider row. It never contains a key or token.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderView {
    pub kind: ProviderKind,
    pub name: String,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    pub configured: bool,
    pub selected: bool,
    pub status: ProviderStatus,
    /// The host that receives data. Absent for an on-device preset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    pub local: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The list response for the settings UI.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderList {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<ProviderKind>,
    pub profiles: Vec<ProviderView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Input for `provider_save`.
///
/// This type deliberately has no `Debug` or `Serialize` implementation: the
/// optional API key must never be formatted into a log or an IPC response.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderSaveRequest {
    pub kind: ProviderKind,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    pub model: String,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProviderFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selected: Option<ProviderKind>,
    #[serde(default)]
    profiles: BTreeMap<ProviderKind, ProviderProfile>,
}

struct ProviderState {
    file: ProviderFile,
    current: Option<Arc<dyn ChatModel>>,
    load_error: Option<String>,
}

/// The current provider selection and model.
pub struct ModelRegistry {
    path: PathBuf,
    secrets: Arc<dyn SecretStore>,
    hide_secrets: Arc<AtomicBool>,
    redaction_stats: Arc<RedactionStats>,
    state: RwLock<ProviderState>,
}

impl ModelRegistry {
    /// Load `providers.json`, keeping a corrupt file visible as an error rather
    /// than failing app startup.
    pub fn open(
        data_dir: &Path,
        secrets: Arc<dyn SecretStore>,
        hide_secrets: Arc<AtomicBool>,
        redaction_stats: Arc<RedactionStats>,
    ) -> Self {
        let path = data_dir.join(PROVIDERS_FILE);
        let (file, load_error) = match load_file(&path) {
            Ok(file) => (file, None),
            Err(()) if path.exists() => (
                ProviderFile::default(),
                Some("The saved provider settings are invalid.".to_owned()),
            ),
            Err(()) => (ProviderFile::default(), None),
        };
        Self {
            path,
            secrets,
            hide_secrets,
            redaction_stats,
            state: RwLock::new(ProviderState {
                file,
                current: None,
                load_error,
            }),
        }
    }

    /// The selected profile kind, if any.
    pub fn selected(&self) -> Option<ProviderKind> {
        self.read().file.selected
    }

    /// A display-safe list of all three provider rows.
    pub fn list(&self) -> ProviderList {
        let state = self.read();
        let selected = state.file.selected;
        let profiles = ProviderKind::ALL
            .into_iter()
            .map(|kind| {
                let profile = state.file.profiles.get(&kind);
                self.view(kind, profile, selected)
            })
            .collect();
        ProviderList {
            selected,
            profiles,
            error: state.load_error.clone(),
        }
    }

    /// Save a profile, optionally replacing or deleting its key.
    pub fn save(&self, request: ProviderSaveRequest) -> Result<ProviderList, String> {
        let kind = request.kind;
        if matches!(kind, ProviderKind::Codex) {
            return Err("Codex sign-in is not available in this build.".into());
        }
        let name = request
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(clean_name)
            .unwrap_or_else(|| kind.label().to_owned());
        let model = clean_model(&request.model)?;
        let base_url = (kind == ProviderKind::Custom)
            .then(|| {
                request
                    .base_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|url| !url.is_empty())
                    .map(str::to_owned)
            })
            .flatten();
        let preset = (kind == ProviderKind::Custom)
            .then(|| normalize_preset(request.preset.as_deref()))
            .flatten();

        let profile = ProviderProfile {
            kind,
            name,
            base_url,
            model,
            preset: preset.clone(),
        };
        validate_profile(&profile)?;

        if let Some(secret_key) = kind.api_key_secret()
            && let Some(api_key) = request.api_key.as_deref()
        {
            self.write_key(&secret_key, api_key)?;
        }

        {
            let mut state = self.write();
            state.file.profiles.insert(kind, profile);
            state.load_error = None;
            state.current = None;
            persist(&self.path, &state.file)?;
        }
        Ok(self.list())
    }

    /// Remove a profile and its secrets. Chat history is untouched.
    pub fn remove(&self, kind: ProviderKind) -> Result<ProviderList, String> {
        {
            let mut state = self.write();
            state.file.profiles.remove(&kind);
            if state.file.selected == Some(kind) {
                state.file.selected = None;
                state.current = None;
            }
            persist(&self.path, &state.file)?;
        }
        if let Some(secret_key) = kind.api_key_secret() {
            let _ = self.secrets.as_ref().delete(&secret_key);
        }
        if let Some(secret_key) = kind.codex_session_secret() {
            let _ = self.secrets.as_ref().delete(&secret_key);
        }
        Ok(self.list())
    }

    /// Select a profile and build its model. `None` clears the selection.
    pub fn select(
        &self,
        kind: Option<ProviderKind>,
    ) -> Result<(ProviderList, Option<Arc<dyn ChatModel>>), String> {
        let model = match kind {
            Some(kind) => {
                if !self.read().file.profiles.contains_key(&kind) {
                    return Err("Save the provider before selecting it.".into());
                }
                Some(self.build_model(kind)?)
            }
            None => None,
        };
        {
            let mut state = self.write();
            state.file.selected = kind;
            state.current = model.clone();
            persist(&self.path, &state.file)?;
        }
        Ok((self.list(), model))
    }

    /// Build a model for `kind`, enforcing a key for hosted providers.
    pub fn build_model(&self, kind: ProviderKind) -> Result<Arc<dyn ChatModel>, String> {
        let model = self.compat_model(kind)?;
        Ok(Arc::new(
            RedactingModel::new(model)
                .with_enabled_flag(self.hide_secrets.clone())
                .with_stats(self.redaction_stats.clone()),
        ))
    }

    /// Build a catalog-only model. OpenRouter can list models after browser
    /// sign-in before the user has picked a model ID for the profile.
    pub(crate) fn catalog_model(&self, kind: ProviderKind) -> Result<OpenAiCompatModel, String> {
        let has_profile = {
            let state = self.read();
            state.file.profiles.contains_key(&kind)
        };
        if has_profile {
            return self.compat_model(kind);
        }
        if kind != ProviderKind::OpenRouter {
            return Err("Save the provider before loading models.".into());
        }
        let key = self
            .read_key(kind)?
            .filter(|key| !key.trim().is_empty())
            .ok_or_else(|| "Add an OpenRouter API key first.".to_owned())?;
        let config = OpenAiCompatConfig::openrouter(key, "catalog");
        OpenAiCompatModel::new(config).map_err(|error| provider_error(error.kind, &error.message))
    }

    /// Build the concrete OpenAI-compatible model, for catalog and probe calls.
    pub(crate) fn compat_model(&self, kind: ProviderKind) -> Result<OpenAiCompatModel, String> {
        let profile = self
            .read()
            .file
            .profiles
            .get(&kind)
            .cloned()
            .ok_or_else(|| "Save the provider before using it.".to_owned())?;
        let key = match kind {
            ProviderKind::Custom => self.read_key(kind)?.filter(|key| !key.trim().is_empty()),
            ProviderKind::OpenRouter => Some(
                self.read_key(kind)?
                    .filter(|key| !key.trim().is_empty())
                    .ok_or_else(|| "Add an OpenRouter API key first.".to_owned())?,
            ),
            ProviderKind::Codex => {
                return Err("Codex sign-in is not available in this build.".into());
            }
        };
        let config = build_config(&profile, key.as_deref())?;
        OpenAiCompatModel::new(config).map_err(|error| provider_error(error.kind, &error.message))
    }

    /// The selected model for a new agent, or `None` if it cannot be built.
    ///
    /// A missing key must not stop a mailbox from connecting; the assistant is
    /// simply not configured until the user fixes the profile.
    pub fn selected_model_or_none(&self) -> Option<Arc<dyn ChatModel>> {
        let kind = self.selected()?;
        if let Some(current) = self.read().current.clone() {
            return Some(current);
        }
        let model = self.build_model(kind).ok()?;
        self.write().current = Some(model.clone());
        Some(model)
    }

    fn view(
        &self,
        kind: ProviderKind,
        profile: Option<&ProviderProfile>,
        selected: Option<ProviderKind>,
    ) -> ProviderView {
        let Some(profile) = profile else {
            let mut view = ProviderView {
                kind,
                name: kind.label().to_owned(),
                model: String::new(),
                base_url: None,
                preset: None,
                configured: false,
                selected: false,
                status: ProviderStatus::NotConfigured,
                host: None,
                local: false,
                error: None,
            };
            // OpenRouter can finish OAuth before a model is chosen. Show the
            // saved key as authorized without inventing a profile or model.
            if kind == ProviderKind::OpenRouter
                && matches!(self.read_key(kind), Ok(Some(key)) if !key.trim().is_empty())
            {
                view.configured = true;
                view.status = ProviderStatus::Connected;
                view.host = Some("openrouter.ai".to_owned());
            }
            return view;
        };

        let mut status = ProviderStatus::NotConfigured;
        let mut error = None;
        let mut local = is_local_preset(profile);
        let mut host = host_for(profile, &mut local);

        if kind == ProviderKind::Codex {
            // Codex sign-in is not implemented in this build.
        } else if kind == ProviderKind::OpenRouter {
            match self.read_key(kind) {
                Ok(Some(key)) if !key.trim().is_empty() => status = ProviderStatus::Connected,
                Ok(_) => status = ProviderStatus::NotConfigured,
                Err(message) => {
                    status = ProviderStatus::Error;
                    error = Some(message);
                }
            }
            host = Some("openrouter.ai".to_owned());
            local = false;
        } else if let Err(message) = validate_profile(profile) {
            status = ProviderStatus::Error;
            error = Some(message);
        } else {
            status = ProviderStatus::Connected;
        }

        ProviderView {
            kind,
            name: profile.name.clone(),
            model: profile.model.clone(),
            base_url: (kind == ProviderKind::Custom)
                .then(|| profile.base_url.clone())
                .flatten(),
            preset: (kind == ProviderKind::Custom)
                .then(|| profile.preset.clone())
                .flatten(),
            configured: true,
            selected: selected == Some(kind),
            status,
            host,
            local,
            error,
        }
    }

    fn read_key(&self, kind: ProviderKind) -> Result<Option<String>, String> {
        let Some(secret_key) = kind.api_key_secret() else {
            return Ok(None);
        };
        self.secrets
            .as_ref()
            .get_str(&secret_key)
            .map(|value| value.map(|value| value.to_string()))
            .map_err(|_| "The OS keychain is unavailable.".to_owned())
    }

    fn write_key(&self, key: &SecretKey, value: &str) -> Result<(), String> {
        let value = value.trim();
        if value.is_empty() {
            let _ = self.secrets.as_ref().delete(key);
            return Ok(());
        }
        if value.len() > MAX_KEY || value.chars().any(char::is_control) {
            return Err("The API key is not valid.".into());
        }
        self.secrets
            .as_ref()
            .set_str(key, value)
            .map_err(|_| "The API key could not be saved in the OS keychain.".to_owned())
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, ProviderState> {
        match self.state.read() {
            Ok(state) => state,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, ProviderState> {
        match self.state.write() {
            Ok(state) => state,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

fn load_file(path: &Path) -> Result<ProviderFile, ()> {
    let raw = std::fs::read(path).map_err(|_| ())?;
    let file: ProviderFile = serde_json::from_slice(&raw).map_err(|_| ())?;
    for (kind, profile) in &file.profiles {
        if profile.kind != *kind {
            return Err(());
        }
        validate_profile(profile).map_err(|_| ())?;
    }
    if let Some(selected) = file.selected
        && !file.profiles.contains_key(&selected)
    {
        return Err(());
    }
    Ok(file)
}

fn persist(path: &Path, file: &ProviderFile) -> Result<(), String> {
    let raw = serde_json::to_vec_pretty(file)
        .map_err(|_| "Could not save the provider settings.".to_owned())?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, raw)
        .map_err(|_| "Could not save the provider settings.".to_owned())?;
    if std::fs::rename(&temporary, path).is_err() {
        // Windows cannot rename over an existing file.
        let _ = std::fs::remove_file(path);
        std::fs::rename(&temporary, path)
            .map_err(|_| "Could not save the provider settings.".to_owned())?;
    }
    Ok(())
}

fn validate_profile(profile: &ProviderProfile) -> Result<(), String> {
    if profile.name.len() > MAX_NAME || profile.name.chars().any(char::is_control) {
        return Err("The provider name is not valid.".into());
    }
    let model = clean_model(&profile.model)?;
    match profile.kind {
        ProviderKind::Codex => Err("Codex sign-in is not available in this build.".into()),
        ProviderKind::OpenRouter => {
            if profile.base_url.is_some() {
                return Err("OpenRouter does not use a custom base URL.".into());
            }
            let config = OpenAiCompatConfig::openrouter("", model);
            config
                .validate()
                .map_err(|error| provider_error(error.kind, &error.message))
        }
        ProviderKind::Custom => {
            let base = custom_base_url(profile)?;
            let mut config = OpenAiCompatConfig::new(base, model);
            if is_local_preset(profile) {
                config = config.local_only();
            }
            config
                .validate()
                .map_err(|error| provider_error(error.kind, &error.message))
        }
    }
}

fn build_config(
    profile: &ProviderProfile,
    api_key: Option<&str>,
) -> Result<OpenAiCompatConfig, String> {
    let model = clean_model(&profile.model)?;
    let mut config = match profile.kind {
        ProviderKind::Codex => {
            return Err("Codex sign-in is not available in this build.".into());
        }
        ProviderKind::OpenRouter => OpenAiCompatConfig::openrouter(api_key.unwrap_or(""), model),
        ProviderKind::Custom => {
            let base = custom_base_url(profile)?;
            let mut config = OpenAiCompatConfig::new(base, model);
            if is_local_preset(profile) {
                config = config.local_only();
            }
            config.provider = "custom".into();
            config.display_name = profile.name.clone();
            config
        }
    };
    if let Some(key) = api_key.filter(|key| !key.trim().is_empty()) {
        config = config.api_key(key);
    }
    config
        .validate()
        .map_err(|error| provider_error(error.kind, &error.message))?;
    Ok(config)
}

fn custom_base_url(profile: &ProviderProfile) -> Result<String, String> {
    let base = profile
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|base| !base.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            if has_default_base(profile) {
                Some(default_local_base(&profile.preset))
            } else {
                None
            }
        })
        .ok_or_else(|| "Enter the provider base URL, including the API prefix.".to_owned())?;
    if base.len() > MAX_BASE_URL || base.chars().any(char::is_control) {
        return Err("The provider base URL is not valid.".into());
    }
    let url = Url::parse(&base).map_err(|_| "The provider base URL is not valid.".to_owned())?;
    if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
        return Err("The provider base URL must be an http or https URL.".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("The provider base URL must not contain credentials.".into());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("The provider base URL must not contain a query or fragment.".into());
    }
    Ok(base.trim_end_matches('/').to_owned())
}

fn default_local_base(preset: &Option<String>) -> String {
    match preset.as_deref() {
        Some("lmstudio") => "http://127.0.0.1:1234/v1".to_owned(),
        Some("vllm") => "http://127.0.0.1:8000/v1".to_owned(),
        _ => "http://127.0.0.1:11434/v1".to_owned(),
    }
}

fn is_local_preset(profile: &ProviderProfile) -> bool {
    matches!(profile.preset.as_deref(), Some("ollama" | "lmstudio"))
}

fn has_default_base(profile: &ProviderProfile) -> bool {
    matches!(
        profile.preset.as_deref(),
        Some("ollama" | "lmstudio" | "vllm")
    )
}

fn normalize_preset(preset: Option<&str>) -> Option<String> {
    let preset = preset?.trim().to_ascii_lowercase();
    match preset.as_str() {
        "" | "custom" => None,
        "lm_studio" | "lm-studio" => Some("lmstudio".to_owned()),
        "ollama" | "lmstudio" | "vllm" => Some(preset),
        _ => Some(preset),
    }
}

fn host_for(profile: &ProviderProfile, local: &mut bool) -> Option<String> {
    if is_local_preset(profile) {
        *local = true;
        return None;
    }
    let base = profile
        .base_url
        .as_deref()
        .map(str::to_owned)
        .or_else(|| has_default_base(profile).then(|| default_local_base(&profile.preset)))?;
    let url = Url::parse(&base).ok()?;
    let host = url.host_str()?;
    let address = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<std::net::IpAddr>()
        .ok();
    if address.is_some_and(|address| address.is_loopback()) {
        *local = true;
        return None;
    }
    Some(host.to_owned())
}

fn clean_name(name: &str) -> String {
    name.chars().take(MAX_NAME).collect()
}

fn clean_model(model: &str) -> Result<String, String> {
    let model = model.trim();
    if model.is_empty() || model.len() > MAX_MODEL || model.chars().any(char::is_control) {
        return Err("The model ID is not valid.".into());
    }
    Ok(model.to_owned())
}

fn provider_error(kind: agent_api::LlmErrorKind, message: &str) -> String {
    let code = match kind {
        agent_api::LlmErrorKind::Authentication => "auth",
        agent_api::LlmErrorKind::RateLimited => "rate",
        agent_api::LlmErrorKind::Timeout => "timeout",
        agent_api::LlmErrorKind::Network => "network",
        agent_api::LlmErrorKind::InvalidRequest => "invalid",
        agent_api::LlmErrorKind::Provider => "provider",
        agent_api::LlmErrorKind::Cancelled => "cancelled",
        agent_api::LlmErrorKind::Other => "other",
    };
    format!("{code}: {message}")
}

/// A stable, display-safe error object for catalog and test responses.
pub fn error_view(kind: &agent_api::LlmError) -> serde_json::Value {
    let code = match kind.kind {
        agent_api::LlmErrorKind::Authentication => "auth",
        agent_api::LlmErrorKind::RateLimited => "rate",
        agent_api::LlmErrorKind::Timeout => "timeout",
        agent_api::LlmErrorKind::Network => "network",
        agent_api::LlmErrorKind::InvalidRequest => "invalid",
        agent_api::LlmErrorKind::Provider => "provider",
        agent_api::LlmErrorKind::Cancelled => "cancelled",
        agent_api::LlmErrorKind::Other => "other",
    };
    json!({"code": code, "message": kind.message})
}

/// Display-safe browser sign-in state.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAuthView {
    pub kind: ProviderKind,
    pub status: ProviderStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authorize_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone)]
struct AuthStatus {
    kind: Option<ProviderKind>,
    phase: ProviderStatus,
    authorize_url: Option<String>,
    expires_at: Option<i64>,
    error: Option<String>,
    cancel: Option<CancellationToken>,
}

impl Default for AuthStatus {
    fn default() -> Self {
        Self {
            kind: None,
            phase: ProviderStatus::SignedOut,
            authorize_url: None,
            expires_at: None,
            error: None,
            cancel: None,
        }
    }
}

impl AuthStatus {
    fn view(&self, kind: ProviderKind) -> ProviderAuthView {
        ProviderAuthView {
            kind,
            status: self.phase,
            authorize_url: self.authorize_url.clone(),
            expires_at: self.expires_at,
            error: self.error.clone(),
        }
    }
}

/// The runtime-owned OpenRouter browser sign-in flow.
///
/// The webview starts it, polls `status`, and may cancel. The authorize URL is
/// display-safe: it carries the PKCE challenge and a random state, never the
/// verifier or a token.
#[derive(Clone)]
pub struct ProviderAuth {
    secrets: Arc<dyn SecretStore>,
    state: Arc<AsyncMutex<AuthStatus>>,
}

impl ProviderAuth {
    pub fn new(secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            secrets,
            state: Arc::new(AsyncMutex::new(AuthStatus::default())),
        }
    }

    pub async fn start(&self, kind: ProviderKind) -> Result<ProviderAuthView, String> {
        if kind != ProviderKind::OpenRouter {
            return Err("This sign-in method is not available in this build.".into());
        }
        {
            let state = self.state.lock().await;
            if state.kind == Some(kind) && state.phase == ProviderStatus::Pending {
                return Ok(state.view(kind));
            }
        }

        let pkce = Pkce::generate().map_err(auth_error)?;
        let expected_state = random_state().map_err(auth_error)?;
        let callback = LoopbackCallback::bind(&[0]).await.map_err(auth_error)?;
        let redirect_uri = callback.redirect_uri();
        let authorize_url =
            openrouter::authorize_url(Some(redirect_uri.as_str()), &pkce, &expected_state)
                .map_err(auth_error)?;
        let verifier = pkce.verifier().to_owned();
        let cancel = CancellationToken::new();
        let expires_at = now_ms().saturating_add(5 * 60 * 1000);
        let view = {
            let mut state = self.state.lock().await;
            *state = AuthStatus {
                kind: Some(kind),
                phase: ProviderStatus::Pending,
                authorize_url: Some(authorize_url),
                expires_at: Some(expires_at),
                error: None,
                cancel: Some(cancel.clone()),
            };
            state.view(kind)
        };
        let task = self.clone();
        tokio::spawn(async move {
            task.run(callback, expected_state, verifier, cancel, kind)
                .await;
        });
        Ok(view)
    }

    pub async fn status(&self, kind: ProviderKind) -> Result<ProviderAuthView, String> {
        let state = self.state.lock().await;
        if state.kind == Some(kind) {
            Ok(state.view(kind))
        } else {
            Ok(ProviderAuthView {
                kind,
                status: ProviderStatus::SignedOut,
                authorize_url: None,
                expires_at: None,
                error: None,
            })
        }
    }

    pub async fn cancel(&self, kind: ProviderKind) -> Result<ProviderAuthView, String> {
        let mut state = self.state.lock().await;
        if state.kind == Some(kind) {
            if let Some(cancel) = state.cancel.take() {
                cancel.cancel();
            }
            state.phase = ProviderStatus::SignedOut;
            state.authorize_url = None;
            state.expires_at = None;
            state.error = None;
        }
        Ok(state.view(kind))
    }

    async fn run(
        &self,
        callback: LoopbackCallback,
        expected_state: String,
        verifier: String,
        cancel: CancellationToken,
        kind: ProviderKind,
    ) {
        let outcome = callback
            .wait(&expected_state, cancel, std::time::Duration::from_secs(300))
            .await;
        match outcome {
            Ok(outcome) => match openrouter::exchange_key(&outcome.code, &verifier).await {
                Ok(secret) => {
                    let key = SecretKey::new("llm/openrouter", "default/api-key");
                    if self.secrets.as_ref().set(&key, &secret).is_ok() {
                        self.finish(kind, ProviderStatus::Connected, None).await;
                    } else {
                        self.finish(
                            kind,
                            ProviderStatus::Error,
                            Some("The API key could not be saved in the OS keychain.".to_owned()),
                        )
                        .await;
                    }
                    drop(secret);
                }
                Err(error) => {
                    let message = if error.kind == agent_api::LlmErrorKind::Authentication {
                        "OpenRouter rejected the sign-in."
                    } else {
                        "OpenRouter sign-in failed."
                    };
                    self.finish(kind, ProviderStatus::Error, Some(message.to_owned()))
                        .await;
                }
            },
            Err(AuthError::Cancelled) => {
                self.finish(kind, ProviderStatus::SignedOut, None).await;
            }
            Err(AuthError::Timeout) => {
                self.finish(
                    kind,
                    ProviderStatus::Error,
                    Some("OpenRouter sign-in timed out.".to_owned()),
                )
                .await;
            }
            Err(_) => {
                self.finish(
                    kind,
                    ProviderStatus::Error,
                    Some("OpenRouter sign-in failed.".to_owned()),
                )
                .await;
            }
        }
    }

    async fn finish(&self, kind: ProviderKind, phase: ProviderStatus, error: Option<String>) {
        let mut state = self.state.lock().await;
        if state.kind != Some(kind) {
            return;
        }
        state.phase = phase;
        state.error = error;
        state.authorize_url = None;
        state.expires_at = None;
        state.cancel = None;
    }
}

fn auth_error(error: AuthError) -> String {
    format!("OpenRouter sign-in could not start ({}).", error.code())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mail_agent_secrets::MemoryStore;
    use serde_json::Value;

    fn registry(dir: &std::path::Path) -> (ModelRegistry, Arc<MemoryStore>) {
        let store = Arc::new(MemoryStore::new());
        let registry = ModelRegistry::open(
            dir,
            store.clone(),
            Arc::new(AtomicBool::new(true)),
            Arc::new(RedactionStats::new()),
        );
        (registry, store)
    }

    fn custom(model: &str, base: &str) -> ProviderSaveRequest {
        ProviderSaveRequest {
            kind: ProviderKind::Custom,
            name: Some("Gateway".into()),
            base_url: Some(base.into()),
            model: model.into(),
            preset: None,
            api_key: Some("sk-test-provider-key".into()),
        }
    }

    #[test]
    fn saves_and_lists_without_exposing_the_key() {
        let directory = tempfile::tempdir().unwrap();
        let (registry, store) = registry(directory.path());
        let list = registry
            .save(custom("model-a", "https://gateway.example.test/v1"))
            .unwrap();
        assert_eq!(list.profiles.len(), 3);
        let custom = list
            .profiles
            .iter()
            .find(|profile| profile.kind == ProviderKind::Custom)
            .unwrap();
        assert!(custom.configured);
        assert_eq!(custom.status, ProviderStatus::Connected);
        assert_eq!(custom.host.as_deref(), Some("gateway.example.test"));

        let key = SecretKey::new("llm/custom", "default/api-key");
        assert_eq!(
            store.get_str(&key).unwrap().unwrap().as_str(),
            "sk-test-provider-key"
        );
        let raw = std::fs::read_to_string(directory.path().join(PROVIDERS_FILE)).unwrap();
        assert!(!raw.contains("sk-test-provider-key"));
        let serialized = serde_json::to_string(&list).unwrap();
        assert!(!serialized.contains("sk-test-provider-key"));
        assert!(!serialized.contains("test-provider"));
    }

    #[test]
    fn selects_and_builds_a_model() {
        let directory = tempfile::tempdir().unwrap();
        let (registry, _store) = registry(directory.path());
        registry
            .save(custom("model-a", "https://gateway.example.test/v1"))
            .unwrap();
        let (list, model) = registry.select(Some(ProviderKind::Custom)).unwrap();
        assert_eq!(list.selected, Some(ProviderKind::Custom));
        assert!(model.is_some());
        assert!(registry.selected_model_or_none().is_some());
    }

    #[test]
    fn removes_the_profile_and_its_key() {
        let directory = tempfile::tempdir().unwrap();
        let (registry, store) = registry(directory.path());
        registry
            .save(custom("model-a", "https://gateway.example.test/v1"))
            .unwrap();
        registry.remove(ProviderKind::Custom).unwrap();
        let key = SecretKey::new("llm/custom", "default/api-key");
        assert!(store.get_str(&key).unwrap().is_none());
        assert_eq!(registry.selected(), None);
    }

    #[test]
    fn rejects_remote_http_and_url_credentials() {
        let directory = tempfile::tempdir().unwrap();
        let (registry, _store) = registry(directory.path());
        assert!(
            registry
                .save(custom("m", "http://remote.example.test/v1"))
                .is_err()
        );
        assert!(
            registry
                .save(custom("m", "https://user:pass@example.test/v1"))
                .is_err()
        );
        assert!(
            registry
                .save(custom("m", "https://example.test/v1?key=secret"))
                .is_err()
        );
        assert!(
            registry
                .save(custom("m", "https://example.test/v1#fragment"))
                .is_err()
        );
    }

    #[test]
    fn a_corrupt_file_does_not_erase_the_ui_or_panic() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join(PROVIDERS_FILE), b"{not json").unwrap();
        let (registry, _store) = registry(directory.path());
        let list = registry.list();
        assert_eq!(list.profiles.len(), 3);
        assert!(list.error.is_some());
        assert_eq!(list.selected, None);
    }

    #[test]
    fn provider_views_are_display_safe() {
        let directory = tempfile::tempdir().unwrap();
        let (registry, _store) = registry(directory.path());
        let list = registry
            .save(custom("m", "https://gateway.example.test/v1"))
            .unwrap();
        let value: Value = serde_json::to_value(&list).unwrap();
        assert!(
            value["profiles"][2]["baseUrl"]
                .as_str()
                .unwrap()
                .contains("gateway.example.test")
        );
        assert!(value["profiles"][2].get("apiKey").is_none());
    }
}
