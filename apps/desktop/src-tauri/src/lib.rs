mod commands;
mod runtime;
mod tray;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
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
            tauri::async_runtime::spawn(async move {
                restore.restore_session().await;
            });
            // Windows declared with `"create": false` are built here so the
            // inspector switch applies to them as it does to the others.
            for config in app.config().app.windows.iter().filter(|config| !config.create) {
                tauri::WebviewWindowBuilder::from_config(app, config)?
                    .devtools(commands::windows::DEVTOOLS)
                    .build()?;
            }
            #[cfg(desktop)]
            tray::create(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Mail Agent");
}
