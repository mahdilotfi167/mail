#[cfg(feature = "app-runtime")]
mod agent_bridge;
mod commands;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(feature = "app-runtime")]
mod notify;
mod runtime;
#[cfg(feature = "app-runtime")]
mod sync_bridge;
#[cfg(feature = "app-runtime")]
mod triage_bridge;
mod tray;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Focused(_)) {
                let app = window.app_handle();
                let active = app
                    .webview_windows()
                    .values()
                    .any(|window| window.is_focused().unwrap_or(false));
                if let Some(state) = app.try_state::<runtime::RuntimeState>() {
                    state.set_app_active(active);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::mail::mail_command,
            commands::approval::approval_list,
            commands::approval::approval_decide,
            commands::approval::approval_focus,
            commands::windows::open_composer_window,
            commands::windows::open_message_window,
            commands::windows::open_approval_window,
            commands::windows::focus_approval_window,
            commands::windows::open_main_window,
            commands::windows::emit_shell_intent,
            commands::attachments::get_attachment_bytes,
            commands::attachments::save_attachment,
            commands::attachments::save_attachments,
            commands::attachments::open_attachment,
            commands::attachments::open_external_url,
            commands::attachments::load_remote_images,
            commands::attachments::set_trusted_image_sender,
            commands::notifications::send_test_notification,
        ])
        .setup(|app| {
            commands::attachments::cleanup_open_dir();
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::path::PathBuf::from("."));
            let runtime = runtime::RuntimeState::open(data_dir)
                .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
            let restore = runtime.clone();
            app.manage(runtime);
            #[cfg(feature = "app-runtime")]
            {
                app.state::<runtime::RuntimeState>()
                    .set_live_sink(std::sync::Arc::new(agent_bridge::WebviewSink::new(
                        app.handle().clone(),
                    )));
                let bridge = app.state::<runtime::RuntimeState>().inner().clone();
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    sync_bridge::run(bridge, handle).await;
                });
                let triage_bridge_state = app.state::<runtime::RuntimeState>().inner().clone();
                let triage_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    triage_bridge::run(triage_bridge_state, triage_handle).await;
                });
            }
            tauri::async_runtime::spawn(async move {
                restore.restore_session().await;
            });
            // Windows declared with `"create": false` are built here so the
            // inspector switch applies to them as it does to the others.
            for config in app
                .config()
                .app
                .windows
                .iter()
                .filter(|config| !config.create)
            {
                let mut builder = tauri::WebviewWindowBuilder::from_config(app, config)?
                    .devtools(commands::windows::DEVTOOLS);
                // WebView2 otherwise keeps F5, Ctrl+R, Ctrl+P and browser zoom for itself.
                // Other WebViews have no equivalent switch and ignore this.
                if config.label == "main" {
                    builder = builder.browser_accelerator_keys(false);
                }
                builder.build()?;
            }
            #[cfg(desktop)]
            tray::create(app.handle())?;
            #[cfg(target_os = "macos")]
            menu::create(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Mail Agent");
}
