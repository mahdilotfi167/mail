//! Server-side NTLM test mode for the mock.

use sspi::{
    AuthIdentity, AuthIdentityBuffers, BufferType, DataRepresentation, Ntlm, SecurityBuffer,
    SecurityStatus, ServerRequestFlags, Sspi, SspiEx, SspiImpl, Username,
};

#[derive(Default)]
pub struct Connection {
    ntlm: Option<Ntlm>,
    credentials: Option<AuthIdentityBuffers>,
    pub authenticated: bool,
}

impl Connection {
    pub fn challenge(&mut self, token: &[u8]) -> Result<Vec<u8>, String> {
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
        ntlm.accept_security_context_impl(builder)
            .map_err(|e| e.to_string())?
            .resolve_to_result()
            .map_err(|e| e.to_string())?;

        self.ntlm = Some(ntlm);
        self.credentials = credentials_handle;
        Ok(std::mem::take(&mut output[0].buffer))
    }

    pub fn authenticate(&mut self, token: &[u8], user: &str, password: &str) -> Result<(), String> {
        let ntlm = self
            .ntlm
            .as_mut()
            .ok_or_else(|| "NTLM negotiate must run first".to_owned())?;
        let mut input = vec![SecurityBuffer::new(token.to_vec(), BufferType::Token)];
        let mut output = vec![SecurityBuffer::new(Vec::new(), BufferType::Token)];

        let builder = ntlm
            .accept_security_context()
            .with_credentials_handle(&mut self.credentials)
            .with_context_requirements(ServerRequestFlags::ALLOCATE_MEMORY)
            .with_target_data_representation(DataRepresentation::Native)
            .with_input(&mut input)
            .with_output(&mut output);
        let status = ntlm
            .accept_security_context_impl(builder)
            .map_err(|e| e.to_string())?
            .resolve_to_result()
            .map_err(|e| e.to_string())?
            .status;

        if matches!(
            status,
            SecurityStatus::CompleteNeeded | SecurityStatus::CompleteAndContinue
        ) {
            let (account, domain) = match user.split_once('\\') {
                Some((domain, account)) => (account, Some(domain)),
                None => (user, None),
            };
            let identity = AuthIdentity {
                username: Username::new(account, domain).map_err(|e| e.to_string())?,
                password: password.to_owned().into(),
            };
            ntlm.custom_set_auth_identity(identity)
                .map_err(|e| e.to_string())?;
            let mut completed = Vec::new();
            ntlm.complete_auth_token(&mut completed)
                .map_err(|e| e.to_string())?;
        }
        self.authenticated = true;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Negotiate,
    Authenticate,
}

pub fn parse_header(value: &str) -> Option<(Kind, Vec<u8>)> {
    use base64::Engine;
    let mut words = value.trim().splitn(2, char::is_whitespace);
    let scheme = words.next()?;
    if !scheme.eq_ignore_ascii_case("NTLM") {
        return None;
    }
    let token = words.next()?.trim();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(token)
        .ok()?;
    let kind = match decoded.get(8..12)? {
        [1, 0, 0, 0] => Kind::Negotiate,
        [3, 0, 0, 0] => Kind::Authenticate,
        _ => return None,
    };
    Some((kind, decoded))
}

pub fn challenge_header(token: &[u8]) -> String {
    use base64::Engine;
    format!(
        "NTLM {}",
        base64::engine::general_purpose::STANDARD.encode(token)
    )
}
