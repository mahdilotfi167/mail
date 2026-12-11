//! Long-lived streaming transport for `GetStreamingEvents`.
//!
//! This path deliberately does not use [`crate::transport::Transport`]: that
//! transport has a total request timeout and reads the whole body. A streaming
//! call keeps the HTTP response open, so it gets its own client with a read
//! timeout and an incremental document splitter.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use reqwest::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE};
use reqwest::{Certificate, Proxy, StatusCode};

use crate::auth::{Auth, Handshake};
use crate::envelope::Envelope;
use crate::error::MailError;
use crate::operation::Operation;
use crate::transport::{HttpConfig, ProxyMode, ntlm_challenge};
use crate::xml::{MAX_RESPONSE_BYTES, ParsedResponse, ensure_success, parse_response};

/// No single document may grow past this while we wait for its closing tag.
const STREAM_BUFFER_BYTES: usize = 1024 * 1024;
/// About 1.5 x the Exchange heartbeat.
const READ_TIMEOUT: Duration = Duration::from_secs(90);

pub struct StreamingEvents {
    response: reqwest::Response,
    buffer: Vec<u8>,
    finished: bool,
}

impl StreamingEvents {
    /// Return the next complete SOAP document, or `None` when the server
    /// closed a cleanly ended stream.
    pub async fn next_document(&mut self) -> Result<Option<ParsedResponse>, MailError> {
        loop {
            if let Some(end) = document_end(&self.buffer) {
                let document: Vec<u8> = self.buffer.drain(..end).collect();
                let parsed = parse_response(&document, MAX_RESPONSE_BYTES)?;
                ensure_success(&parsed)?;
                return Ok(Some(parsed));
            }
            if self.finished {
                if self.buffer.iter().all(u8::is_ascii_whitespace) {
                    self.buffer.clear();
                    return Ok(None);
                }
                return Err(MailError::InvalidResponse(
                    "streaming response ended inside a document".to_owned(),
                ));
            }
            let Some(chunk) = self
                .response
                .chunk()
                .await
                .map_err(|error| MailError::Transport(error.to_string()))?
            else {
                self.finished = true;
                continue;
            };
            if self.buffer.len().saturating_add(chunk.len()) > STREAM_BUFFER_BYTES {
                return Err(MailError::ResponseTooLarge(self.buffer.len() + chunk.len()));
            }
            self.buffer.extend_from_slice(&chunk);
        }
    }
}

/// Open one streaming HTTP response. The returned reader owns the connection
/// until it is dropped.
pub(crate) async fn open_stream(
    config: &HttpConfig,
    operation: Operation,
    attrs: &str,
    inner: &str,
) -> Result<StreamingEvents, MailError> {
    let body = Envelope {
        version: config.exchange_version,
        time_zone: config.time_zone.clone(),
    }
    .wrap_with(operation, attrs, inner);
    let client = build_client(config)?;

    let response = match &config.auth {
        Auth::Ntlm { .. } => {
            let host = config
                .endpoint
                .host_str()
                .ok_or_else(|| MailError::Config("EWS endpoint has no host".to_owned()))?;
            let credentials = config.auth.ntlm_credentials(host)?.ok_or_else(|| {
                MailError::Config("NTLM requested without credentials".to_owned())
            })?;
            let mut handshake = Handshake::new(&credentials)?;
            let type1 = handshake.negotiate()?;
            let probe = client
                .post(config.endpoint.clone())
                .header(CONTENT_TYPE, "text/xml; charset=utf-8")
                .header("SOAPAction", operation.soap_action())
                .header(CONTENT_LENGTH, "0")
                .header(AUTHORIZATION, format!("NTLM {}", BASE64.encode(&type1)))
                .send()
                .await
                .map_err(|error| MailError::Transport(error.to_string()))?;
            if probe.status() != StatusCode::UNAUTHORIZED {
                return Err(MailError::HttpStatus {
                    status: probe.status().as_u16(),
                    message: "NTLM probe expected 401".to_owned(),
                });
            }
            let challenge = ntlm_challenge(probe.headers())?;
            if challenge.is_empty() {
                return Err(MailError::Missing("NTLM challenge"));
            }
            let type3 = handshake.authenticate(&challenge)?;
            client
                .post(config.endpoint.clone())
                .header(CONTENT_TYPE, "text/xml; charset=utf-8")
                .header("SOAPAction", operation.soap_action())
                .header(AUTHORIZATION, format!("NTLM {}", BASE64.encode(&type3)))
                .body(body)
                .send()
                .await
                .map_err(|error| MailError::Transport(error.to_string()))?
        }
        _ => {
            let mut request = client
                .post(config.endpoint.clone())
                .header(CONTENT_TYPE, "text/xml; charset=utf-8")
                .header("SOAPAction", operation.soap_action())
                .body(body);
            if let Some(authorization) = config.auth.basic_header() {
                request = request.header(AUTHORIZATION, authorization);
            }
            request
                .send()
                .await
                .map_err(|error| MailError::Transport(error.to_string()))?
        }
    };

    if response.status() == StatusCode::UNAUTHORIZED {
        return Err(MailError::HttpStatus {
            status: 401,
            message: "authentication rejected".to_owned(),
        });
    }
    if response.status().as_u16() == 440 {
        return Err(MailError::HttpStatus {
            status: 440,
            message: "Exchange session expired".to_owned(),
        });
    }
    if !response.status().is_success() {
        return Err(MailError::HttpStatus {
            status: response.status().as_u16(),
            message: "streaming request failed".to_owned(),
        });
    }

    Ok(StreamingEvents {
        response,
        buffer: Vec::new(),
        finished: false,
    })
}

fn build_client(config: &HttpConfig) -> Result<reqwest::Client, MailError> {
    let mut builder = reqwest::Client::builder()
        .http1_only()
        .pool_max_idle_per_host(1)
        .tcp_keepalive(Duration::from_secs(30))
        .connect_timeout(config.connect_timeout)
        .read_timeout(READ_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("mail-agent-ews/", env!("CARGO_PKG_VERSION")));
    match &config.proxy {
        ProxyMode::System => {}
        ProxyMode::None => builder = builder.no_proxy(),
        ProxyMode::Explicit(proxy) => {
            let proxy = Proxy::all(proxy)
                .map_err(|error| MailError::Config(format!("invalid proxy URL: {error}")))?;
            builder = builder.proxy(proxy);
        }
    }
    if let Some(path) = &config.ca_file {
        let pem = std::fs::read(path).map_err(|error| {
            MailError::Config(format!("cannot read CA file {}: {error}", path.display()))
        })?;
        let certificate = Certificate::from_pem(&pem)
            .map_err(|error| MailError::Config(format!("invalid CA PEM: {error}")))?;
        builder = builder.add_root_certificate(certificate);
    }
    builder
        .build()
        .map_err(|error| MailError::Config(format!("cannot build streaming client: {error}")))
}

fn document_end(buffer: &[u8]) -> Option<usize> {
    const CLOSERS: [&[u8]; 3] = [b"</s:Envelope>", b"</soap:Envelope>", b"</Envelope>"];
    CLOSERS
        .iter()
        .filter_map(|closer| find(buffer, closer).map(|index| index + closer.len()))
        .min()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitter_finds_only_complete_documents() {
        let mut buffer = b"<s:Envelope><s:Body>one</s:Body></s:Envelope>".to_vec();
        let end = document_end(&buffer).expect("complete document");
        assert_eq!(&buffer[..end], buffer.as_slice());
        buffer.truncate(end - 4);
        assert!(document_end(&buffer).is_none());
    }

    #[test]
    fn splitter_handles_concatenated_documents() {
        let buffer = b"<a></s:Envelope><b></soap:Envelope>".to_vec();
        assert_eq!(document_end(&buffer), Some(16));
    }
}
