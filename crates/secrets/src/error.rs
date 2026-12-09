use thiserror::Error;

/// Errors returned by a [`SecretStore`](crate::SecretStore).
///
/// A missing secret is not an error: `get` returns `Ok(None)` and `delete` is
/// idempotent.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum SecretError {
    /// The platform credential store could not be reached or initialized.
    #[error("the OS credential store is unavailable: {0}")]
    Unavailable(String),

    /// The credential store is present but locked (for example, a locked
    /// Secret Service keyring).
    #[error("the OS credential store is locked")]
    Locked,

    /// The credential store rejected an otherwise valid operation.
    #[error("the credential store rejected the operation: {0}")]
    Backend(String),

    /// The key is empty, contains a NUL, or is unreasonably long.
    #[error("invalid secret key: {0}")]
    InvalidKey(String),
}

impl SecretError {
    pub(crate) fn backend(message: impl Into<String>) -> Self {
        Self::Backend(message.into())
    }

    pub(crate) fn unavailable(message: impl Into<String>) -> Self {
        Self::Unavailable(message.into())
    }
}
