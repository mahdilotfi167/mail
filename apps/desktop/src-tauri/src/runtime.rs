//! Managed application runtime.
//!
//! All mailbox, calendar, agent and settings work is dispatched into the
//! `mail-agent-app-runtime` crate. This module contains no mailbox logic and
//! no duplicate state; it only owns the process-wide `Runtime` handle.

use serde_json::Value;

#[cfg(feature = "app-runtime")]
use std::sync::Arc;

#[derive(Clone)]
pub struct RuntimeState {
    #[cfg(feature = "app-runtime")]
    runtime: Option<Arc<mail_agent_app_runtime::Runtime>>,
}

impl RuntimeState {
    #[cfg(feature = "app-runtime")]
    pub fn open(data_dir: std::path::PathBuf) -> Result<Self, String> {
        let runtime = mail_agent_app_runtime::Runtime::open(data_dir)?;
        Ok(Self {
            runtime: Some(Arc::new(runtime)),
        })
    }

    #[cfg(not(feature = "app-runtime"))]
    pub fn open(_data_dir: std::path::PathBuf) -> Result<Self, String> {
        Ok(Self {})
    }

    /// Reconnect the last saved production account. Errors are not fatal: the
    /// app then starts on onboarding, as it does for a first launch.
    #[cfg(feature = "app-runtime")]
    pub async fn restore_session(&self) {
        if let Some(runtime) = self.runtime.as_ref() {
            let _ = runtime.restore_session().await;
        }
    }

    #[cfg(not(feature = "app-runtime"))]
    pub async fn restore_session(&self) {}

    /// Route live assistant steps to the webview.
    #[cfg(feature = "app-runtime")]
    pub fn set_live_sink(
        &self,
        sink: std::sync::Arc<dyn mail_agent_app_runtime::agent_service::LiveSink>,
    ) {
        if let Some(runtime) = self.runtime.as_ref() {
            runtime.set_live_sink(sink);
        }
    }

    #[cfg(feature = "app-runtime")]
    pub fn set_app_active(&self, active: bool) {
        if let Some(runtime) = self.runtime.as_ref() {
            runtime.set_app_active(active);
        }
    }

    #[cfg(not(feature = "app-runtime"))]
    pub fn set_app_active(&self, _active: bool) {}

    #[cfg(feature = "app-runtime")]
    pub fn is_app_active(&self) -> bool {
        self.runtime
            .as_ref()
            .is_some_and(|runtime| runtime.is_app_active())
    }

    #[cfg(not(feature = "app-runtime"))]
    pub fn is_app_active(&self) -> bool {
        true
    }

    #[cfg(feature = "app-runtime")]
    pub fn app_started_at_ms(&self) -> i64 {
        self.runtime
            .as_ref()
            .map(|runtime| runtime.app_started_at_ms())
            .unwrap_or(0)
    }

    #[cfg(not(feature = "app-runtime"))]
    pub fn app_started_at_ms(&self) -> i64 {
        0
    }

    #[cfg(feature = "app-runtime")]
    pub async fn preferences_snapshot(&self) -> serde_json::Value {
        match self.runtime.as_ref() {
            Some(runtime) => runtime.preferences_snapshot().await,
            None => serde_json::json!({}),
        }
    }

    #[cfg(not(feature = "app-runtime"))]
    pub async fn preferences_snapshot(&self) -> serde_json::Value {
        serde_json::json!({})
    }

    #[cfg(feature = "app-runtime")]
    pub async fn subscribe_sync(
        &self,
    ) -> Option<tokio::sync::broadcast::Receiver<mail_agent_app_runtime::scheduler::SyncEvent>>
    {
        match self.runtime.as_ref() {
            Some(runtime) => runtime.subscribe_sync().await,
            None => None,
        }
    }

    #[cfg(feature = "app-runtime")]
    pub fn subscribe_triage(
        &self,
    ) -> Option<tokio::sync::broadcast::Receiver<mail_agent_app_runtime::triage_service::TriageEventPayload>>
    {
        self.runtime.as_ref().map(|runtime| runtime.subscribe_triage())
    }

    #[cfg(feature = "app-runtime")]
    pub async fn sync_state(&self) -> Option<serde_json::Value> {
        match self.runtime.as_ref() {
            Some(runtime) => runtime
                .sync_state()
                .await
                .and_then(|state| serde_json::to_value(state).ok()),
            None => None,
        }
    }

    #[cfg(not(feature = "app-runtime"))]
    pub async fn sync_state(&self) -> Option<serde_json::Value> {
        None
    }

    #[cfg(feature = "app-runtime")]
    pub async fn dispatch(&self, request: Value) -> Result<Value, String> {
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| "The application runtime is not available.".to_string())?;
        runtime.dispatch(request).await
    }

    #[cfg(not(feature = "app-runtime"))]
    pub async fn dispatch(&self, _request: Value) -> Result<Value, String> {
        Err("This build was compiled without the app-runtime feature.".into())
    }

    #[cfg(feature = "app-runtime")]
    pub async fn attachment_bytes(
        &self,
        account_id: &str,
        attachment_id: &str,
    ) -> Result<Vec<u8>, String> {
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| "The application runtime is not available.".to_string())?;
        runtime.attachment_bytes(account_id, attachment_id).await
    }

    #[cfg(not(feature = "app-runtime"))]
    pub async fn attachment_bytes(
        &self,
        _account_id: &str,
        _attachment_id: &str,
    ) -> Result<Vec<u8>, String> {
        Err("This build was compiled without the app-runtime feature.".into())
    }

    #[cfg(feature = "app-runtime")]
    pub async fn load_remote_images(&self, urls: Vec<String>) -> Result<Value, String> {
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| "The application runtime is not available.".to_string())?;
        runtime.load_remote_images(urls).await
    }

    #[cfg(not(feature = "app-runtime"))]
    pub async fn load_remote_images(&self, _urls: Vec<String>) -> Result<Value, String> {
        Err("This build was compiled without the app-runtime feature.".into())
    }

    #[cfg(feature = "app-runtime")]
    pub async fn set_trusted_image_sender(&self, email: &str, trusted: bool) -> Result<(), String> {
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| "The application runtime is not available.".to_string())?;
        runtime.set_trusted_image_sender(email, trusted).await
    }

    #[cfg(not(feature = "app-runtime"))]
    pub async fn set_trusted_image_sender(
        &self,
        _email: &str,
        _trusted: bool,
    ) -> Result<(), String> {
        Err("This build was compiled without the app-runtime feature.".into())
    }

    /// Dedicated trusted-window approval methods. These intentionally bypass
    /// `dispatch`; the runtime's `mail_command` surface rejects approval ops.
    #[cfg(feature = "app-runtime")]
    pub async fn approval_list(&self) -> Result<Value, String> {
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| "The application runtime is not available.".to_string())?;
        runtime.approval_list().await
    }

    #[cfg(not(feature = "app-runtime"))]
    pub async fn approval_list(&self) -> Result<Value, String> {
        Err("This build was compiled without the app-runtime feature.".into())
    }

    #[cfg(feature = "app-runtime")]
    pub async fn approval_decide(
        &self,
        approval_id: String,
        decision: String,
    ) -> Result<Value, String> {
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| "The application runtime is not available.".to_string())?;
        runtime.approval_decide(approval_id, decision).await
    }

    #[cfg(not(feature = "app-runtime"))]
    pub async fn approval_decide(
        &self,
        _approval_id: String,
        _decision: String,
    ) -> Result<Value, String> {
        Err("This build was compiled without the app-runtime feature.".into())
    }
}
