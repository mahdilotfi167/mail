//! Stateful synthetic Exchange EWS server for tests and local development.
//!
//! The library exposes an in-process server (`MockServer::start`) with Basic
//! and NTLM modes. The binary adds a small CLI. It never contacts a real
//! Exchange server and its credentials are test values only.

mod dump;
pub mod model;
pub mod ntlm;
pub mod server;
pub mod soap;

pub use model::Mailbox;
pub use server::{AuthMode, MockConfig, MockExchange, MockServer, Seed};

/// Start a Basic-auth mock on an ephemeral loopback port.
pub async fn start_basic(
    username: impl Into<String>,
    password: impl Into<String>,
) -> std::io::Result<MockServer> {
    MockServer::start(MockConfig::basic(username, password)).await
}
