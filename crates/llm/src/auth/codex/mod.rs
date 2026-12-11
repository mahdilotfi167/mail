//! Codex sign-in and keychain-backed, single-flight token rotation.

pub mod protocol;

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use agent_api::{LlmError, LlmErrorKind};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use mail_agent_secrets::{SecretKey, SecretStore, SecretValue};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;
use url::Url;

use super::{AuthError, LoopbackCallback, Pkce, random_state};
use crate::http::{MAX_AUTH_BODY, map_reqwest_error, map_status, read_bounded};
use protocol::*;

pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

pub async fn bind_browser() -> Result<LoopbackCallback, AuthError> {
    LoopbackCallback::bind_at(PORTS, CALLBACK_HOST, CALLBACK_PATH).await
}

pub fn authorize_url(callback: &LoopbackCallback, pkce: &Pkce, state: &str) -> Url {
    let mut url =
        Url::parse(&format!("{ISSUER}/oauth/authorize")).expect("fixed Codex authorize URL");
    url.query_pairs_mut().extend_pairs([
        ("client_id", CLIENT_ID),
        ("response_type", "code"),
        ("redirect_uri", &callback.redirect_uri()),
        ("scope", SCOPE),
        ("code_challenge", pkce.challenge()),
        ("code_challenge_method", "S256"),
        ("state", state),
        ("id_token_add_organizations", "true"),
        ("codex_cli_simplified_flow", "true"),
        ("originator", ORIGINATOR),
    ]);
    url
}

#[derive(Deserialize)]
pub struct DeviceGrant {
    device_auth_id: String,
    #[serde(alias = "usercode")]
    user_code: String,
    #[serde(default)]
    interval: Value,
    #[serde(default)]
    expires_in: Value,
}

impl DeviceGrant {
    pub fn user_code(&self) -> &str {
        &self.user_code
    }
    pub fn lifetime(&self) -> Duration {
        Duration::from_secs(
            number(&self.expires_in)
                .filter(|n| *n > 0)
                .unwrap_or(LOGIN_TIMEOUT.as_secs()),
        )
        .min(LOGIN_TIMEOUT)
    }
}

#[derive(Serialize, Deserialize)]
struct SessionData {
    access: String,
    refresh: String,
    expires_at: u64,
    account_id: String,
    login_id: String,
    revision: String,
    email: Option<String>,
    plan: Option<String>,
}

/// Kept opaque so a login result cannot be sent over IPC or printed.
pub struct Session(SecretValue);

#[derive(Serialize)]
pub struct Identity {
    pub email: Option<String>,
    pub plan: Option<String>,
}

pub(crate) struct Access {
    bearer: SecretValue,
    account_id: String,
    login_id: String,
    revision: String,
}

impl Access {
    pub(crate) fn apply(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
            .bearer_auth(self.bearer.expose_str().expect("UTF-8 token"))
            .header("ChatGPT-Account-Id", &self.account_id)
    }
}

pub struct Sessions {
    store: Arc<dyn SecretStore>,
    rotation: Mutex<()>,
    issuer: String,
    client: reqwest::Client,
}

impl Sessions {
    pub fn new(store: Arc<dyn SecretStore>) -> Result<Self, LlmError> {
        Ok(Self {
            store,
            rotation: Mutex::new(()),
            issuer: ISSUER.into(),
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(20))
                .build()
                .map_err(map_reqwest_error)?,
        })
    }

    fn key() -> SecretKey {
        SecretKey::new("llm/codex", "default/session")
    }

    pub fn identity(&self) -> Result<Option<Identity>, LlmError> {
        Ok(self.load()?.map(|data| Identity {
            email: data.email,
            plan: data.plan,
        }))
    }

    pub async fn save(&self, session: Session) -> Result<(), LlmError> {
        let _guard = self.rotation.lock().await;
        self.write(&session)
    }

    pub async fn disconnect(&self) -> Result<(), LlmError> {
        let _guard = self.rotation.lock().await;
        self.clear()
    }

    fn clear(&self) -> Result<(), LlmError> {
        self.store
            .delete(&Self::key())
            .map_err(|_| keychain_error())
    }

    fn write(&self, session: &Session) -> Result<(), LlmError> {
        self.store
            .set(&Self::key(), &session.0)
            .map_err(|_| keychain_error())
    }

    fn load(&self) -> Result<Option<SessionData>, LlmError> {
        self.store
            .get(&Self::key())
            .map_err(|_| keychain_error())?
            .map(|raw| {
                serde_json::from_slice::<SessionData>(raw.expose_secret())
                    .map_err(|_| authorize_again())
                    .and_then(|data| {
                        if data.valid() {
                            Ok(data)
                        } else {
                            Err(authorize_again())
                        }
                    })
            })
            .transpose()
    }

    pub async fn exchange_browser(
        &self,
        code: &str,
        pkce: &Pkce,
        redirect: &str,
    ) -> Result<Session, LlmError> {
        self.exchange_code(code, pkce.verifier(), redirect).await
    }

    async fn exchange_code(
        &self,
        code: &str,
        verifier: &str,
        redirect: &str,
    ) -> Result<Session, LlmError> {
        self.token(
            &[
                ("grant_type", "authorization_code"),
                ("client_id", CLIENT_ID),
                ("code", code),
                ("redirect_uri", redirect),
                ("code_verifier", verifier),
            ],
            None,
        )
        .await
    }

    pub async fn request_device(&self) -> Result<DeviceGrant, LlmError> {
        let response = self
            .client
            .post(format!("{}/api/accounts/deviceauth/usercode", self.issuer))
            .json(&json!({"client_id": CLIENT_ID}))
            .send()
            .await
            .map_err(map_reqwest_error)?;
        if matches!(response.status().as_u16(), 403 | 404) {
            return Err(LlmError::new(
                LlmErrorKind::Authentication,
                "Enable device-code login in ChatGPT or your workspace, then try again.",
            ));
        }
        if !response.status().is_success() {
            return Err(map_status(response.status().as_u16()));
        }
        let grant: DeviceGrant = read_json(response).await?;
        if grant.device_auth_id.is_empty()
            || grant.user_code.is_empty()
            || grant.user_code.len() > 32
            || !grant
                .user_code
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(invalid_response());
        }
        Ok(grant)
    }

    pub async fn exchange_device(&self, grant: DeviceGrant) -> Result<Session, LlmError> {
        let interval = Duration::from_secs(
            number(&grant.interval)
                .unwrap_or(5)
                .max(1)
                .min(LOGIN_TIMEOUT.as_secs()),
        );
        let exchange = async {
            loop {
                tokio::time::sleep(interval).await;
                let response = self.client.post(format!("{}/api/accounts/deviceauth/token", self.issuer))
                    .json(&json!({"device_auth_id": grant.device_auth_id, "user_code": grant.user_code}))
                    .send().await.map_err(map_reqwest_error)?;
                match response.status().as_u16() {
                    403 | 404 => continue,
                    200 => {
                        #[derive(Deserialize)]
                        struct Approved {
                            authorization_code: String,
                            code_verifier: String,
                        }
                        let grant: Approved = read_json(response).await?;
                        let pkce = Pkce::from_verifier(grant.code_verifier)
                            .map_err(|_| invalid_response())?;
                        return self
                            .exchange_code(
                                &grant.authorization_code,
                                pkce.verifier(),
                                &format!("{}/deviceauth/callback", self.issuer),
                            )
                            .await;
                    }
                    status => return Err(map_status(status)),
                }
            }
        };
        tokio::time::timeout(grant.lifetime(), exchange)
            .await
            .map_err(|_| LlmError::new(LlmErrorKind::Timeout, "Codex sign-in timed out."))?
    }

    pub(crate) async fn access(
        self: &Arc<Self>,
        login: &str,
        stale: Option<Access>,
    ) -> Result<Access, LlmError> {
        let sessions = self.clone();
        let login = login.to_owned();
        // The provider may already have rotated the token when a caller cancels.
        // Let this bounded operation finish and persist independently of that turn.
        tokio::spawn(async move { sessions.access_inner(&login, stale.as_ref()).await })
            .await
            .map_err(|_| invalid_response())?
    }

    async fn access_inner(&self, login: &str, stale: Option<&Access>) -> Result<Access, LlmError> {
        let _guard = self.rotation.lock().await;
        let data = self
            .load()?
            .filter(|data| data.login_id == login)
            .ok_or_else(authorize_again)?;
        let needs_refresh = match stale {
            Some(stale) => stale.revision == data.revision,
            None => data.expires_at <= now().saturating_add(300),
        };
        if !needs_refresh {
            return Ok(data.into_access());
        }
        let session = self
            .token(
                &[
                    ("grant_type", "refresh_token"),
                    ("client_id", CLIENT_ID),
                    ("refresh_token", &data.refresh),
                ],
                Some(&data),
            )
            .await?;
        self.write(&session)?;
        self.load()?
            .ok_or_else(authorize_again)
            .map(SessionData::into_access)
    }

    pub(crate) fn login(&self) -> Result<String, LlmError> {
        Ok(self.load()?.ok_or_else(authorize_again)?.login_id)
    }

    pub(crate) async fn reject(&self, stale: &Access) -> Result<(), LlmError> {
        let _guard = self.rotation.lock().await;
        if self
            .load()?
            .is_some_and(|s| s.login_id == stale.login_id && s.revision == stale.revision)
        {
            self.clear()?;
        }
        Ok(())
    }

    async fn token(
        &self,
        form: &[(&str, &str)],
        previous: Option<&SessionData>,
    ) -> Result<Session, LlmError> {
        let response = self
            .client
            .post(format!("{}/oauth/token", self.issuer))
            .form(form)
            .send()
            .await
            .map_err(map_reqwest_error)?;
        let status = response.status();
        if !status.is_success() {
            if previous.is_some() && matches!(status.as_u16(), 400 | 401 | 403) {
                let value: Value = read_json(response).await.unwrap_or_default();
                if permanently_rejected(&value) {
                    self.clear()?;
                    return Err(authorize_again());
                }
            }
            return Err(map_status(status.as_u16()));
        }
        let value: Value = read_json(response).await?;
        let data = SessionData::parse(&value, previous)?;
        pack(&data)
    }
}

impl SessionData {
    fn parse(value: &Value, previous: Option<&Self>) -> Result<Self, LlmError> {
        let access = value
            .get("access_token")
            .and_then(Value::as_str)
            .ok_or_else(invalid_response)?;
        let id = claims(
            value
                .get("id_token")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        );
        let access_claims = claims(access);
        let claim = |key| {
            id["https://api.openai.com/auth"]
                .get(key)
                .and_then(Value::as_str)
                .or_else(|| {
                    access_claims["https://api.openai.com/auth"]
                        .get(key)
                        .and_then(Value::as_str)
                })
        };
        let account_id = claim("chatgpt_account_id")
            .or_else(|| previous.map(|data| data.account_id.as_str()))
            .ok_or_else(invalid_response)?;
        if previous.is_some_and(|old| old.account_id != account_id)
            || access_claims
                .pointer("/https:~1~1api.openai.com~1auth/chatgpt_account_id")
                .and_then(Value::as_str)
                .is_some_and(|id| id != account_id)
        {
            return Err(invalid_response());
        }
        let data = Self {
            access: access.to_owned(),
            refresh: value
                .get("refresh_token")
                .and_then(Value::as_str)
                .or_else(|| previous.map(|data| data.refresh.as_str()))
                .ok_or_else(invalid_response)?
                .to_owned(),
            expires_at: value
                .get("expires_in")
                .and_then(number)
                .filter(|n| *n > 0)
                .map(|n| now().saturating_add(n))
                .or_else(|| access_claims.get("exp").and_then(Value::as_u64))
                .unwrap_or_else(|| now() + 3300),
            account_id: account_id.to_owned(),
            login_id: match previous {
                Some(old) => old.login_id.clone(),
                None => random_state().map_err(|_| invalid_response())?,
            },
            revision: random_state().map_err(|_| invalid_response())?,
            email: display(
                id["email"]
                    .as_str()
                    .or_else(|| access_claims["https://api.openai.com/profile"]["email"].as_str()),
            )
            .or_else(|| previous.and_then(|data| data.email.clone())),
            plan: display(claim("chatgpt_plan_type"))
                .or_else(|| previous.and_then(|data| data.plan.clone())),
        };
        if data.valid() {
            Ok(data)
        } else {
            Err(invalid_response())
        }
    }

    fn valid(&self) -> bool {
        [&self.access, &self.refresh]
            .iter()
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic()))
            && !self.account_id.is_empty()
            && self.account_id.len() <= 128
            && self
                .account_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            && !self.login_id.is_empty()
            && !self.revision.is_empty()
    }

    fn into_access(self) -> Access {
        Access {
            bearer: SecretValue::from_bytes(self.access.into_bytes()),
            account_id: self.account_id,
            login_id: self.login_id,
            revision: self.revision,
        }
    }
}

fn pack(data: &SessionData) -> Result<Session, LlmError> {
    Ok(Session(SecretValue::from_bytes(
        serde_json::to_vec(data).map_err(|_| invalid_response())?,
    )))
}

fn claims(token: &str) -> Value {
    token
        .split('.')
        .nth(1)
        .and_then(|part| URL_SAFE_NO_PAD.decode(part).ok())
        .and_then(|body| serde_json::from_slice(&body).ok())
        .unwrap_or_default()
}

fn display(value: Option<&str>) -> Option<String> {
    value
        .filter(|value| {
            !value.is_empty() && value.len() <= 254 && !value.chars().any(char::is_control)
        })
        .map(str::to_owned)
}

fn number(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}

fn oauth_code(value: &Value) -> Option<&str> {
    value["error"]
        .as_str()
        .or_else(|| value["error"]["code"].as_str())
        .or_else(|| value["code"].as_str())
}

async fn read_json<T: serde::de::DeserializeOwned>(
    response: reqwest::Response,
) -> Result<T, LlmError> {
    let body = SecretValue::from_bytes(read_bounded(response, MAX_AUTH_BODY).await?);
    serde_json::from_slice(body.expose_secret()).map_err(|_| invalid_response())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(crate) fn authorize_again() -> LlmError {
    LlmError::new(
        LlmErrorKind::Authentication,
        "Authorize Codex again in AI settings.",
    )
}
pub(crate) fn permanently_rejected(value: &Value) -> bool {
    matches!(
        oauth_code(value),
        Some(
            "invalid_grant"
                | "refresh_token_expired"
                | "refresh_token_reused"
                | "refresh_token_invalidated"
                | "invalid_token"
        )
    )
}
fn invalid_response() -> LlmError {
    LlmError::new(
        LlmErrorKind::Provider,
        "OpenAI returned an invalid sign-in response.",
    )
}
fn keychain_error() -> LlmError {
    LlmError::new(
        LlmErrorKind::Authentication,
        "Could not access the Codex session in the OS keychain.",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::mock_http::serve;
    use mail_agent_secrets::MemoryStore;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_util::sync::CancellationToken;

    pub(crate) fn sessions(issuer: String) -> Arc<Sessions> {
        let mut sessions = Sessions::new(Arc::new(MemoryStore::new())).unwrap();
        sessions.issuer = issuer;
        Arc::new(sessions)
    }

    pub(crate) fn token_response(access: &str, refresh: &str, expires: u64) -> Value {
        let claims = json!({"email":"demo@example.test", "https://api.openai.com/auth":{"chatgpt_account_id":"test-account", "chatgpt_plan_type":"test-plan"}});
        let claims = URL_SAFE_NO_PAD.encode(claims.to_string());
        json!({"access_token":access, "refresh_token":refresh, "expires_in":expires, "id_token": format!("a.{claims}.b")})
    }

    pub(crate) async fn seed(sessions: &Sessions, expires: u64) {
        let data = SessionData::parse(&token_response("old-access", "old-refresh", expires), None)
            .unwrap();
        sessions.save(pack(&data).unwrap()).await.unwrap();
    }

    #[tokio::test]
    async fn browser_contract_and_local_callback_exchange() {
        assert_eq!(PORTS, &[1455, 1457]);
        let occupied = tokio::net::TcpListener::bind((CALLBACK_HOST, 0))
            .await
            .unwrap();
        let port = occupied.local_addr().unwrap().port();
        assert!(
            LoopbackCallback::bind_at(&[port], CALLBACK_HOST, CALLBACK_PATH)
                .await
                .is_err()
        );
        let listener = LoopbackCallback::bind_at(&[port, 0], CALLBACK_HOST, CALLBACK_PATH)
            .await
            .unwrap();
        let port = listener.port();
        let redirect = listener.redirect_uri();
        assert_eq!(redirect, format!("http://127.0.0.1:{port}/auth/callback"));
        let pkce = Pkce::generate().unwrap();
        let authorize = authorize_url(&listener, &pkce, "test-state");
        assert_eq!(authorize.host_str(), Some("auth.openai.com"));
        assert_eq!(authorize.path(), "/oauth/authorize");
        let query: std::collections::BTreeMap<_, _> = authorize.query_pairs().collect();
        assert_eq!(query["client_id"], CLIENT_ID);
        assert_eq!(query["redirect_uri"], redirect);
        assert_eq!(query["scope"], SCOPE);
        assert_eq!(query["code_challenge"], pkce.challenge());
        assert_eq!(query["code_challenge_method"], "S256");
        assert_eq!(query["state"], "test-state");
        assert!(!authorize.as_str().contains(pkce.verifier()));
        let callback = tokio::spawn(async move {
            listener
                .wait("test-state", CancellationToken::new(), LOGIN_TIMEOUT)
                .await
                .unwrap()
        });
        for (path, status) in [
            ("/wrong?state=test-state&code=junk", "404"),
            ("/auth/callback?error=x&state=wrong", "400"),
            ("/auth/callback?state=test-state&code=mock-code", "200"),
        ] {
            let mut socket = tokio::net::TcpStream::connect((CALLBACK_HOST, port))
                .await
                .unwrap();
            socket
                .write_all(
                    format!("GET {path} HTTP/1.1\r\nHost: {CALLBACK_HOST}:{port}\r\n\r\n")
                        .as_bytes(),
                )
                .await
                .unwrap();
            let mut body = String::new();
            socket.read_to_string(&mut body).await.unwrap();
            assert!(body.starts_with(&format!("HTTP/1.1 {status}")));
            assert!(!body.contains("mock-code"));
        }
        let callback = callback.await.unwrap();
        assert!(
            tokio::net::TcpStream::connect((CALLBACK_HOST, port))
                .await
                .is_err()
        );
        assert!(!format!("{callback:?}").contains("mock-code"));
        let (issuer, requests) = serve(vec![(
            200,
            token_response("access-demo", "refresh-demo", 3600).to_string(),
        )])
        .await;
        let sessions = sessions(issuer);
        let session = sessions
            .exchange_browser(&callback.code, &pkce, &redirect)
            .await
            .unwrap();
        sessions.save(session).await.unwrap();
        let view = serde_json::to_string(&sessions.identity().unwrap()).unwrap();
        assert!(view.contains("demo@example.test"));
        for secret in ["access-demo", "refresh-demo", "test-account"] {
            assert!(!view.contains(secret));
        }
        let requests = requests.await.unwrap();
        let form: std::collections::BTreeMap<_, _> =
            url::form_urlencoded::parse(requests[0].split_once("\r\n\r\n").unwrap().1.as_bytes())
                .collect();
        assert_eq!(form["redirect_uri"], redirect);
        assert_eq!(form["code_verifier"], pkce.verifier());
        assert_eq!(form["code"], "mock-code");
    }

    #[tokio::test]
    async fn device_code_polls_then_exchanges_with_device_redirect() {
        let (issuer, requests) = serve(vec![
            (
                200,
                json!({"device_auth_id":"device-1", "usercode":"MOCK-CODE", "interval":"1"})
                    .to_string(),
            ),
            (403, "{}".into()),
            (
                200,
                json!({"authorization_code":"approved", "code_verifier":"v".repeat(43)})
                    .to_string(),
            ),
            (
                200,
                token_response("device-access", "device-refresh", 3600).to_string(),
            ),
        ])
        .await;
        let sessions = sessions(issuer.clone());
        let grant = sessions.request_device().await.unwrap();
        assert_eq!(grant.user_code(), "MOCK-CODE");
        let session = sessions.exchange_device(grant).await.unwrap();
        sessions.save(session).await.unwrap();
        let requests = requests.await.unwrap();
        assert!(requests[0].starts_with("POST /api/accounts/deviceauth/usercode "));
        for request in &requests[1..3] {
            assert!(request.starts_with("POST /api/accounts/deviceauth/token "));
            assert!(request.contains("device-1"));
        }
        let body = requests[3].split_once("\r\n\r\n").unwrap().1;
        let form: std::collections::BTreeMap<_, _> =
            url::form_urlencoded::parse(body.as_bytes()).collect();
        assert_eq!(
            form["redirect_uri"],
            format!("{issuer}/deviceauth/callback")
        );
    }

    #[tokio::test]
    async fn refresh_rotates_once_for_two_concurrent_requests_and_survives_restart() {
        let (issuer, requests) = serve(vec![(
            200,
            token_response("new-access", "new-refresh", 3600).to_string(),
        )])
        .await;
        let sessions = sessions(issuer);
        seed(&sessions, 60).await;
        let login = sessions.login().unwrap();
        let (first, second) =
            tokio::join!(sessions.access(&login, None), sessions.access(&login, None));
        for result in [first, second] {
            assert_eq!(result.unwrap().bearer.expose_str().unwrap(), "new-access");
        }
        let reopened = Sessions::new(sessions.store.clone()).unwrap();
        assert_eq!(reopened.load().unwrap().unwrap().refresh, "new-refresh");
        assert_eq!(reopened.login().unwrap(), login);
        assert!(requests.await.unwrap()[0].contains("refresh_token=old-refresh"));
        sessions.disconnect().await.unwrap();
        assert!(sessions.access(&login, None).await.is_err());
    }

    #[tokio::test]
    async fn retains_session_after_transient_error_but_clears_permanent_refusal() {
        let (issuer, requests) = serve(vec![
            (503, "temporary failure".into()),
            (
                400,
                json!({"error":{"code":"refresh_token_reused", "message":"private-value"}})
                    .to_string(),
            ),
        ])
        .await;
        let sessions = sessions(issuer);
        seed(&sessions, 60).await;
        let login = sessions.login().unwrap();
        assert!(sessions.access(&login, None).await.is_err());
        assert!(sessions.identity().unwrap().is_some());
        let error = sessions.access(&login, None).await.err().unwrap();
        assert_eq!(error, authorize_again());
        assert!(sessions.identity().unwrap().is_none());
        assert_eq!(requests.await.unwrap().len(), 2);
    }
}
