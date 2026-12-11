use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// The web inspector is for development only. Release builds never open it,
/// even if a `devtools` Cargo feature is switched on by mistake.
pub const DEVTOOLS: bool = cfg!(debug_assertions);

const COMPOSER: &str = "composer";
const APPROVAL: &str = "approval";

fn focus(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

fn composer_url(draft_id: &str) -> String {
    let safe: String = draft_id
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        .take(64)
        .collect();
    format!("/composer/{}", if safe.is_empty() { "new" } else { &safe })
}

#[tauri::command(rename_all = "camelCase")]
pub async fn open_composer_window(
    app: AppHandle,
    draft_id: Option<String>,
    width: Option<f64>,
    height: Option<f64>,
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(COMPOSER) {
        let hash = composer_url(draft_id.as_deref().unwrap_or("new"));
        let _ = window.eval(format!(
            "window.location.hash = {};",
            serde_json::to_string(&hash).map_err(|error| error.to_string())?
        ));
        focus(&window);
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(&app, COMPOSER, WebviewUrl::App("index.html".into()))
        .devtools(DEVTOOLS)
        .browser_accelerator_keys(false)
        .title("New message — Mail Agent")
        .inner_size(width.unwrap_or(760.0), height.unwrap_or(700.0))
        .min_inner_size(560.0, 480.0)
        .center()
        .resizable(true)
        .build()
        .map_err(|error| error.to_string())?;
    window
        .eval(format!(
            "window.location.hash = {};",
            serde_json::to_string(&composer_url(draft_id.as_deref().unwrap_or("new")))
                .map_err(|error| error.to_string())?
        ))
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub async fn open_message_window(
    app: AppHandle,
    account_id: String,
    message_id: String,
) -> Result<(), String> {
    let safe_id: String = message_id
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        .take(80)
        .collect();
    if safe_id.is_empty() {
        return Err("Message id is required.".into());
    }
    let label = format!("message-{safe_id}");
    if let Some(window) = app.get_webview_window(&label) {
        focus(&window);
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("index.html".into()))
        .devtools(DEVTOOLS)
        .browser_accelerator_keys(false)
        .title("Message — Mail Agent")
        .inner_size(980.0, 760.0)
        .min_inner_size(720.0, 520.0)
        .center()
        .resizable(true)
        .build()
        .map_err(|error| error.to_string())?;
    let _ = account_id;
    let hash = format!("/mail/f-inbox/{}", urlencode(&safe_id));
    window
        .eval(format!(
            "window.location.hash = {};",
            serde_json::to_string(&hash).map_err(|error| error.to_string())?
        ))
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub async fn open_approval_window(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(APPROVAL) {
        focus(&window);
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(&app, APPROVAL, WebviewUrl::App("approval.html".into()))
        .devtools(DEVTOOLS)
        .browser_accelerator_keys(false)
        .title("Approval required — Mail Agent")
        .inner_size(560.0, 720.0)
        .min_inner_size(560.0, 480.0)
        .max_inner_size(560.0, 760.0)
        .resizable(false)
        .always_on_top(true)
        .center()
        .build()
        .map_err(|error| error.to_string())?;
    focus(&window);
    Ok(())
}

/// Main-window helper; it can only focus an existing approval window.
#[tauri::command(rename_all = "camelCase")]
pub async fn focus_approval_window(app: AppHandle) -> Result<(), String> {
    crate::commands::approval::focus_existing(&app)
}

/// Platform plumbing used by the tray/menu. It intentionally performs no
/// mailbox work.
#[tauri::command(rename_all = "camelCase")]
pub async fn open_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        focus(&window);
    }
    Ok(())
}

/// Emit a tray/menu intent to the main webview. The webview decides what to do
/// through the normal typed API; this command does not read or write mail.
#[tauri::command(rename_all = "camelCase")]
pub async fn emit_shell_intent(app: AppHandle, intent: String) -> Result<(), String> {
    let allowed = [
        "new-message",
        "pause-sync",
        "pause-automations",
        "open-inbox",
    ];
    if !allowed.contains(&intent.as_str()) {
        return Err("Unknown shell intent.".into());
    }
    app.emit("mailagent://shell-intent", intent)
        .map_err(|error| error.to_string())
}

fn urlencode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
