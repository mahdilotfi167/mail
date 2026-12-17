# Area 14: native shell

Class **X**: needs the real desktop window and the operating system, so it **cannot run in a browser session**. Session: the native Tauri window. Leases: `lease-app`, and `lease-write` for scenarios that cause mail.

## Purpose

What only the desktop shell provides works: windows, tray, menu, OS notifications, attachment open and save, external links, trusted windows, focus and close behavior, and packaging basics.

## Read first

[app-control](../runbooks/app-control.md) (native fallback section) · [safety](../runbooks/safety.md) · [reporting](../runbooks/reporting.md)

## How to run

Drive the real window with `tauri-driver` and `WebKitWebDriver`, as in the fallback section of the app-control runbook. OS-level surfaces (tray, notification center, file dialogs, default-browser launch) are outside what WebDriver can see: observe them through the desktop session (screenshots of the desktop, D-Bus notification monitoring, process and file-system checks) and say which observation method was used for each scenario. If a surface cannot be observed, the scenario is `blocked` with that reason, not a pass.

## Rules for this area

- Use the isolated copy of the store; never start a second process on the real data directory.
- Exactly one app instance at a time. Verify with `/proc/<pid>/exe`; never `pkill -f`.
- Downloaded and saved files go to a directory under `/tmp/opencode/e2e/<runId>/files/`. Remove them at the end.
- Test mail that triggers notifications is sent from C, marked, within safety rules.

## Scenarios

### Windows and lifecycle

| ID | Scenario |
|---|---|
| NS-01 | Launch: window appears with correct size, title, icon; state restored (position, size, maximized); minimum size enforced |
| NS-02 | Close, minimize, quit: close-to-tray or quit follows the setting; background sync continues if designed; quit stops cleanly |
| NS-03 | Second launch while running: focuses the existing window rather than starting another store holder |
| NS-04 | Multiple windows (composer pop-out, message in new window, approval window): open, focus, close, state shared with main window, closing the main window handles children |
| NS-05 | Window state across display changes: moves to a different monitor, scaling, off-screen position recovery |
| NS-06 | Crash or kill and relaunch: recovers without needing a manual cleanup |

### Menu, tray, shortcuts

| ID | Scenario |
|---|---|
| NS-10 | Application menu: every item works or is disabled correctly; accelerators match the in-app shortcuts and scheme |
| NS-11 | Tray icon: presence, tooltip, unread badge or state, click and menu actions, restore from tray |
| NS-12 | Global and window shortcuts do not conflict with the desktop environment or steal keys from other apps |
| NS-13 | Context menus (text fields, links, messages): native versus app menus, copy and paste work |
| NS-14 | Clipboard and drag-drop with the OS: paste images and text into the composer, drag files from the file manager, drag messages out |

### Notifications

| ID | Scenario |
|---|---|
| NS-20 | New mail from C produces one OS notification with the right sender and subject (or none when preview is off); respects the notifications toggle |
| NS-21 | Clicking the notification opens the right conversation and focuses the window |
| NS-22 | Notification when the window is focused, unfocused, minimized, in tray, and in do-not-disturb |
| NS-23 | Test notification button works and reports unavailability honestly |
| NS-24 | Burst of mail: notifications coalesce or cap sensibly |
| NS-25 | Meeting reminders and invitation notifications, if offered |

### Files and links

| ID | Scenario |
|---|---|
| NS-30 | Open an attachment: written to a safe temp location, opens in the default app, name sanitized, file removed or retained as designed |
| NS-31 | Save an attachment: dialog, default name, overwrite handling, hash equals the original |
| NS-32 | Save all, drag attachment out, copy attachment |
| NS-33 | Dangerous attachment types (executables, scripts, double extensions): warning and no auto-execution |
| NS-34 | Links in mail open in the default browser via the external-URL command, with a safe scheme check; `javascript:`, `file:`, custom schemes and tracking redirects are refused or confirmed |
| NS-35 | Meeting Join links and mailto links route correctly |
| NS-36 | Print and view-source/original, if offered |

### Trusted surfaces

| ID | Scenario |
|---|---|
| NS-40 | Approval window is a separate trusted window: cannot be spoofed by mail content, shows the real action, focus and ordering correct |
| NS-41 | Permissions and capabilities: the webview can call only the commands it should; the capability check passes; arbitrary navigation inside the webview is blocked |
| NS-42 | Content-security behavior for mail bodies (frames, remote content, scripts) in the real webview versus the browser path |

### Packaging

| ID | Scenario |
|---|---|
| NS-50 | Installed package (deb or AppImage as produced): installs, launches, uninstalls cleanly; desktop entry, icon, MIME and URL handlers |
| NS-51 | Autostart and update behavior as designed |

## Out of scope

Everything the browser path covers.
