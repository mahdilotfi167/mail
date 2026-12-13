//! Live assistant steps → one webview event.
//!
//! Each step is already display-safe: text and reasoning deltas, tool rows
//! built from the same filtered fields as a saved chat, and counters. Nothing
//! here carries a key, a token or raw tool output.

use mail_agent_app_runtime::agent_service::{LiveEnvelope, LiveSink};
use tauri::{AppHandle, Emitter};

pub(crate) const EVENT: &str = "mailagent://agent-event";

pub(crate) struct WebviewSink {
    app: AppHandle,
}

impl WebviewSink {
    pub(crate) fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl LiveSink for WebviewSink {
    fn emit(&self, envelope: LiveEnvelope) {
        let _ = self.app.emit(EVENT, envelope);
    }
}
