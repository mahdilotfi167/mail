# Spec (R&D): connect to the system calendar

Status: **research and spike plan, not an implementation plan.** The answer to "can we provide
native calendar sync?" is **yes, on all three desktop platforms, with different mechanisms, and one
design question has to be decided first** (section 3). Nothing here is built yet.

Scope: a new Rust crate (`crates/system-calendar`), a small slice of `crates/app-runtime`, and the
calendar UI (`apps/desktop/ui/src/components/calendar`). Mobile is out of scope for this round.

Research basis: official Apple, Microsoft and GNOME documentation and API references, the Rust
crates named below, and **read-only probes of this machine's GNOME session** (no calendar contents
were read). Anything not proven on a real machine is labeled **unverified** and has a spike in
section 8.

---

## 1. The question, split into two features

"Native calendar sync" can mean two different things. They have different risk, different value and
different mechanisms, so the spec treats them separately.

| | **A. Read the system calendar into Mail Agent** | **B. Publish Exchange events into the system calendar** |
|---|---|---|
| What the user gets | Personal, Google, iCloud, CalDAV and other calendars show **next to** the Exchange calendar in the week/day views. The assistant can see them, so it can find free time across everything. | Meetings from the work mailbox show up in GNOME Calendar, Apple Calendar or Windows Calendar and trigger the OS's own reminders. |
| Data direction | OS → app (read), optional write-back | app → OS (write) |
| Fits "private" Exchange | Yes. Nothing leaves the machine. | Yes, but it **copies work data into another store** (section 6). |
| Rough value | **High.** Solves "I have two calendars and double-book myself". | Medium. Nice, but the OS already offers its own Exchange sync on macOS and Windows. |
| Rough effort | M per platform | S once A exists |

**Recommendation:** build **A first, read-only**. Treat **B** as an opt-in follow-up. Do not build
two-way sync between the Exchange calendar and the system calendar (section 7).

---

## 2. What is true today (verified in code)

| Fact | Where |
|---|---|
| The calendar is Exchange-only. `CalendarService` lists, creates, updates and soft-deletes events over EWS (`FindItem` with a calendar view, `CreateItem`, `UpdateItem`, `SoftDelete`). | `crates/app-runtime/src/calendar.rs` |
| Events are **not stored locally**. There is no `events` table in the schema even though ADR-0005 lists one. Each view change asks Exchange again. | `crates/store/src/migrations.rs` |
| The UI contract is already source-agnostic: `CalendarEvent { id, calendarId, title, start, end, allDay?, location?, attendees?, notes?, onlineUrl?, response?, … }` and a `calendars[]` list in bootstrap. | `presentation.rs`, `api/types.ts` |
| Today's range limit: one request returns at most `CALENDAR_PAGE_SIZE` events, a wider range fails with `RangeTooLarge`. Recurring events are **expanded by the server** (calendar view), so the app never parses recurrence rules. | `calendar.rs` |
| Exchange does not give the app a stable cross-system UID: the EWS client has no `UID` or `iCalUid` field. This matters for de-duplication (section 6). | `crates/ews/src/types.rs` |
| `tauri-plugin-opener` and `-dialog` exist. No macOS or Windows specific code exists anywhere, and no `#[cfg(target_os)]` in the shell. CI builds Linux only. The release workflow builds Linux, Windows and macOS unsigned. | repo grep, `.github/workflows` |
| `zbus 5.13` is already in the lockfile (pulled in by `keyring`'s Secret Service backend). It is a transitive dependency, not a direct one. | `Cargo.lock` |

Consequence: the data model needs **one new idea**, an event *source*, and then each platform
supplies a reader behind it.

---

## 3. The design question to decide first: where do outside events live?

| Option | How | Pros | Cons |
|---|---|---|---|
| **1. Live read (recommended for v1)** | For a visible range, ask each source (Exchange, system) in parallel, merge in the runtime, return one list. Nothing from the system calendar is stored. | No copy of private data in our encrypted DB. No staleness or conflict bugs. Matches how Exchange events work today. Works on day one. | Slower week view if a source is slow (mitigated with a short timeout and "loading from X"). No offline search of system events. |
| 2. Mirror into SQLite | Sync system events into an `events` table with delta tokens. | Fast, searchable, offline, usable by the agent's local tools. | Needs the missing `events` table, change tracking per platform, and encrypted storage of data the user did not give us. Much more code. |

Decision for v1: **option 1**, with a `CalendarSource` trait so that option 2 can be added later
without changing the UI. If the agent later needs a "find free time across all calendars" tool,
that tool can call the same live merge (a free/busy query is cheap).

The runtime shape:

```rust
trait CalendarSource: Send + Sync {
    fn id(&self) -> &str;                          // "exchange", "system"
    async fn calendars(&self) -> Result<Vec<SourceCalendar>>;
    async fn events(&self, calendar_ids: &[String], from: Zoned, to: Zoned) -> Result<Vec<SourceEvent>>;
    fn capabilities(&self) -> Capabilities;        // read_only, can_write, can_watch
    async fn watch(&self) -> Option<BoxStream<'static, ChangeHint>>; // "something changed, refetch"
}
```

`ExchangeCalendar` wraps the existing `CalendarService`. `SystemCalendar` is new and platform
specific (section 4). Ids are namespaced: `exchange:<id>` and `system:<calendar-uid>/<event-uid>`,
so a system event can never be mistaken for an Exchange one and a write is never routed to the
wrong store.

---

## 4. Platform research

### 4.1 Summary

| | **Linux (GNOME and others with EDS)** | **macOS** | **Windows** |
|---|---|---|---|
| API | **Evolution Data Server (EDS)** over D-Bus | **EventKit** (`EKEventStore`) | **WinRT `Windows.ApplicationModel.Appointments`** (`AppointmentStore`) |
| Who owns the accounts | GNOME Online Accounts (Google, Microsoft 365, Nextcloud, …), Evolution, plus local and CalDAV sources | System Settings → Internet Accounts (iCloud, Google, Exchange, CalDAV, subscribed feeds) | Windows Settings → Accounts, the Mail and Calendar accounts |
| Credentials needed by us | **None.** EDS holds the tokens. | **None.** | **None.** |
| Permission model | None for the user session bus. | **TCC prompt** "Calendars", needs `NSCalendarsFullAccessUsageDescription` in `Info.plist`. A bundle is required for the prompt. | App capability `appointmentsSystem` is **restricted**: unpackaged desktop apps have limited reliable access (unverified, spike W1). |
| Read | Yes | Yes (full access since macOS 14) | Yes (read-only for most apps) |
| Write | Yes (to writable sources) | Yes | Yes, through the store, or `ShowAddAppointmentAsync` (opens the system UI) |
| Change notification | D-Bus view signals (`ObjectsAdded/Modified/Removed`) | `EKEventStoreChangedNotification` | `AppointmentStore.StoreChanged` |
| Recurrence expansion | **Not by D-Bus.** The server returns the master and exceptions as iCalendar, expansion is the client's job (libecal does it). | **Done by EventKit** (`events(matching:)` returns occurrences). | **Done by the store** (`FindAppointmentsAsync` returns instances). |
| Rust story | `zbus` (pure Rust) plus an iCalendar parser, or a small helper using `libecal` | `objc2-event-kit` (low level, maintained by the objc2 project) or the `eventkit` crate (safe wrapper, links a Swift bridge) | `windows` crate (`windows::ApplicationModel::Appointments`), official Microsoft bindings |
| Mobile | – | iOS has EventKit too, same code | Android needs a separate `CalendarContract` plugin |

### 4.2 Linux: Evolution Data Server

What I verified on this machine (GNOME 46 on Wayland, `evolution-data-server 3.52.3`), read-only:

- `org.gnome.evolution.dataserver.Sources5` exposes `SourceManager` as a standard D-Bus
  `ObjectManager`. `GetManagedObjects` returned **18** source objects, including **2 calendar
  sources** (one `local` backend, one `contacts` backend for birthdays) and 2 task/memo lists. I
  counted them and read their backend names. I did **not** read titles or events.
- `org.gnome.evolution.dataserver.Calendar8` has a `CalendarFactory` with `OpenCalendar(s) → (s, s)`,
  and all of Sources5, Calendar8, AddressBook10 and UserPrompter0 are **D-Bus activatable**: they
  start on first use, so an app does not need Evolution to be running. `evolution-alarm-notify` and
  `goa-daemon` were running.
- The `evolution-ews` backend is **not installed** on this machine, and no Online Account is
  configured. So the **real value case, a Microsoft 365 or Google account added in GNOME Settings
  → Online Accounts, was not testable here.** It needs a second machine or a throwaway account.
  Spike L2.

Reading events (the documented path):

1. `Sources5` → list sources, keep those with a `[Calendar]` section, read `UID`, `DisplayName`,
   `BackendName`, `Color` and `ReadOnly` from the key file in the `Data` property. Skip the
   `contacts` backend (birthdays) unless the user wants it, and skip disabled sources.
2. `Calendar8.CalendarFactory.OpenCalendar(source_uid)` → `(object_path, bus_name)` of a per-source
   `Calendar` object.
3. Open a **`CalendarView`** with an S-expression query for the date range, for example
   `(occur-in-time-range? (make-time "20261201T000000Z") (make-time "20261231T000000Z") "Asia/Tehran")`.
4. The view streams iCalendar components (`ObjectsAdded`, `ObjectsModified`, `ObjectsRemoved`) and
   we parse them. **Recurring events come back as the master plus exceptions**, so we must expand
   `RRULE`, `RDATE`, `EXDATE` and `RECURRENCE-ID` ourselves, honoring `TZID`. This is the largest
   piece of Linux work (section 4.5).
5. Cleanup: close the view, and close the calendar if we opened it.

Two alternatives were considered and rejected for v1:

- **Link `libecal` / `libedataserver` (C, via GObject introspection or `gtk-rs`).** It expands
  recurrences for us (`e_cal_client_generate_instances_sync`). But it adds a system C dependency
  that the release build and CI do not have, and it breaks the "one self-contained binary" goal on
  every distro. Keep it as the **fallback** if the pure-D-Bus recurrence code proves too fragile
  (spike L3).
- **Akonadi / KDE.** A separate protocol and store. Not planned, but KDE users usually have EDS
  sources too through `kalendarac` only if they use Evolution, so a KDE-only desktop will report
  "no system calendar service". Say so honestly in the UI.

UI states on Linux: `Available` (EDS reachable), `NoService` (not installed or not activatable),
`NoCalendars` (reachable but no calendar sources).

### 4.3 macOS: EventKit

- `EKEventStore.requestFullAccessToEvents` (macOS 14+) shows the system prompt the first time and
  remembers the answer. On macOS 13 and earlier use the legacy `requestAccess(to:)`. A **bundled
  app with `NSCalendarsFullAccessUsageDescription`** is required, otherwise the call fails silently
  or the process is killed. Tauri merges an `Info.plist` into the bundle, and the FocalPlanner
  project documents doing exactly this for EventKit.
- Authorization is system-wide and persists, so a store can be created per call. `EKEventStore` is
  **not `Send`**, so every call runs in `spawn_blocking` on a dedicated thread (the same pattern
  FocalPlanner uses).
- Read: `events(matching: predicate(withStart:end:calendars:))` returns **expanded occurrences**
  with `eventIdentifier`, `calendarItemExternalIdentifier` (the CalDAV/iCal UID, stable across
  devices), `title`, `startDate`, `endDate`, `isAllDay`, `location`, `notes`, `url`, `attendees`,
  `status` and the calendar's `color` and `allowsContentModifications`.
- Change tracking: observe `EKEventStoreChangedNotification`, and treat it as "refetch the visible
  range". It has no payload.
- Rust options: `objc2-event-kit` (bindings, `unsafe`-heavy, no Swift runtime) or the `eventkit`
  crate (safe API, links a Swift bridge, which requires an `-rpath` build-script workaround for the
  Swift runtime, per FocalPlanner). **Prefer `objc2-event-kit`** to avoid a Swift toolchain in our
  build. Spike M1 proves it.
- Exchange accounts added to macOS Internet Accounts already appear here, so on a Mac the user may
  see the **same Exchange events twice** (ours and the OS's). Section 6 handles that.
- macOS 14 introduced "write-only" and "full" access levels. We need **full** for reading, and say
  so in the prompt text.

### 4.4 Windows: Appointments API

- `AppointmentManager.RequestStoreAsync(AppointmentStoreAccessType)` returns an `AppointmentStore`.
  `FindAppointmentsAsync(rangeStart, rangeLength)` returns expanded instances.
  `StoreChanged` signals changes. Rust bindings: the official `windows` crate with the
  `ApplicationModel_Appointments` feature.
- **The risk is access.** The manifest capability is `appointmentsSystem`, which is a **restricted
  capability** and, for unpackaged Win32 apps, the store API may return nothing or `AccessDenied`
  without package identity. I could not verify this (no Windows machine here, and the documentation
  does not settle the unpackaged case). **Spike W1 decides whether Windows is viable** before any
  Windows code is written.
- Fallbacks if W1 fails, in order of preference:
  1. Package identity through a **sparse MSIX package** (an unpackaged app granted identity), which
     Tauri does not support out of the box. This is real work.
  2. Read the user's **Outlook COM** model when classic Outlook is installed (it often is in
     Exchange shops). Brittle, and being retired.
  3. **No system calendar on Windows in v1.** Offer ICS file import and a read-only "Add ICS/CalDAV
     URL" source instead (section 4.6).

### 4.5 Shared work: iCalendar parsing and recurrence (Linux, and the ICS fallback)

macOS and Windows hand us expanded occurrences. Linux and the ICS fallback hand us raw iCalendar,
so we need a small, well-tested component:

- Parse `VEVENT`: `UID`, `SUMMARY`, `DTSTART`, `DTEND` or `DURATION`, `RRULE`, `RDATE`, `EXDATE`,
  `RECURRENCE-ID`, `STATUS`, `TRANSP`, `LOCATION`, `DESCRIPTION`, `ORGANIZER`, `ATTENDEE`,
  `URL`, `X-…` for online meeting links (`X-GOOGLE-CONFERENCE`, `X-MICROSOFT-SKYPETEAMSMEETINGURL`).
- Time zones: `TZID` plus `VTIMEZONE`, and the IANA zone database. Floating times and `VALUE=DATE`
  (all-day). DST edges. **Persian (Jalali) calendar display is the UI's job, not storage's**: store
  Gregorian instants, as the rest of the app does.
- Expansion over a requested window with `EXDATE`, `RECURRENCE-ID` overrides and `COUNT/UNTIL`
  limits and a hard cap on instances (a malicious `RRULE:FREQ=SECONDLY` must not hang the app).
- Crates (none are in the lockfile today, so each needs a network fetch and a build check): `icalendar`
  or `ical` for parsing, `rrule` for expansion, `jiff` or `chrono-tz` for zones. Spike L3 picks the
  set and benchmarks it with a nasty corpus (the RFC 5545 examples, Google and Outlook exports,
  Persian-language event text, DST transitions in `Asia/Tehran`, `Europe/Berlin`,
  `America/New_York`).
- Treat every field as **untrusted input**: system calendars contain invitations from strangers. The
  description goes through `mail-agent-sanitize`, and URLs are validated the same way as mail links.

### 4.6 Not OS-specific: URL and file sources (cheap, valuable, works everywhere)

A **read-only ICS subscription** ("Add calendar from URL or file") works on every platform, needs
no OS permission and no platform code. It covers Google's "secret address", Outlook.com published
calendars, public holiday feeds (including Iranian and Persian calendars), and `.ics` files. It
shares the iCalendar component from 4.5 and is the **best first spike** because it proves the whole
pipeline (source trait, merge, UI) before any platform API.

CalDAV (Nextcloud, iCloud, Fastmail) is a possible later source: it needs credentials, so it
becomes an account type, not a system integration. Out of scope here.

---

## 5. Product and UI behavior

### 5.1 Setup

- Settings → **Calendar** → a new **"Other calendars"** section, off by default.
  - Linux: "Show calendars from this computer" (lists GNOME/Evolution calendars with their colors).
  - macOS: "Show calendars from the Calendar app", with a "Grant access" button that triggers the
    system prompt, and a link to System Settings if denied.
  - Windows: only after spike W1.
  - Everywhere: "Add calendar from URL or file".
- A checklist per calendar (shown, color, read-only badge). Names and colors come from the OS, and
  the user can override the color locally.
- Nothing is requested or read until the user turns it on. The first read triggers the OS prompt in
  context, with our own explanation first ("Mail Agent will read your calendars on this Mac. It
  does not change them.").

### 5.2 Display

- Events from other sources use the **source calendar's color**, a small source glyph (`Laptop`
  for system, `Link` for subscription), and the calendar name in the event popover.
- **Read-only by default.** Selecting a system event shows its details and "Open in {Calendar app}"
  (opens the OS app through the opener), not an editor. A "can edit" source can be allowed later.
- Overlap and double-booking: events from all shown calendars share the same time grid. The
  existing busy/free logic treats a system event as busy unless it is marked `TRANSPARENT` or
  declined.
- Persian calendar, RTL and digits follow the existing `calendar`, `digits` and `language`
  settings. Titles use per-text direction (`detectDirection`).
- Performance: sources are fetched **in parallel** with a 2 second budget for the system source. The
  grid renders Exchange events immediately and adds the others when they arrive, with a quiet
  "loading Calendar app…" chip, and "couldn't read {source}" (not a blocking error) on failure.
- Cache: keep the last result per (source, range) in memory only, for instant redraws while
  scrolling between weeks. Never write system events to disk in v1.

### 5.3 The assistant

- **Read:** a `calendar_free_busy` style tool can ask the live merge for busy intervals across all
  shown calendars. By default it returns **times only**, not titles, descriptions or attendees, to
  keep private events out of model prompts. Titles for system events are included only if the user
  enables "Let the assistant read titles from other calendars".
- **Write:** the assistant never writes to a system calendar. Creating a meeting still goes to
  Exchange, through the approval flow that exists today.
- The "hide secrets" rule from the AI providers spec applies to anything that does reach a model.

---

## 6. Feature B: publishing Exchange events to the system calendar (optional, later)

Do this only if A ships and users ask. It is a **write** into a store the user shares with other
apps, so the bar is higher.

- **Why it may be unnecessary:** on macOS and Windows the OS can already sync the same Exchange
  account into its own Calendar app. On Linux, Evolution's EWS backend can do the same. B mainly
  helps people who do not want to add the account to the OS.
- **What it would do:** create a dedicated local calendar named "Mail Agent (Exchange)" and mirror
  events into it **one way**, Exchange → system, with a stable key `exchange:<itemId>` stored in the
  event's UID or an `X-` property so re-sync updates in place instead of duplicating. Read-only for
  the user (edits in the OS app would be overwritten, and the UI says so).
- **Privacy:** copying work meetings into a personal store (which may sync to Google or iCloud
  because the user chose that calendar) is a **data-leak vector**. Rules: a dedicated **local-only**
  calendar (EventKit `EKSourceType.local`, EDS `local` backend, Windows `Create…Calendar` in the
  local account), never an existing synced calendar, a clear first-run warning, a per-calendar
  switch, a "remove everything" button, and private/confidential events published as "Busy" only.
- **Deduplication when A and B are both on, or the OS also syncs Exchange:** match on a normalized
  key `(iCalUID or EWS UID, start)` and fall back to `(normalized title, start, end, organizer)`. Hide
  the **system copy** of an event that matches an Exchange event, and show a one-line note in the
  popover ("Also in Calendar app"). This needs the EWS `calendar:UID` field added to
  `crates/ews` (it is not requested today).

---

## 7. What we will not do

- **Two-way sync between Exchange and the system calendar.** It creates conflicts, ordering bugs and
  silent data loss. The Exchange calendar stays the source of truth for work events.
- **Edit system events from inside Mail Agent in v1.** Reading is the value. Editing needs per-store
  capability checks, conflict handling and organizer rules.
- **Install or require Evolution, or link GNOME libraries**, unless spike L3 forces the libecal
  fallback.
- **Store system calendar events in the mailbox database.** Not without a separate privacy decision.
- **Ask for credentials.** The whole point of the OS route is that it already has them.

---

## 8. Spikes (R&D plan), in order

Each spike has a pass condition and a fallback, like the R1 to R7 gates in PLAN-platform.

| # | Spike | Needs | Pass | If it fails |
|---|---|---|---|---|
| **S0** | **ICS source end to end.** `CalendarSource` trait, `IcsSource` (file or URL), the iCalendar parser and recurrence expansion, merge into the existing week view, in the mock. | Network for 2 to 3 crates (build is offline) | An RFC 5545 corpus plus real Google and Outlook exports render correctly, DST and `EXDATE` right, a `FREQ=SECONDLY` bomb is capped | Pick a different parser. This is required groundwork for Linux anyway. |
| **L1** | **EDS source and calendar listing over `zbus`** on this machine. | This laptop. Read names and colors only after the user agrees. | Lists the 2 calendar sources with the right color and read-only flag. Works when Evolution is not running (D-Bus activation). | Use `busctl`-style raw D-Bus calls, or the libecal fallback. |
| **L2** | **A real synced account** (Google or Microsoft 365 added through GNOME Online Accounts, or Evolution with `evolution-ews`). | A second machine or a throwaway account, and the owner's consent | Events from the remote account arrive through the same API and keep updating | Document Linux support as "local and file calendars only". |
| **L3** | **Recurrence over D-Bus.** Read a recurring series with exceptions through a `CalendarView` and expand it ourselves. Compare against `libecal` results for 50 hand-built series. | L1 | 100% match on the corpus | Use `libecal` through a tiny helper process (system dependency, Linux only). |
| **M1** | **EventKit through `objc2-event-kit`** in a Tauri bundle: prompt, list calendars, range query, change notification. | A Mac and a signed or ad-hoc-signed bundle | The prompt appears once, a range query returns expanded occurrences with UIDs, the change notification fires | Try the `eventkit` crate with the Swift bridge. |
| **M2** | **Duplicate Exchange events on a Mac** that already syncs the account. | M1 and a Mac with Exchange in Internet Accounts | The dedupe key (section 6) hides the system copy with no false positives on a week of real events | Show a "hide calendars from account X" switch instead of automatic matching. |
| **W1** | **Appointments API from an unpackaged Tauri app.** | A Windows 11 machine | `RequestStoreAsync` returns a store and a range query returns events | Sparse package identity, or ICS-only on Windows. **Decide this before any Windows code.** |
| **W2** | `StoreChanged` and expanded instances behave | W1 | Matches the Calendar app | Poll every 60 seconds. |

Recommended order: **S0 → L1 → L3 → M1 → W1**, then L2, M2, W2. S0 and L1 can start immediately.
Nothing here needs the owner's mailbox or the live Exchange server.

---

## 9. Implementation phases (after the spikes)

| Phase | Result | Depends on |
|---|---|---|
| **0. Source seam** | `CalendarSource` trait, `ExchangeCalendar` adapter, merge in the runtime, namespaced ids, `calendars[]` from several sources, UI shows source color and a read-only popover. No new data yet. | – |
| **1. ICS subscriptions** | The iCalendar component, `IcsSource`, "Add from URL or file", refresh rules (ETag/`If-Modified-Since`, 15 minute minimum). | S0, Phase 0 |
| **2. Linux system calendar** | `crates/system-calendar` `eds` module, activation-aware availability states, change hints from view signals. | L1, L3, Phase 0 |
| **3. macOS system calendar** | `eventkit` module, permission flow, `Info.plist`, notification-based refresh. | M1, Phase 0 |
| **4. Windows system calendar** | `appointments` module. **Only if W1 passes.** | W1, Phase 0 |
| **5. Assistant free/busy tool** | `calendar_free_busy` (times only), title opt-in. | Phase 0, the AI spec |
| **6. Publish to system (optional)** | Feature B (section 6). | Phases 0 to 3, EWS `UID` |

Phases 2 to 4 are independent per platform and can run in parallel. Each platform module is behind
`#[cfg(target_os = …)]` and feature-gated, so a Linux build never needs Apple or Windows crates.

CI: the Linux module can be tested with a **fake EDS on a private D-Bus** (a `dbus-daemon` started in
the test with a stub service, like the mock-exchange pattern). macOS and Windows need their own
runners (`macos-latest`, `windows-latest` are already in `release.yml`, but `ci.yml` is Linux only).
Adding them is part of Phases 3 and 4.

---

## 10. Risks

| Risk | Mitigation |
|---|---|
| **Windows access is not available to unpackaged apps.** | Spike W1 first, with ICS-only as the planned fallback. |
| **Recurrence correctness on Linux** (DST, exceptions, `COUNT`, `UNTIL`, floating times). | A corpus, a comparison against `libecal`, a hard instance cap, and the helper-process fallback. |
| **Permission denied or revoked** (macOS TCC). | Explicit state in the UI, a "Open System Settings" link, never an endless prompt. |
| **Private events leak into model prompts or logs.** | Times-only free/busy by default, titles opt-in, secrets rule applies, audit logs record counts only. |
| **Duplicate meetings** on a Mac or Linux box that also syncs Exchange. | The dedupe key, a per-calendar "hide" switch, and EWS `UID` support. |
| **Slow or hung source blocks the week view.** | Parallel fetch, 2 second budget, per-source timeout, Exchange renders first. |
| **Adds heavy platform crates to every build.** | `cfg(target_os)` plus Cargo features, and an offline-build check in each phase (the build here is offline). |
| **No EDS, no calendars, or a KDE-only desktop.** | The three explicit availability states and an honest message. ICS stays available. |
| **Malicious invitations in a system calendar** (huge `RRULE`, script in `DESCRIPTION`, link spoofing). | Input caps, sanitize through `mail-agent-sanitize`, link handling through the existing validated opener. |
| **Scope creep into two-way sync.** | Section 7 is a decision, not a suggestion. |

---

## 11. New dependencies (network needed; the build is offline today)

| Need | Candidates | Platforms |
|---|---|---|
| iCalendar parse | `icalendar` or `ical` | all |
| Recurrence expansion | `rrule` | all |
| Time zones | `jiff` (or `chrono-tz`) | all |
| D-Bus | `zbus` (already in the lockfile, make it a direct dependency) | Linux |
| EventKit | `objc2`, `objc2-event-kit`, `objc2-foundation`, `block2` | macOS |
| Appointments | `windows` with the `ApplicationModel_Appointments` and `Foundation` features | Windows |

Each crate is checked for license, maintenance, `unsafe` surface and offline-build behavior in the
spike that first uses it. None is added speculatively.

---

## 12. Open questions for the product owner

1. Is **A (read the system calendar)** the right target, or did you mean **B (push work meetings
   into the OS calendar)**? Recommendation: A first. B only on request.
2. Which platforms matter **first**? You are on GNOME, so Linux is testable now. Do you have a Mac
   and a Windows machine for spikes M1 and W1?
3. Is **read-only** acceptable for v1, with "Open in Calendar app" for edits?
4. Should the **assistant** see titles from personal calendars, or only busy/free times?
   (Recommended: times only by default.)
5. May the Linux spike read calendar **names and colors** from your GNOME session? (It will not read
   event contents. I only counted sources so far.)
6. Do you want **ICS subscriptions** (Google "secret address", holiday feeds) in the first release
   even before any system integration? They work everywhere, so they are the cheapest win.
