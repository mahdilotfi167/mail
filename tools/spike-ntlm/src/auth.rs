//! NTLM client handshake for the R1 spike.
//!
//! Only the standard client side of NTLM is implemented. The library does not
//! perform any mailbox writes; callers can only send the two read operations
//! built in [`crate::ews`].

use sspi::{
    AuthIdentity, BufferType, ClientRequestFlags, CredentialUse, DataRepresentation, Ntlm, Secret,
    SecurityBuffer, SecurityStatus, Sspi, SspiImpl, Username,
};
use thiserror::Error;
use zeroize::Zeroizing;

/// A credential set that is kept only for the lifetime of the diagnostic.
///
/// The password is held in [`Zeroizing`], so it is erased when the credential
/// set is dropped. Other fields are not secret.
#[derive(Clone)]
pub struct Credentials {
    username: Username,
    password: Zeroizing<String>,
    target_name: String,
}

impl Credentials {
    /// Build credentials from a `DOMAIN\user` or `user@domain` name.
    ///
    /// `target_name` is the SSPI target, normally `HTTP/<host>`.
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

    pub fn user_label(&self) -> String {
        self.username.inner().to_owned()
    }
}

/// One NTLM handshake (Type 1, Type 2 challenge, Type 3).
///
/// A handshake belongs to one HTTP connection. A new [`Handshake`] must be
/// created after a connection is closed; NTLM is connection-bound.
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
    pub fn new(credentials: &Credentials) -> Result<Self, AuthError> {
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

    /// Produce the NTLM Type 1 (NEGOTIATE) token.
    pub fn negotiate(&mut self) -> Result<Vec<u8>, AuthError> {
        if self.step != Step::Initial {
            return Err(AuthError::OutOfSequence("NEGOTIATE requested twice"));
        }

        let token = self.step_with_input(Vec::new())?;
        self.step = Step::Challenge;
        Ok(token)
    }

    /// Consume the server's Type 2 (CHALLENGE) token and produce Type 3
    /// (AUTHENTICATE).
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
