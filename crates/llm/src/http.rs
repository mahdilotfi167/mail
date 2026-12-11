//! Shared transport helpers for catalog, probe and sign-in requests.

use agent_api::{LlmError, LlmErrorKind};
use futures::StreamExt;

/// The largest JSON body we accept from a provider metadata endpoint.
pub(crate) const MAX_METADATA_BODY: usize = 2 * 1024 * 1024;
/// The largest sign-in response body we accept.
pub(crate) const MAX_AUTH_BODY: usize = 64 * 1024;

/// Read a response body with a hard size cap.
///
/// A body over the cap is rejected without being buffered completely, and the
/// provider's text is never put into an error.
pub(crate) async fn read_bounded(
    response: reqwest::Response,
    limit: usize,
) -> Result<Vec<u8>, LlmError> {
    let mut stream = response.bytes_stream();
    let mut body = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(map_reqwest_error)?;
        if body.len().saturating_add(chunk.len()) > limit {
            return Err(LlmError::new(
                LlmErrorKind::Provider,
                "the provider response was larger than expected",
            ));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub(crate) fn map_reqwest_error(error: reqwest::Error) -> LlmError {
    if error.is_timeout() {
        return LlmError::new(LlmErrorKind::Timeout, "the provider request timed out").retryable();
    }
    if error.is_connect() {
        return LlmError::new(LlmErrorKind::Network, "could not connect to the provider")
            .retryable();
    }
    LlmError::new(LlmErrorKind::Network, "the provider request failed")
}

pub(crate) fn map_status(status: u16) -> LlmError {
    let (kind, message) = match status {
        300..=399 => (LlmErrorKind::Other, "provider redirects are not followed"),
        401 | 403 => (
            LlmErrorKind::Authentication,
            "provider authentication failed",
        ),
        408 | 504 => (LlmErrorKind::Timeout, "the provider request timed out"),
        429 => (
            LlmErrorKind::RateLimited,
            "the provider rate limit was reached",
        ),
        500..=599 => (LlmErrorKind::Provider, "the provider request failed"),
        400..=499 => (
            LlmErrorKind::InvalidRequest,
            "the provider rejected the request",
        ),
        _ => (
            LlmErrorKind::Other,
            "the provider returned an unexpected status",
        ),
    };
    let mut error = LlmError::new(kind, message).status(status);
    if matches!(
        kind,
        LlmErrorKind::Timeout | LlmErrorKind::RateLimited | LlmErrorKind::Provider
    ) {
        error = error.retryable();
    }
    error
}

/// Whether an HTTP status must never be treated as success.
pub(crate) fn reject_redirect(status: reqwest::StatusCode) -> Result<(), LlmError> {
    if status.is_redirection() {
        return Err(
            LlmError::new(LlmErrorKind::Other, "provider redirects are not followed")
                .status(status.as_u16()),
        );
    }
    Ok(())
}
