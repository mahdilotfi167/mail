//! HTTP transport with a connection-bound NTLM handshake.
//!
//! `reqwest` is used with HTTP/1.1 only. NTLM authenticates a TCP connection,
//! not an individual request, so connection reuse is a measured part of the
//! spike rather than an incidental optimisation.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, WWW_AUTHENTICATE};
use reqwest::{Certificate, Proxy, StatusCode, Url};
use thiserror::Error;
use tower::{Layer, Service};

use crate::auth::{AuthError, Credentials, Handshake};
use crate::ews::{
    EwsError, EwsResponse, MAX_RESPONSE_BYTES, Operation, find_item_envelope, get_folder_envelope,
    parse_response,
};

const MAX_BODY_BYTES: usize = MAX_RESPONSE_BYTES;

/// Small pause after a completed response so reqwest's pool can register the
/// now-idle connection. Without it, a fast loopback peer can cause the next
/// request (including the NTLM Type 3 message) to open a second connection.
pub const POOL_SETTLE_MS: u64 = 2;

/// Where the diagnostic should send traffic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyMode {
    /// Let reqwest read the platform/environment proxy settings.
    System,
    /// Ignore all proxy settings.
    None,
    /// Use this one proxy for all requests.
    Explicit(String),
}

/// HTTP/TLS settings for the diagnostic.
#[derive(Debug, Clone)]
pub struct TransportConfig {
    pub url: Url,
    pub proxy: ProxyMode,
    pub ca_file: Option<std::path::PathBuf>,
    pub connect_timeout: Duration,
    pub request_timeout: Duration,
    pub exchange_version: String,
}

impl TransportConfig {
    pub fn proxy_label(&self) -> String {
        match &self.proxy {
            ProxyMode::System => "system".to_owned(),
            ProxyMode::None => "none".to_owned(),
            ProxyMode::Explicit(value) => redact_url(value),
        }
    }
}

/// Counters filled while the diagnostic runs.
#[derive(Debug, Default)]
pub struct Stats {
    pub connections_opened: AtomicU64,
    pub probes: AtomicU64,
    pub handshakes: AtomicU64,
    pub reauths: AtomicU64,
    pub requests: AtomicU64,
    pub statuses: Mutex<BTreeMap<u16, u64>>,
}

impl Stats {
    fn record_status(&self, status: StatusCode) {
        let mut statuses = self.statuses.lock().expect("status counter poisoned");
        *statuses.entry(status.as_u16()).or_default() += 1;
    }

    pub fn statuses_snapshot(&self) -> BTreeMap<u16, u64> {
        self.statuses
            .lock()
            .expect("status counter poisoned")
            .clone()
    }

    pub fn connections(&self) -> u64 {
        self.connections_opened.load(Ordering::SeqCst)
    }

    pub fn handshakes(&self) -> u64 {
        self.handshakes.load(Ordering::SeqCst)
    }

    pub fn reauths(&self) -> u64 {
        self.reauths.load(Ordering::SeqCst)
    }

    pub fn probes(&self) -> u64 {
        self.probes.load(Ordering::SeqCst)
    }

    pub fn requests(&self) -> u64 {
        self.requests.load(Ordering::SeqCst)
    }
}

/// A small read-only EWS client with one NTLM session.
///
/// The session is intentionally not `Clone`: credentials and the
/// authenticated-connection assumption belong to one client instance.
pub struct EwsClient {
    client: reqwest::Client,
    url: Url,
    credentials: Credentials,
    authenticated: bool,
    stats: Arc<Stats>,
    exchange_version: String,
}

impl EwsClient {
    pub fn new(credentials: Credentials, config: &TransportConfig) -> Result<Self, TransportError> {
        let stats = Arc::new(Stats::default());
        let mut builder = reqwest::Client::builder()
            .http1_only()
            .pool_max_idle_per_host(1)
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_keepalive(Duration::from_secs(30))
            .connect_timeout(config.connect_timeout)
            .timeout(config.request_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("spike-ntlm/", env!("CARGO_PKG_VERSION")))
            .connector_layer(ConnectionCounterLayer::new(stats.clone()));

        match &config.proxy {
            ProxyMode::System => {}
            ProxyMode::None => {
                builder = builder.no_proxy();
            }
            ProxyMode::Explicit(proxy) => {
                let proxy = Proxy::all(proxy)
                    .map_err(|e| TransportError::Config(format!("invalid proxy URL: {e}")))?;
                builder = builder.proxy(proxy);
            }
        }

        if let Some(path) = &config.ca_file {
            let pem = std::fs::read(path).map_err(|e| {
                TransportError::Config(format!("cannot read CA file {}: {e}", path.display()))
            })?;
            let cert = Certificate::from_pem(&pem)
                .map_err(|e| TransportError::Config(format!("invalid CA PEM: {e}")))?;
            builder = builder.add_root_certificate(cert);
        }

        let client = builder
            .build()
            .map_err(|e| TransportError::Config(format!("cannot build HTTP client: {e}")))?;

        Ok(Self {
            client,
            url: config.url.clone(),
            credentials,
            authenticated: false,
            stats,
            exchange_version: config.exchange_version.clone(),
        })
    }

    pub fn stats(&self) -> Arc<Stats> {
        self.stats.clone()
    }

    pub async fn get_folder(&mut self) -> Result<EwsResponse, TransportError> {
        self.execute(
            Operation::GetFolder,
            &get_folder_envelope(&self.exchange_version),
        )
        .await
    }

    pub async fn find_item(&mut self, offset: u32) -> Result<EwsResponse, TransportError> {
        self.execute(
            Operation::FindItem,
            &find_item_envelope(&self.exchange_version, offset, 1),
        )
        .await
    }

    async fn execute(&mut self, op: Operation, body: &str) -> Result<EwsResponse, TransportError> {
        let raw = if self.authenticated {
            self.stats.requests.fetch_add(1, Ordering::SeqCst);
            let response = self.send_raw(body, None, op).await?;
            if response.status == StatusCode::UNAUTHORIZED {
                // A pooled connection may have been closed by the server. NTLM
                // must be negotiated again on the replacement connection.
                self.authenticated = false;
                self.stats.reauths.fetch_add(1, Ordering::SeqCst);
                self.handshake_and_send(body, op).await?
            } else {
                response
            }
        } else {
            self.stats.requests.fetch_add(1, Ordering::SeqCst);
            self.handshake_and_send(body, op).await?
        };

        check_http_status(raw.status)?;
        let parsed = parse_response(&raw.body)?;
        if parsed.fault_code.is_some() || parsed.fault_string.is_some() {
            return Err(TransportError::SoapFault {
                code: parsed.fault_code.clone().unwrap_or_default(),
                message: parsed.fault_string.clone().unwrap_or_default(),
            });
        }
        if !parsed.is_success() {
            return Err(TransportError::EwsStatus {
                status: parsed.status_label(),
                message: parsed.message_text.clone().unwrap_or_default(),
            });
        }
        Ok(parsed)
    }

    async fn handshake_and_send(
        &mut self,
        body: &str,
        op: Operation,
    ) -> Result<RawResponse, TransportError> {
        let mut handshake = Handshake::new(&self.credentials)?;
        let type1 = handshake.negotiate()?;
        let probe_authorization = authorization_header(&type1);

        self.stats.probes.fetch_add(1, Ordering::SeqCst);
        let probe = self.send_raw("", Some(&probe_authorization), op).await?;
        if probe.status != StatusCode::UNAUTHORIZED {
            return Err(TransportError::UnexpectedProbeStatus(probe.status.as_u16()));
        }

        let challenge = ntlm_challenge(&probe.headers)?;
        if challenge.is_empty() {
            return Err(TransportError::MissingChallenge);
        }

        let type3 = handshake.authenticate(&challenge)?;
        debug_assert!(handshake.is_complete());
        let response = self
            .send_raw(body, Some(&authorization_header(&type3)), op)
            .await?;

        if response.status == StatusCode::UNAUTHORIZED {
            return Err(TransportError::AuthenticationRejected);
        }
        if response.status == StatusCode::FORBIDDEN {
            return Err(TransportError::Forbidden);
        }
        if response.status.as_u16() == 440 {
            return Err(TransportError::SessionExpired);
        }
        if response.status.is_success() {
            self.stats.handshakes.fetch_add(1, Ordering::SeqCst);
            self.authenticated = true;
        }
        Ok(response)
    }

    async fn send_raw(
        &self,
        body: &str,
        authorization: Option<&str>,
        op: Operation,
    ) -> Result<RawResponse, TransportError> {
        let mut request = self
            .client
            .post(self.url.clone())
            .header(CONTENT_TYPE, "text/xml; charset=utf-8")
            .header("SOAPAction", op.soap_action())
            .body(body.to_owned());
        if let Some(value) = authorization {
            request = request.header(AUTHORIZATION, value);
        }

        let response = request.send().await.map_err(|e| {
            // reqwest's Display never includes request headers, but keep the
            // message deliberately short anyway.
            TransportError::Http(e.to_string())
        })?;
        let status = response.status();
        if std::env::var_os("SPIKE_NTLM_DEBUG_HTTP").is_some() {
            eprintln!(
                "client {} {} -> {}",
                op.action(),
                authorization
                    .map(|value| value.split_whitespace().next().unwrap_or("?"))
                    .unwrap_or("none"),
                status.as_u16()
            );
        }
        self.stats.record_status(status);

        if let Some(length) = response.content_length()
            && length > MAX_BODY_BYTES as u64
        {
            return Err(TransportError::ResponseTooLarge(length as usize));
        }

        let headers = response.headers().clone();
        let body = read_bounded(response).await?;
        // Give reqwest's pool a chance to register the now-idle connection.
        // Loopback responses can otherwise race the pool bookkeeping and make
        // a sequential client open a second connection. This is deliberately
        // tiny and is reported so it cannot be mistaken for a protocol delay.
        tokio::time::sleep(Duration::from_millis(POOL_SETTLE_MS)).await;
        Ok(RawResponse {
            status,
            headers,
            body,
        })
    }
}

struct RawResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

async fn read_bounded(mut response: reqwest::Response) -> Result<Vec<u8>, TransportError> {
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| TransportError::Http(e.to_string()))?
    {
        if body.len().saturating_add(chunk.len()) > MAX_BODY_BYTES {
            return Err(TransportError::ResponseTooLarge(body.len() + chunk.len()));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn authorization_header(token: &[u8]) -> String {
    format!("NTLM {}", BASE64.encode(token))
}

fn ntlm_challenge(headers: &HeaderMap) -> Result<Vec<u8>, TransportError> {
    for value in headers.get_all(WWW_AUTHENTICATE) {
        let Ok(value) = value.to_str() else {
            continue;
        };
        // A server may combine schemes: `Negotiate, NTLM <token>`.
        for part in value.split(',') {
            let part = part.trim();
            let mut words = part.splitn(2, char::is_whitespace);
            let scheme = words.next().unwrap_or_default();
            if !scheme.eq_ignore_ascii_case("NTLM") {
                continue;
            }
            let token = words.next().unwrap_or_default().trim();
            if token.is_empty() {
                return Ok(Vec::new());
            }
            return BASE64
                .decode(token)
                .map_err(|_| TransportError::MalformedChallenge);
        }
    }
    Err(TransportError::MissingChallenge)
}

fn check_http_status(status: StatusCode) -> Result<(), TransportError> {
    match status {
        status if status.is_success() => Ok(()),
        StatusCode::UNAUTHORIZED => Err(TransportError::AuthenticationRejected),
        StatusCode::FORBIDDEN => Err(TransportError::Forbidden),
        status if status.as_u16() == 440 => Err(TransportError::SessionExpired),
        status if status.is_redirection() => Err(TransportError::Redirected(status.as_u16())),
        status if status.is_server_error() => Err(TransportError::ServerError(status.as_u16())),
        other => Err(TransportError::UnexpectedStatus(other.as_u16())),
    }
}

fn redact_url(value: &str) -> String {
    match Url::parse(value) {
        Ok(mut url) => {
            if !url.username().is_empty() || url.password().is_some() {
                let _ = url.set_username("redacted");
                let _ = url.set_password(Some("redacted"));
            }
            url.to_string()
        }
        Err(_) => "<unparseable proxy URL>".to_owned(),
    }
}

// ---------------------------------------------------------------------------
// Connection counting
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct ConnectionCounterLayer {
    counter: Arc<Stats>,
}

impl ConnectionCounterLayer {
    fn new(counter: Arc<Stats>) -> Self {
        Self { counter }
    }
}

impl<S> Layer<S> for ConnectionCounterLayer {
    type Service = ConnectionCounter<S>;

    fn layer(&self, inner: S) -> Self::Service {
        ConnectionCounter {
            inner,
            counter: self.counter.clone(),
        }
    }
}

#[derive(Clone)]
struct ConnectionCounter<S> {
    inner: S,
    counter: Arc<Stats>,
}

impl<S, R> Service<R> for ConnectionCounter<S>
where
    S: Service<R> + Clone + Send + 'static,
    S::Future: Send + 'static,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: R) -> Self::Future {
        self.counter
            .connections_opened
            .fetch_add(1, Ordering::SeqCst);
        let future = self.inner.call(request);
        Box::pin(future)
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("configuration error: {0}")]
    Config(String),
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("NTLM error: {0}")]
    Auth(#[from] AuthError),
    #[error("EWS error: {0}")]
    Ews(#[from] EwsError),
    #[error("NTLM probe returned HTTP {0}, expected 401")]
    UnexpectedProbeStatus(u16),
    #[error("server did not advertise an NTLM challenge")]
    MissingChallenge,
    #[error("server advertised a malformed NTLM challenge")]
    MalformedChallenge,
    #[error("server rejected the NTLM Type 3 message")]
    AuthenticationRejected,
    #[error("server refused authorization (HTTP 403)")]
    Forbidden,
    #[error("the Exchange session expired (HTTP 440)")]
    SessionExpired,
    #[error("server redirected the request (HTTP {0}); redirects are not followed")]
    Redirected(u16),
    #[error("Exchange server error (HTTP {0})")]
    ServerError(u16),
    #[error("unexpected HTTP status {0}")]
    UnexpectedStatus(u16),
    #[error("response exceeded the {0}-byte limit")]
    ResponseTooLarge(usize),
    #[error("SOAP fault {code}: {message}")]
    SoapFault { code: String, message: String },
    #[error("EWS returned {status}: {message}")]
    EwsStatus { status: String, message: String },
}

impl TransportError {
    /// A short classification suitable for a JSON report.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Config(_) => "configuration",
            Self::Http(_) => "network",
            Self::Auth(_) => "ntlm",
            Self::Ews(_) => "ews-parse",
            Self::UnexpectedProbeStatus(_) | Self::MissingChallenge | Self::MalformedChallenge => {
                "ntlm-protocol"
            }
            Self::AuthenticationRejected => "authentication",
            Self::Forbidden => "authorization",
            Self::SessionExpired => "session",
            Self::Redirected(_) => "redirect",
            Self::ServerError(_) => "server",
            Self::UnexpectedStatus(_) => "http",
            Self::ResponseTooLarge(_) => "limit",
            Self::SoapFault { .. } => "soap-fault",
            Self::EwsStatus { .. } => "ews-status",
        }
    }
}

// Keep a small helper testable without starting a server.
pub fn is_safe_read_operation(op: Operation) -> bool {
    matches!(op, Operation::GetFolder | Operation::FindItem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bare_and_combined_challenges() {
        let mut headers = HeaderMap::new();
        headers.append(
            WWW_AUTHENTICATE,
            "Negotiate, NTLM TlRMTVNTUAACAAAABgAGADgAAAAFAoKi"
                .parse()
                .unwrap(),
        );
        let decoded = ntlm_challenge(&headers).unwrap();
        assert_eq!(&decoded[0..8], b"NTLMSSP\0");
    }

    #[test]
    fn rejects_missing_or_malformed_challenge() {
        let headers = HeaderMap::new();
        assert!(matches!(
            ntlm_challenge(&headers),
            Err(TransportError::MissingChallenge)
        ));

        let mut headers = HeaderMap::new();
        headers.append(WWW_AUTHENTICATE, "NTLM !!!".parse().unwrap());
        assert!(matches!(
            ntlm_challenge(&headers),
            Err(TransportError::MalformedChallenge)
        ));
    }

    #[test]
    fn redacts_proxy_credentials() {
        let label = redact_url("http://alice:secret@proxy.example:8080");
        assert!(label.contains("redacted"));
        assert!(!label.contains("alice"));
        assert!(!label.contains("secret"));
    }

    #[test]
    fn all_supported_operations_are_reads() {
        assert!(is_safe_read_operation(Operation::GetFolder));
        assert!(is_safe_read_operation(Operation::FindItem));
    }
}
