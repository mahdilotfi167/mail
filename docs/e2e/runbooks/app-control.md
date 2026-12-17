# Runbook: app control (session A)

## The problem

The UI chooses its backend like this (`apps/desktop/ui/src/api/client.ts`, `native.ts`): inside a Tauri window it calls `invoke('mail_command', …)` into the real Rust runtime; in any normal browser it falls back to the **seeded mock**. So a Chrome tab pointed at the dev server shows fake mail, not the real mailbox. Playwright on Chrome cannot test the real app until the real runtime is reachable from a browser.

## Chosen approach: a debug-only HTTP bridge

Run the real runtime in a small debug host and let the UI talk to it over loopback HTTP instead of Tauri IPC. Playwright then drives the UI in Chrome (session A), and the same page can be asserted against Outlook in B and C.

This does not exist yet. It is the first piece of dev work for this plan. Contract:

| Requirement | Detail |
|---|---|
| Same dispatcher | Calls the same `Runtime::dispatch` that the Tauri `mail_command` uses, with the same request JSON. No second implementation of any operation. |
| Live events | Forwards the events the Tauri shell emits (`mailagent://sync`, `mailagent://agent-event`, shell intents) to the page, for example as server-sent events, so streaming and sync status behave as in the desktop app. |
| UI transport switch | The UI picks the bridge only when asked, for example `?mock=0&bridge=http://127.0.0.1:7421`. Default behavior (mock in browser, Tauri in the app) is unchanged. |
| Loopback and token | Binds `127.0.0.1` only and requires a per-launch random token, passed to the page by the launcher, never logged. |
| Debug builds only | Not compiled into release builds. |
| Commands outside `mail_command` | Attachment open/save, external URL, notifications, windows and approvals use other Tauri commands. The bridge either implements them or returns a clear "native only" error. It must never silently succeed. |
| Real data, isolated | Starts on a data directory the operator names (a copy of the real store plus saved session, or the real one) and uses the OS keychain entry for the saved password. It refuses to start if a desktop app instance already has that directory open. |
| Same logs | Honors `MAIL_AGENT_SYNC_LOG=1` and writes to a known log path that testers may read for content-free lines only. |

Anything the browser path cannot exercise because of a native dependency is listed in area 14, not skipped silently.

## Launch and teardown (once the bridge exists)

1. Check memory and that no other app instance is running against the chosen data directory (`/proc/<pid>/exe`, never `pkill -f`).
2. Start the bridge host, then the UI (Vite dev server on `127.0.0.1:5173`), then open the page in Chrome 9231 with the bridge URL.
3. Confirm the Inbox is the real one: real counts, no seeded subjects.
4. Teardown: stop the host with SIGINT or SIGTERM, close the tab. If the operator's regular desktop app was stopped to free the data directory, the operator restarts it with its usual command.

Never start a second process on the user's real data directory while another holds it. An earlier run did this by accident (a launch without the isolated environment) and altered the real store's WAL and session metadata.

## Data directory choice

| Choice | Use when | Cost |
|---|---|---|
| Isolated copy of the real store | Default. Areas that restart, reset cursors or re-sync (09). | Needs the copy step and a check that no writes are queued in the copy. |
| The real directory | Only if the operator says so and the regular app is stopped. | Tests act on the user's own cache. |

Whichever is used, record it in the report header.

## Fallback: driving the native window

Area 14, and any area if the bridge is not ready, can use the real Tauri window through `tauri-driver` and `WebKitWebDriver` (installed system-wide; version must match system WebKit). The prior run used this successfully; its tooling is on branch `fix/e2e` under `tools/e2e/`. This path cannot share the Playwright MCP, so it needs its own CLI helpers. Prefer the bridge for everything that does not need a native window.

## What a tester may assume

- Session A is a single runtime. Several tabs on it share one local store and one sync engine. Folder selection and selection state are per tab.
- A tester that changes app settings (language, theme, window size) restores them before leaving.
- The app's own automatic mark-as-read can change mailbox state when a message is opened. Check the setting before opening unread mail ([safety](safety.md)).
