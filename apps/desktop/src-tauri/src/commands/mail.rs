use serde_json::Value;
use tauri::{AppHandle, State, Window};
use tauri_plugin_opener::OpenerExt;

use crate::runtime::RuntimeState;

/// The only mailbox IPC entry point. The approval window is deliberately
/// denied: only the trusted approval commands may reach decision state.
#[tauri::command(rename_all = "camelCase")]
pub async fn mail_command(
    window: Window,
    app: AppHandle,
    state: State<'_, RuntimeState>,
    request: Value,
) -> Result<Value, String> {
    if window.label() == "approval" {
        return Err("The approval window cannot issue mailbox commands.".into());
    }
    let op = request
        .get("op")
        .and_then(Value::as_str)
        .ok_or("Mailbox command requires an operation.")?
        .to_owned();
    let response = state.dispatch(request).await?;
    // The runtime owns the sign-in flow; the shell only opens the provider URL
    // it returned. The URL is fixed to OpenRouter and never carries a token.
    if op == "provider_auth_start" {
        if let Some(url) = response.get("authorizeUrl").and_then(Value::as_str) {
            if url.starts_with("https://openrouter.ai/auth") {
                let _ = app.opener().open_url(url, None::<&str>);
            }
        }
    }
    Ok(response)
}
