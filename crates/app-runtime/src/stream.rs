//! Exchange streaming worker.
//!
//! Streaming is an upgrade over polling: it only wakes the scheduler with
//! [`SyncRequest::Inbox`]. It never writes mail to the store, and any failure
//! falls back to the polling loop that always runs.

use std::time::Duration;

use std::sync::Arc;

use mail_agent_ews::{FolderRef, MailError, StreamEvent, response};
use tokio::time::sleep;

use crate::Mailbox;
use crate::scheduler::{StreamHealth, SyncCoordinator, SyncRequest};

const CONNECTION_TIMEOUT_MINUTES: u8 = 29;
const THROTTLE_PAUSE: Duration = Duration::from_secs(30 * 60);
const MAX_RECONNECT: Duration = Duration::from_secs(60);

/// Own one streaming connection per account. Returns when authentication is
/// rejected; the polling scheduler keeps working in every other case.
pub(crate) async fn run(mailbox: Arc<Mailbox>, coordinator: SyncCoordinator) {
    let mut backoff = Duration::from_secs(1);

    loop {
        coordinator.set_stream_health(StreamHealth::Connecting);
        let mut client = match mailbox.fork_client().await {
            Ok(client) => client,
            Err(reason) => {
                coordinator.set_stream_health(StreamHealth::Unavailable(reason));
                return;
            }
        };

        let subscription = match client
            .subscribe_streaming(FolderRef::distinguished("inbox"))
            .await
        {
            Ok(subscription) => subscription,
            Err(error) => {
                let reason = stream_error_label(&error);
                coordinator.set_stream_health(StreamHealth::Unavailable(reason.clone()));
                if is_auth(&error) {
                    return;
                }
                if is_throttle(&error) {
                    sleep(THROTTLE_PAUSE).await;
                } else {
                    sleep(backoff).await;
                    backoff = (backoff * 2).min(MAX_RECONNECT);
                }
                continue;
            }
        };

        coordinator.set_stream_health(StreamHealth::Connected);
        backoff = Duration::from_secs(1);
        // Events can be missed while the connection is down. One Inbox sync
        // after every reconnect is the safety net.
        coordinator.try_request(SyncRequest::Inbox);

        let mut resubscribe = false;
        loop {
            let mut events = match client
                .open_streaming_events(&subscription, CONNECTION_TIMEOUT_MINUTES)
                .await
            {
                Ok(events) => events,
                Err(error) => {
                    coordinator
                        .set_stream_health(StreamHealth::Unavailable(stream_error_label(&error)));
                    if is_auth(&error) {
                        return;
                    }
                    resubscribe = is_invalid_subscription(&error);
                    break;
                }
            };

            loop {
                match events.next_document().await {
                    Ok(Some(document)) => {
                        let mut relevant = false;
                        let mut closed = false;
                        for event in response::parse_streaming_events(&document.root) {
                            match event {
                                StreamEvent::Status => {}
                                StreamEvent::Closed => closed = true,
                                StreamEvent::NewMail { .. }
                                | StreamEvent::Created { .. }
                                | StreamEvent::Modified { .. }
                                | StreamEvent::Deleted { .. }
                                | StreamEvent::Moved { .. } => relevant = true,
                            }
                        }
                        if relevant {
                            coordinator.try_request(SyncRequest::Inbox);
                        }
                        if closed {
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        coordinator.set_stream_health(StreamHealth::Unavailable(
                            stream_error_label(&error),
                        ));
                        if is_auth(&error) {
                            return;
                        }
                        resubscribe = is_invalid_subscription(&error);
                        break;
                    }
                }
            }

            if resubscribe || !is_connected(&coordinator) {
                break;
            }
            // A clean `Closed` after the server timeout reopens the same
            // subscription without another Subscribe.
            coordinator.set_stream_health(StreamHealth::Connecting);
        }

        // Best effort: do not let a dead subscription linger after a hard
        // failure. The server times it out anyway.
        let _ = client.unsubscribe_streaming(&subscription).await;
        if resubscribe || !is_connected(&coordinator) {
            sleep(backoff).await;
            backoff = (backoff * 2).min(MAX_RECONNECT);
        }
        coordinator.try_request(SyncRequest::Inbox);
    }
}

fn is_connected(coordinator: &SyncCoordinator) -> bool {
    matches!(coordinator.stream_health(), StreamHealth::Connected)
}

fn is_auth(error: &MailError) -> bool {
    matches!(error, MailError::Auth(_))
        || matches!(
            error,
            MailError::HttpStatus { status, .. } if matches!(status, 401 | 403 | 407 | 440)
        )
}

fn is_throttle(error: &MailError) -> bool {
    match error {
        MailError::Ews { code, .. } => {
            code.contains("ExceededSubscriptionCount")
                || code.contains("ServerBusy")
                || code.contains("Throttl")
        }
        _ => false,
    }
}

fn is_invalid_subscription(error: &MailError) -> bool {
    matches!(
        error.ews_code(),
        Some("ErrorInvalidSubscription" | "ErrorSubscriptionNotFound")
    )
}

fn stream_error_label(error: &MailError) -> String {
    if is_auth(error) {
        "authentication rejected".to_owned()
    } else if is_throttle(error) {
        "Exchange subscription limit".to_owned()
    } else if is_invalid_subscription(error) {
        "subscription expired".to_owned()
    } else {
        "streaming unavailable".to_owned()
    }
}
