use serde_json::Value;
use tauri::{AppHandle, Manager, State, Window};

use crate::runtime::RuntimeState;

fn ensure_approval_window(window: &Window) -> Result<(), String> {
    if window.label() != "approval" {
        return Err("Approval decisions are only accepted in the approval window.".into());
    }
    Ok(())
}

/// Reads the pending review object from the runtime. The approval window has
/// its own capability scope and cannot call `mail_command`.
#[tauri::command(rename_all = "camelCase")]
pub async fn approval_list(
    window: Window,
    state: State<'_, RuntimeState>,
) -> Result<Value, String> {
    ensure_approval_window(&window)?;
    state.approval_list().await
}

#[tauri::command(rename_all = "camelCase")]
pub async fn approval_decide(
    window: Window,
    state: State<'_, RuntimeState>,
    approval_id: String,
    decision: String,
) -> Result<Value, String> {
    ensure_approval_window(&window)?;
    if decision != "approve" && decision != "deny" {
        return Err("Unknown approval decision.".into());
    }
    if approval_id.trim().is_empty() {
        return Err("Approval id is required.".into());
    }
    state.approval_decide(approval_id, decision).await
}

#[tauri::command(rename_all = "camelCase")]
pub async fn approval_focus(window: Window) -> Result<(), String> {
    ensure_approval_window(&window)?;
    window.set_focus().map_err(|error| error.to_string())
}

/// Used by the main window's *Rust-plumbed* open command. It is not a decision
/// command and grants no approval authority.
pub fn focus_existing(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("approval") {
        let _ = window.show();
        let _ = window.unminimize();
        window.set_focus().map_err(|error| error.to_string())?;
    }
    Ok(())
}
