//! One normalized error type for every EWS and HTTP failure.
//!
//! Writes are never retried by this crate. The `may_have_succeeded` hint tells
//! an outbox/sync layer when it must reconcile (for example after a timeout)
//! instead of blindly repeating a write.

use thiserror::Error;

use crate::auth::AuthError;

#[derive(Debug, Error)]
pub enum MailError {
    #[error("configuration error: {0}")]
    Config(String),
    #[error("authentication configuration error: {0}")]
    Auth(#[from] AuthError),
    #[error("HTTP transport failed before a response was received: {0}")]
    Transport(String),
    #[error("HTTP status {status}: {message}")]
    HttpStatus { status: u16, message: String },
    #[error("EWS response is not valid UTF-8")]
    NotUtf8,
    #[error("EWS response exceeds the {0}-byte limit")]
    ResponseTooLarge(usize),
    #[error("invalid EWS XML: {0}")]
    Xml(String),
    #[error("SOAP fault {code}: {message}")]
    SoapFault { code: String, message: String },
    #[error("EWS returned {response_class}/{code}: {message}")]
    Ews {
        response_class: String,
        code: String,
        message: String,
        backoff_ms: Option<u64>,
    },
    #[error("EWS response is missing {0}")]
    Missing(&'static str),
    #[error("unexpected EWS response: {0}")]
    InvalidResponse(String),
}

impl MailError {
    /// Whether a caller may retry a **read**. A write must not use this to
    /// resend automatically; it should reconcile first.
    pub fn retryable(&self) -> bool {
        match self {
            Self::Transport(_) => true,
            Self::HttpStatus { status, .. } => {
                *status == 408 || *status == 429 || (500..=599).contains(status)
            }
            Self::Ews {
                code, backoff_ms, ..
            } => {
                backoff_ms.is_some()
                    || matches!(
                        code.as_str(),
                        "ErrorServerBusy"
                            | "ErrorTimeoutExpired"
                            | "ErrorInternalServerTransientError"
                            | "ErrorConnectionFailed"
                    )
            }
            _ => false,
        }
    }

    /// True when a write may have reached Exchange. This is intentionally
    /// conservative: a caller must reconcile through sync before resending.
    pub fn may_have_succeeded(&self) -> bool {
        match self {
            Self::Transport(_) => true,
            Self::ResponseTooLarge(_) => true,
            Self::HttpStatus { status, .. } => (500..=599).contains(status),
            Self::Ews {
                code, backoff_ms, ..
            } => {
                backoff_ms.is_some()
                    || matches!(
                        code.as_str(),
                        "ErrorServerBusy"
                            | "ErrorTimeoutExpired"
                            | "ErrorInternalServerTransientError"
                            | "ErrorConnectionFailed"
                    )
            }
            _ => false,
        }
    }

    /// A read the server refused because of a property it does not accept. The
    /// request ran no further, so the same read may be repeated without it.
    pub fn is_property_rejection(&self) -> bool {
        matches!(
            self.ews_code(),
            Some(
                "ErrorInvalidPropertyRequest"
                    | "ErrorInvalidPropertyForOperation"
                    | "ErrorInvalidProperty"
                    | "ErrorSchemaValidation"
                    | "ErrorInvalidRequest"
            )
        )
    }

    pub fn ews_code(&self) -> Option<&str> {
        match self {
            Self::Ews { code, .. } => Some(code),
            _ => None,
        }
    }

    pub fn backoff(&self) -> Option<std::time::Duration> {
        match self {
            Self::Ews {
                backoff_ms: Some(ms),
                ..
            } => Some(std::time::Duration::from_millis(*ms)),
            _ => None,
        }
    }
}

impl From<quick_xml::Error> for MailError {
    fn from(value: quick_xml::Error) -> Self {
        Self::Xml(value.to_string())
    }
}
