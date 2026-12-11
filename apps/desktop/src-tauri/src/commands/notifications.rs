use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

/// Settings → Notifications: show one notification without touching mail.
#[tauri::command]
pub fn send_test_notification(app: AppHandle) -> Result<(), String> {
    app.notification()
        .builder()
        .title("Mail Agent")
        .body("Desktop notifications are working.")
        .show()
        .map_err(|error| error.to_string())
}
