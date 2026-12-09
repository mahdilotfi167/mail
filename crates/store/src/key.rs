use std::fmt;

use zeroize::Zeroizing;

/// The SQLCipher key for one account database.
///
/// The bytes are kept in a [`Zeroizing`] buffer. `Debug` never prints them.
/// Obtain the key from the OS keychain in `mail-agent-secrets`; do not derive it
/// from a password in this crate.
pub struct StoreKey {
    bytes: Zeroizing<Vec<u8>>,
}

impl StoreKey {
    /// Wrap raw key material.
    pub fn from_bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: Zeroizing::new(bytes.into()),
        }
    }

    /// Wrap a passphrase as UTF-8 bytes.
    ///
    /// This is a convenience for tests and for setups that already keep a
    /// passphrase. Production desktop builds should pass keychain bytes through
    /// [`StoreKey::from_bytes`].
    pub fn from_passphrase(passphrase: &str) -> Self {
        Self::from_bytes(passphrase.as_bytes().to_vec())
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

impl fmt::Debug for StoreKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StoreKey")
            .field("bytes", &"[redacted]")
            .finish()
    }
}
