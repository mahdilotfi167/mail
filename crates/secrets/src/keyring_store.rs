use keyring::Entry;

use crate::{SecretError, SecretKey, SecretStore, SecretValue};

/// Secret storage backed by the native OS credential store.
///
/// * Linux and other non-Apple Unix targets use Secret Service.
/// * macOS uses Keychain Services.
/// * Windows uses Credential Manager.
///
/// Entries are named `"{service_prefix}/{key.service()}"` as the credential
/// service and `key.name()` as the user name, so the app's secrets cannot
/// collide with another application's entries.
#[derive(Clone, Debug)]
pub struct KeyringStore {
    service_prefix: String,
}

impl KeyringStore {
    /// The application service prefix used by [`KeyringStore::default`].
    pub const DEFAULT_SERVICE_PREFIX: &'static str = "mail-agent";

    /// Creates a store whose entries live under `service_prefix`.
    ///
    /// An empty or whitespace-only prefix falls back to
    /// [`Self::DEFAULT_SERVICE_PREFIX`] rather than writing to an unscoped
    /// service name.
    pub fn new(service_prefix: impl Into<String>) -> Self {
        Self {
            service_prefix: service_prefix.into(),
        }
    }

    fn service_name(&self, key: &SecretKey) -> String {
        let prefix = self.service_prefix.trim();
        let prefix = if prefix.is_empty() {
            Self::DEFAULT_SERVICE_PREFIX
        } else {
            prefix
        };
        format!("{prefix}/{}", key.service())
    }

    fn entry(&self, key: &SecretKey) -> Result<Entry, SecretError> {
        key.validate()?;
        Entry::new(&self.service_name(key), key.name()).map_err(map_keyring_error)
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new(Self::DEFAULT_SERVICE_PREFIX)
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, key: &SecretKey) -> Result<Option<SecretValue>, SecretError> {
        let entry = self.entry(key)?;
        match entry.get_secret() {
            Ok(bytes) => Ok(Some(SecretValue::from_bytes(bytes))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(map_keyring_error(error)),
        }
    }

    fn set(&self, key: &SecretKey, value: &SecretValue) -> Result<(), SecretError> {
        let entry = self.entry(key)?;
        entry
            .set_secret(value.expose_secret())
            .map_err(map_keyring_error)
    }

    fn delete(&self, key: &SecretKey) -> Result<(), SecretError> {
        let entry = self.entry(key)?;
        match entry.delete_credential() {
            // Deleting a missing entry is idempotent, matching the trait.
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(map_keyring_error(error)),
        }
    }
}

fn map_keyring_error(error: keyring::Error) -> SecretError {
    match error {
        keyring::Error::NoEntry => SecretError::backend("credential not found"),
        keyring::Error::NoStorageAccess(error) => {
            let message = error.to_string();
            if message.to_ascii_lowercase().contains("lock") {
                SecretError::Locked
            } else {
                SecretError::Unavailable(message)
            }
        }
        keyring::Error::NoDefaultStore => {
            SecretError::unavailable("no default credential store is available")
        }
        keyring::Error::NotSupportedByStore(reason) => SecretError::Unavailable(reason),
        keyring::Error::TooLong(attribute, limit) => SecretError::InvalidKey(format!(
            "{attribute} is longer than the platform limit of {limit} characters"
        )),
        keyring::Error::Invalid(attribute, reason) => {
            SecretError::InvalidKey(format!("{attribute}: {reason}"))
        }
        other => SecretError::backend(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_the_credential_service() {
        let store = KeyringStore::new("mail-agent");
        let key = SecretKey::new("ews", "account-1/password");
        assert_eq!(store.service_name(&key), "mail-agent/ews");
    }

    #[test]
    fn falls_back_to_the_default_prefix() {
        let store = KeyringStore::new("   ");
        let key = SecretKey::new("graph", "account-1/refresh-token");
        assert_eq!(store.service_name(&key), "mail-agent/graph");
    }

    #[test]
    fn trims_the_prefix() {
        let store = KeyringStore::new("  custom  ");
        let key = SecretKey::new("llm", "openrouter");
        assert_eq!(store.service_name(&key), "custom/llm");
    }

    #[test]
    fn validates_before_reaching_the_keychain() {
        // These calls must fail on the key, not on an unavailable OS store, so
        // the test is safe on headless CI.
        let store = KeyringStore::default();
        let invalid = SecretKey::new("", "x");
        assert!(matches!(
            store.get(&invalid),
            Err(SecretError::InvalidKey(_))
        ));
        assert!(matches!(
            store.set(&invalid, &SecretValue::from("x")),
            Err(SecretError::InvalidKey(_))
        ));
        assert!(matches!(
            store.delete(&invalid),
            Err(SecretError::InvalidKey(_))
        ));
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<KeyringStore>();
        assert_send_sync::<crate::SharedSecretStore>();
    }

    #[test]
    fn maps_keyring_failures_to_stable_errors() {
        assert!(matches!(
            map_keyring_error(keyring::Error::NoDefaultStore),
            SecretError::Unavailable(_)
        ));
        assert!(matches!(
            map_keyring_error(keyring::Error::TooLong("service".to_owned(), 10)),
            SecretError::InvalidKey(_)
        ));
        assert!(matches!(
            map_keyring_error(keyring::Error::Invalid(
                "service".to_owned(),
                "bad".to_owned()
            )),
            SecretError::InvalidKey(_)
        ));
        assert!(matches!(
            map_keyring_error(keyring::Error::NotSupportedByStore("no".to_owned())),
            SecretError::Unavailable(_)
        ));
    }
}
