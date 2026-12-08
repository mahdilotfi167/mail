//! PLAN-platform R1 opt-in diagnostic.
//!
//! The library exposes a deliberately small read-only EWS surface:
//! `GetFolder(inbox)` and `FindItem(inbox)` with an NTLM-authenticated
//! `reqwest` connection. See `README.md` for the operational runbook.
//!
//! Safety boundaries:
//! - no write operation is implemented;
//! - the binary does not open a socket without `--execute`;
//! - credentials are read from an environment variable, never argv;
//! - redirects are not followed and response bodies are capped.

pub mod auth;
pub mod config;
pub mod diagnostic;
pub mod ews;
pub mod transport;

pub use config::{Cli, RunConfig};
pub use diagnostic::{Report, run};
