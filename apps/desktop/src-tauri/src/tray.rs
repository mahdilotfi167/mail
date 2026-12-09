use tauri::{
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager,
};

/// Tray with mail-specific intents. It is intentionally thin: the webview
/// performs the actual action through the runtime.
pub fn create(app: &tauri::AppHandle) -> tauri::Result<()> {
    let open = MenuItemBuilder::with_id("open", "Open Mail Agent").build(app)?;
    let new_message = MenuItemBuilder::with_id("new-message", "New message").build(app)?;
    let unread = MenuItemBuilder::with_id("unread", "Unread mail")
        .enabled(false)
        .build(app)?;
    let pause_sync = MenuItemBuilder::with_id("pause-sync", "Pause sync").build(app)?;
    let pause_automations =
        MenuItemBuilder::with_id("pause-automations", "Pause automations").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
    let menu = MenuBuilder::new(app)
        .items(&[
            &open,
            &new_message,
            &unread,
            &pause_sync,
            &pause_automations,
            &quit,
        ])
        .build()?;

    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .tooltip("Mail Agent")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "new-message" | "pause-sync" | "pause-automations" => {
                let intent = event.id.as_ref();
                let _ = app.emit("mailagent://shell-intent", intent);
                show_main(app);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
