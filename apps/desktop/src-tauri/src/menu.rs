use tauri::{
    menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder},
    AppHandle, Emitter, Manager,
};

/// A standard macOS application menu. Editor items are predefined so text
/// fields keep their native Undo, Cut, Copy, Paste and Select All behaviour;
/// mail actions are forwarded to the webview through `mailagent://shell-intent`.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let settings = MenuItemBuilder::with_id("settings", "Settings…")
        .accelerator("CmdOrCtrl+,")
        .build(app)?;

    let new_message = MenuItemBuilder::with_id("new-message", "New Message")
        .accelerator("CmdOrCtrl+N")
        .build(app)?;

    let mail = MenuItemBuilder::with_id("go-mail", "Mail")
        .accelerator("CmdOrCtrl+1")
        .build(app)?;
    let calendar = MenuItemBuilder::with_id("go-calendar", "Calendar")
        .accelerator("CmdOrCtrl+2")
        .build(app)?;
    let people = MenuItemBuilder::with_id("go-people", "People")
        .accelerator("CmdOrCtrl+3")
        .build(app)?;
    let palette = MenuItemBuilder::with_id("command-palette", "Command Palette…")
        .accelerator("CmdOrCtrl+K")
        .build(app)?;
    let search = MenuItemBuilder::with_id("search", "Search Mail")
        .accelerator("CmdOrCtrl+F")
        .build(app)?;
    let agent = MenuItemBuilder::with_id("toggle-agent", "Agent")
        .accelerator("CmdOrCtrl+J")
        .build(app)?;
    let ask_ai = MenuItemBuilder::with_id("ask-ai", "Ask AI About This Message")
        .accelerator("CmdOrCtrl+Shift+J")
        .build(app)?;

    let reply = MenuItemBuilder::with_id("reply", "Reply").build(app)?;
    let reply_all = MenuItemBuilder::with_id("reply-all", "Reply All").build(app)?;
    let forward = MenuItemBuilder::with_id("forward", "Forward").build(app)?;
    let archive = MenuItemBuilder::with_id("archive", "Archive").build(app)?;
    let delete = MenuItemBuilder::with_id("delete", "Delete").build(app)?;
    let mark_read = MenuItemBuilder::with_id("mark-read", "Mark Read").build(app)?;
    let mark_unread = MenuItemBuilder::with_id("mark-unread", "Mark Unread").build(app)?;
    let flag = MenuItemBuilder::with_id("flag", "Flag").build(app)?;
    let move_to = MenuItemBuilder::with_id("move", "Move To…").build(app)?;

    let shortcuts = MenuItemBuilder::with_id("shortcut-help", "Keyboard Shortcuts").build(app)?;
    let zoom = MenuItemBuilder::with_id("window-zoom", "Zoom").build(app)?;

    let app_menu = SubmenuBuilder::new(app, "Mail Agent")
        .about(None::<tauri::menu::AboutMetadata<'_>>)
        .separator()
        .item(&settings)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;

    let file_menu = SubmenuBuilder::new(app, "File")
        .item(&new_message)
        .separator()
        .close_window()
        .build()?;

    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;

    let view_menu = SubmenuBuilder::new(app, "View")
        .item(&mail)
        .item(&calendar)
        .item(&people)
        .separator()
        .item(&palette)
        .item(&search)
        .item(&agent)
        .item(&ask_ai)
        .build()?;

    let message_menu = SubmenuBuilder::new(app, "Message")
        .item(&reply)
        .item(&reply_all)
        .item(&forward)
        .separator()
        .item(&archive)
        .item(&delete)
        .separator()
        .item(&mark_read)
        .item(&mark_unread)
        .item(&flag)
        .item(&move_to)
        .build()?;

    let window_menu = SubmenuBuilder::new(app, "Window")
        .minimize()
        .item(&zoom)
        .separator()
        .bring_all_to_front()
        .build()?;

    let help_menu = SubmenuBuilder::new(app, "Help").item(&shortcuts).build()?;

    let menu = MenuBuilder::new(app)
        .item(&app_menu)
        .item(&file_menu)
        .item(&edit_menu)
        .item(&view_menu)
        .item(&message_menu)
        .item(&window_menu)
        .item(&help_menu)
        .build()?;

    app.set_menu(menu)?;

    app.on_menu_event(|app, event| {
        let id = event.id().as_ref().to_string();
        if id == "window-zoom" {
            if let Some(window) = app.get_webview_window("main") {
                let _ = if window.is_maximized().unwrap_or(false) {
                    window.unmaximize()
                } else {
                    window.maximize()
                };
            }
            return;
        }
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        let _ = app.emit("mailagent://shell-intent", id);
    });

    Ok(())
}
