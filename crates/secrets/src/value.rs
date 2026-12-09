use std::fmt;
use std::str::Utf8Error;

use zeroize::Zeroizing;

/// A secret held in memory.
///
/// The backing buffer is zeroized when the value is dropped. `Debug` never
/// prints the bytes, so logging a request or credential struct cannot leak the
/// secret by accident.
#[derive(Clone)]
pub struct SecretValue(Zeroizing<Vec<u8>>);

impl SecretValue {
    /// Wraps raw bytes.
    pub fn from_bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self(Zeroizing::new(bytes.into()))
    }

    /// Returns the secret bytes.
    ///
    /// Callers should keep the borrow short and avoid copying the result into
    /// unmanaged memory.
    pub fn expose_secret(&self) -> &[u8] {
        &self.0
    }

    /// Returns the secret as UTF-8 text, or an error if it is not valid UTF-8.
    pub fn expose_str(&self) -> Result<&str, Utf8Error> {
        std::str::from_utf8(&self.0)
    }

    /// The number of bytes in the secret.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the secret is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue([REDACTED])")
    }
}

impl From<&str> for SecretValue {
    fn from(value: &str) -> Self {
        Self::from_bytes(value.as_bytes().to_vec())
    }
}

impl From<String> for SecretValue {
    fn from(value: String) -> Self {
        Self::from_bytes(value.into_bytes())
    }
}

impl From<Vec<u8>> for SecretValue {
    fn from(value: Vec<u8>) -> Self {
        Self::from_bytes(value)
    }
}

impl From<&[u8]> for SecretValue {
    fn from(value: &[u8]) -> Self {
        Self::from_bytes(value.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_text_and_bytes() {
        let text = SecretValue::from("top-secret");
        assert_eq!(text.expose_str().unwrap(), "top-secret");
        assert_eq!(text.expose_secret(), b"top-secret");
        assert_eq!(text.len(), 10);
        assert!(!text.is_empty());

        let bytes = SecretValue::from_bytes(vec![0, 1, 255]);
        assert_eq!(bytes.expose_secret(), &[0, 1, 255]);
        assert!(bytes.expose_str().is_err());
    }

    #[test]
    fn debug_is_redacted() {
        let rendered = format!("{:?}", SecretValue::from("hunter2"));
        assert!(!rendered.contains("hunter2"));
        assert!(rendered.contains("REDACTED"));
    }

    #[test]
    fn clones_are_independent() {
        let first = SecretValue::from("value");
        let second = first.clone();
        drop(first);
        assert_eq!(second.expose_str().unwrap(), "value");
    }
}
