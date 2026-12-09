//! Managed application runtime.
//!
//! All mailbox, calendar, agent and settings work is dispatched into the
//! `mail-agent-app-runtime` crate. This module contains no mailbox logic and
//! no duplicate state; it only owns the process-wide `Runtime` handle.

use serde_json::Value;

#[cfg(feature = "app-runtime")]
use std::sync::Arc;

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
