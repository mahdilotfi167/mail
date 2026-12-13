//! Opt-in sync diagnostics, switched on with `MAIL_AGENT_SYNC_LOG=1`.
//!
//! Lines go to stderr and carry only counts, durations, error classes and
//! folder-id suffixes. They never carry subjects, addresses, bodies, server
//! error text or sync-state tokens.

use std::fmt;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use mail_agent_ews::MailError;

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("MAIL_AGENT_SYNC_LOG").is_ok_and(|value| value == "1"))
}

pub(crate) fn line(args: fmt::Arguments<'_>) {
    if !enabled() {
        return;
    }
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0);
    eprintln!("[sync {at}] {args}");
}

/// The end of a folder id, enough to tell folders apart in a log.
pub(crate) fn tag(id: &str) -> String {
    let skip = id.chars().count().saturating_sub(8);
    id.chars().skip(skip).collect()
}

pub(crate) fn mail_error(error: &MailError) -> String {
    match error {
        MailError::Ews {
            response_class,
            code,
            ..
        } => format!("ews {response_class}/{code}"),
        MailError::SoapFault { code, .. } => format!("soap-fault {code}"),
        MailError::HttpStatus { status, .. } => format!("http {status}"),
        MailError::Transport(_) => "transport".to_owned(),
        MailError::Auth(_) => "auth".to_owned(),
        MailError::Config(_) => "config".to_owned(),
        MailError::Xml(_) => "xml".to_owned(),
        MailError::Missing(what) => format!("missing {what}"),
        MailError::InvalidResponse(_) => "invalid-response".to_owned(),
        MailError::NotUtf8 => "not-utf8".to_owned(),
        MailError::ResponseTooLarge(limit) => format!("too-large {limit}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logging_is_off_unless_asked_for() {
        assert!(std::env::var("MAIL_AGENT_SYNC_LOG").is_err());
        assert!(!enabled());
    }

    #[test]
    fn folder_ids_are_shortened_to_their_tail() {
        assert_eq!(tag("AAMkAGI2THVSAAA="), "THVSAAA=");
        assert_eq!(tag("AAMkAGI2THVSAAA=").chars().count(), 8);
        assert_eq!(tag("abc"), "abc");
        assert_eq!(tag("اینباکس-طولانی-فارسی").chars().count(), 8);
    }

    #[test]
    fn error_classes_never_carry_server_text() {
        let secret = "alice@example.test subject: payroll";
        let errors = [
            MailError::Ews {
                response_class: "Error".into(),
                code: "ErrorInvalidSyncStateData".into(),
                message: secret.into(),
                backoff_ms: None,
            },
            MailError::SoapFault {
                code: "Fault".into(),
                message: secret.into(),
            },
            MailError::HttpStatus {
                status: 503,
                message: secret.into(),
            },
            MailError::Transport(secret.into()),
            MailError::Config(secret.into()),
            MailError::Xml(secret.into()),
            MailError::InvalidResponse(secret.into()),
        ];
        for error in &errors {
            let line = mail_error(error);
            assert!(!line.contains("alice") && !line.contains("payroll"), "{line}");
        }
        assert_eq!(mail_error(&errors[0]), "ews Error/ErrorInvalidSyncStateData");
        assert_eq!(mail_error(&errors[2]), "http 503");
    }
}
