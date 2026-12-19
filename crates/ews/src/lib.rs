//! Typed Exchange Web Services (EWS) SOAP client for the Mail Agent platform.
//!
//! The crate owns request envelopes, the standard read/sync/write operations
//! through D4, authentication, HTTP policy and error mapping. It does not own a
//! local store, retry scheduler or UI. See `INTERFACE.md` for the wiring guide.

pub mod auth;
pub mod categories;
pub mod client;
pub mod envelope;
pub mod error;
pub mod operation;
pub mod request;
pub mod response;
pub mod stream;
pub mod transport;
pub mod types;
pub mod xml;

pub use auth::{Auth, AuthError};
pub use categories::{
    decode_category_list, encode_category_list, parse_category_list, serialize_category_list,
};
pub use client::{EwsClient, EwsClientConfig};
pub use error::MailError;
pub use operation::Operation;
pub use transport::{HttpConfig, ProxyMode, TransportStats};
pub use types::*;
pub use xml::MAX_RESPONSE_BYTES;

/// The version reported by the most recent successful response, if the caller
/// keeps a client around it can use [`EwsClient::server_version`].
pub fn default_exchange_version() -> ExchangeVersion {
    ExchangeVersion::Exchange2016
}
