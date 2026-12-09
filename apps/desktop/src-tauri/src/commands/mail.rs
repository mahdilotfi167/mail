use serde_json::Value;
use tauri::{State, Window};

use crate::runtime::RuntimeState;

/// The only mailbox IPC entry point. The approval window is deliberately
/// denied: only the trusted approval commands may reach decision state.
#[tauri::command(rename_all = "camelCase")]
pub async fn mail_command(
    window: Window,
    state: State<'_, RuntimeState>,
    request: Value,
) -> Result<Value, String> {
    if window.label() == "approval" {
        return Err("The approval window cannot issue mailbox commands.".into());
    }
    if request.get("op").and_then(Value::as_str).is_none() {
        return Err("Mailbox command requires an operation.".into());
    }
    state.dispatch(request).await
}
