use crate::{SecretError, SecretKey, SecretStore, SecretValue};

/// OS keychain backend.
///
/// The `keyring` crate only supports desktop targets. On Android and iOS the
/// platform glue must provide a Keystore-backed implementation and install it in
/// the runtime; until then every operation reports a clear
/// [`SecretError::Unavailable`] instead of silently storing a secret somewhere
/// unsafe.
#[derive(Clone, Debug, Default)]
pub struct KeyringStore {
    service_prefix: String,
}

impl KeyringStore {
    /// The application service prefix used by [`KeyringStore::default`].
    pub const DEFAULT_SERVICE_PREFIX: &'static str = "mail-agent";

    /// Creates a store whose entries live under `service_prefix`.
    pub fn new(service_prefix: impl Into<String>) -> Self {
        Self {
            service_prefix: service_prefix.into(),
        }
    }

    fn unavailable(&self) -> SecretError {
        SecretError::unavailable(format!(
            "OS keychain is not available on this target (service prefix {:?}); install a mobile secret-store backend",
            self.service_prefix
        ))
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, key: &SecretKey) -> Result<Option<SecretValue>, SecretError> {
        key.validate()?;
        Err(self.unavailable())
    }

    fn set(&self, key: &SecretKey, _value: &SecretValue) -> Result<(), SecretError> {
        key.validate()?;
        Err(self.unavailable())
    }

    fn delete(&self, key: &SecretKey) -> Result<(), SecretError> {
        key.validate()?;
        Err(self.unavailable())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_unavailable_instead_of_pretending() {
        let store = KeyringStore::default();
        let key = SecretKey::new("ews", "account");
        assert!(matches!(store.get(&key), Err(SecretError::Unavailable(_))));
        assert!(matches!(
            store.set(&key, &SecretValue::from("x")),
            Err(SecretError::Unavailable(_))
        ));
    }
}
