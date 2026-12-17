# Fix plan: meetings and calendar (from run e2e-20261215-mc06)

Status: proposal, not started. Written to be split between coding agents.

Source: `docs/e2e/reports/06-meetings-calendar-e2e-20261215-mc06.md` (the tester's account) and its notes in
`/tmp/opencode/e2e/e2e-20261215-mc06/evidence/06/notes.md`. Scenario IDs below are from
`docs/e2e/areas/06-meetings-calendar.md`.

Scope: `crates/ews`, `crates/app-runtime` (`lib.rs`, `calendar.rs`, `presentation.rs`, `sync.rs`),
`apps/desktop/ui` (`meeting-card.tsx`, `calendar-view.tsx`), `tools/mock-exchange`, `tools/e2e`.

Goal: answering, organizing, updating and cancelling meetings does what the card and the calendar say it does,
and this is proven against the real server, not only against the mock.

---

## 1. Findings, with how sure we are

"Code" means it was read in the repo. "Docs" means Microsoft's EWS reference. "Report" means only the tester saw it.
Nothing below was reproduced by the author of this plan.

| # | Failure | What we know | Cause |
|---|---|---|---|
| F1 | MC-10/11/12: card says "could not be sent", but the answer went out | The message exists in one place only: the error mapping around the answer call in `Request::RespondToMeeting`. The tester read "no `meeting response failed` line" as proof the call succeeded. That proof is void: `tools/e2e/sync-diagnostics.mjs` forwards only a fixed list of line shapes and drops every other line. | **Unconfirmed.** The call returned an error although the server acted. Need the response class and code. |
| F2 | MC-30: event from the app drops attendees, no invitation | Code: on `master`, `create_calendar_event` writes `RequiredAttendees` as bare `<Mailbox>` children. The schema requires `<Attendee><Mailbox>`. The mock accepts both, so tests never saw it. `fix/e2e` already has an `attendees_xml` wrapper, and the tester's binary contains it, so the wrapper alone did not fix the live case. Docs: `FindItem` (the calendar list) never returns attendees, so "attendees=None" in the list is expected and is not evidence. The real evidence is "no Sent copy, C received nothing". | **Unconfirmed on the live path.** Master's XML is wrong. Whether it is the only fault is not known. |
| F3 | MC-32 "Edit Save did not persist" and the Delete button "unresponsive" | Code: `update_item` sends no `SendMeetingInvitationsOrCancellations`, and `delete_item` sends no `SendMeetingCancellations`. Docs: both are **required** for calendar items and the server rejects the request without them (`ErrorSendMeetingInvitationsOrCancellationsRequired`, `ErrorSendMeetingCancellationsRequired`). Code: the Delete handler in `calendar-view.tsx` has no `try/catch`, so the rejection is silent. The mock does not enforce either attribute. | **Very likely.** Confirm with the live error code. |
| F4 | MC-02: all-day and recurring flags missing on invitations | Code: `parse_meeting` reads `IsRecurring`, `stored_meeting` reads `IsAllDayEvent`, `meeting_from_store` maps both. So the chain exists. Either the server did not send them, the body row was stored before they were read, or the shape drops them. | **Unconfirmed.** Needs raw `GetItem` XML for the fixtures. |
| F5 | Calendar events never carry my answer (`response`, `tentative`, `declined` always empty) | Code: `event_from_item` hard-codes all three to `None`. `calendar:MyResponseType` is never requested or parsed. | **Confirmed.** |
| F6 | MC-22: a cancelled meeting stays in the calendar list | Code: the list does not read `IsCancelled` and does not filter on it. Docs: Exchange keeps the cancelled item in the attendee's calendar until a `RemoveItem` response is made. | **Confirmed in code.** Whether OWA hides it automatically is the oracle question. |
| F7 | MC-20: no "Updated invitation exists" | Report: the app store holds one message with the new time. Exchange updated the item in place, and OWA builds the stacked view from elsewhere. `master` has no replacement check at all. `fix/e2e` has `meeting_replacement`. | **Spec expectation is probably wrong for this server.** The useful fix is to show what changed (`ChangeHighlights`), not to hunt for a stale second message. |
| F8 | MC-34: all-day event starts a day early | Code: the editor sends `new Date(local).toISOString()`, which is an instant. All-day events must be midnight to midnight in a named zone. No zone is sent. | **Likely.** Confirm on live read-back. |
| F9 | Recurring series show only the first occurrence | Report only. The list asks for a calendar view, which should expand them. | **Unconfirmed.** May be the fixtures (series end date) rather than the app. |
| F10 | Gaps, not bugs: no reminder, zone, attendee type or recurrence control in the editor; no "change answer"; no "Propose new time"; one calendar only; availability and room finder have a backend but no UI; list rows show no meeting glyph | Report and code. | Features. Lowest priority. |
| F11 | MC-06 conflict count | Server only counts accepted meetings. App matches the server. The fixtures also ended adjacent, not overlapping. | **Not a bug.** Fix the scenario. |

Two process facts matter for everything below:

1. **The tester did not run `master`.** The binary came from the `fix/e2e` worktree (Dec 14), which differs from
   `master` in 70+ files, including the answer path. A fix verified against one branch says nothing about the other.
2. **The mock is more forgiving than Exchange.** It accepts bare attendees, does not require the two attributes in F3,
   and returns attendees in list results. That is why 400+ passing tests did not catch F2 and F3.

---

## 2. Rules for this plan

1. **Live proof is part of "done".** Every item has a mock test (fast, in CI) and a live check (real server, the two
   test mailboxes). A task is not finished until its live check passes or the operator has accepted a written reason.
2. **Live work follows `docs/e2e/runbooks/safety.md`.** Only me.lotfi and a.sedighi exchange mail. Every subject carries
   a run marker. One write lease. Every write goes in the ledger. **The operator's go-ahead is needed before the first
   live write**, and the plan lists which steps write.
3. **Never retry a write.** The answer path, the save path and the delete path stay one attempt each. An unknown result
   is reconciled by reading, never by sending again.
4. **Never print secrets, subjects, addresses or bodies** in logs or reports. Diagnostics carry element names, response
   classes and codes only.
5. **Do not point a second process at the real data directory.** Use an isolated copy, as the e2e runbooks say.
6. **Pin the build.** Every live run states the git commit and whether the tree was clean. Agents build from `master`
   plus their change, unless the operator says otherwise.

---

## 3. Work items

### W0. Foundations (do first; every other item needs them)

**W0.1 Wire diagnostics for live runs**
- `crates/ews`: an opt-in trace, `MAIL_AGENT_EWS_TRACE=1`, that writes one line per call to stderr: operation, response
  class, response code, HTTP status, duration, and the **element-name skeleton** of the response (no text values, no
  attributes, no ids). This is enough to see "Success but unexpected shape" without leaking mail.
- `crates/app-runtime/src/synclog.rs`: the answer path logs the response class and code through the same channel.
- `tools/e2e/sync-diagnostics.mjs`: forward lines of the new, typed shapes (`ews-call`, `meeting-response`). Add a test
  that an unknown line is still dropped. Tell testers in `docs/e2e/runbooks/reporting.md` that absence of a line in the
  forwarded log is not evidence.

**W0.2 Make the mock behave like Exchange** (`tools/mock-exchange`)
- `CreateItem(CalendarItem)`: reject attendees that are not wrapped in `<Attendee>`.
- `CreateItem(CalendarItem)`: require `SendMeetingInvitations`. `UpdateItem` of a calendar item: require
  `SendMeetingInvitationsOrCancellations`. `DeleteItem` of a calendar item: require `SendMeetingCancellations`. Return
  the real error codes.
- `FindItem` with a calendar view: leave out the recipient and attendee lists, as Exchange does. `GetItem` returns them.
- Calendar items carry `IsCancelled`, `MyResponseType`, `IsRecurring`, `IsAllDayEvent`, `CalendarItemType`.
- A recurring series expands inside a calendar view and not outside it.
- Answering an invitation also creates the calendar item with the answer, and cancelling leaves the cancelled item in
  the attendee's calendar until `RemoveItem`.
- Expect existing tests to fail first. That is the point; fix the code, not the mock.

**W0.3 Live probe (read-only)** a small tool in `tools/` (or a mode of the e2e harness) that, for given marked
fixtures, fetches the raw `GetItem`/`FindItem` XML and writes a **redacted** copy: element names and flags kept,
addresses, subjects and bodies replaced with placeholders. It answers F4, F8 and F9 with no mail sent. The operator
provides the credential through the keychain path used today; the tool must not print it.

**W0.4 Pin the base.** Decide with the operator whether the `fix/e2e` answer-path work (replacement check, refetch
before sending) is wanted on `master`. This plan assumes it is *not* merged and treats `master` as the base. If it is
merged first, W1 is rerun against the merged code.

Acceptance: `cargo test --locked --workspace -- --test-threads=1` fails on the old request builders after W0.2, and
passes after W2. The probe runs against the two accounts and produces redacted files.
Effort: M. Owner: EWS/mock agent (W0.1, W0.2) and harness agent (W0.1 forwarding, W0.3).

---

### W1. Answering reports failure after it succeeded (F1) — priority P0

**Step 1: find the real cause (live, one write, needs go-ahead).** With W0.1 in place, C sends one marked invitation
to me. Answer it once from the app. Record: response class and code, HTTP status, duration, response element skeleton.
This is one real Accept, as in MC-10, and leaves one Sent copy and one answer to C. Clean up per
`docs/e2e/runbooks/cleanup.md`.

**Step 2: fix the cause that Step 1 shows.** Likely shapes, not conclusions:
- the call returned `Success` with a code or element the client treats as an error;
- the 30 s request timeout fired after the server had already acted (`Transport` counts as "may have succeeded");
- an error that is really from a later step, mapped to the same text.

**Step 3: fix the design weakness regardless of cause.** Today any error reads as "not sent" and the buttons stay
active, which invites a second answer. Replace it with three outcomes:

| Outcome | When | Card |
|---|---|---|
| Sent | The call returned success | Shows the answer. |
| Not sent | A definite rejection (`may_have_succeeded == false`) | "The response was not sent" plus a short reason. Buttons stay active. |
| Unknown | `may_have_succeeded == true` | The runtime reconciles first: sync, then look for the invitation in Deleted Items with my answer, or my answer in Sent Items. If found, return Sent. If not found, return Unknown. |

For Unknown the card says "We could not confirm this. Check Sent Items before answering again." and **disables the
answer buttons for that invitation** until a later sync resolves it. The runtime refuses a second answer for the same
invitation while one is Unknown. The reply carries a typed `outcome` field. The UI shows no raw server text.

**Tests.** Mock: a server that returns success, a definite error, a timeout after acting, and a dropped connection after
acting. Each gives the right outcome and at most one write. UI: each outcome, and disabled buttons for Unknown.
**Live check:** MC-10, MC-11, MC-12 with the card showing the answer, plus MC-18 (one Sent copy) and MC-19.

Effort: M. Owner: runtime agent (steps 1 to 3), UI agent (card).

---

### W2. Organizing, updating and deleting events (F2, F3) — priority P0

- `request.rs`: `create_calendar_event` writes attendees as `<Attendee><Mailbox>`. Keep `SendMeetingInvitations`.
  Add `Resources` only if the feature needs it later.
- `request.rs` and `client.rs`: `update_item` for a calendar item sends `SendMeetingInvitationsOrCancellations`. Value:
  `SendToAllAndSaveCopy` when the event has attendees, `SendToNone` when it has none. (Docs warn that the default can
  turn an appointment into a meeting.) The value is chosen from the loaded item, not from the UI.
- `delete_item` for a calendar item sends `SendMeetingCancellations`. Organizer of a meeting with attendees:
  `SendToAllAndSaveCopy`. Appointment or an event I only attend: `SendToNone`. For an invitation I attend, the right
  action is Decline, not Delete (see W6); until then the delete of an attended meeting is blocked with a clear message.
- `calendar.rs`: load the item first (already done) and read `IsMeeting`, `MyResponseType` and attendee lists, to choose
  the values above. Updating attendees uses a full `SetItemField` of the list, which the docs support, and never a
  partial edit.
- Read-back after create: one `GetItem` of the created id, to confirm attendees and return them. If the read fails, the
  save is still reported as saved, with `needsReconcile`.
- `calendar-view.tsx`: handle errors in Delete the way Save does (toast with the message). Disable the button while the
  call runs. Show "This event has guests. Delete will send a cancellation." before sending one.
- Distinguish the three outcomes of W1 for saves too, with the same no-retry rule.

**Mock tests:** create with attendees sends one invitation and one Sent copy; update without the attribute fails (so a
regression is caught); delete of a meeting sends a cancellation; delete of an appointment sends none.
**Live checks (writes, go-ahead needed):**
- MC-30: create an event with C invited. C receives one invitation; my Sent Items holds it once; `GetItem` returns the
  attendee. If this still fails, the W0.1 trace names the code, and the fix goes here.
- MC-32: change time and location; C gets one update; Sent holds it once.
- MC-33: cancel; C gets one cancellation; the event is gone for both; Sent holds it once.
- MC-34: appointment with no attendees: create, edit, delete send no mail.

Effort: M. Owner: EWS agent (request builders) and runtime agent (`calendar.rs`), UI agent (Delete).

---

### W3. Meeting facts on invitations and calendar items (F4, F5, F9) — priority P1

Do after the W0.3 probe, because it tells which half of each problem is real.

- **F5 (confirmed):** read `calendar:MyResponseType` and `IsCancelled` for calendar items and fill `response`,
  `tentative`, `declined` in `event_from_item`. Add `isMeeting` and `organizer` to `CalendarEvent` so the UI can tell
  an event I organize from one I attend. Update `ui/src/api/types.ts` on both sides.
- **F4:** from the probe, find where all-day and recurring are lost:
  - not in the server's response: read them from the associated calendar item with one extra `GetItem` per
    invitation (`AssociatedCalendarItemId`), done once when the body is stored;
  - in the response but dropped: fix the parser or the stored body version. Bump `CURRENT_BODY_VERSION` so existing rows
    refresh, and add a migration test.
- **Change summary:** read `meetingRequest:ChangeHighlights` (`HasStartTimeChanged`, `HasLocationChanged`,
  `HasEndTimeChanged`, old values). The card shows "Time changed from … to …" and "Location changed from …". This
  replaces the F7 expectation.
- **F9:** use the probe to compare an expanded calendar view with OWA for the same range. If the app is wrong, fix the
  request (`CalendarView` must be used and `IncludesLastItemInRange` respected). If the fixtures were wrong, fix the
  scenario.
- Recurring marker: the card shows "Recurring" and, for answers, says the choice covers the series (the occurrence
  choice itself is W6).

**Tests:** parser tests from the redacted live XML (kept as fixtures); presentation tests for every flag; store test for
the body-version refresh. **Live checks:** MC-02 (all-day, multi-day, recurring), MC-16 flag, MC-20 change summary,
MC-11 shows tentative on the calendar.

Effort: M. Owner: EWS agent (parsers), runtime agent (presentation, store), UI agent (card).

---

### W4. Cancelled meetings in the calendar (F6) — priority P1

- List: skip calendar items with `IsCancelled = true`. Keep a way to see them if Outlook does (decision in W0.3 after
  looking at OWA).
- Cancellation card: add **Remove from calendar** for an attendee, using the `RemoveItem` response object with the
  cancellation as reference. It is a user action, one attempt, no retry, same outcomes as W1.
- When a cancellation arrives and I never answered, nothing is left on my calendar; the list must agree.

**Tests:** mock keeps a cancelled item until `RemoveItem`; list hides it; `RemoveItem` removes it.
**Live checks:** MC-22 (card and calendar agree), MC-24 (cancel after accept), MC-47 (open grid updates).

Effort: S to M. Owner: runtime and UI agents.

---

### W5. All-day and time zone handling (F8) — priority P1

- The editor treats all-day as a **date**, not an instant. It sends date-only values, and the runtime builds midnight to
  midnight in the mailbox's time zone with `StartTimeZone`/`EndTimeZone` (or the `TimeZoneContext` header). The
  mailbox zone comes from the server (Tehran here, UTC+03:30), not from the device.
- Timed events carry the zone they were entered in. Reads use the server's zone for display unless the user asks
  otherwise.
- The all-day end date is exclusive on the wire and inclusive on screen. Convert once, in one function with tests,
  including Persian-calendar year and leap-day boundaries.

**Tests:** table tests at +03:30, a year boundary and a leap day; round trip create to read for all-day and timed events.
**Live checks:** MC-34 (all-day read-back equals what was entered), MC-02 (multi-day), MC-42 (midnight).

Effort: M. Owner: runtime agent and UI agent.

---

### W6. Features the report found missing — priority P2, plan separately after W1 to W5

Each needs its own short spec before work. Listed so they are not lost:

| Feature | Notes | Scenarios |
|---|---|---|
| Change my answer | Outlook answers from the calendar item after the invitation has moved to Deleted Items. The details dialog gets Accept, Tentative, Decline for events I attend, using the calendar item as the reference. Live spike first: does the server accept an answer on the calendar item? | MC-13 |
| Answer one occurrence or the series | Needs the recurring flag from W3 and the occurrence id | MC-16, MC-35 |
| Reminder, time zone, attendee type (required, optional, resource), recurrence in the editor | `reminder_minutes` already exists in the backend | MC-30, MC-34 |
| Answer with a message, "Propose new time" | Not offered today | MC-14 |
| Availability and room finder | Backend exists, no UI | MC-50, MC-51 |
| Several calendars (birthdays, shared) | One calendar today | MC-45 |
| Meeting glyph in the conversation list | Needs a `meeting` flag in the summary | RD, MC-01 |

---

### W7. Scenarios and runbooks to correct (docs only)

- `06-meetings-calendar.md`: MC-06 must say that only **accepted** meetings count as conflicts, so the fixture is an
  accepted event overlapping a new invitation, and the fixtures must be checked to overlap (the tester's ended
  adjacent). MC-20 expects "old invitation shows Updated invitation exists"; change it to the actual oracle once W3
  shows what the server does. MC-22 states the oracle after the OWA check in W4.
- `fixtures.md`: after creating a fixture in OWA, read back its start and end before using it.
- `reporting.md`: a missing log line is not evidence (W0.1).
- `cleanup.md`: the report lists leftovers (13 calendar events and about 40 mail items under the marker
  `e2e-20261215-mc06`). Add a step that counts what is left and fails the run if marked items remain.

---

## 4. Live validation protocol (applies to W1 to W5)

1. **Before any write:** run the W0.3 probe against the fixtures. Read-only. Record the raw shapes.
2. **Prepare:** pinned build, isolated data copy, marker `e2e-<date>-<id>`, lease, ledger, and the operator's go-ahead
   for the listed writes.
3. **Run the scenario IDs given in each item** through the area 06 tester flow (A is the app, B is me.lotfi in Outlook
   on the web, C is a.sedighi). The oracle is Outlook, as in `oracle-and-timing.md`.
4. **Count the mail** each step should produce (one answer, one Sent copy, one cancellation) and check the counts in B and C.
5. **Clean up** with the runbook and list what remains. A run with marked leftovers is not complete.
6. **Report** with the commit, the trace lines and the redacted XML. No subjects or addresses.

Live writes by item: W1 (3 answers), W2 (create, update, cancel, appointment), W4 (cancel, remove), W3 and W5 reuse
those runs. About 12 marked messages in all, between the two test accounts only.

---

## 5. Dispatch plan

| Agent | Items | Depends on | Parallel with |
|---|---|---|---|
| **A. EWS and mock** | W0.2, W2 request builders, W3 parsers | none | B, D |
| **B. Harness and probe** | W0.1 forwarding, W0.3, W7 doc fixes | none | A, D |
| **C. Runtime** | W0.1 trace, W1, W2 (`calendar.rs`), W3 presentation and store, W4, W5 | A for the new builders and mock | UI work |
| **D. UI** | W1 card outcomes, W2 Delete and Save errors, W3 change summary, W4 button, W5 editor dates | C for the reply types | A, B |
| **E. Live validation** | Section 4, with the operator | the item under test | next item's build |

Order: W0 first (A and B together). Then W1 and W2 in parallel. Then W3, W4, W5. W6 only after specs.
After each merge: `cargo test --locked --workspace -- --test-threads=1`, `npm run typecheck -w apps/desktop/ui`,
`npm --prefix apps/desktop/ui run lint:tokens`, `npm test -w apps/desktop/ui -- --maxWorkers=1`. One Cargo job at a time;
check memory and disk first. Commit only when asked.

## 6. Definition of done

- W1: three answers from the app show the answer on the card, with exactly one Sent copy each, and a forced failure
  shows Not sent or Unknown and never allows a second answer while Unknown.
- W2: an event with a guest sends one invitation and reaches C; edit and cancel send one message each; Delete and Save
  show errors.
- W3 to W5: the live fixtures read back with the right flags, answers, change summary, calendar presence and all-day
  dates.
- The mock rejects every request shape the real server rejected, and a regression test exists for each.
- The e2e report for area 06 reruns with these scenarios passing, or each remaining failure has a named gap in W6.

## 7. Open questions for the operator

1. Merge the `fix/e2e` answer-path work into `master` first, or fix on `master` alone? (W0.4)
2. May agents do the live writes in section 4 (about 12 marked messages, pair-only)? A yes unlocks W1 Step 1, which
   everything else in W1 waits for.
3. Should cancelled meetings be hidden in the calendar list, or shown struck through until removed? (W4)
4. Is "change my answer from the calendar item" wanted soon, or later? (W6)
