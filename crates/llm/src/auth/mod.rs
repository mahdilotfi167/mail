//! Shared OAuth primitives: PKCE, state, a one-shot loopback callback and
//! fixed-error responses.
//!
//! The listener is loopback-only, accepts one callback, checks the `Host`
//! header (DNS-rebinding defence) and the PKCE `state`, and never writes a
//! token, code or provider error into its response.
//!
//! Credentials exchanged by a provider flow are returned as
//! [`mail_agent_secrets::SecretValue`], which redacts itself in `Debug` and
//! zeroizes on drop.

pub mod openrouter;

use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use getrandom::fill as fill_random;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_util::sync::CancellationToken;
use url::Url;

/// One bounded HTTP request header.
const MAX_HEADER_BYTES: usize = 8 * 1024;
/// One callback connection may take this long to send its request.
const CALLBACK_READ_TIMEOUT: Duration = Duration::from_secs(10);

/// A fixed, typed sign-in failure. It never contains provider text or a secret.
#[derive(Clone, Debug, Eq, Error, PartialEq)]
pub enum AuthError {
    #[error("could not generate a secure random value")]
    Random,
    #[error("the PKCE verifier is invalid")]
    InvalidVerifier,
    #[error("the local sign-in listener is unavailable")]
    Listener,
    #[error("sign-in timed out")]
    Timeout,
    #[error("sign-in was cancelled")]
    Cancelled,
    #[error("the sign-in callback was not valid")]
    InvalidCallback,
    #[error("the sign-in callback host was not valid")]
    InvalidHost,
    #[error("the sign-in callback path was not found")]
    InvalidPath,
    #[error("the sign-in state did not match")]
    StateMismatch,
    #[error("the provider reported a sign-in error")]
    Provider,
    #[error("the sign-in response was invalid")]
    Response,
    #[error("the sign-in request failed")]
    Network,
}

impl AuthError {
    /// A stable machine-readable code for IPC and tests.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Random => "random",
            Self::InvalidVerifier => "invalid_verifier",
            Self::Listener => "listener",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::InvalidCallback => "invalid_callback",
            Self::InvalidHost => "invalid_host",
            Self::InvalidPath => "invalid_path",
            Self::StateMismatch => "state",
            Self::Provider => "provider",
            Self::Response => "response",
            Self::Network => "network",
        }
    }
}

/// A PKCE verifier and its S256 challenge.
pub struct Pkce {
    verifier: String,
    challenge: String,
}

impl Pkce {
    /// Generate a random verifier (43 base64url characters) and challenge.
    pub fn generate() -> Result<Self, AuthError> {
        let mut bytes = [0u8; 32];
        fill_random(&mut bytes).map_err(|_| AuthError::Random)?;
        Self::from_verifier(URL_SAFE_NO_PAD.encode(bytes))
    }

    /// Build a challenge from an existing RFC 7636 verifier.
    pub fn from_verifier(verifier: impl Into<String>) -> Result<Self, AuthError> {
        let verifier = verifier.into();
        if !(43..=128).contains(&verifier.len())
            || !verifier.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
            })
        {
            return Err(AuthError::InvalidVerifier);
        }
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        Ok(Self {
            verifier,
            challenge,
        })
    }

    /// The secret verifier sent only in the token exchange.
    pub fn verifier(&self) -> &str {
        &self.verifier
    }

    /// The S256 challenge sent in the authorize URL.
    pub fn challenge(&self) -> &str {
        &self.challenge
    }
}

/// A random, URL-safe OAuth state value.
pub fn random_state() -> Result<String, AuthError> {
    let mut bytes = [0u8; 32];
    fill_random(&mut bytes).map_err(|_| AuthError::Random)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// The result of one accepted loopback callback.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CallbackOutcome {
    pub code: String,
}

/// A one-shot loopback listener for an OAuth callback.
pub struct LoopbackCallback {
    listener: TcpListener,
    port: u16,
    path: &'static str,
}

impl LoopbackCallback {
    /// Bind one of `ports` on `127.0.0.1`, in order.
    ///
    /// Port `0` asks the OS for a free port and is useful in tests.
    pub async fn bind(ports: &[u16]) -> Result<Self, AuthError> {
        for &port in ports {
            if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)).await {
                let port = listener
                    .local_addr()
                    .map_err(|_| AuthError::Listener)?
                    .port();
                return Ok(Self {
                    listener,
                    port,
                    path: "/callback",
                });
            }
        }
        Err(AuthError::Listener)
    }

    /// The bound port.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The redirect URI to register with the provider.
    pub fn redirect_uri(&self) -> String {
        format!("http://localhost:{}{}", self.port, self.path)
    }

    /// Wait for one callback with the expected state.
    ///
    /// Wrong paths and hosts end the flow with an error. A wrong or missing
    /// `state` answers 400 and keeps the listener open until the deadline, so
    /// an unrelated local request cannot consume the flow.
    pub async fn wait(
        &self,
        expected_state: &str,
        cancel: CancellationToken,
        timeout: Duration,
    ) -> Result<CallbackOutcome, AuthError> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err(AuthError::Timeout);
            }
            let accept = tokio::select! {
                _ = cancel.cancelled() => return Err(AuthError::Cancelled),
                _ = tokio::time::sleep(remaining) => return Err(AuthError::Timeout),
                accepted = self.listener.accept() => accepted,
            };
            let (socket, _) = accept.map_err(|_| AuthError::Listener)?;
            let handled =
                tokio::time::timeout(CALLBACK_READ_TIMEOUT, self.handle(socket, expected_state))
                    .await;
            match handled {
                Ok(Handled::Accepted(outcome)) => return Ok(outcome),
                Ok(Handled::Retry) => continue,
                Ok(Handled::Reject(error)) => return Err(error),
                // A stalled connection must not consume the flow.
                Err(_) => continue,
            }
        }
    }

    async fn handle(&self, mut socket: TcpStream, expected_state: &str) -> Handled {
        let Some((method, target, host)) = read_request(&mut socket).await else {
            respond(&mut socket, "400 Bad Request", "Invalid sign-in request.").await;
            return Handled::Reject(AuthError::InvalidCallback);
        };
        if method != "GET" {
            respond(&mut socket, "405 Method Not Allowed", "Use GET.").await;
            return Handled::Reject(AuthError::InvalidCallback);
        }
        let local_ip = format!("127.0.0.1:{}", self.port);
        let local_host = format!("localhost:{}", self.port);
        if !host.eq_ignore_ascii_case(&local_ip) && !host.eq_ignore_ascii_case(&local_host) {
            respond(&mut socket, "400 Bad Request", "Invalid sign-in host.").await;
            return Handled::Reject(AuthError::InvalidHost);
        }
        let Ok(url) = Url::parse(&format!("http://{host}{target}")) else {
            respond(&mut socket, "400 Bad Request", "Invalid sign-in request.").await;
            return Handled::Reject(AuthError::InvalidCallback);
        };
        if url.path() != self.path {
            respond(&mut socket, "404 Not Found", "Not found.").await;
            return Handled::Reject(AuthError::InvalidPath);
        }

        let mut code = None;
        let mut state = None;
        let mut provider_error = false;
        for (name, value) in url.query_pairs() {
            match name.as_ref() {
                "code" => code = Some(value.into_owned()),
                "state" => state = Some(value.into_owned()),
                "error" => provider_error = true,
                _ => {}
            }
        }
        if provider_error {
            respond(
                &mut socket,
                "400 Bad Request",
                "The provider reported a sign-in error. Return to Mail Agent.",
            )
            .await;
            return Handled::Reject(AuthError::Provider);
        }
        if state.as_deref() != Some(expected_state) {
            respond(&mut socket, "400 Bad Request", "Invalid sign-in state.").await;
            return Handled::Retry;
        }
        let Some(code) = code.filter(|code| !code.is_empty()) else {
            respond(&mut socket, "400 Bad Request", "Missing sign-in code.").await;
            return Handled::Retry;
        };

        respond(
            &mut socket,
            "200 OK",
            "You can close this tab and return to Mail Agent.",
        )
        .await;
        Handled::Accepted(CallbackOutcome { code })
    }
}

enum Handled {
    Accepted(CallbackOutcome),
    Retry,
    Reject(AuthError),
}

async fn read_request(socket: &mut TcpStream) -> Option<(String, String, String)> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        if buffer.len() >= MAX_HEADER_BYTES {
            return None;
        }
        let read = socket.read(&mut chunk).await.ok()?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    let request = String::from_utf8(buffer).ok()?;
    let mut lines = request.split("\r\n");
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_owned();
    let target = first.next()?.to_owned();
    let host = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("host"))
        .map(|(_, value)| value.trim().to_owned())?;
    Some((method, target, host))
}

async fn respond(socket: &mut TcpStream, status: &str, message: &str) {
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Mail Agent</title></head>\
         <body><p>{message}</p></body></html>"
    );
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = socket.write_all(response.as_bytes()).await;
    let _ = socket.shutdown().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn matches_the_rfc_7636_vector() {
        let pkce = Pkce::from_verifier("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap();
        assert_eq!(
            pkce.challenge(),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn rejects_short_or_unsafe_verifiers() {
        assert!(Pkce::from_verifier("short").is_err());
        assert!(Pkce::from_verifier("a".repeat(43) + " ").is_err());
    }

    #[test]
    fn generated_values_are_url_safe() {
        let pkce = Pkce::generate().unwrap();
        assert!(pkce.verifier().len() >= 43);
        assert!(pkce.verifier().bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
        }));
        let state = random_state().unwrap();
        assert!(state.len() >= 32);
        assert!(!state.contains(['+', '/', '=']));
    }

    #[tokio::test]
    async fn listener_rejects_wrong_state_without_consuming_the_flow() {
        let listener = LoopbackCallback::bind(&[0]).await.unwrap();
        let redirect = listener.redirect_uri();
        let state = random_state().unwrap();
        let expected = state.clone();
        let cancel = CancellationToken::new();
        let task = tokio::spawn(async move {
            listener
                .wait(&expected, cancel, Duration::from_secs(5))
                .await
        });

        // A wrong state is rejected and the listener stays open.
        let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port_of(&redirect)))
            .await
            .unwrap();
        let request = format!(
            "GET /callback?code=bad&state=wrong HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
            port_of(&redirect)
        );
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 400"));

        // The real callback is still accepted.
        let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port_of(&redirect)))
            .await
            .unwrap();
        let request = format!(
            "GET /callback?code=good&state={state} HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
            port_of(&redirect)
        );
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 200"));

        let outcome = task.await.unwrap().unwrap();
        assert_eq!(outcome.code, "good");
    }

    #[tokio::test]
    async fn listener_rejects_a_foreign_host() {
        let listener = LoopbackCallback::bind(&[0]).await.unwrap();
        let port = listener.port();
        let cancel = CancellationToken::new();
        let task =
            tokio::spawn(
                async move { listener.wait("state", cancel, Duration::from_secs(5)).await },
            );
        let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let request = format!(
            "GET /callback?code=good&state=state HTTP/1.1\r\nHost: evil.example:{port}\r\n\r\n"
        );
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 400"));
        let error = task.await.unwrap().unwrap_err();
        assert_eq!(error, AuthError::InvalidHost);
    }

    fn port_of(redirect: &str) -> u16 {
        Url::parse(redirect)
            .unwrap()
            .port()
            .expect("redirect has a port")
    }
}
