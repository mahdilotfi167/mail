use zeroize::Zeroizing;

use crate::{SecretError, SecretKey, SecretValue};

/// Storage for credentials and provider keys.
///
/// Implementations must be safe to share between tasks. They must not log
/// values, persist them outside their own backend, or expose them to the
/// webview. A missing entry is `Ok(None)`, and deleting a missing entry is
/// `Ok(())`, so callers do not need to distinguish those cases.
pub trait SecretStore: Send + Sync {
    /// Fetches one secret.
    fn get(&self, key: &SecretKey) -> Result<Option<SecretValue>, SecretError>;

    /// Creates or replaces one secret.
    fn set(&self, key: &SecretKey, value: &SecretValue) -> Result<(), SecretError>;

    /// Deletes one secret. Deleting a missing secret is not an error.
    fn delete(&self, key: &SecretKey) -> Result<(), SecretError>;
}

/// Convenience methods for callers that hold text secrets.
pub trait SecretStoreExt: SecretStore {
    /// Stores a UTF-8 string.
    fn set_str(&self, key: &SecretKey, value: &str) -> Result<(), SecretError> {
        self.set(key, &SecretValue::from(value))
    }

    /// Fetches a secret and converts it to zeroizing UTF-8 text, if it exists.
    ///
    /// The returned string is zeroized when dropped. Prefer [`SecretStore::get`]
    /// and [`SecretValue`] when the caller does not specifically need text.
    fn get_str(&self, key: &SecretKey) -> Result<Option<Zeroizing<String>>, SecretError> {
        match self.get(key)? {
            Some(value) => {
                let text = value.expose_str().map_err(|_| {
                    SecretError::Backend("stored secret is not valid UTF-8".to_owned())
                })?;
                Ok(Some(Zeroizing::new(text.to_owned())))
            }
            None => Ok(None),
        }
    }
}

impl<T: SecretStore + ?Sized> SecretStoreExt for T {}
