//! Stable identifiers used across the agent boundary.
//!
//! They are opaque strings. Engines may persist them, but must not infer
//! ordering or meaning from them beyond equality.

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            /// A fresh random identifier.
            pub fn new() -> Self {
                Self(Uuid::new_v4().to_string())
            }

            /// Parse an identifier produced by this crate or by the store.
            pub fn parse(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            /// The identifier as an opaque string.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

id_type!(
    /// A chat thread. One thread survives every run and every engine switch.
    ThreadId
);
id_type!(
    /// One execution of the agent loop.
    RunId
);
id_type!(
    /// One stored message.
    MessageId
);
id_type!(
    /// One model-requested tool call.
    ToolCallId
);
id_type!(
    /// One pending or resolved approval.
    ApprovalId
);
id_type!(
    /// One issued, single-use permit.
    PermitId
);

/// The account a call belongs to.
///
/// The value is a validated opaque identifier, never an address or a secret.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(String);

impl AccountId {
    /// Validate an account identifier before it can appear in a scope or a
    /// path.
    pub fn parse(value: &str) -> Option<Self> {
        if value.is_empty()
            || value.len() > 64
            || !value.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
            })
        {
            return None;
        }
        Some(Self(value.to_owned()))
    }

    /// The account as an opaque string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AccountId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<AccountId> for String {
    fn from(value: AccountId) -> Self {
        value.0
    }
}

/// A millisecond Unix timestamp.
///
/// Wall-clock values are evidence for reviews and audits, never a security
/// primitive. Permit expiry is checked against the injected [`Clock`].
///
/// [`Clock`]: crate::Clock
pub type TimestampMs = i64;
