//! HTTP transport for EWS.
//!
//! The transport sends exactly one request for an operation. NTLM may perform
//! its authentication probe and, if a pooled connection was closed, re-run the
//! handshake; it never retries a request after a 5xx, timeout or ambiguous
//! write response.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use reqwest::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, HeaderMap, WWW_AUTHENTICATE};
use reqwest::{Certificate, Proxy, StatusCode, Url};

use crate::auth::{Auth, Handshake};
use crate::envelope::Envelope;
use crate::error::MailError;
use crate::operation::Operation;
use crate::xml::{MAX_RESPONSE_BYTES, ParsedResponse, ensure_success, exact_item_response, parse_response};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyMode {
    System,
    None,
    Explicit(String),
}

#[derive(Debug, Clone)]
pub struct HttpConfig {
    pub endpoint: Url,
    pub auth: Auth,
    pub exchange_version: crate::types::ExchangeVersion,
    pub time_zone: Option<String>,
    pub proxy: ProxyMode,
    pub ca_file: Option<PathBuf>,
    pub connect_timeout: Duration,
    pub request_timeout: Duration,
    pub max_response_bytes: usize,
}

#[derive(Debug, Default)]
pub struct TransportStats {
    requests: AtomicU64,
    handshakes: AtomicU64,
    probes: AtomicU64,
    reauths: AtomicU64,
    statuses: Mutex<BTreeMap<u16, u64>>,
}

impl TransportStats {
    pub fn requests(&self) -> u64 {
        self.requests.load(Ordering::SeqCst)
    }

    pub fn handshakes(&self) -> u64 {
        self.handshakes.load(Ordering::SeqCst)
    }

    pub fn probes(&self) -> u64 {
        self.probes.load(Ordering::SeqCst)
    }

    pub fn reauths(&self) -> u64 {
        self.reauths.load(Ordering::SeqCst)
    }

    pub fn statuses(&self) -> BTreeMap<u16, u64> {
        self.statuses
            .lock()
            .expect("transport status counter poisoned")
            .clone()
    }

    fn status(&self, status: StatusCode) {
        let mut statuses = self
            .statuses
            .lock()
            .expect("transport status counter poisoned");
        *statuses.entry(status.as_u16()).or_default() += 1;
    }
}

pub(crate) struct Transport {
    client: reqwest::Client,
    endpoint: Url,
    host: String,
    auth: Auth,
    envelope: Envelope,
    max_response_bytes: usize,
    authenticated: bool,
    stats: Arc<TransportStats>,
}

#[derive(Clone, Copy)]
enum ResponseCheck { Normal, PerFolder, ExactItem }

impl Transport {
    pub fn new(config: HttpConfig) -> Result<Self, MailError> {
        let host = config
            .endpoint
            .host_str()
            .ok_or_else(|| MailError::Config("EWS endpoint has no host".to_owned()))?
            .to_owned();
        let stats = Arc::new(TransportStats::default());

        let mut builder = reqwest::Client::builder()
            .http1_only()
            .pool_max_idle_per_host(1)
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_keepalive(Duration::from_secs(30))
            .connect_timeout(config.connect_timeout)
            .timeout(config.request_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .user_agent(concat!("mail-agent-ews/", env!("CARGO_PKG_VERSION")));

        match &config.proxy {
            ProxyMode::System => {}
            ProxyMode::None => builder = builder.no_proxy(),
            ProxyMode::Explicit(proxy) => {
                let proxy = Proxy::all(proxy)
                    .map_err(|e| MailError::Config(format!("invalid proxy URL: {e}")))?;
                builder = builder.proxy(proxy);
            }
        }

        if let Some(path) = &config.ca_file {
            let pem = std::fs::read(path).map_err(|e| {
                MailError::Config(format!("cannot read CA file {}: {e}", path.display()))
            })?;
            let certificate = Certificate::from_pem(&pem)
                .map_err(|e| MailError::Config(format!("invalid CA PEM: {e}")))?;
            builder = builder.add_root_certificate(certificate);
        }

        let client = builder
            .build()
            .map_err(|e| MailError::Config(format!("cannot build HTTP client: {e}")))?;

        Ok(Self {
            client,
            endpoint: config.endpoint,
            host,
            auth: config.auth,
            envelope: Envelope {
                version: config.exchange_version,
                time_zone: config.time_zone,
            },
            max_response_bytes: config.max_response_bytes.min(MAX_RESPONSE_BYTES),
            authenticated: false,
            stats,
        })
    }

    pub fn stats(&self) -> Arc<TransportStats> {
        self.stats.clone()
    }

    pub async fn execute(
        &mut self,
        operation: Operation,
        attrs: &str,
        inner: &str,
    ) -> Result<ParsedResponse, MailError> {
        let body = self.envelope.wrap_with(operation, attrs, inner);
        self.execute_body(operation, &body, ResponseCheck::Normal).await
    }

    pub(crate) async fn execute_exact_item(&mut self, operation: Operation, attrs: &str, inner: &str) -> Result<ParsedResponse, MailError> {
        let body = self.envelope.wrap_with(operation, attrs, inner);
        self.execute_body(operation, &body, ResponseCheck::ExactItem).await
    }

    /// GetFolder reports each requested ID independently. Let the caller
    /// validate the individual outcomes rather than discarding a whole batch
    /// when an optional distinguished folder does not exist.
    pub(crate) async fn lookup_distinguished_ids(&mut self, inner: &str) -> Result<ParsedResponse, MailError> {
        let operation = Operation::GetFolder;
        let body = self.envelope.wrap_with(operation, "", inner);
        self.execute_body(operation, &body, ResponseCheck::PerFolder).await
    }

    async fn execute_body(
        &mut self,
        operation: Operation,
        body: &str,
        check: ResponseCheck,
    ) -> Result<ParsedResponse, MailError> {
        self.stats.requests.fetch_add(1, Ordering::SeqCst);

        let raw = if self.uses_ntlm() {
            if self.authenticated {
                let response = self.send_raw(body, None, operation).await?;
                if response.status == StatusCode::UNAUTHORIZED {
                    self.authenticated = false;
                    self.stats.reauths.fetch_add(1, Ordering::SeqCst);
                    self.handshake_and_send(body, operation).await?
                } else {
                    response
                }
            } else {
                self.handshake_and_send(body, operation).await?
            }
        } else {
            let authorization = self.auth.basic_header();
            self.send_raw(body, authorization.as_deref(), operation)
                .await?
        };

        if raw.status == StatusCode::UNAUTHORIZED {
            return Err(MailError::HttpStatus {
                status: 401,
                message: "authentication rejected".to_owned(),
            });
        }
        if raw.status == StatusCode::FORBIDDEN {
            return Err(MailError::HttpStatus {
                status: 403,
                message: "authorization refused".to_owned(),
            });
        }
        if raw.status.as_u16() == 440 {
            return Err(MailError::HttpStatus {
                status: 440,
                message: "Exchange session expired".to_owned(),
            });
        }
        if raw.status.is_redirection() {
            return Err(MailError::HttpStatus {
                status: raw.status.as_u16(),
                message: "redirects are not followed".to_owned(),
            });
        }
        if !raw.status.is_success() {
            if let Some(error) = definite_fault(&raw.body) {
                return Err(error);
            }
            return Err(MailError::HttpStatus {
                status: raw.status.as_u16(),
                message: String::from_utf8_lossy(&raw.body)
                    .chars()
                    .take(300)
                    .collect(),
            });
        }

        let parsed = parse_response(&raw.body, self.max_response_bytes)?;
        if matches!(check, ResponseCheck::ExactItem) && parsed.fault.is_none() {
            exact_item_response(&parsed.root, operation.action())?;
        }
        if !matches!(check, ResponseCheck::PerFolder) || parsed.fault.is_some() {
            ensure_success(&parsed)?;
        }
        Ok(parsed)
    }

    fn uses_ntlm(&self) -> bool {
        matches!(self.auth, Auth::Ntlm { .. })
    }

    async fn handshake_and_send(
        &mut self,
        body: &str,
        operation: Operation,
    ) -> Result<RawResponse, MailError> {
        let credentials = self
            .auth
            .ntlm_credentials(&self.host)?
            .ok_or_else(|| MailError::Config("NTLM requested without credentials".to_owned()))?;
        let mut handshake = Handshake::new(&credentials)?;
        let type1 = handshake.negotiate()?;
        let probe_authorization = format!("NTLM {}", BASE64.encode(&type1));

        self.stats.probes.fetch_add(1, Ordering::SeqCst);
        let probe = self
            .send_raw("", Some(&probe_authorization), operation)
            .await?;
        if probe.status != StatusCode::UNAUTHORIZED {
            return Err(MailError::HttpStatus {
                status: probe.status.as_u16(),
                message: "NTLM probe expected 401".to_owned(),
            });
        }
        let challenge = ntlm_challenge(&probe.headers)?;
        if challenge.is_empty() {
            return Err(MailError::Missing("NTLM challenge"));
        }
        let type3 = handshake.authenticate(&challenge)?;
        let response = self
            .send_raw(
                body,
                Some(&format!("NTLM {}", BASE64.encode(&type3))),
                operation,
            )
            .await?;
        if response.status.is_success() {
            self.authenticated = true;
            self.stats.handshakes.fetch_add(1, Ordering::SeqCst);
        }
        Ok(response)
    }

    async fn send_raw(
        &self,
        body: &str,
        authorization: Option<&str>,
        operation: Operation,
    ) -> Result<RawResponse, MailError> {
        let mut request = self
            .client
            .post(self.endpoint.clone())
            .header(CONTENT_TYPE, "text/xml; charset=utf-8")
            .header("SOAPAction", operation.soap_action())
            .body(body.to_owned());
        // IIS can reject the empty NTLM negotiation POST unless it is framed
        // explicitly, even though no SOAP operation is being submitted yet.
        if body.is_empty() {
            request = request.header(CONTENT_LENGTH, "0");
        }
        if let Some(value) = authorization {
            request = request.header(AUTHORIZATION, value);
        }

        let response = request
            .send()
            .await
            .map_err(|e| MailError::Transport(e.to_string()))?;
        let status = response.status();
        self.stats.status(status);

        if let Some(length) = response.content_length()
            && length > self.max_response_bytes as u64
        {
            return Err(MailError::ResponseTooLarge(length as usize));
        }

        let headers = response.headers().clone();
        let body = read_bounded(response, self.max_response_bytes).await?;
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

async fn read_bounded(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, MailError> {
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| MailError::Transport(e.to_string()))?
    {
        if body.len().saturating_add(chunk.len()) > max_bytes {
            return Err(MailError::ResponseTooLarge(body.len() + chunk.len()));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// EWS answers a request it refuses to run with HTTP 500 and a SOAP fault that
/// names the reason in `ResponseCode`. For a request rejected before it ran
/// (the XML failed schema validation, or the request is malformed) nothing was
/// applied, so it must not read as a possibly applied write. Any other 5xx
/// stays ambiguous.
fn definite_fault(body: &[u8]) -> Option<MailError> {
    const REJECTED_BEFORE_RUNNING: [&str; 3] = [
        "ErrorSchemaValidation",
        "ErrorInvalidRequest",
        "ErrorInvalidServerVersion",
    ];
    let parsed = parse_response(body, MAX_RESPONSE_BYTES).ok()?;
    let code = parsed.root.child("Body")?.child("Fault")?.child("detail")?.child_text("ResponseCode")?;
    REJECTED_BEFORE_RUNNING
        .contains(&code.as_str())
        .then(|| MailError::Ews {
            response_class: "Error".to_owned(),
            code,
            message: String::new(),
            backoff_ms: None,
        })
}

pub(crate) fn ntlm_challenge(headers: &HeaderMap) -> Result<Vec<u8>, MailError> {
    for value in headers.get_all(WWW_AUTHENTICATE) {
        let Ok(value) = value.to_str() else {
            continue;
        };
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
                .map_err(|_| MailError::InvalidResponse("malformed NTLM challenge".to_owned()));
        }
    }
    Err(MailError::Missing("NTLM challenge"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fault(code: &str) -> String {
        format!(
            r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><s:Fault><faultcode>a:{code}</faultcode><faultstring>text</faultstring><detail><e:ResponseCode xmlns:e="http://schemas.microsoft.com/exchange/services/2006/errors">{code}</e:ResponseCode></detail></s:Fault></s:Body></s:Envelope>"#
        )
    }

    #[test]
    fn a_schema_rejection_is_definite_not_possibly_applied() {
        let error = definite_fault(fault("ErrorSchemaValidation").as_bytes()).expect("definite");
        assert_eq!(error.ews_code(), Some("ErrorSchemaValidation"));
        assert!(!error.may_have_succeeded());
        assert!(definite_fault(fault("ErrorInvalidRequest").as_bytes()).is_some());
    }

    #[test]
    fn other_server_errors_stay_ambiguous() {
        for code in [
            "ErrorInternalServerError",
            "ErrorServerBusy",
            "ErrorTimeoutExpired",
        ] {
            assert!(definite_fault(fault(code).as_bytes()).is_none(), "{code}");
        }
        assert!(definite_fault(b"injected write failure").is_none());
        assert!(definite_fault(b"").is_none());
        let unrelated = r#"<Envelope><Body><OtherResponse><ResponseCode>ErrorInvalidRequest</ResponseCode></OtherResponse></Body></Envelope>"#;
        assert!(definite_fault(unrelated.as_bytes()).is_none());
    }

    #[test]
    fn combined_ntlm_challenge_is_decoded() {
        let mut headers = HeaderMap::new();
        headers.append(
            WWW_AUTHENTICATE,
            "Negotiate, NTLM TlRMTVNTUAACAAAABgAGADgAAAAFAoKi"
                .parse()
                .unwrap(),
        );
        assert_eq!(&ntlm_challenge(&headers).unwrap()[..8], b"NTLMSSP\0");
    }
}
