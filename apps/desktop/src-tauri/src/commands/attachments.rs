//! Attachment bytes, native save/open and external links.
//!
//! All bytes come from the app runtime's EWS client; this module only moves
//! them to disk or to the OS opener and validates user-facing inputs.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::runtime::RuntimeState;

/// The prefix for files opened from mail. It is cleared at startup so a crash
/// cannot leave stale attachments behind forever.
fn open_dir() -> PathBuf {
    std::env::temp_dir().join("mail-agent-open")
}

/// Removes files opened by a previous run.
pub fn cleanup_open_dir() {
    let _ = std::fs::remove_dir_all(open_dir());
}

fn safe_file_name(name: &str) -> String {
    Path::new(name)
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.trim().replace(['/', '\\'], "-"))
        .filter(|name| !name.is_empty() && name != "." && name != "..")
        .unwrap_or_else(|| "attachment".to_owned())
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("attachment");
    let extension = path.extension().and_then(|extension| extension.to_str());
    for index in 2..10_000 {
        let name = match extension {
            Some(extension) => format!("{stem} ({index}).{extension}"),
            None => format!("{stem} ({index})"),
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}.tmp", std::process::id()))
}

fn is_dangerous(name: &str) -> bool {
    mail_agent_app_runtime::dangerous_attachment(name)
}

#[tauri::command]
pub async fn get_attachment_bytes(
    runtime: State<'_, RuntimeState>,
    account_id: String,
    attachment_id: String,
    message_id: String,
) -> Result<tauri::ipc::Response, String> {
    let _ = message_id;
    let bytes = runtime
        .attachment_bytes(&account_id, &attachment_id)
        .await?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn save_attachment(
    app: AppHandle,
    runtime: State<'_, RuntimeState>,
    account_id: String,
    attachment_id: String,
    name: String,
    message_id: String,
) -> Result<Option<String>, String> {
    let _ = message_id;
    let Some(path) = app
        .dialog()
        .file()
        .set_file_name(safe_file_name(&name))
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = path
        .into_path()
        .map_err(|_| "The save location could not be used".to_owned())?;
    let bytes = runtime
        .attachment_bytes(&account_id, &attachment_id)
        .await?;
    std::fs::write(&path, bytes).map_err(|_| "The attachment could not be saved".to_owned())?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
pub async fn save_attachments(
    app: AppHandle,
    runtime: State<'_, RuntimeState>,
    account_id: String,
    message_id: String,
    attachments: Vec<AttachmentInput>,
) -> Result<Vec<String>, String> {
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return Ok(Vec::new());
    };
    let folder = folder
        .into_path()
        .map_err(|_| "The folder could not be used".to_owned())?;
    let mut saved = Vec::new();
    for attachment in attachments {
        let bytes = runtime
            .attachment_bytes(&account_id, &attachment.id)
            .await?;
        let path = unique_path(&folder, &safe_file_name(&attachment.name));
        std::fs::write(&path, bytes).map_err(|_| format!("Could not save {}", attachment.name))?;
        saved.push(path.to_string_lossy().into_owned());
    }
    let _ = message_id;
    Ok(saved)
}

#[tauri::command]
pub async fn open_attachment(
    app: AppHandle,
    runtime: State<'_, RuntimeState>,
    account_id: String,
    attachment_id: String,
    name: String,
    confirmed_dangerous: bool,
) -> Result<(), String> {
    if is_dangerous(&name) && !confirmed_dangerous {
        return Err("This attachment type needs confirmation before opening".into());
    }
    let bytes = runtime
        .attachment_bytes(&account_id, &attachment_id)
        .await?;
    let dir = open_dir();
    std::fs::create_dir_all(&dir).map_err(|_| "Could not create the temp folder".to_owned())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    let path = unique_path(&dir, &safe_file_name(&name));
    std::fs::write(&path, bytes).map_err(|_| "The attachment could not be written".to_owned())?;
    app.opener()
        .open_path(path.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|_| "The attachment could not be opened".to_owned())
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let url = url.trim();
    if url.is_empty() || url.len() > 2048 || url.chars().any(char::is_control) {
        return Err("Invalid link".into());
    }
    let parsed = url::Url::parse(url).map_err(|_| "Invalid link".to_owned())?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Only http and https links can be opened".into());
    }
    app.opener()
        .open_url(parsed.as_str(), None::<&str>)
        .map_err(|_| "The link could not be opened".to_owned())
}

#[tauri::command]
pub async fn load_remote_images(
    runtime: State<'_, RuntimeState>,
    urls: Vec<String>,
    message_id: String,
) -> Result<serde_json::Value, String> {
    let _ = message_id;
    runtime.load_remote_images(urls).await
}

#[tauri::command]
pub async fn set_trusted_image_sender(
    runtime: State<'_, RuntimeState>,
    email: String,
    trusted: bool,
) -> Result<(), String> {
    runtime.set_trusted_image_sender(&email, trusted).await
}

#[derive(serde::Deserialize)]
pub struct AttachmentInput {
    id: String,
    name: String,
}
