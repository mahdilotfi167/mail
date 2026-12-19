//! Triage events → the webview's `mailagent://triage` event.
//!
//! The payload contains changed conversation ids and the status snapshot, never
//! mail text or summaries.

use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tokio::time::sleep;

use crate::runtime::RuntimeState;

pub(crate) async fn run(state: RuntimeState, app: AppHandle) {
    loop {
        let Some(mut events) = state.subscribe_triage() else {
            sleep(Duration::from_millis(500)).await;
            continue;
        };
        loop {
            match events.recv().await {
                Ok(payload) => {
                    let _ = app.emit("mailagent://triage", payload);
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    }
}
