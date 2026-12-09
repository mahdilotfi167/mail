use std::path::Path;

use mail_agent_ews::{Auth, EwsClient, EwsClientConfig, ProxyMode};
use mail_agent_secrets::{SecretKey, SecretStore, SecretValue};
use mail_agent_store::{Store, StoreKey};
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
