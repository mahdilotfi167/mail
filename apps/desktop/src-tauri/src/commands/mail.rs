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
    // it returned. Only the exact OAuth origins and paths are allowed.
    if matches!(op.as_str(), "provider_auth_start" | "provider_auth_open") {
        if let Some(url) = response.get("authorizeUrl").and_then(Value::as_str) {
            if approved_auth_url(url) {
                if app.opener().open_url(url, None::<&str>).is_err() && op == "provider_auth_open" {
                    return Err(
                        "Could not open the sign-in page. Copy the URL to open it manually.".into(),
                    );
                }
            }
        }
    }
    Ok(response)
}

fn approved_auth_url(raw: &str) -> bool {
    let Ok(url) = url::Url::parse(raw) else {
        return false;
    };
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && matches!(
            (url.host_str(), url.path()),
            (Some("openrouter.ai"), "/auth")
                | (
                    Some("auth.openai.com"),
                    "/oauth/authorize" | "/codex/device"
                )
        )
}

#[cfg(test)]
mod tests {
    use super::approved_auth_url;

    #[test]
    fn allows_only_the_provider_authorization_origins_and_paths() {
        for url in [
            "https://auth.openai.com/oauth/authorize?state=demo",
            "https://auth.openai.com/codex/device",
            "https://openrouter.ai/auth",
        ] {
            assert!(approved_auth_url(url));
        }
        for url in [
            "https://auth.openai.com.example.test/oauth/authorize",
            "https://auth.openai.com:444/oauth/authorize",
            "https://auth.openai.com/oauth/token",
            "https://a@auth.openai.com/oauth/authorize",
            "http://auth.openai.com/codex/device",
            "https://openrouter.ai/auth-example",
        ] {
            assert!(!approved_auth_url(url));
        }
    }
}
