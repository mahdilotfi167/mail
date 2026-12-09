//! Authentication material and the NTLM client handshake.
//!
//! NTLM is connection-bound: a new handshake is required on every replacement
//! TCP/TLS connection. The transport creates a fresh handshake when the pooled
//! session gets a 401.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use sspi::{
    AuthIdentity, BufferType, ClientRequestFlags, CredentialUse, DataRepresentation, Ntlm, Secret,
    SecurityBuffer, SecurityStatus, Sspi, SspiImpl, Username,
};
use thiserror::Error;
use zeroize::Zeroizing;

/// Authentication configured for one EWS endpoint.
#[derive(Clone, Default)]
pub enum Auth {
    #[default]
    None,
    Basic {
        username: String,
        password: Zeroizing<String>,
    },
    Ntlm {
        user: String,
        password: Zeroizing<String>,
    },
}

impl Auth {
    pub fn basic(username: impl Into<String>, password: impl Into<String>) -> Self {
        Self::Basic {
            username: username.into(),
            password: Zeroizing::new(password.into()),
        }
    }

    pub fn ntlm(user: impl Into<String>, password: impl Into<String>) -> Self {
        Self::Ntlm {
            user: user.into(),
            password: Zeroizing::new(password.into()),
        }
    }

    pub fn basic_header(&self) -> Option<String> {
        match self {
            Self::Basic { username, password } => Some(format!(
                "Basic {}",
                BASE64.encode(format!("{username}:{}", password.as_str()))
            )),
            _ => None,
        }
    }

    pub fn ntlm_credentials(&self, host: &str) -> Result<Option<NtlmCredentials>, AuthError> {
        match self {
            Self::Ntlm { user, password } => Ok(Some(NtlmCredentials::new(
                user,
                password.as_str().to_owned(),
                host,
            )?)),
            _ => Ok(None),
        }
    }
}

impl fmt::Debug for Auth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => f.write_str("Auth::None"),
            Self::Basic { username, .. } => f
                .debug_struct("Auth::Basic")
                .field("username", username)
                .field("password", &"<redacted>")
                .finish(),
            Self::Ntlm { user, .. } => f
                .debug_struct("Auth::Ntlm")
                .field("user", user)
                .field("password", &"<redacted>")
                .finish(),
        }
    }
}

/// Credentials for one NTLM handshake.
pub struct NtlmCredentials {
    username: Username,
    password: Zeroizing<String>,
    target_name: String,
}

impl NtlmCredentials {
    pub fn new(user: &str, password: String, target_host: &str) -> Result<Self, AuthError> {
        let username = Username::parse(user).map_err(|e| AuthError::InvalidUser(e.to_string()))?;
        if target_host.is_empty() {
            return Err(AuthError::InvalidTarget);
        }
        Ok(Self {
            username,
            password: Zeroizing::new(password),
            target_name: format!("HTTP/{target_host}"),
        })
    }

    fn identity(&self) -> AuthIdentity {
        AuthIdentity {
            username: self.username.clone(),
            password: Secret::new(self.password.as_str().to_owned()),
        }
    }
}

/// One NTLM Type 1 -> Type 2 -> Type 3 exchange.
pub struct Handshake {
    ntlm: Ntlm,
    credential_handle: Option<sspi::AuthIdentityBuffers>,
    target_name: String,
    step: Step,
    complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Initial,
    Challenge,
    Done,
}

impl Handshake {
    pub fn new(credentials: &NtlmCredentials) -> Result<Self, AuthError> {
        let mut ntlm = Ntlm::new();
        let identity = credentials.identity();
        let acquired = ntlm
            .acquire_credentials_handle()
            .with_credential_use(CredentialUse::Outbound)
            .with_auth_data(&identity)
            .execute(&mut ntlm)
            .map_err(|e| AuthError::Sspi(e.to_string()))?;

        Ok(Self {
            ntlm,
            credential_handle: acquired.credentials_handle,
            target_name: credentials.target_name.clone(),
            step: Step::Initial,
            complete: false,
        })
    }

    pub fn negotiate(&mut self) -> Result<Vec<u8>, AuthError> {
        if self.step != Step::Initial {
            return Err(AuthError::OutOfSequence("NEGOTIATE requested twice"));
        }
        let token = self.step_with_input(Vec::new())?;
        self.step = Step::Challenge;
        Ok(token)
    }

    pub fn authenticate(&mut self, challenge: &[u8]) -> Result<Vec<u8>, AuthError> {
        if self.step != Step::Challenge {
            return Err(AuthError::OutOfSequence(
                "AUTHENTICATE requested before challenge",
            ));
        }
        if challenge.is_empty() {
            return Err(AuthError::EmptyChallenge);
        }
        let token = self.step_with_input(challenge.to_vec())?;
        self.step = Step::Done;
        self.complete = true;
        Ok(token)
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    fn step_with_input(&mut self, input_bytes: Vec<u8>) -> Result<Vec<u8>, AuthError> {
        let mut input = vec![SecurityBuffer::new(input_bytes, BufferType::Token)];
        let mut output = vec![SecurityBuffer::new(Vec::new(), BufferType::Token)];

        let result = {
            let mut builder = self
                .ntlm
                .initialize_security_context()
                .with_credentials_handle(&mut self.credential_handle)
                .with_context_requirements(
                    ClientRequestFlags::CONFIDENTIALITY | ClientRequestFlags::ALLOCATE_MEMORY,
                )
                .with_target_data_representation(DataRepresentation::Native)
                .with_target_name(&self.target_name)
                .with_input(&mut input)
                .with_output(&mut output);

            self.ntlm
                .initialize_security_context_impl(&mut builder)
                .map_err(|e| AuthError::Sspi(e.to_string()))?
                .resolve_to_result()
                .map_err(|e| AuthError::Sspi(e.to_string()))?
        };

        if matches!(
            result.status,
            SecurityStatus::CompleteNeeded | SecurityStatus::CompleteAndContinue
        ) {
            self.ntlm
                .complete_auth_token(&mut output)
                .map_err(|e| AuthError::Sspi(e.to_string()))?;
        }

        if output[0].buffer.is_empty() {
            return Err(AuthError::EmptyToken);
        }
        Ok(std::mem::take(&mut output[0].buffer))
    }
}

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("invalid username: {0}")]
    InvalidUser(String),
    #[error("target host is empty")]
    InvalidTarget,
    #[error("SSPI error: {0}")]
    Sspi(String),
    #[error("NTLM handshake out of sequence: {0}")]
    OutOfSequence(&'static str),
    #[error("the server returned an empty NTLM token")]
    EmptyToken,
    #[error("the NTLM challenge token is empty")]
    EmptyChallenge,
}
