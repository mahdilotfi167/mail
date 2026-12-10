# Spec: automatic mail sync, live updates and new-mail notifications

Status: proposal, not started. Written to be split between coding agents.

Scope: the Rust runtime (`crates/app-runtime`, `crates/ews`, `crates/store`), the mock server
(`tools/mock-exchange`), the Tauri shell (`apps/desktop/src-tauri`) and the UI
(`apps/desktop/ui`).

Goal: new mail shows up without the user doing anything, within seconds when the server allows
it, and the user can be told about it when the window is not in front.

---

## 1. What is true today (verified in code)

| Fact | Where |
|---|---|
| Delta sync works. `SyncEngine::sync_all` calls `SyncFolderItems` with a stored cursor per folder and writes only the changes. It is tested for new mail, deletes and cursors that survive a restart. | `crates/app-runtime/src/sync.rs` |
| A sync runs only at sign-in or restore, on "Sync now" or pull-to-refresh, and once after the user's own write (move, archive, delete, save draft, send). | `crates/app-runtime/src/lib.rs` (`refresh`) |
| Nothing runs on a timer. Nothing listens for server events. There is no `Subscribe`, `GetStreamingEvents` or `GetEvents` in the EWS client. | `crates/ews/src/operation.rs` |
| The UI sets `refetchOnWindowFocus: false`, so returning to the app checks nothing. | `ui/src/main.tsx` |
| `sync_action` accepts only `now` and `resume`. `pause` returns "Unsupported sync action", so the Pause button and the tray's "pause-sync" fail. | `lib.rs` (`Request::SyncAction`) |
| `refresh` calls `sync_all`, which syncs **every folder in turn** while holding the one `mailbox` mutex. Every other request (list, open, send) takes the same mutex, so a long sync freezes the UI. | `lib.rs` (`Runtime::mailbox`) |
| The sync summary counts items (`upserted_items`) but does not say which ones are new. | `sync.rs` (`SyncSummary`) |
| The settings have `notifications` and `notificationPreview`, but nothing sends a notification and no notification plugin is installed. The runtime default is `false`. | `settings.rs`, `Cargo.toml` |
| The EWS HTTP client has a 30 s total timeout and reads the whole body before returning. A streaming call needs neither. | `crates/ews/src/transport.rs` |
| The mock has `deliver_message` for tests, but no subscription or streaming. | `tools/mock-exchange` |
| The UI already listens to native events (`mailagent://shell-intent`). | `ui/src/components/shell/app-shell.tsx` |

Phase 0 comes first because of the `refresh` row and the `SyncSummary` row: background polling or
streaming is not safe until a sync stops blocking every other request, and notifications cannot work
until a sync can say which messages are new.

---

## 2. Decisions

1. **One sync scheduler in Rust**, owned by the runtime. The UI never runs its own timer. It asks for
   a sync or listens for "mail changed" events.
2. **Polling is the floor, streaming is an upgrade.** Streaming can be blocked by proxies, firewalls
   or an Exchange throttling policy (`EwsMaxSubscriptions`). The scheduler must always fall back to
   polling, and must work with streaming turned off.
3. **A notification means "go and sync", not "here is the data".** Events only wake the scheduler.
   All data still comes through the existing delta sync, so there is one write path and one source of
   truth.
4. **Inbox first.** The Inbox syncs often. Other folders sync on a slower clock, on focus and when
   opened. `sync_all` stays for "Sync now" and for sign-in.
5. **Notifications show only genuinely new, unread mail that arrived after the app was already
   running.** The first sync after sign-in or after a long gap must never produce a burst.
6. **No new dependencies except `tauri-plugin-notification`** (official). It needs network on the
   first build, and the build is offline by default. Streaming uses `reqwest`, `tokio`, `bytes` and
   `futures-util` that are already in the lockfile.

---

## 3. Phase 0 — make sync safe to run in the background

Everything else relies on this.

### 3.1 Do not hold the mailbox lock for the whole sync

Today `refresh(state)` borrows the locked `Mailbox` for the whole `sync_all`.

Change:
- Split `Mailbox` so the **EWS client** and the **store** have separate access. The store is
  already `Arc<Store>` and internally locked (`Mutex<Connection>`), so reads can run while a sync is
  in flight. Put the client behind its own `tokio::sync::Mutex` inside `Mailbox`, and let sync take
  only that.
- Reads (`list`, `get_conversation`, `get_message`, `bootstrap`, `search`) must not wait on the
  client lock. Writes that call Exchange (`move`, `send`, `save_draft`) still take it.
- Add `SyncCoordinator` in a new `crates/app-runtime/src/scheduler.rs`: a single task per account
  that owns "what to sync next" and runs syncs one at a time. Callers send it a request and do not
  call `refresh` directly.

```rust
pub enum SyncRequest {
    /// Inbox only, delta. Cheap.
    Inbox,
    /// A specific folder, for example when the user opens it.
    Folder(String),
    /// Every folder: sign-in, "Sync now", pull-to-refresh.
    All,
}
```

- Requests are **coalesced**: if an `Inbox` sync is queued or running, another `Inbox` request is
  dropped. An `All` request absorbs queued `Inbox` and `Folder` requests.
- A sync that starts while another is running waits, up to a limit, then returns "already syncing"
  instead of stacking up.

### 3.2 Report what changed

Extend `SyncSummary` / `SyncOutcome` with `new_unread: Vec<NewMailRef>`:

```rust
pub struct NewMailRef {
    pub item_id: String,
    pub folder_id: String,
    pub conversation_id: String,
    pub sender_name: String,
    pub sender_address: String,
    pub subject: String,
    pub preview: String,       // short; the UI decides whether to show it
    pub received_at_ms: i64,
}
```

An item counts as new when it is an `ItemUpserted` for an **id that was not in the store before**,
is unread, is in the Inbox (or another folder the user marked for alerts later), is not a draft and
is not from the account's own address. The store's `apply_sync_batch` already has the old rows in
hand, so this is decided inside the batch transaction. It must not be derived from a second read.

### 3.3 Scheduler events to the UI

The coordinator publishes `SyncEvent` on a `tokio::sync::broadcast` channel:

```rust
pub enum SyncEvent {
    Started { scope: SyncRequest },
    Finished { scope: SyncRequest, changed_folders: Vec<String>, new_unread: Vec<NewMailRef> },
    Failed { scope: SyncRequest, kind: FailureKind },   // Offline | Auth | Server | Other
    StateChanged(SyncStatus),                             // idle | syncing | offline | paused | error
}
```

The Tauri shell turns these into one webview event, `mailagent://sync`, with the payload
`{ status, lastSyncedAt, changedFolders: string[], newCount: number }`. The payload must not contain
message text.

### 3.4 Make `pause` real

`sync_action` gains `pause`. While paused the coordinator accepts only an explicit `All` from "Sync
now" and does nothing else. `resume` clears it and runs one `Inbox` sync. The state survives a
restart through `preferences`. `SyncState.status = 'paused'` already exists in the UI type.

### 3.5 Tests (Phase 0)

- Reads return while a sync is blocked on a slow mock response (use a mock delay hook).
- Two `Inbox` requests while one runs produce one extra sync, not two.
- `All` absorbs a queued `Inbox`.
- A pause stops background requests and still runs "Sync now". A restart keeps it paused.
- `new_unread` contains a mock-delivered message, and does **not** contain: a read message, a draft, the
  user's own sent mail, a message that was already in the store, or the whole first sync of a new account.
- No existing sync test changes behaviour.

Effort: M. Owner: runtime agent.

---

## 4. Phase 1 — background polling and refresh on focus

### 4.1 Scheduler timing

| Trigger | What runs | When |
|---|---|---|
| Timer, app focused | `Inbox` | every 30 s |
| Timer, app in background (window hidden or unfocused) | `Inbox` | every 120 s |
| Timer | `All` (other folders) | every 10 min |
| Window gets focus | `Inbox`, plus `All` if the last one was more than 2 min ago | once, debounced 500 ms |
| App resumes from sleep (the tick gap is much larger than the interval) | `Inbox` | once, immediately |
| User opens a folder | `Folder(id)` | once, if it was synced more than 60 s ago |
| After the user's own write | `Inbox` | as today |

- Add ±15% jitter to every timer so several windows or machines do not align.
- Back off on failure: 30 s → 60 s → 2 min → 5 min, reset on success. While `Offline`, poll
  only at the longest interval. A "network reachable again" hint (focus, or a successful request)
  retries at once.
- An `Auth` failure (HTTP 401 or an NTLM failure) stops background syncing and raises the existing
  sign-in banner. It must not retry in a loop, because that can lock the account out.
- The intervals live in one `SyncConfig` struct with defaults and are read from preferences, so
  they can be tuned without a rebuild.

### 4.2 Shell and focus

- `src-tauri` forwards window focus changes to the runtime (`set_app_active(bool)`), using
  `WindowEvent::Focused` on every window. The app is "active" when any window is focused.
- Hidden to the tray counts as background. The tray stays alive and the scheduler keeps running.

### 4.3 UI

- Subscribe once to `mailagent://sync` in `app-shell.tsx`. On `Finished` with `changedFolders`
  non-empty, call `invalidateQueries` for `['conversations']` and `['bootstrap']` (folder counts)
  and, if a conversation is open, for that conversation. Do **not** refetch when nothing changed.
- Keep `refetchOnWindowFocus: false`. Focus is handled natively so there is one trigger, not two.
- `SyncLine` (sidebar) shows the real status and "Last synced {time}", driven by `lastSyncedAt`.
  Remove the hard-coded "Exchange 15.2 · sync idle · 2 accounts" in `settings-view.tsx` and show the
  real state.
- The list must not jump. A new row appears at the top. If the user has scrolled down, show a
  small "N new" pill at the top instead of moving the content, like the pull-to-refresh pattern we
  already have. Clicking it scrolls up. If the user is at the top, the rows slide in.
- An opened conversation that gains a message shows an "N new message" banner above the composer
  line and does not move the reading position.
- The Pause button works. The tray's "Pause sync" works and shows the state.

### 4.4 Tests (Phase 1)

- Rust, with `tokio::time::pause`: intervals, jitter bounds, back-off sequence and reset, sleep resume,
  foreground vs background cadence, focus debounce, `Auth` failure stops the loop.
- Rust, mock server: `deliver_message` is visible in the list within one tick with no user action.
- UI: a `mailagent://sync` event with changes invalidates the right queries and one without does
  not; the "N new" pill appears when scrolled down and does not shift scroll position; `SyncLine` text for each status.

Effort: M. Owner: runtime agent (scheduler) and UI agent (events, pill, status), in parallel after Phase 0.

---

## 5. Phase 2 — new-mail notifications

### 5.1 Behaviour

- A native desktop notification for new unread mail, **only when** `settings.notifications` is on
  **and** the app is not the focused window (hidden, minimised or behind another app).
- Several new messages inside a 5 s window collapse into one notification: "3 new messages" and, with
  one, the sender and subject.
- `notificationPreview` off: title "New message", body "from {sender}" only. On: the sender, subject and
  the first line of the preview. Never put message HTML or attachments in a notification.
- Clicking a notification focuses the main window and opens that conversation
  (`/mail/{folder}/{conversationId}`). A grouped notification opens the Inbox.
- Muted, spam and the user's own mail never notify. Folders other than the Inbox do not notify in
  this phase.
- The first sync after sign-in, restore or a gap longer than 30 min never notifies. Only items whose
  `received_at` is after the app's own start time and that were not in the store count.
- Unread count badge on the tray icon and the window title ("(3) Mail Agent") is shown even when
  notifications are off.

### 5.2 Native

- Add `tauri-plugin-notification` (needs network once; a Tauri v2 official plugin). Register it in
  `src-tauri/src/lib.rs` and grant only `notification:default` in `capabilities/main.json`. On
  desktop there is no permission prompt (the plugin always reports "granted"), so the toggle is the only
  consent.
- A `notify::NotificationCenter` in `src-tauri` that subscribes to the runtime's `SyncEvent`, applies
  the rules above, and calls the plugin. It lives in the shell so the Rust core stays free of UI.
- The default for `notifications` stays `false`. Onboarding asks once, with a plain explanation, and
  the user opts in. An app that notifies without being asked is a trust problem.

### 5.3 UI

- Settings → Notifications: the existing two toggles work. Add "Only notify for people I've
  emailed or VIPs" as a later option, not now. Add a "Send a test notification" button.
- Onboarding adds one optional step: "Tell me about new mail".

### 5.4 Tests (Phase 2)

- Rust unit tests on the pure decision function `should_notify(event, settings, app_active, now)`:
  every rule in 5.1 is a case, including the first-sync and 30-minute-gap rules, grouping and the
  preview toggle.
- Notification text for one, several and zero-preview messages. Text never contains HTML.
- Clicking routes to the right path (unit test the path builder, including Persian ids that need URL
  encoding, which we have hit before).
- Manual check list for Linux (libnotify), and a note for Windows and macOS since they are not
  testable here.

Effort: S–M. Owner: shell agent. Depends on Phase 0 (new_unread) and Phase 1 (focus).

---

## 6. Phase 3 — near real-time with Exchange streaming notifications

Polling already works after Phase 1. This phase cuts the delay from up to 30 s to about 1–3 s when
the server allows it, and cuts idle traffic.

### 6.1 EWS operations (`crates/ews`)

Add `Operation::Subscribe`, `Operation::GetStreamingEvents` and `Operation::Unsubscribe`. Use the
wire format from Microsoft's documentation, with the server version header the client already sends.

Subscribe request body:

```xml
<m:Subscribe>
  <m:StreamingSubscriptionRequest>
    <t:FolderIds><t:DistinguishedFolderId Id="inbox"/></t:FolderIds>
    <t:EventTypes>
      <t:EventType>NewMailEvent</t:EventType>
      <t:EventType>CreatedEvent</t:EventType>
      <t:EventType>DeletedEvent</t:EventType>
      <t:EventType>ModifiedEvent</t:EventType>
      <t:EventType>MovedEvent</t:EventType>
    </t:EventTypes>
  </m:StreamingSubscriptionRequest>
</m:Subscribe>
```

Response: `SubscribeResponseMessage` with `SubscriptionId`. Treat anything but `NoError` as "streaming
unavailable" and fall back to polling.

GetStreamingEvents request:

```xml
<m:GetStreamingEvents>
  <m:SubscriptionIds><t:SubscriptionId>…</t:SubscriptionId></m:SubscriptionIds>
  <m:ConnectionTimeout>29</m:ConnectionTimeout>   <!-- minutes; 1–30 -->
</m:GetStreamingEvents>
```

The server keeps this HTTP request open. It writes a `GetStreamingEventsResponse` document each time
it has events, and a `StatusEvent` heartbeat about every minute so we can tell the connection is alive.
When the timeout ends the final message carries `ConnectionStatus` = `Closed`. We then open a new
`GetStreamingEvents` with the same subscription.

Folders: Inbox only at first. Subscribing the whole mailbox (`SubscribeToAllFolders`) is a later option,
because it multiplies the events and counts against `EwsMaxSubscriptions`.

### 6.2 A real streaming transport

The current `Transport` has a total timeout of 30 s and reads the whole body. Streaming needs its own path:

- A separate method, `Transport::stream_post(body) -> impl Stream<Item = Result<Bytes>>`, built on
  `reqwest::Response::bytes_stream` or `chunk()`. **No total timeout.** Use a read timeout of
  about 90 s (about 1.5× the heartbeat) so a half-dead connection is noticed.
- Reuse the same auth (NTLM or Basic) and proxy settings as the normal client. NTLM is a
  connection-bound handshake, so the streaming connection needs its own authenticated connection.
  **Do not share it with the request pool** (`pool_max_idle_per_host(1)` today, and a hanging GET would
  block every other call on that connection).
- An incremental XML splitter: the response is a sequence of complete `<s:Envelope>`/`<m:GetStreamingEventsResponse>`
  documents in one HTTP body. Find the end of each document, parse it with the existing `xml.rs`
  parser, and keep partial data in a buffer with a size cap (for example 1 MiB) so a bad server
  cannot grow memory.
- Parse the events we use: `NewMailEvent`, `CreatedEvent`, `ModifiedEvent`, `DeletedEvent`, `MovedEvent`,
  `StatusEvent`. Unknown events are ignored, not errors.

### 6.3 The streaming worker (`crates/app-runtime/src/stream.rs`)

A task owned by the scheduler, with its **own EWS client** (a second authenticated connection) built from the same
saved credentials.

```
loop:
  subscribe → ok? else report StreamingUnavailable(reason) and stop (polling continues)
  loop:
     open GetStreamingEvents
     on events (batched for 2 s, as Microsoft recommends): coordinator.request(Inbox)
     on StatusEvent: reset the watchdog
     on Closed / read timeout / network error: break
  back off (1 s → 2 → 4 … max 60 s), then resubscribe
```

- Events only trigger `SyncRequest::Inbox`. They never carry data into the store. This keeps the
  one write path.
- Batch events for about 2 s, because one new message produces three events (Created, NewMail,
  Modified for the folder).
- **Resubscribe after any failure.** A subscription expires after about 30 minutes without a
  connection, or the server may restart. After each reconnect, run one `Inbox` sync, because events
  could have been missed in the gap.
- `ErrorInvalidSubscription` → subscribe again. `ErrorSubscriptionNotFound` is the same. HTTP 401 → stop
  (Auth), do not retry. HTTP 5xx or a connection reset → back off.
- **Throttling guard:** if Subscribe fails with `ErrorExceededSubscriptionCount` or
  `ErrorServerBusy` or similar, mark streaming unavailable for 30 min and use polling. Never loop.
- Unsubscribe on a clean shutdown and on sign-out (best effort; the server also times it out).
- When streaming is healthy, **slow the poll** for the Inbox to every 5 min as a safety net, and keep
  the 10 min `All` poll. When it is not healthy, go back to the Phase 1 cadence. The scheduler reads a
  `StreamHealth` value (`Connected | Connecting | Unavailable(reason)`).
- Do not hold the stream open in the background to save the battery. On a laptop on battery
  with the window hidden for more than 10 min, drop to polling every 2 min and close the stream. Reopen
  on focus. (Battery state is not available on all platforms; use "hidden for 10 min" only.)

### 6.4 Mock server (`tools/mock-exchange`)

The mock must support the whole flow, so CI can test it without a real Exchange:

- `Subscribe` (streaming) returns a `SubscriptionId`.
- `GetStreamingEvents` holds the response open on an axum streaming body, writes a `StatusEvent` on a configurable
  interval (default 1 s in tests) and writes `CreatedEvent`/`NewMailEvent`/`ModifiedEvent` when
  `deliver_message` is called. It closes with `ConnectionStatus=Closed` after the timeout.
- `Unsubscribe`.
- Fault knobs for tests: reject Subscribe with a given error, drop the connection after N events, send
  an invalid subscription error, delay a heartbeat.

### 6.5 Tests (Phase 3)

- `ews`: request XML for the three operations; parsing of each event type, of `StatusEvent`, of two
  documents in one chunk, of one document split across three chunks, and of a malformed or oversized
  document (rejected with a bounded buffer).
- Streaming worker against the mock, with `tokio::time::pause`:
  - a delivered message reaches the list in under 3 s with no polling;
  - a dropped connection resubscribes and then syncs once;
  - `Closed` after the timeout reopens without a resubscribe;
  - `ErrorInvalidSubscription` resubscribes;
  - a Subscribe rejection falls back to polling and does not retry for 30 min;
  - a 401 stops without a retry loop;
  - events in a 2 s burst cause one sync.
- Scheduler: the Inbox poll interval changes with `StreamHealth`.
- The stream path never writes to the store (a test that fails if it does).
- **Live check, read-only, only with the user's explicit go-ahead:** one `Subscribe` and a 60 s
  `GetStreamingEvents` against the real server, to see whether it allows it. It sends
  no mail and changes nothing. Record the result in the PR.

Effort: L. Owner: EWS agent (6.1, 6.2, 6.4) and runtime agent (6.3), after Phase 0.

---

## 7. Phase 4 — status, settings and diagnostics

- Settings → Sync: shows the mode ("Live (streaming)", "Checking every 30 s" or "Paused"), the last sync
  time and the last error in plain words. Controls: Pause or Resume, "Sync now", and an "Update
  frequency" choice (Live, Every minute, Every 5 minutes, Manual). "Live" is hidden or disabled with a
  reason when streaming is unavailable.
- The sidebar `SyncLine` shows "Live", "Syncing…", "Offline · last synced {time}", "Paused" or an
  error with a "Try again" action.
- A small diagnostics panel (Settings → About): subscription state, last event time, last stream
  error code, poll interval. No message content and no credentials.
- Logging: one `info` line per sync (scope, duration, counts) and one per stream state change. Never
  log subjects, addresses or bodies.

Effort: S. Owner: UI agent.

---

## 8. Dispatch plan for coding agents

| Agent | Tasks | Depends on | Can run in parallel with |
|---|---|---|---|
| **A. Runtime** | Phase 0 (3.1–3.4), then 4.1 scheduler | – | B after the Phase 0 types are merged |
| **B. EWS and mock** | 6.1, 6.2, 6.4 (no runtime changes) | – | A, C |
| **C. Shell and UI** | 4.2, 4.3, Phase 2 native and UI, Phase 4 | Phase 0 event types | B |
| **D. Streaming worker** | 6.3 | A (coordinator), B | C |

Suggested order of merges: Phase 0 → Phase 1 → Phase 2 → Phase 3 → Phase 4. After Phase 1 the app
already shows new mail on its own. After Phase 2 it can tell the user. Phase 3 is an improvement
and can be dropped without losing anything.

Contract to agree before starting, so A, B and C do not collide:
1. `SyncRequest`, `SyncEvent`, `NewMailRef` and `StreamHealth` types (section 3).
2. The `mailagent://sync` payload `{ status, lastSyncedAt, changedFolders, newCount }`.
3. The `sync_action` actions: `now`, `pause`, `resume`.

Gates for every phase (same as the rest of the repo):
`cargo test --locked --workspace -- --test-threads=1`, `npm run typecheck -w apps/desktop/ui`,
`npm test -w apps/desktop/ui -- --maxWorkers=1`, `npm run check:devtools -w apps/desktop`, then a debug build and a manual check
against the mock. Phase 3 also needs the manual live check above.

---

## 9. Risks

| Risk | Mitigation |
|---|---|
| The sync lock split (3.1) touches every request path. | Do it first and alone, with the existing tests unchanged as the safety net. |
| A background loop locks the account out after a password change. | An `Auth` failure stops background syncing and shows the banner. No retries on 401. |
| Streaming is blocked by a proxy or load balancer that cuts idle connections. | The read timeout and heartbeat detect it, the worker reconnects, and after repeated short-lived connections it marks streaming unavailable and polls. |
| NTLM on a long-lived connection. | A dedicated connection and client for the stream. Verify against the real server before relying on it. |
| Server limits on subscriptions (`EwsMaxSubscriptions`). | One subscription per account, unsubscribe on exit, throttling guard in 6.3. |
| Notification spam, or a first-sync burst. | The rules in 5.1, tested as a pure function. |
| Battery and data use on laptops. | Slower background cadence, stream closed after 10 min hidden, jittered timers. |
| Events missed during a gap. | One `Inbox` sync after every reconnect. The 5 min safety poll continues while streaming. |
| Sleep and wake leave a dead socket. | Tick-gap detection and the read timeout. |

## 10. Out of scope

- Notifications for folders other than the Inbox, per-sender rules and VIP filtering.
- Mobile push (APNs/FCM). It needs a server relay and is a separate design.
- Calendar and contacts sync cadence. They should reuse the scheduler later.
- Exchange Online / OAuth. This spec assumes the current on-premises NTLM or Basic sign-in.
- Offline body prefetch and the attachment disk cache (mentioned in ADR-0005). They are separate work.

## 11. Open questions for the product owner

1. Is polling every 30 s acceptable for the first release, with streaming as a follow-up?
2. Should notifications be on by default for new installs, or only offered during onboarding?
   (This spec recommends asking once in onboarding.)
3. May the live streaming check be run against `email.bluteam.ir` when it is reachable again?
