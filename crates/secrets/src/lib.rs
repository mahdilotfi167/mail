//! Secret storage for Mail Agent.
//!
//! Credentials and provider keys never belong in the webview, logs, or the
//! mailbox database. This crate keeps them behind a small [`SecretStore`] trait:
//!
//! * [`KeyringStore`] uses the native OS credential store on desktop platforms.
//! * [`MemoryStore`] is a process-local backend for tests and short-lived
//!   fallbacks. It is deliberately not persisted.
//!
//! Values are wrapped in [`SecretValue`], which zeroizes its buffer when
//! dropped and redacts itself in `Debug` output.
//!
//! ```no_run
//! use mail_agent_secrets::{KeyringStore, SecretKey, SecretStore, SecretValue};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let store = KeyringStore::default();
//! let key = SecretKey::new("ews", "account-1/password");
//! store.set(&key, &SecretValue::from("hunter2"))?;
//! let secret = store.get(&key)?;
//! assert!(secret.is_some());
//! store.delete(&key)?;
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod error;
mod key;
mod memory;
mod store;
mod value;

#[cfg(all(any(unix, windows), not(any(target_os = "ios", target_os = "android"))))]
mod keyring_store;

#[cfg(not(all(any(unix, windows), not(any(target_os = "ios", target_os = "android")))))]
mod keyring_store_mobile;

pub use error::SecretError;
pub use key::SecretKey;
pub use memory::MemoryStore;
pub use store::{SecretStore, SecretStoreExt};
pub use value::SecretValue;

/// Re-exported so callers can name the zeroizing string returned by
/// [`SecretStoreExt::get_str`] without adding a direct `zeroize` dependency.
pub use zeroize::Zeroizing;

#[cfg(all(any(unix, windows), not(any(target_os = "ios", target_os = "android"))))]
pub use keyring_store::KeyringStore;

#[cfg(not(all(any(unix, windows), not(any(target_os = "ios", target_os = "android")))))]
pub use keyring_store_mobile::KeyringStore;

use std::sync::Arc;

/// A shareable, type-erased secret store.
///
/// The app runtime owns one of these and passes clones to the network and LLM
/// layers. The webview never receives it.
pub type SharedSecretStore = Arc<dyn SecretStore>;
