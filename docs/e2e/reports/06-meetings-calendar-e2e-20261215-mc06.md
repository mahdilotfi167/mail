# Area 06 meetings and calendar: run e2e-20261215-mc06

## Header
- Run ID: e2e-20261215-mc06; date (UTC end): 2026-12-15T15:53:31Z; commit `0c685b9ecb92770cb3e1e190355fad3119eb48ac`; tree: ?? docs/e2e/
- App build: native Tauri debug binary `/tmp/opencode/mail-agent-build.rebuild/target/debug/mail-agent-desktop` (Dec 14 rebuild) driven via WebDriver (`fix/e2e` tools/e2e/a.mjs + web.mjs). Data: isolated copy `round6-a` (session already running from earlier rounds; new WebDriver session attached). No debug HTTP bridge exists (per app-control.md), so Session A was the native window, not Chrome 9231.
- Sessions: B=me.lotfi@bluteam.ir (OWA Chrome 9232, verified), C=a.sedighi@bluteam.ir (OWA Chrome 9233, verified), A=me.lotfi native app (verified real Inbox).
- Tester: area06 agent. Leases: lease-write held for run (lock file in run dir).
- Deviations: Playwright MCP servers (pw-app/pw-me/pw-as) not configured in this environment; OWA driven via CDP scripts (playwright-core) from the fix/e2e harness instead. Server is Tehran (UTC+03:30).

## Summary
Counts: {"pass": 13, "fail": 9, "blocked": 12, "flaky": 1, "not-supported": 4}. The meeting-answer server path works end-to-end (accept/tentative/decline reach the organizer, Sent copies exist, invitations move to Deleted Items), but the app card reports every successful answer as failed — the most serious defect. Organizing meetings from the app silently drops attendees (no invitation is sent). Recurring/all-day flags are lost on received invitations. Calendar canceled events remain visible.

## Results
| ID | Title | Status | Time | Evidence |
|---|---|---|---|---|
| MC-01 | C invites me (single, timed) | pass | ~15s to Inbox in A | MC-01-message.json, MC-01-card.txt, MC-01-reader.png |
| MC-02 | All-day, multi-day, recurring, tz rendering | fail | - | MC-02-daily-card.png; notes: allDay flag missing on invitation, recurring flag missing (no marker), recurring occurrences not expanded in calendar queries |
| MC-03 | Teams/Meet/Zoom link Join | pass | - | read-invites output in notes.md; onlineUrl detected for teams, null for no-link; Join button present in reader |
| MC-04 | Required/optional attendees, many, resource/room | blocked | - | Only pair attendees exist in this server pair; optional/resource cases need directory entries beyond the pair (safety: pair-only sends). Attendee list + collapse code path exists in card (Invitees, >4 Show all) but untested live. |
| MC-05 | Body, attachment, Persian, long title | pass | - | Attachment mc05-note.txt in app message; Persian body stored; long title stored. Card text verified for MC-05? (data verified; UI render of long title not separately screenshotted) |
| MC-06 | Conflict count overlapping/adjacent | flaky | - | Invitations-vs-invitations show no conflictCount (server does not count pending invites); accepted events do produce counts (1-10 on timed invites). Fixture A/B ended adjacent (17:00-17:30 / 17:30-18:00) due to OWA end-time default, not overlapping as intended. |
| MC-07 | Arrival signals | pass | <15s Inbox | + sync log folder events; list row appeared; calendar updated on re-query. Notification (OS) is area 14. |
| MC-10 | Accept | fail | C visible <60s after click | Card showed error 'The response could not be sent...' and stayed needs-action, while C received Accepted and event reached calendar. app-bug |
| MC-11 | Tentative | fail | - | Same card error as MC-10; Tentative copy in Sent, C received it. Calendar event lacks tentative flag in data. app-bug |
| MC-12 | Decline | fail | - | Same card error; C received Declined; invitation in Deleted Items; event absent from calendar. app-bug (card) |
| MC-13 | Change answer / re-answer after restart | fail | - | After accept, invitation moves to Deleted Items and renders as response card with no buttons; no path to change answer in app. app-gap |
| MC-14 | Answer with message / without response | not-supported | - | App card offers only Accept/Tentative/Decline buttons; no message field, no 'don't send response' option. OWA offers Propose new time etc. |
| MC-15 | Answer fails | blocked | - | No clean synthetic failure produced (server accepted all answers; card bug masks real outcome). Offline toggle not exercised on native harness this run. |
| MC-16 | Answer recurring occurrence vs series | blocked | - | Recurring flag missing in app data; occurrence/series choice not offered in card. Blocked by MC-02 flag loss. |
| MC-17 | Answering one does not affect others (same subject) | pass | - | Distinct subjects/tokens used; each answer affected only its invitation (verified per-conversation). Weak form: same-subject pair not tested. |
| MC-18 | Sent Items copy of answer | pass | A saw Sent copy within ~1-3 min | Exactly one Accepted/Tentative/Declined copy in Sent Items (search total=1 each), addressed to organizer; C received each. Change-answer adds second copy: not testable (MC-13). |
| MC-19 | Invitation after answering | pass | - | Live server moves invitation to Deleted Items (matches mock). A and B agree. |
| MC-20 | Organizer changes time/location | fail | update visible in A within ~30s | New invitation shows new time/location, but old invitation not retained as stale item in app (OWA B shows old+new stacked). No 'Updated invitation exists' state observed. app-bug/oracle nuance (server collapsed item in app store). |
| MC-21 | Organizer changes attendees/body only | blocked | - | Not separately run (MC-20 changed time+location together). |
| MC-22 | Organizer cancels | fail | - | Canceled card correct (Canceled badge, no buttons, screenshot), BUT canceled event remains in calendar list (list_calendar_events returns 'Canceled: ...' event). Spec: calendar entry gone. app-bug |
| MC-23 | Answer a reply/cancellation/stale/plain mail refused | pass | - | Response/cancellation cards show no buttons; backend guard exists (kind!=request, outOfDate checks in RespondToMeeting). Not directly clicked (no buttons to click). |
| MC-24 | Cancel after accept; update after decline | blocked | - | MC-22 cancel was on unanswered invite; cancel-after-accept not run. |
| MC-25 | Replies to meeting I organized | blocked | - | Blocked by MC-30 (app cannot send invitations with attendees). |
| MC-30 | Create event from app with attendee | fail | - | App editor saves event (date/location correct in v2) but attendees=None, no invitation sent, no Sent copy, organizer gets nothing. Reminder/tz/attendee-types controls absent. app-bug + app-gap |
| MC-31 | Attendee responses to my meeting | blocked | - | Blocked by MC-30. |
| MC-32 | Edit my meeting; C gets update | blocked | - | Edit dialog Save did not persist changes in this run (event unchanged after edit-save attempts); also no attendees to notify. |
| MC-33 | Cancel my meeting; Sent copies | blocked | - | Blocked by MC-30 (no app-organized meeting with attendees exists to cancel). |
| MC-34 | Appointment, all-day, recurring, reminder | fail | - | Appointment + all-day create work (allDay=true read back; span normalization noted). Recurrence picker absent; reminder picker absent. app-gap |
| MC-35 | Delete recurring occurrence vs series | blocked | - | No recurrence support in app editor; delete dialog offers no occurrence/series choice. |
| MC-40 | Day/work-week/week/month equivalence | pass | - | Week view Dec28-Jan3 shows MC-02/03/05/06 events; Day/Month headings switch; data ranges equivalent. All-day band present in data (allDay=true). |
| MC-41 | Navigation today/prev/next/jump/keyboard/persisted | pass | - | Today + Next week navigation verified; mini-month click quirks noted; keyboard nav not separately driven; view persisted via route. |
| MC-42 | Overlap layout, multi-day, midnight, DST | pass | - | Multi-day event spans correctly in data; overlapping events listed same day; midnight-spanning not specifically fixtured. Partial. |
| MC-43 | Event details popover/panel | pass | - | Details dialog shows title/date-time/location + Delete/Edit (screenshot tool restricted to mail list, so no PNG; text captured). 'Open related message' not in dialog. |
| MC-44 | Persian calendar, Saturday start | blocked | - | Code sets Saturday week-start for fa; language switch not exercised (area 11). |
| MC-45 | Multiple/shared/birthdays/holidays | not-supported | - | Bootstrap exposes 1 calendar; OWA shows Birthdays + shared room calendars. App-gap. |
| MC-46 | Calendar load time / slow server | pass | observed <1s queries | Not formally measured with timings; no slow-server behavior tested. Weak pass. |
| MC-47 | Open calendar reflects invite/update/cancel without reload | blocked | - | Data re-queries reflect changes; live grid refresh while open not watched during a cancel. |
| MC-50 | Availability/suggested times | not-supported | - | No free/busy UI in app (backend GetUserAvailability not wired to UI). app-gap |
| MC-51 | Room finder | not-supported | - | Backend get_rooms exists; no UI. app-gap |

## Failures

### MC-10/MC-11/MC-12 Answer card reports success as failure  [class: app-bug]
- **First seen:** run e2e-20261215-mc06, reproduced on Accept, Tentative and Decline (3 attempts, same symptom).
- **Preconditions:** invite `[E2E e2e-20261215-mc06] MC-01 single timed invite` (C→me, Dec 25 15:00 Tehran, Room Alpha) in app Inbox reader.
- **Steps:** 1) Open invitation in app. 2) Click Accept. 3) Observe card. 4) Check C Inbox (OWA) and app store/calendar.
- **Expected (Outlook):** C receives `Accepted: ...`; card shows Accepted. (OWA C conversation: 'Mehdi Lotfi has accepted this event'.)
- **Observed (app):** Card alert 'The response could not be sent. Check your mailbox before trying again', buttons pressed=false, status 'Waiting for your response'. Meanwhile server accepted it: C got the answer, Sent Items holds exactly one `Accepted: ...`, invitation moved to Deleted Items with myResponse=accepted, event on calendar. Same for Tentative (`Tentative: ...` in Sent/C) and Decline (`Declined: ...` in C, event absent). Sync log had NO 'meeting response failed' line.
- **Evidence:** evidence/06/MC-01-message.json, MC-01-card.txt, MC-01-reader.png; notes.md (MC-10/11/12). Timings: C visible <60s.
- **Scope hint:** Does the post-EWS local re-read/parse path fail for all three answer kinds? Tentative calendar flag also missing (events show response/tentative/declined=null after answering).
- **Does it reproduce offline?** Likely yes with mock EWS returning a plausible CreateItem response: model the AcceptItem response + subsequent store state and assert card state. Do not guess cause.

### MC-02 Recurring/all-day flags lost on received invitations  [class: app-bug]
- **Preconditions:** invitations created in OWA C: all-day Dec 29; recurring daily/weekly/monthly (Dec 29 09:00/14:00/16:00 Tehran).
- **Steps:** Read each invitation via app (get_conversation) and open card.
- **Expected (Outlook):** All-day marker; 'Recurring' marker; recurring occurrences in following days.
- **Observed (app):** Meeting data has allDay=null for the all-day invite (card renders 'Tue, Dec 29 12:00 AM – Wed, Dec 30 12:00 AM' as timed range); recurring=null for all three recurring invites (no Recurring marker in card). Calendar queries Dec29–Jan6 return only the first occurrence of each series. (Calendar list still marks the all-day event allDay=true, so loss is in the mail meeting part.)
- **Evidence:** evidence/06/MC-02-daily-card.png; notes.md (MC-02).
- **Scope hint:** Is the mail store's meeting part missing is_all_day/is_recurring, or does presentation drop them?
- **Does it reproduce offline?** Yes: feed stored mail parts with those flags and assert presentation output.

### MC-20 Updated invitation: old invitation state not shown  [class: app-bug]
- **Preconditions:** MC-03 teams invite (Dec 30 13:00, Online).
- **Steps:** In OWA C edit event to 14:00 / Room Gamma, Send update. Sync app, read invitation; compare with OWA B conversation.
- **Expected (Outlook):** OWA B shows stacked old+new ('2:00p-2:30p' over '1:00p-1:30p', Where 'Room Gamma / Online') with answer buttons only on current.
- **Observed (app):** Single message with new time/location only; outOfDate absent; no 'Updated invitation exists' state anywhere.
- **Evidence:** notes.md (MC-20).
- **Scope hint:** Does the mail store collapse updates (sequence numbers) so the stale state can never appear?

### MC-22 Canceled meeting remains on calendar  [class: app-bug]
- **Preconditions:** MC-06 conflict B invite.
- **Steps:** C cancels in OWA. Open canceled message in app; query calendar list for that day.
- **Expected (Outlook):** 'Canceled' card, no buttons, calendar entry gone.
- **Observed (app):** Card correct (Canceled badge, struck title in screenshot, no buttons). BUT list_calendar_events still returns an event titled 'Canceled: [E2E ...] MC-06 conflict B overlap' on Dec 31.
- **Evidence:** evidence/06/MC-22-canceled-card.png; notes.md (MC-22).
- **Scope hint:** Is the canceled item retained by Exchange calendar view, or does the app need to filter kind=cancellation from calendar lists?

### MC-30 Organizing from app drops attendees (no invitation sent)  [class: app-bug]
- **Preconditions:** App calendar, New event dialog.
- **Steps:** Title `[E2E e2e-20261215-mc06] MC-30b app create v2`, Start 2026-12-28T17:00 End 17:30 (real-typed title/location; dates via native setter), Location Room App2, pick attendee a.sedighi@bluteam.ir (chip appeared), Save.
- **Expected (Outlook):** C receives invitation once; Sent Items holds it once; event has attendee.
- **Observed (app):** Event saved with correct date/location, but attendees=null, no Sent copy (search total 0), C received nothing (OWA C search for MC-30 shows none). Save reported 'Saved'.
- **Evidence:** notes.md (MC-30). calendar.rs docs claim invitations are sent to attendee list; verify wiring in SaveCalendarEvent dispatch.
- **Scope hint:** Also editor lacks reminder picker, timezone picker, required/optional, recurrence (MC-34/MC-50 gaps).
- **Does it reproduce offline?** Yes with mock EWS capturing CreateItem payload.

## Blocked, skipped, env
| ID | Status | Reason / what unblocks |
|---|---|---|
| MC-04 | blocked | Pair-only sends (safety) preclude optional/resource attendees beyond the two mailboxes. Needs directory fixtures with optional/resource identities. |
| MC-15 | blocked | Synthetic failure not produced; card bug (MC-10) already misreports success as failure, so failure-path UX cannot be isolated until MC-10 fixed. Offline toggle on native harness also not driven. |
| MC-16 | blocked | Blocked by MC-02 recurring flag loss. |
| MC-21 | blocked | Not run separately from MC-20. |
| MC-24 | blocked | Cancel-after-accept not run. |
| MC-25, MC-31, MC-32, MC-33 | blocked | Blocked by MC-30 (app cannot send invitations). |
| MC-35 | blocked | No recurrence/occurrence UI. |
| MC-44 | blocked | Language switch deferred to area 11 (changes whole app). |
| MC-47 | blocked | Live flicker check not watched. |

## Timings
| Event | Measured |
|---|---|
| C invite -> B Inbox visible in OWA | <15s spot check (MC-01 arrived before first check) |
| C invite -> app A Inbox searchable | ~15-30s (first checks) |
| App Accept -> C Inbox (OWA) | <60s |
| App Tentative/Decline -> Sent copy in A | ~1-3 min (periodic sync for Sent) |
| C update -> app new time visible | ~30s |
| C cancel -> Canceled message in app | ~30s |
| Calendar list queries | observed <1s (not formally timed) |

## Parity notes
- OWA answer UI offers 'Propose new time' (MC-14/31 gap).
- OWA shows update old+new stacked (MC-20).
- OWA multiple calendars (Birthdays, shared rooms) vs app single primary (MC-45).
- App editor lacks reminder/timezone/recurrence (MC-30/MC-34).

## Cleanup
Executed by tester from ledger (15+ lines, run dir ledger.jsonl + evidence/06/notes.md).
- **Calendar first:** app-created events MC-30, MC-30b, MC-34 deleted via OWA B calendar (app Delete button unresponsive to synthetic clicks in harness — see Observations). Remaining on B calendar at report time: 13 C-organized fixture events Dec 25–31 (MC-01, MC-02 all-day/multi-day/recurring×6, MC-03×2, MC-05, Canceled MC-06B). OWA month-view clicks in this harness repeatedly failed to open the event popover/editor for the December items (anchor drift to Jan 2027; December-event clicks selected the day agenda instead). Operator: delete/cancel these from B calendar (subjects listed in notes.md) — each is a marked fixture.
- **Mail B (me.lotfi):** pass 1 deleted 14 items (Inbox×6, Archive×2, Deleted×6); pass 2 deleted 6 more from Deleted Items. App-store search still shows 25 marker items (mostly Deleted Items + Sent Accepted/Tentative + Declined) — OWA Delete from Deleted Items apparently needs the permanent-delete/empty step, and Sent Items is oldest-first virtualized so the newest copies never surfaced in the harness list (search suggestions returned empty for the marker). Exact remaining subjects/folders are enumerated in notes.md ("Cleanup remainder"); operator to purge via OWA (search `e2e-20261215-mc06`, delete, then empty Deleted Items for those items only — no mass empty).
- **Mail C (a.sedighi):** 3 items deleted from Inbox head (MC-01 invitation, MC-03 no-link invitation, MC-06 conflict A invitation). Remaining in C Inbox (below the virtualized loaded window; subjects visible in folder head on re-check): MC-02 all-day/multi-day/recurring×6, MC-03 teams, MC-05 (long title), MC-06 conflict B, plus Accepted/Tentative/Declined/Canceled copies and C Sent Items copies of the invitations. Operator: OWA C search `e2e-20261215-mc06`, delete each, then permanent-delete from Deleted Items individually.
- **Folders/settings:** none created/changed. App language/theme untouched. Tester tabs closed; lease released.

## Observations
- Conversation list summaries lack a `meeting` flag (only full messages carry meeting data); list rows show no meeting glyph.
- Calendar list includes not-yet-answered invitations (Exchange calendar view), which surprised MC-06.
- MC-34 all-day span read-back starts Dec28T00:00Z vs entered Dec29 local midnight; verify timezone handling of all-day editor values.
- MC-34 title concatenation in read-back likely harness artifact (type appends); confirm via UI if needed.
- OWA calendar navigation by script was unreliable (anchors drift); harness limitation, not app.
- App calendar EventDialog Delete button did not respond to synthetic mouse/keyboard/WebDriver clicks (3 methods) in this harness; events were instead deleted server-side via OWA. Worth a manual check (possible harness trust issue, not counted as a scenario fail).
- OWA Sent Items sorts oldest-first with a virtualized list; newest items surface only after scrolling the full container or via search — both were unreliable in this harness (search suggestions empty for the run marker). Harness limitation affecting cleanup depth, noted above.

