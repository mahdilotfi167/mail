# Spec: send later and scheduled send

Status: proposal, not started. Written to be split between coding agents.

Scope: the composer and mail views in `apps/desktop/ui`, the runtime (`crates/app-runtime`), the EWS
client (`crates/ews`), the store (`crates/store`) and the mock server (`tools/mock-exchange`).

Goal: the user writes a message now and chooses when it is delivered. The message goes out at that
time even if the app is closed, and the user can see, change and cancel what is waiting.

---

## 1. What is true today (verified in code)

| Fact | Where |
|---|---|
| The Send split button has a "Send later…" item. It only shows a toast with its own label. Nothing is scheduled. | `ui/src/components/composer/composer.tsx` (`DropdownMenuItem`) |
| "Send later…" already has a Persian string. DESIGN.md describes it as a date-time picker. | `ui/src/i18n/dictionary.ts`, `DESIGN.md` §footer |
| `ComposerDraft` has no schedule field, and it is `deny_unknown_fields`. A new field must be added on both sides. | `crates/app-runtime/src/composer.rs`, `ui/src/api/types.ts` |
| Send is one attempt, never retried. New message: `CreateItem(SendAndSaveCopy)`. Saved draft: `UpdateItem`, then `SendItem` with a saved copy. An ambiguous failure blocks a blind second send. | `composer.rs` (`send`), `writes.rs` |
| `NewMessage` has subject, body, recipients, importance and categories. It has no extended properties, and the EWS client has none anywhere. | `crates/ews/src/types.rs`, `request.rs` |
| The runtime reply to a send always says `undoSeconds: 0`. The "Undo" in the UI toast does nothing but show another toast. Undo send is not real today. | `lib.rs` (`Request::SendMessage`), `composer.tsx` (`send`) |
| Drafts are autosaved after 900 ms, and a draft with an id is updated in place before it is sent. | `composer.tsx`, `composer.rs` |
| Composer sends reject attachments, replies and forwards. A scheduled send inherits those limits. | `composer.rs` (`validate`) |
| The store has an `outbox` table for queued writes (pending, in flight, retry with a due time). Nothing in the runtime drains it for sends. | `crates/store`, `store/tests/store.rs` |
| The mock server handles `CreateItem`/`SendItem` dispositions. It ignores extended properties and has no notion of a delivery time. | `tools/mock-exchange/src/server.rs` |
| Sync reads a fixed item shape. It does not request extended properties, and the Drafts folder is flagged only by name (`is_drafts_folder`). | `crates/app-runtime/src/sync.rs` |

---

## 2. Decisions

1. **The server holds the message, not the app.** A scheduled message must leave on time with the app
   closed or the laptop asleep. Exchange supports this through the MAPI property
   `PidTagDeferredSendTime` (`0x3FEF`, type `SystemTime`) set on the message before it is submitted.
   A client-side timer is rejected as the main design.
2. **Prove the server behaviour before building the UI.** Sources disagree about what a server does
   with a deferred message: Microsoft's page says the message sits in Outbox and a copy reaches Sent
   Items after delivery. Reports for Exchange 2019 and Exchange Online say it waits in Drafts and
   moves to Sent Items at delivery, and one report says it appears in Sent Items at once and is never
   delivered when `SavedItemFolderId` is set. Section 4 is a mandatory spike that settles this for
   `email.bluteam.ir`. The rest of this spec describes what to build once the spike passes.
3. **No client-side fallback in v1.** If the spike shows the server does not honour the property, the
   "Send later…" item is hidden, not faked. A fallback (the app sends at the time) is a different
   feature with a different promise and needs its own decision.
4. **Never retry a write.** Scheduling follows the same rule as sending: one attempt. An ambiguous
   result is reconciled through sync before the UI offers the action again. A message the server
   might already hold must not be scheduled a second time.
5. **Online only.** Scheduling needs the server's answer. Offline, the item is disabled with a
   reason. It does not queue.
6. **Time is stored and sent in UTC.** The picker works in the user's chosen calendar and zone and
   converts once, at the edge. The server zone is Tehran (UTC+03:30), which is not a whole-hour
   offset, so no code may assume one.
7. **One source of truth for "scheduled".** A message is scheduled when it carries a future deferred
   time and has not been delivered. The app derives that from synced items, not from a separate list
   it keeps.

---

## 3. Phase 0: groundwork that is also useful alone

### 3.1 EWS: extended properties

In `crates/ews`:

- Add `extended: Vec<ExtendedProperty>` to `NewMessage` and `ItemChange`. A property is a tag, a
  type and a value. Start with `SystemTime` only.
- `request.rs`: write `<t:ExtendedProperty><t:ExtendedFieldURI PropertyTag="16367"
  PropertyType="SystemTime"/><t:Value>2026-12-20T05:30:00.000Z</t:Value></t:ExtendedProperty>`.
  Send an explicit `Z` (a typed UTC value). One report shows a value without a zone behaving
  differently. In a `CreateItem` the element goes inside `<t:Message>`, after the body.
- Do **not** pass `SavedItemFolderId` for a deferred send. One report shows that this changes where
  the message lands. Whether the server cares is decided in the spike.
- `UpdateItem`: `SetItemField` and `DeleteItemField` with `ExtendedFieldURI`, for rescheduling and
  for cancelling.
- Parse: `GetItem` and `SyncFolderItems` shapes accept `AdditionalProperties` with the same URI.
  Read the value back into `Item` as `deferred_send_at: Option<String>`.
- Unit tests for the request XML, for the update variants and for parsing a response with and without
  the property.

### 3.2 Server clock

The deferred time is compared with the **server's** clock. If the device clock is wrong, "in 1 hour"
becomes the wrong moment.

- Keep the offset between the device and the server, taken from the `Date` header of any EWS
  response, in memory per account.
- The runtime exposes `serverNow`. The picker and the validation use it, not `Date.now()`.
- If the offset is more than 2 minutes, show a notice in the picker ("Your computer's clock differs
  from the server's by about N minutes"). Do not block.

### 3.3 Mock server

In `tools/mock-exchange`:

- Accept the extended property on `CreateItem` and `UpdateItem`, and return it when requested.
- A message with a future deferred time is created in **the folder the spike found**, not delivered,
  and not copied to Sent Items. A test hook, `advance_clock(duration)`, delivers due messages: it
  moves the message to Sent Items and places a copy in each recipient's Inbox.
- Fault knobs: reject the property with an error, ignore the property (deliver at once), and
  deliver but drop the stored time.

Effort: M. Owner: EWS agent. Depends on nothing.

---

## 4. Phase 1: live spike (read this before Phase 2)

Real mail, so it needs the operator's explicit go-ahead. Only me.lotfi and a.sedighi take part. Every
subject carries a run marker from `docs/e2e/runbooks/safety.md`, and every step goes in the ledger. Use
a throwaway test program or script, not the app, so a bug here cannot touch the app's store. Never
point a second process at the real data directory.

Questions, each answered with a short note and the raw request and response (secrets removed):

| # | Question | How |
|---|---|---|
| S1 | Does the server accept `0x3FEF` on `CreateItem(SendAndSaveCopy)` with no `SavedItemFolderId`? | Send one message to a.sedighi due in 10 minutes |
| S2 | Where does the waiting message sit: Drafts, Outbox, Sent Items or elsewhere? Does it show in Sent Items at once? | List the folders through EWS and through Outlook on the web, minute by minute |
| S3 | Does it arrive at the due time, and how late? | Record the arrival time in a.sedighi's mailbox. Repeat 3 times |
| S4 | After delivery, where is the sender's copy, and is it unique? | Look in Sent Items and the original folder |
| S5 | Does `SendItem` on a saved draft honour the property set earlier by `UpdateItem`? | Draft, update, send, observe |
| S6 | Can the waiting message be cancelled by `DeleteItemField` on the property, by `DeleteItem`, or both, and does it then stay un-sent? | One message each, then wait past the due time |
| S7 | Can the time be changed by `SetItemField`, and does the new time win? | Move a due time earlier and later |
| S8 | What does Outlook on the web show for it (a "Scheduled" label, a draft with a time, nothing)? | Look in B |
| S9 | Is a time in the past delivered at once, or kept? Is there a maximum lead time? | One message at 1 minute in the past. One at +1 year. If the server refuses, record the error text |
| S10 | Does `SyncFolderItems` report the waiting item and its time as `AdditionalProperties`, and how does a change show up (create, update, delete, move)? | Run a sync before and after each step |
| S11 | Does a message scheduled in the app appear in Outlook on the web as the same kind of object as one scheduled there, and the reverse? | Schedule in B with the web UI, then read it by EWS |

Output: a section appended to this file ("Spike results") and a decision for each of the three
possible outcomes:

- **Honoured, held in Drafts or Outbox, delivered on time:** continue with Phase 2.
- **Honoured but held in Sent Items:** the list in Phase 3 reads Sent Items. Cancel and reschedule may
  not be possible. Reduce the scope to "schedule" only and say so in the UI.
- **Not honoured, or delivered at once:** stop. Hide the menu item and close this spec. Fallback is a
  separate decision (see 2.3).

Effort: S. Owner: one agent with the operator present.

---

## 5. Phase 2: scheduling from the composer

### 5.1 Types and runtime

- `ComposerDraft` gets `scheduledFor: string | null` (ISO 8601 UTC) on both sides.
- `validate_for_send`: `scheduledFor` must parse, be at least **60 seconds after server now**, and be
  within the server's limit found in S9 (use 1 year until known). Error codes, not free text, so the UI
  can translate them: `ScheduleInPast`, `ScheduleTooFar`, `ScheduleInvalid`.
- New request `ScheduleMessage { draft }` next to `SendMessage`, so the two paths cannot be confused.
  It never sends in the same call.
  - New message: `CreateItem(SendAndSaveCopy)` with the property.
  - Saved draft: `UpdateItem` adds the property and the other fields, then `SendItem`, one attempt each.
    An ambiguous result at either step stops there and reports the stage, exactly as send does.
- The reply: `{messageId, scheduledFor, needsReconcile}`. There is no `undoSeconds`.
- After the write, ask for a full sync, the same as send does today.
- The runtime refuses `ScheduleMessage` when the account is offline.

### 5.2 UI

- Replace the toast in the Send menu with a **Schedule send** dialog:
  - Presets: *Later today* (the first of 17:00 or 19:00 that is at least one hour away), *Tomorrow
    morning* (08:00), *Monday morning* (08:00, only shown if it is not the next day), and a custom
    date and time.
  - The custom picker follows the app's calendar setting (Gregorian or Persian), the digit setting
    and the language direction. It shows the zone name and the offset it is using.
  - It shows the result in plain words: "Will be sent Tuesday 16 December at 08:00 (Tehran)". It
    shows the same time in the recipient's zone only if that is known. It does not guess.
  - Disabled with a reason when offline, when the server did not pass the spike, or when the message
    has attachments, a reply or a forward (the same limits as send).
- The pre-send checks (empty subject, forgotten attachment, external recipients) run first, exactly
  as for Send.
- The primary button reads *Schedule*. After success: close the composer and show a toast "Scheduled
  for …" with a **View** action that opens the Scheduled list. **No Undo** (it was never real here).
- Command palette and keyboard: a `send-later` action (not bound by default; the palette finds it).
  Add it to the keyboard map so it appears in the shortcut help.
- Use only design tokens and logical properties (the repo lint rejects raw hex, physical sides and
  arbitrary sizes). The picker must work with the keyboard alone.
- Strings go through `t()` with Persian entries in `i18n/dictionary.ts`, including the plural forms.

### 5.3 Mock UI transport

`ui/src/api/mock.ts` implements `scheduleMessage` with a visible fake clock so UI tests and the demo
mode work without a server.

Effort: M. Owner: runtime agent (5.1) and UI agent (5.2, 5.3), after Phase 0 and the spike.

---

## 6. Phase 3: the Scheduled list, edit and cancel

### 6.1 Seeing what is waiting

- Store: `items.deferred_send_at` (nullable, unix millis) with a migration. The sync shape asks for the
  property and fills the column. Items without it keep `NULL`.
- A **Scheduled** entry appears in the sidebar below Drafts. It is a virtual list, not a server
  folder: items whose `deferred_send_at` is in the future and which sit where the spike says they
  wait. It shows a count, hides itself at zero, and lists rows with the send time in place of the
  received time.
- Rows show: recipients, subject, "Sends Tue 08:00" (relative when under 24 h), and a clock icon. The
  row's accessible name states that it is scheduled and when.
- A scheduled message does **not** appear in Sent Items or in unread counts, and Drafts does not show
  it twice. After delivery the item leaves Scheduled and its copy shows in Sent Items on the next sync
  (the periodic full sync for non-Inbox folders; see `docs/spec/mail-sync-and-notifications-plan.md`).
- The view says honestly when it might be stale: "Last checked {time}".

### 6.2 Actions

| Action | What it does | Notes |
|---|---|---|
| Open | Opens the message read-only with a banner "Scheduled for …" | Never opens the composer by itself |
| Edit | Cancels the schedule (`DeleteItemField`), then opens the message in the composer as a normal draft | If the cancel fails or is ambiguous, do not open it. Tell the user the message may still be sent |
| Reschedule | `SetItemField` with the new time | One attempt. Same validation as 5.1 |
| Send now | Cancels the schedule, then sends as a normal send | Two writes, so stop at the first ambiguous result |
| Cancel send | Removes the schedule and keeps the message as a draft | Confirm in a dialog. Do not delete the message |
| Delete | Moves it to Deleted Items | Only if the spike shows that deleting also stops delivery. Otherwise the action is *Cancel send* only |

- All actions are single attempts. A "too late" outcome (the server sent it first) is shown as such:
  "This message was already sent at 08:00", with a link to the copy in Sent Items.
- The UI must never claim a message is cancelled until the server's reply or a sync says so.

### 6.3 Conflicts

- A message changed in Outlook while it waits (new time, cancelled, sent now) shows the server's
  state after the next sync. The app never overwrites it from a cached view: every action refetches
  the item for a fresh `ChangeKey` first, as `update_draft` does.
- If the same message is edited in the app while it is delivered, the write fails and the UI shows the
  "already sent" outcome above.

Effort: M. Owner: store and runtime agent, then UI agent.

---

## 7. Edge cases the implementation must handle

| Case | Required behaviour |
|---|---|
| Time lands in the past while the dialog is open | Re-validate on confirm against server now. Show the error without losing the draft |
| Device clock differs from the server's | Use server time. Show the notice from 3.2 |
| Scheduling twice by double-click or two windows | The button disables on the first press. The second call is refused by an in-flight guard. An ambiguous result blocks a repeat |
| Unknown result (timeout after the write) | Reconcile through sync before anything else. The UI says "Check Scheduled and Sent before trying again" |
| App closed or machine asleep at the due time | The server sends it. The app shows it in Sent Items at the next sync. No missed-send logic in the app |
| Recipient list edited after scheduling | Not allowed in place. The user uses *Edit*, which cancels and reopens |
| Bcc and categories | Preserved exactly as for a normal send |
| Draft deleted in Outlook while the app shows it as scheduled | The next sync removes it from the list. No stale row |
| Account removed or signed out with scheduled mail | Warn before removing the account that the server will still send them |
| Time zone or calendar setting changed after scheduling | Stored time does not change. Only the label does |
| Scheduling across a year boundary and leap days in the Persian calendar | The picker converts correctly. Test 29 Esfand and 1 Farvardin |
| Maximum lead time | Enforced from the S9 result, with a clear error |
| Very long subject, Persian or mixed-direction text | Labels truncate on the correct side |
| Many scheduled messages | The list pages like other lists, and counts stay right |
| The server starts honouring a different folder after an upgrade | The sync reads the property, not the folder, so the list keeps working. The live check in section 8 catches a change |

---

## 8. Tests

Automated (no network):

- `ews`: request XML for create, set, delete of the property. Parsing with and without it. A value
  without a zone is rejected on parse, not guessed.
- Mock server: a scheduled message is held, `advance_clock` delivers it once, a cancelled one is never
  delivered, a rescheduled one uses the new time, the "ignore property" knob is detected.
- Runtime: validation (past, too far, invalid), one write attempt, ambiguous result blocks a repeat,
  offline refusal, the two-step draft path stopping at the first ambiguous step, the sync filling
  `deferred_send_at`, the "already sent" outcome.
- Store: migration from the previous schema keeps old rows. The Scheduled query ignores past times
  and Sent Items.
- UI: dialog presets and their times for several fixed server-clock values, custom picker in both
  calendars and both directions, disabled states, error messages, keyboard-only use, no raw hex, no
  physical sides (`npm run lint:tokens`), the toast and its View action.
- Time: fixed-offset tests at +03:30, at a year boundary and at a leap day.

Live (needs the operator's say-so, marked mail only, between the two test accounts):

- The scenarios in `docs/e2e/areas/04-composer-send.md` (CS-12, to be expanded after the spike) and a
  new block for this feature, covering schedule, deliver on time, cancel, reschedule, send now, edit,
  and cross-checks against Outlook on the web in session B and arrival in session C. Add them once the
  spike results are in.

---

## 9. Out of scope

- A real Undo send (a short hold after pressing Send). It is related and also missing, but it needs a
  design of its own: the runtime has to hold the message back for a few seconds without losing it on a
  crash.
- Repeating or recurring sends.
- A client-side scheduler that sends from the app.
- Scheduling replies, forwards and mail with attachments before the composer supports them.
- Scheduling on a shared mailbox or as a delegate.
- Automatic "send at the recipient's best time".

---

## 10. Dispatch plan for coding agents

| Agent | Tasks | Depends on | Can run in parallel with |
|---|---|---|---|
| **A. EWS and mock** | 3.1, 3.3 | – | B, and the UI part of C that uses mock data |
| **B. Spike** | Section 4, with the operator | A for the request builders, or a throwaway script | A |
| **C. Runtime and UI** | 3.2, then 5.1 to 5.3 | A, and the spike result | – |
| **D. Store, list and actions** | Phase 3 | C | – |

Order of merges: Phase 0, then the spike result, then Phase 2, then Phase 3. After Phase 2 the user can
schedule a message. After Phase 3 they can manage what is waiting.

Verification for each merge: `cargo test --locked --workspace -- --test-threads=1`,
`npm run typecheck -w apps/desktop/ui`, `npm --prefix apps/desktop/ui run lint:tokens`,
`npm test -w apps/desktop/ui -- --maxWorkers=1`. Run one Cargo job at a time and check memory and
disk first.

---

## 11. Open questions

1. Is a fixed set of presets right, or should the user be able to edit the preset times (08:00, 17:00)
   in Settings?
2. Should *Scheduled* be a sidebar entry (proposed) or a filter inside Drafts?
3. Should the Send button's default action ever change to "Schedule" (the way some clients remember the
   last choice)? Proposed: no.
4. If the spike shows deleting a waiting message does not stop delivery, is "Cancel send" alone enough?
   Proposed: yes, and the Delete action is removed from the Scheduled list.
