use std::path::Path;

use mail_agent_ews::{Auth, EwsClient, EwsClientConfig, MailError, ProxyMode};
use mail_agent_secrets::{SecretKey, SecretStore, SecretStoreExt, SecretValue};
use mail_agent_store::{Store, StoreKey};
use sha2::{Digest, Sha256};
use url::Url;
use zeroize::Zeroizing;

pub(crate) fn open_stores(
    path: &Path,
    secrets: &dyn SecretStore,
    account_id: &str,
) -> Result<(Store, StoreKey), String> {
    let key_id = SecretKey::new("mailbox", format!("{account_id}/sqlcipher"));
    let key = match secrets
        .get(&key_id)
        .map_err(|_| "Mailbox keychain unavailable")?
    {
        Some(key) => key,
        None if path.exists() => return Err("The key for the existing mailbox is missing".into()),
        None => {
            let mut bytes = Zeroizing::new(vec![0; 32]);
            getrandom::fill(bytes.as_mut_slice()).map_err(|_| "Could not generate mailbox key")?;
            let key = SecretValue::from_bytes(bytes.to_vec());
            secrets
                .set(&key_id, &key)
                .map_err(|_| "Could not save mailbox key")?;
            key
        }
    };
    let key = StoreKey::from_bytes(key.expose_secret().to_vec());
    let store =
        Store::open(path, &key).map_err(|_| "Could not open encrypted mailbox".to_owned())?;
    Ok((store, key))
}

pub(crate) fn open_mock_client(endpoint: &str) -> Result<(EwsClient, String), String> {
    let endpoint = Url::parse(endpoint).map_err(|_| "Invalid Mock Exchange URL")?;
    if !matches!(endpoint.scheme(), "http" | "https")
        || !matches!(
            endpoint.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]")
        )
        || !endpoint.username().is_empty()
        || endpoint.password().is_some()
        || endpoint.query().is_some()
        || endpoint.fragment().is_some()
        || endpoint.path() != "/EWS/Exchange.asmx"
    {
        return Err("Mock Exchange requires a loopback EWS URL without credentials".into());
    }
    let account_id = format!(
        "mock-{}-{}",
        endpoint
            .host_str()
            .unwrap_or_default()
            .replace(['[', ']', ':', '.'], "-"),
        endpoint
            .port_or_known_default()
            .ok_or("Mock Exchange port is missing")?
    );
    let mut config = EwsClientConfig::new(endpoint, Auth::None);
    config.proxy = ProxyMode::None;
    config.mailbox_address = Some("demo@example.test".into());
    let client = EwsClient::new(config).map_err(|_| "Could not initialize Mock Exchange client")?;
    Ok((client, account_id))
}

/// Non-secret identity for one production Exchange mailbox.
///
/// This type is deliberately not `Debug`: the values are safe to show, but
/// keeping the struct non-printable prevents an accidental log line from
/// pairing an identity with a credential later.
pub(crate) struct ExchangeIdentity {
    pub account_id: String,
    pub endpoint: Url,
    pub auth_user: String,
    pub mailbox: String,
    pub display_name: String,
}

/// A suggested EWS endpoint for an email address.
pub(crate) struct ExchangeSuggestion {
    pub endpoint: String,
    pub username: String,
    pub mailbox: String,
}

/// Suggest the standard EWS URL without contacting the network.
///
/// Autodiscover is a separate spike/operation. This keeps first-run sign-in
/// usable with a manual URL while never sending mail or credentials to a
/// guessed host before the user confirms it.
pub(crate) fn discover_exchange(email: &str) -> Result<ExchangeSuggestion, String> {
    let mailbox = validate_mailbox(email)?;
    let domain = mailbox
        .split_once('@')
        .map(|(_, domain)| domain)
        .ok_or("Enter a complete email address.")?;
    let endpoint = format!("https://{domain}/EWS/Exchange.asmx");
    Ok(ExchangeSuggestion {
        endpoint,
        username: mailbox.clone(),
        mailbox,
    })
}

/// Validate metadata and derive one stable, account-scoped identity.
pub(crate) fn exchange_identity(
    endpoint: &str,
    username: &str,
    domain: Option<&str>,
    mailbox: Option<&str>,
) -> Result<ExchangeIdentity, String> {
    let endpoint = validate_endpoint(endpoint)?;
    let username = validate_username(username)?;
    let domain = match domain.map(str::trim).filter(|value| !value.is_empty()) {
        Some(domain) => Some(validate_domain(domain)?),
        None => None,
    };
    let auth_user = if let Some((prefix, _)) = username.split_once('\\') {
        if let Some(domain) = &domain
            && !prefix.eq_ignore_ascii_case(domain)
        {
            return Err("The domain does not match the username.".into());
        }
        username.clone()
    } else if username.contains('@') {
        if domain.is_some() {
            return Err("The username already includes its domain.".into());
        }
        username.clone()
    } else if let Some(domain) = domain {
        format!("{domain}\\{username}")
    } else {
        username.clone()
    };
    let mailbox = match mailbox.map(str::trim).filter(|value| !value.is_empty()) {
        Some(mailbox) => validate_mailbox(mailbox)?,
        None => {
            if username.contains('\\') || !username.contains('@') {
                return Err("Enter the mailbox email address for this account.".into());
            }
            validate_mailbox(&username)?
        }
    };
    let account_id = account_id_for(&endpoint, &mailbox, &auth_user);
    if mail_agent_core::AccountId::parse(&account_id).is_none() {
        return Err("Could not derive a safe account identifier.".into());
    }
    Ok(ExchangeIdentity {
        account_id,
        endpoint,
        auth_user,
        mailbox: mailbox.clone(),
        display_name: display_name_for(&mailbox),
    })
}

/// Build a production EWS client. The caller must have loaded the password from
/// the keychain; this function never persists it.
pub(crate) fn open_exchange_client(
    identity: &ExchangeIdentity,
    password: &str,
) -> Result<EwsClient, String> {
    build_exchange_client(identity, password, ProxyMode::System)
}

fn build_exchange_client(
    identity: &ExchangeIdentity,
    password: &str,
    proxy: ProxyMode,
) -> Result<EwsClient, String> {
    let mut config = EwsClientConfig::new(
        identity.endpoint.clone(),
        Auth::ntlm(identity.auth_user.clone(), password),
    );
    config.proxy = proxy;
    config.mailbox_address = Some(identity.mailbox.clone());
    EwsClient::new(config).map_err(|_| "Could not initialize the Exchange client.".into())
}

/// The keychain address of an Exchange password.
///
/// It is scoped to the computed account identity (endpoint + normalized login +
/// mailbox), not just the mailbox. Changing the server or username therefore
/// cannot reuse an old credential or send its NTLM response to a new origin.
pub(crate) fn exchange_password_key(account_id: &str) -> SecretKey {
    SecretKey::new("ews", format!("{account_id}/password"))
}

/// Load an Exchange password from the OS keychain.
pub(crate) fn load_exchange_password(
    secrets: &dyn SecretStore,
    account_id: &str,
) -> Result<Zeroizing<String>, String> {
    match secrets.get_str(&exchange_password_key(account_id)) {
        Ok(Some(password)) if !password.trim().is_empty() => Ok(password),
        Ok(Some(_)) => Err(format!(
            "The stored Exchange password is empty. Update the keychain entry \
             '{account_id}/password'."
        )),
        Ok(None) => Err(format!(
            "No Exchange password is stored for this account yet. Add the keychain \
             entry '{account_id}/password' under service 'mail-agent/ews', then try again."
        )),
        Err(_) => Err("The OS keychain could not provide the Exchange password.".into()),
    }
}

/// Map a sign-in failure to a safe message. It must not echo credentials, raw
/// SOAP, or mailbox content.
pub(crate) fn sign_in_error(error: MailError) -> String {
    match error {
        MailError::HttpStatus { status: 401, .. } => "Exchange rejected the username or password.",
        MailError::HttpStatus { status: 403, .. } => {
            "Exchange refused this account. Check the mailbox permissions."
        }
        MailError::HttpStatus { status: 440, .. } => "The Exchange session expired. Sign in again.",
        MailError::Auth(_) => "The username or domain is not valid for NTLM.",
        MailError::Transport(_) => {
            "Could not reach Exchange. Check the server address and network."
        }
        MailError::Config(_) => "The Exchange endpoint is not valid.",
        _ => "Exchange did not accept the sign-in.",
    }
    .to_owned()
}

fn validate_endpoint(value: &str) -> Result<Url, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("Enter the Exchange EWS URL.".into());
    }
    let mut endpoint = Url::parse(value).map_err(|_| "Enter a valid Exchange EWS URL.")?;
    if !endpoint.username().is_empty()
        || endpoint.password().is_some()
        || endpoint.query().is_some()
        || endpoint.fragment().is_some()
    {
        return Err("The Exchange URL must not contain credentials, a query or a fragment.".into());
    }
    if endpoint.host_str().is_none() {
        return Err("The Exchange URL has no host.".into());
    }
    if endpoint.scheme() != "https" {
        // Production credentials must never cross plain HTTP, even to loopback.
        // The synthetic Mock Exchange has its own `connect_mock` path.
        return Err("Exchange requires an HTTPS endpoint.".into());
    }
    if !endpoint.path().eq_ignore_ascii_case("/EWS/Exchange.asmx") {
        return Err("The Exchange endpoint must be the EWS Exchange.asmx URL.".into());
    }
    // Canonical path so the derived account identity is stable for any casing
    // the user typed.
    endpoint.set_path("/EWS/Exchange.asmx");
    Ok(endpoint)
}

fn validate_username(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
        return Err("Enter the Exchange username.".into());
    }
    if value.contains('@') && value.contains('\\') {
        return Err("Use either DOMAIN\\user or user@domain, not both.".into());
    }
    Ok(value.to_owned())
}

fn validate_domain(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty()
        || value.len() > 255
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return Err("Enter a valid domain name.".into());
    }
    Ok(value.to_owned())
}

fn validate_mailbox(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty()
        || value.len() > 320
        || value.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Enter a complete email address.".into());
    }
    let (local, domain) = value
        .split_once('@')
        .ok_or("Enter a complete email address.")?;
    if local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || !domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return Err("Enter a complete email address.".into());
    }
    Ok(value.to_owned())
}

fn account_id_for(endpoint: &Url, mailbox: &str, auth_user: &str) -> String {
    let host = endpoint
        .host_str()
        .unwrap_or("exchange")
        .to_ascii_lowercase();
    let host: String = host
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let host: String = host.trim_matches('-').chars().take(16).collect();
    let host = if host.is_empty() {
        "exchange".to_owned()
    } else {
        host
    };
    let mut key = endpoint.as_str().to_owned();
    key.push('|');
    key.push_str(&mailbox.to_ascii_lowercase());
    key.push('|');
    key.push_str(&auth_user.to_ascii_lowercase());
    let digest = Sha256::digest(key.as_bytes());
    let mut account_id = String::with_capacity(9 + host.len() + 1 + 32);
    account_id.push_str("exchange-");
    account_id.push_str(&host);
    account_id.push('-');
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for &byte in &digest[..16] {
        account_id.push(char::from(HEX[usize::from(byte >> 4)]));
        account_id.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    account_id
}

fn display_name_for(mailbox: &str) -> String {
    let local = mailbox
        .split_once('@')
        .map(|(local, _)| local)
        .unwrap_or(mailbox);
    let name = local
        .replace(['.', '_', '-'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if name.is_empty() {
        mailbox.to_owned()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTTPS_ENDPOINT: &str = "https://mail.example.test/EWS/Exchange.asmx";

    #[test]
    fn mock_endpoint_rejects_external_hosts_and_credentials() {
        for endpoint in [
            "https://example.test/EWS/Exchange.asmx",
            "http://localhost.example.test/EWS/Exchange.asmx",
            "http://user:password@localhost/EWS/Exchange.asmx",
            "http://127.0.0.1/EWS/Exchange.asmx?target=other",
        ] {
            assert!(open_mock_client(endpoint).is_err());
        }
    }

    #[test]
    fn exchange_identity_is_deterministic_and_scoped() {
        let first = exchange_identity(
            HTTPS_ENDPOINT,
            "CORP\\alice",
            Some("CORP"),
            Some("alice@example.test"),
        )
        .unwrap();
        let again = exchange_identity(
            HTTPS_ENDPOINT,
            "CORP\\alice",
            None,
            Some("ALICE@example.test"),
        )
        .unwrap();
        assert_eq!(first.account_id, again.account_id);
        assert_eq!(first.auth_user, "CORP\\alice");
        assert_eq!(first.mailbox, "alice@example.test");
        assert_eq!(first.display_name, "alice");
        assert!(mail_agent_core::AccountId::parse(&first.account_id).is_some());

        let combined = exchange_identity(
            HTTPS_ENDPOINT,
            "alice",
            Some("CORP"),
            Some("alice@example.test"),
        )
        .unwrap();
        assert_eq!(combined.auth_user, "CORP\\alice");
        assert_eq!(combined.account_id, first.account_id);

        let lowercase_path = exchange_identity(
            "https://mail.example.test/ews/exchange.asmx",
            "CORP\\alice",
            None,
            Some("alice@example.test"),
        )
        .unwrap();
        assert_eq!(lowercase_path.account_id, first.account_id);
        assert_eq!(lowercase_path.endpoint.path(), "/EWS/Exchange.asmx");

        let other_login = exchange_identity(
            HTTPS_ENDPOINT,
            "CORP\\bob",
            None,
            Some("alice@example.test"),
        )
        .unwrap();
        let other_endpoint = exchange_identity(
            "https://other.example.test/EWS/Exchange.asmx",
            "CORP\\alice",
            None,
            Some("alice@example.test"),
        )
        .unwrap();
        let other_mailbox = exchange_identity(
            HTTPS_ENDPOINT,
            "CORP\\alice",
            None,
            Some("bob@example.test"),
        )
        .unwrap();
        for other in [
            other_login.account_id,
            other_endpoint.account_id,
            other_mailbox.account_id,
        ] {
            assert_ne!(first.account_id, other);
        }
    }

    #[test]
    fn exchange_identity_requires_a_mailbox_and_consistent_domain() {
        assert!(exchange_identity(HTTPS_ENDPOINT, "CORP\\alice", Some("CORP"), None).is_err());
        assert!(
            exchange_identity(
                HTTPS_ENDPOINT,
                "OTHER\\alice",
                Some("CORP"),
                Some("alice@example.test")
            )
            .is_err()
        );
        assert!(
            exchange_identity(
                HTTPS_ENDPOINT,
                "alice@example.test",
                Some("CORP"),
                Some("alice@example.test")
            )
            .is_err()
        );
        let upn = exchange_identity(HTTPS_ENDPOINT, "alice@example.test", None, None).unwrap();
        assert_eq!(upn.mailbox, "alice@example.test");
    }

    #[test]
    fn exchange_identity_rejects_insecure_endpoints() {
        for endpoint in [
            "http://mail.example.test/EWS/Exchange.asmx",
            "http://127.0.0.1:8080/EWS/Exchange.asmx",
            "https://user:secret@mail.example.test/EWS/Exchange.asmx",
            "https://mail.example.test/EWS/Exchange.asmx?target=other",
            "https://mail.example.test/EWS/Exchange.asmx#fragment",
            "https://mail.example.test/owa/",
            "ftp://mail.example.test/EWS/Exchange.asmx",
        ] {
            assert!(
                exchange_identity(endpoint, "CORP\\alice", None, Some("alice@example.test"))
                    .is_err(),
                "{endpoint}"
            );
        }
    }

    #[test]
    fn endpoint_suggestion_does_not_claim_autodiscover() {
        let suggestion = discover_exchange("alice@example.test").unwrap();
        assert_eq!(
            suggestion.endpoint,
            "https://example.test/EWS/Exchange.asmx"
        );
        assert_eq!(suggestion.username, "alice@example.test");
        assert!(discover_exchange("alice").is_err());
    }

    #[test]
    fn exchange_password_is_scoped_to_the_computed_account() {
        use mail_agent_secrets::{MemoryStore, SecretStoreExt};

        let secrets = MemoryStore::new();
        let account = "exchange-mail-example-tes-0123456789abcdef0123456789abcdef";
        let key = exchange_password_key(account);
        assert_eq!(key.service(), "ews");
        assert_eq!(key.name(), format!("{account}/password"));
        secrets.set_str(&key, "secret").unwrap();
        assert!(load_exchange_password(&secrets, account).is_ok());

        let missing = load_exchange_password(&secrets, "exchange-other").unwrap_err();
        assert!(missing.contains("exchange-other"));
        assert!(!missing.contains("secret"));
    }

    #[tokio::test]
    async fn ntlm_client_performs_an_authenticated_read_before_use() {
        use mock_exchange::{MockConfig, MockServer};

        let server = MockServer::start(MockConfig::ntlm("TESTDOMAIN\\testuser", "Password123!"))
            .await
            .unwrap();
        let identity = ExchangeIdentity {
            account_id: "exchange-local-test-0000000000000000".into(),
            endpoint: server.endpoint().clone(),
            auth_user: "TESTDOMAIN\\testuser".into(),
            mailbox: "testuser@example.test".into(),
            display_name: "testuser".into(),
        };

        let mut client = build_exchange_client(&identity, "Password123!", ProxyMode::None).unwrap();
        let inbox = client
            .get_folder(mail_agent_ews::FolderRef::distinguished("inbox"))
            .await
            .unwrap();
        assert_eq!(inbox.display_name.as_deref(), Some("Inbox"));

        let mut rejected =
            build_exchange_client(&identity, "not-the-password", ProxyMode::None).unwrap();
        let error = rejected
            .get_folder(mail_agent_ews::FolderRef::distinguished("inbox"))
            .await
            .unwrap_err();
        assert_eq!(
            sign_in_error(error),
            "Exchange rejected the username or password."
        );

        server.shutdown().await;
    }
}
