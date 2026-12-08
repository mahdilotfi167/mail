//! Deterministic local protocol tests.
//!
//! These tests start a loopback-only HTTP server that speaks the NTLM
//! handshake and returns synthetic EWS SOAP. No external host is contacted,
//! and the credentials are test constants.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::header::{AUTHORIZATION, CONNECTION, CONTENT_TYPE, WWW_AUTHENTICATE};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use sspi::{
    AuthIdentity, AuthIdentityBuffers, BufferType, DataRepresentation, Ntlm, SecurityBuffer,
    SecurityStatus, ServerRequestFlags, Sspi, SspiEx, SspiImpl, Username,
};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use zeroize::Zeroizing;

use spike_ntlm::config::RunConfig;
use spike_ntlm::diagnostic;
use spike_ntlm::transport::ProxyMode;

const TEST_USER: &str = "testuser";
const TEST_DOMAIN: &str = "TESTDOMAIN";
const TEST_PASSWORD: &str = "Password123!";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_handshake_covers_get_folder_and_twenty_find_items() {
    let (address, mock, shutdown) = spawn_mock(None, TEST_PASSWORD).await;
    let report = diagnostic::run(config(address, 20)).await;

    assert_eq!(report.error.as_ref().map(|e| e.message.as_str()), None);
    assert_eq!(report.passed, Some(true), "report: {report:#?}");
    assert!(report.checks.strict_reuse_pass);
    assert!(report.operations.get_folder_ok);
    assert_eq!(report.operations.find_item_ok, 20);
    assert_eq!(report.auth.connections_opened, 1);
    assert_eq!(report.auth.ntlm_handshakes, 1);
    assert_eq!(report.auth.probes, 1);
    assert_eq!(report.auth.reauths, 0);
    assert_eq!(report.http_statuses.get(&401), Some(&1));
    assert_eq!(report.http_statuses.get(&200), Some(&21));
    assert_eq!(mock.authenticated_operations(), 21);
    assert_eq!(mock.handshakes(), 1);

    shutdown.send(()).ok();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reauthenticates_once_after_server_closes_the_connection() {
    let (address, mock, shutdown) = spawn_mock(Some(1), TEST_PASSWORD).await;
    let report = diagnostic::run(config(address, 3)).await;

    assert_eq!(report.error.as_ref().map(|e| e.message.as_str()), None);
    assert!(report.checks.all_operations_ok, "report: {report:#?}");
    assert_eq!(report.operations.find_item_ok, 3);
    assert_eq!(report.auth.connections_opened, 2);
    assert_eq!(report.auth.ntlm_handshakes, 2);
    assert_eq!(report.auth.reauths, 1);
    assert!(!report.auth.connection_reused);
    assert_eq!(report.passed, Some(true));
    assert!(!report.checks.strict_reuse_pass);
    assert_eq!(mock.handshakes(), 2);

    shutdown.send(()).ok();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn explicit_proxy_carries_the_ntlm_session() {
    let (address, mock, shutdown) = spawn_mock(None, TEST_PASSWORD).await;
    let mut config = config(address, 3);
    config.url = "http://target.invalid/EWS/Exchange.asmx"
        .parse()
        .expect("proxy target URL");
    config.proxy = ProxyMode::Explicit(format!("http://{address}"));

    let report = diagnostic::run(config).await;

    assert_eq!(
        report.error.as_ref().map(|e| e.message.as_str()),
        None,
        "report: {report:#?}"
    );
    assert_eq!(report.passed, Some(true), "report: {report:#?}");
    assert!(report.checks.strict_reuse_pass);
    assert_eq!(report.operations.find_item_ok, 3);
    assert_eq!(report.auth.connections_opened, 1);
    assert_eq!(report.auth.ntlm_handshakes, 1);
    assert_eq!(mock.authenticated_operations(), 4);
    assert!(report.proxy.starts_with("explicit:"));

    shutdown.send(()).ok();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wrong_password_is_reported_without_a_mailbox_request() {
    let (address, mock, shutdown) = spawn_mock(None, "different-password").await;
    let report = diagnostic::run(config(address, 3)).await;

    assert_eq!(report.passed, Some(false));
    assert!(!report.operations.get_folder_ok);
    assert_eq!(report.operations.find_item_ok, 0);
    assert!(report.error.is_some());
    assert_eq!(mock.authenticated_operations(), 0);

    shutdown.send(()).ok();
}

fn config(address: SocketAddr, requests: u32) -> RunConfig {
    RunConfig {
        url: format!("http://{address}/EWS/Exchange.asmx")
            .parse()
            .expect("test URL"),
        user: format!("{TEST_DOMAIN}\\{TEST_USER}"),
        password: Zeroizing::new(TEST_PASSWORD.to_owned()),
        requests,
        proxy: ProxyMode::None,
        ca_file: None,
        timeout: Duration::from_secs(5),
        connect_timeout: Duration::from_secs(2),
        delay: Duration::ZERO,
        exchange_version: "Exchange2016".to_owned(),
        execute: true,
    }
}

// ---------------------------------------------------------------------------
// Local NTLM + EWS mock
// ---------------------------------------------------------------------------

struct Mock {
    state: Mutex<MockState>,
    password: String,
}

#[derive(Default)]
struct MockState {
    connections: HashMap<SocketAddr, Connection>,
    authenticated_operations: usize,
    handshakes: usize,
    served_total: usize,
    closed_once: bool,
    close_after: Option<usize>,
}

#[derive(Default)]
struct Connection {
    ntlm: Option<Ntlm>,
    credentials: Option<AuthIdentityBuffers>,
    authenticated: bool,
}

impl Mock {
    fn authenticated_operations(&self) -> usize {
        self.state.lock().unwrap().authenticated_operations
    }

    fn handshakes(&self) -> usize {
        self.state.lock().unwrap().handshakes
    }
}

async fn spawn_mock(
    close_after: Option<usize>,
    password: &str,
) -> (SocketAddr, Arc<Mock>, oneshot::Sender<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mock = Arc::new(Mock {
        state: Mutex::new(MockState {
            close_after,
            ..MockState::default()
        }),
        password: password.to_owned(),
    });
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();

    let server_mock = mock.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => break,
                accepted = listener.accept() => {
                    let Ok((stream, peer)) = accepted else { break };
                    let mock = server_mock.clone();
                    tokio::spawn(async move {
                        let service = service_fn(move |request| {
                            handle(request, peer, mock.clone())
                        });
                        let _ = http1::Builder::new()
                            .keep_alive(true)
                            .serve_connection(TokioIo::new(stream), service)
                            .await;
                    });
                }
            }
        }
    });

    (address, mock, shutdown_tx)
}

async fn handle(
    request: Request<Incoming>,
    peer: SocketAddr,
    mock: Arc<Mock>,
) -> Result<Response<Full<Bytes>>, Infallible> {
    let (parts, body) = request.into_parts();
    let body = body.collect().await.expect("request body").to_bytes();
    let auth = parts
        .headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_ntlm_header);

    let mut state = mock.state.lock().expect("mock state");
    state.connections.entry(peer).or_default();
    if std::env::var_os("SPIKE_NTLM_DEBUG_HTTP").is_some() {
        eprintln!(
            "mock peer={peer} auth={:?} conns={}",
            auth.as_ref().map(|(kind, _)| *kind),
            state.connections.len()
        );
    }

    match auth {
        None => {
            let authenticated = state
                .connections
                .get(&peer)
                .is_some_and(|c| c.authenticated);
            if authenticated {
                let close = mark_authenticated_operation(&mut state);
                drop(state);
                Ok(operation(&parts, &body, &mock).with_close(close))
            } else {
                Ok(unauthorized(None))
            }
        }
        Some((Kind::Negotiate, token)) => {
            let connection = state.connections.get_mut(&peer).expect("connection");
            let challenge = accept_negotiate(connection, &token).expect("NTLM type 1");
            drop(state);
            Ok(unauthorized(Some(&challenge)))
        }
        Some((Kind::Authenticate, token)) => {
            let connection = state.connections.get_mut(&peer).expect("connection");
            let ok = accept_authenticate(connection, &token, &mock.password).is_ok();
            if ok {
                connection.authenticated = true;
                state.handshakes += 1;
                let close = mark_authenticated_operation(&mut state);
                drop(state);
                Ok(operation(&parts, &body, &mock).with_close(close))
            } else {
                drop(state);
                Ok(unauthorized(None))
            }
        }
    }
}

fn mark_authenticated_operation(state: &mut MockState) -> bool {
    state.authenticated_operations += 1;
    state.served_total += 1;
    let close = if !state.closed_once
        && state
            .close_after
            .is_some_and(|limit| state.served_total >= limit)
    {
        state.closed_once = true;
        true
    } else {
        false
    };
    if close {
        eprintln!(
            "mock closing connection after {} authenticated ops (close_after={:?})",
            state.served_total, state.close_after
        );
    }
    close
}

fn accept_negotiate(connection: &mut Connection, token: &[u8]) -> Result<Vec<u8>, sspi::Error> {
    let mut ntlm = Ntlm::new();
    let mut credentials_handle: Option<AuthIdentityBuffers> = None;
    let mut input = vec![SecurityBuffer::new(token.to_vec(), BufferType::Token)];
    let mut output = vec![SecurityBuffer::new(Vec::new(), BufferType::Token)];

    let builder = ntlm
        .accept_security_context()
        .with_credentials_handle(&mut credentials_handle)
        .with_context_requirements(ServerRequestFlags::ALLOCATE_MEMORY)
        .with_target_data_representation(DataRepresentation::Native)
        .with_input(&mut input)
        .with_output(&mut output);
    ntlm.accept_security_context_impl(builder)?
        .resolve_to_result()?;

    connection.ntlm = Some(ntlm);
    connection.credentials = credentials_handle;
    Ok(std::mem::take(&mut output[0].buffer))
}

fn accept_authenticate(
    connection: &mut Connection,
    token: &[u8],
    password: &str,
) -> Result<(), sspi::Error> {
    let ntlm = connection.ntlm.as_mut().expect("negotiate must run first");
    let mut input = vec![SecurityBuffer::new(token.to_vec(), BufferType::Token)];
    let mut output = vec![SecurityBuffer::new(Vec::new(), BufferType::Token)];

    let builder = ntlm
        .accept_security_context()
        .with_credentials_handle(&mut connection.credentials)
        .with_context_requirements(ServerRequestFlags::ALLOCATE_MEMORY)
        .with_target_data_representation(DataRepresentation::Native)
        .with_input(&mut input)
        .with_output(&mut output);
    let status = ntlm
        .accept_security_context_impl(builder)?
        .resolve_to_result()?
        .status;

    if matches!(
        status,
        SecurityStatus::CompleteNeeded | SecurityStatus::CompleteAndContinue
    ) {
        let identity = AuthIdentity {
            username: Username::new(TEST_USER, Some(TEST_DOMAIN)).expect("test user"),
            password: password.to_owned().into(),
        };
        ntlm.custom_set_auth_identity(identity)?;
        let mut completed = Vec::new();
        ntlm.complete_auth_token(&mut completed)?;
    }

    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Negotiate,
    Authenticate,
}

fn parse_ntlm_header(value: &str) -> Option<(Kind, Vec<u8>)> {
    let mut words = value.trim().splitn(2, char::is_whitespace);
    let scheme = words.next()?;
    if !scheme.eq_ignore_ascii_case("NTLM") {
        return None;
    }
    let token = words.next()?.trim();
    let decoded = BASE64.decode(token).ok()?;
    let kind = match decoded.get(8..12)? {
        [1, 0, 0, 0] => Kind::Negotiate,
        [3, 0, 0, 0] => Kind::Authenticate,
        _ => return None,
    };
    Some((kind, decoded))
}

fn unauthorized(challenge: Option<&[u8]>) -> Response<Full<Bytes>> {
    let value = match challenge {
        Some(token) => format!("NTLM {}", BASE64.encode(token)),
        None => "NTLM".to_owned(),
    };
    Response::builder()
        .status(StatusCode::UNAUTHORIZED)
        .header(WWW_AUTHENTICATE, value)
        .body(Full::new(Bytes::new()))
        .expect("401 response")
}

fn operation(
    parts: &hyper::http::request::Parts,
    _body: &[u8],
    _mock: &Mock,
) -> Response<Full<Bytes>> {
    let action = parts
        .headers
        .get("SOAPAction")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let xml = if action.contains("GetFolder") {
        GET_FOLDER_OK
    } else {
        FIND_ITEM_OK
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, "text/xml; charset=utf-8")
        .body(Full::new(Bytes::from(xml)))
        .expect("200 response")
}

trait CloseResponse {
    fn with_close(self, close: bool) -> Self;
}

impl CloseResponse for Response<Full<Bytes>> {
    fn with_close(mut self, close: bool) -> Self {
        if close {
            self.headers_mut()
                .insert(CONNECTION, "close".parse().unwrap());
        }
        self
    }
}

const GET_FOLDER_OK: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
  <s:Header>
    <h:ServerVersionInfo xmlns:h="http://schemas.microsoft.com/exchange/services/2006/types"
      MajorVersion="15" MinorVersion="2" MajorBuildNumber="2562" MinorBuildNumber="57"/>
  </s:Header>
  <s:Body>
    <m:GetFolderResponse xmlns:m="http://schemas.microsoft.com/exchange/services/2006/messages"
      xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types">
      <m:ResponseMessages>
        <m:GetFolderResponseMessage ResponseClass="Success">
          <m:ResponseCode>NoError</m:ResponseCode>
          <m:Folders>
            <t:Folder><t:FolderId Id="local-folder-id" ChangeKey="local-change-key"/></t:Folder>
          </m:Folders>
        </m:GetFolderResponseMessage>
      </m:ResponseMessages>
    </m:GetFolderResponse>
  </s:Body>
</s:Envelope>"#;

const FIND_ITEM_OK: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
  <s:Body>
    <m:FindItemResponse xmlns:m="http://schemas.microsoft.com/exchange/services/2006/messages">
      <m:ResponseMessages>
        <m:FindItemResponseMessage ResponseClass="Success">
          <m:ResponseCode>NoError</m:ResponseCode>
          <m:RootFolder TotalItemsInView="3" IndexedPagingOffset="1"/>
        </m:FindItemResponseMessage>
      </m:ResponseMessages>
    </m:FindItemResponse>
  </s:Body>
</s:Envelope>"#;
