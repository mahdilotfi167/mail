//! OpenRouter's standards-based PKCE sign-in.
//!
//! The browser flow uses `https://openrouter.ai/auth` with a loopback callback;
//! the headless fallback omits `callback_url` and exchanges the pasted code.
//! Both end at `POST /api/v1/auth/keys`, which returns a user-owned API key.
//! Disconnecting only removes the local keychain copy; revoking is done on the
//! OpenRouter dashboard.

use agent_api::{LlmError, LlmErrorKind};
use mail_agent_secrets::SecretValue;
use serde_json::{Value, json};
use url::Url;

use crate::http::{MAX_AUTH_BODY, map_reqwest_error, map_status, read_bounded, reject_redirect};

use super::{AuthError, Pkce};

/// The OpenRouter authorization page.
pub const AUTHORIZE_ENDPOINT: &str = "https://openrouter.ai/auth";
/// The key exchange endpoint.
pub const KEYS_ENDPOINT: &str = "https://openrouter.ai/api/v1/auth/keys";

/// Build the browser authorization URL.
///
/// `callback_url` is `None` for the headless fallback, where OpenRouter shows a
/// code that the user pastes into the app.
pub fn authorize_url(
    callback_url: Option<&str>,
    pkce: &Pkce,
    state: &str,
) -> Result<String, AuthError> {
    let mut url = Url::parse(AUTHORIZE_ENDPOINT).map_err(|_| AuthError::Response)?;
    {
        let mut query = url.query_pairs_mut();
        if let Some(callback_url) = callback_url {
            query.append_pair("callback_url", callback_url);
        }
        query.append_pair("code_challenge", pkce.challenge());
        query.append_pair("code_challenge_method", "S256");
        query.append_pair("state", state);
        query.append_pair("key_label", "Mail Agent");
    }
    Ok(url.to_string())
}

/// A hardened client for the fixed OpenRouter endpoints.
pub fn auth_client() -> Result<reqwest::Client, LlmError> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(10))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|_| LlmError::new(LlmErrorKind::Network, "could not build the sign-in client"))
}

/// Exchange an authorization code for an OpenRouter API key.
///
/// The returned [`SecretValue`] redacts `Debug` and zeroizes on drop. No
/// response body, request body or key ever appears in an error.
pub async fn exchange_key(code: &str, verifier: &str) -> Result<SecretValue, LlmError> {
    let client = auth_client()?;
    exchange_key_with_client(&client, KEYS_ENDPOINT, code, verifier).await
}

/// The testable exchange with an explicit endpoint.
pub async fn exchange_key_with_client(
    client: &reqwest::Client,
    endpoint: &str,
    code: &str,
    verifier: &str,
) -> Result<SecretValue, LlmError> {
    validate_exchange(endpoint, code, verifier)?;
    let response = client
        .post(endpoint)
        .json(&json!({
            "code": code,
            "code_verifier": verifier,
            "code_challenge_method": "S256",
        }))
        .send()
        .await
        .map_err(map_reqwest_error)?;
    let status = response.status();
    reject_redirect(status)?;
    if !status.is_success() {
        return Err(map_status(status.as_u16()));
    }
    let body = read_bounded(response, MAX_AUTH_BODY).await?;
    let value: Value = serde_json::from_slice(&body)
        .map_err(|_| LlmError::new(LlmErrorKind::Provider, "the sign-in response was invalid"))?;
    let key = value
        .get("key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|key| !key.is_empty() && key.len() <= 4096)
        .filter(|key| !key.chars().any(char::is_control))
        .ok_or_else(|| {
            LlmError::new(
                LlmErrorKind::Provider,
                "the provider did not return an API key",
            )
        })?;
    Ok(SecretValue::from(key))
}

fn validate_exchange(endpoint: &str, code: &str, verifier: &str) -> Result<(), LlmError> {
    let url = Url::parse(endpoint)
        .map_err(|_| LlmError::new(LlmErrorKind::InvalidRequest, "invalid sign-in endpoint"))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(LlmError::new(
            LlmErrorKind::InvalidRequest,
            "invalid sign-in endpoint",
        ));
    }
    if url.scheme() == "http" && !is_loopback(&url) {
        return Err(LlmError::new(
            LlmErrorKind::InvalidRequest,
            "the sign-in endpoint must use https",
        ));
    }
    if code.trim().is_empty()
        || code.len() > 4096
        || code.chars().any(char::is_control)
        || verifier.trim().is_empty()
        || verifier.len() > 128
        || verifier.chars().any(char::is_control)
    {
        return Err(LlmError::new(
            LlmErrorKind::InvalidRequest,
            "invalid sign-in code",
        ));
    }
    Ok(())
}

fn is_loopback(url: &Url) -> bool {
    url.host_str().is_some_and(|host| {
        host.trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorize_url_carries_pkce_and_optional_callback() {
        let pkce = Pkce::from_verifier("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap();
        let url = authorize_url(Some("http://localhost:1455/callback"), &pkce, "state-1").unwrap();
        assert!(url.starts_with(AUTHORIZE_ENDPOINT));
        assert!(url.contains("code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("callback_url=http%3A%2F%2Flocalhost%3A1455%2Fcallback"));
        assert!(url.contains("key_label=Mail+Agent"));
        assert!(url.contains("state=state-1"));

        let headless = authorize_url(None, &pkce, "state-2").unwrap();
        assert!(!headless.contains("callback_url="));
        assert!(headless.contains("state=state-2"));
    }

    #[test]
    fn exchange_rejects_bad_endpoints_and_codes() {
        let client = auth_client().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            assert!(
                exchange_key_with_client(&client, "http://evil.example/keys", "code", "verifier")
                    .await
                    .is_err()
            );
            assert!(
                exchange_key_with_client(&client, KEYS_ENDPOINT, "", "verifier")
                    .await
                    .is_err()
            );
        });
    }

    #[tokio::test]
    async fn exchange_returns_a_redacted_secret() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = [0u8; 4096];
            let _ = socket.read(&mut buffer).await.unwrap();
            let body = "{\"key\":\"test-openrouter-key\"}";
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        });

        let client = auth_client().unwrap();
        let endpoint = format!("http://127.0.0.1:{port}/keys");
        let secret = exchange_key_with_client(
            &client,
            &endpoint,
            "code",
            "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk",
        )
        .await
        .unwrap();
        assert_eq!(secret.expose_str().unwrap(), "test-openrouter-key");
        assert!(!format!("{secret:?}").contains("test-openrouter-key"));
        server.await.unwrap();
    }
}
