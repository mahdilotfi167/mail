//! Codex CLI wire contract. Recheck upstream before changing the pinned client.

pub const ISSUER: &str = "https://auth.openai.com";
pub const DEVICE_URL: &str = "https://auth.openai.com/codex/device";
pub const CALLBACK_HOST: &str = "127.0.0.1";
pub const CALLBACK_PATH: &str = "/auth/callback";
pub const PORTS: &[u16] = &[1455, 1457];
pub(crate) const CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
pub(crate) const CLIENT_VERSION: &str = "0.174.0";
pub(crate) const ORIGINATOR: &str = "codex_cli_rs";
pub(crate) const SCOPE: &str =
    "openid profile email offline_access api.connectors.read api.connectors.invoke";
pub(crate) const BACKEND: &str = "https://chatgpt.com/backend-api/codex";
