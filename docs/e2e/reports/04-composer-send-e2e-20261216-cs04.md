# Area 04: composer and send: run e2e-20261216-cs04

## Header
- Run ID: `e2e-20261216-cs04`; date: 2026-12-16 (10:57Z–11:44Z); commit `2ad396785cea5887f8f5989b711e64431ff84673`. Tree was **dirty from concurrent dev work** (5 files modified + untracked docs; same dirty set as Areas 06/01/03). The tester made no code changes **except test-harness scripts** under `/tmp/opencode/mail-agent-e2e06/` (send/reply/draft helpers for this run).
- App build: native Tauri window via the existing `fix/e2e` WebDriver harness (`tools/e2e/a.mjs`), existing server process (PID 2285581), attached session (port 33673). **Running binary is not HEAD:** `/proc/3587072/exe` sha256 **`8a4b12f74d03f37a56d75785b9492d49f8809e91973d3ccd88b9e85b978ff89b`**, started 2026-12-15T18:50:23Z; on-disk binary differs (`4a2ab651…`). Data directory: isolated copy `round6-a` (not the real store). **Deviation from the area file/runbook:** the planned debug HTTP bridge does not exist; the native window was driven instead, as in prior areas. Consequences: composer body entry via WebDriver is unreliable (textarea typing sometimes drops or doubles text — see Observations), file attach works via the hidden input's `/value`, drag-drop and pop-out windows are not drivable, and the Settings `undoSeconds` number input could not be committed via the harness.
- Sessions: **A** native app `me.lotfi@bluteam.ir`; **B** OWA 9232 `me.lotfi@bluteam.ir` (oracle); **C** OWA 9233 `a.sedighi@bluteam.ir`. Verified at run start and after a C-side CDP stall (~11:19Z, recovered unaided).
- Tester: `area04`, 2026-12-16T10:57Z–11:44Z.
- Leases: `lease-write` held whole run (released and verified free at cleanup end). No `lease-app`.
- Settings at run start (verified unchanged at end): `markRead=never`, `conversationView=true`, `readingPane=right`, `language=en`, `notifications=false`, `warnExternal=true`, **`undoSeconds=0`**, `syncPaused=false`. Note: code default is 5 (`settings-context.tsx`) but the persisted value is 0; the backend hardcodes `undo_seconds: 0` in every send confirmation regardless (see CS-40).
- Attachment fixtures (in `/tmp/opencode/e2e/e2e-20261216-cs04/files/`): `cs-note.txt` 44 B sha256 `59cf72cb4630d8b120b23896b46c385331af4dbe8a00d45c60240fcfe160cb70`; `cs-img.png` 67 B `0a64b890a8453691dda8c30b75b48f3d0723ceb9377ebabeba5812c034a1a2b3`; `cs-doc.pdf` 69 B `cfa3181c1ee36e8bce5e39f84959f4558ea7ba32c0e4539a8ab3c8ce8c716ec6`; `cs-big1mb.bin` 1,048,576 B `eaffc88d6a05bc96c58d1f0786b87b2223aa97f71224955c3e384a1964c76d01`; `cs-huge.bin` 31,457,280 B `518f43b4afcbab5b994d99da51a1ee9c7a7e19a3b6faecc2a827246a3f39e67b`. **No byte comparisons at C were possible: the backend rejects all attachments (CS-07).**

## Summary
Counts by status: **pass 13, fail 1, flaky 0, blocked 11, not-supported 5** (30 scenarios CS-01…CS-47).

The composer core is sound: recipients (name-search pick, paste/address, dedupe, remove, display-name parse), empty-subject and external-recipient warnings with Cancel/Send-anyway, invalid-recipient rejection with fields retained, autosave drafts visible in both A and B, in-place draft updates, draft send (Drafts entry removed, one Sent, one at C), plain reply/reply-all/forward with server-side quoting and correct threading subjects, and the no-undo send path (exactly one copy each side) all agree with Outlook. Two real defects stand out for dev: **Discard does not delete the autosaved server draft** (CS-24, fail) and **Escape inside a recipient field discards the whole composer** (CS-47/CS-02 hazard). Attachments are entirely unsupported at the backend (`AttachmentsUnsupported`) despite a working attach UI — recorded as app-gap/not-supported with correct send-time failure handling, plus a silent-strip-on-autosave observation. Undo send does not exist in practice (backend always returns 0; the toast Undo is a stub), so CS-40/42 are not-supported/blocked rather than passes. Several scenarios are blocked by harness limits (body-text entry, C-side true-reply for multi-turn threads, pop-out windows, synthetic transport faults) and say so explicitly; none of the passes depend on those paths.

## Results
| ID | Title | Status | Time | Evidence |
|---|---|---|---|---|
| CS-01 | Open composer (toolbar/shortcut/contact), sender | pass | 10:58Z | shortcut opens, From=me.lotfi; **no toolbar New-mail button exists** in mail view (partial) |
| CS-02 | Recipient entry | pass | 10:59Z | name pick, paste, dedupe, remove, display-name verified; Persian-name search: no suggestions; separators/paste-multi not driven |
| CS-03 | Cc/Bcc + Bcc privacy | pass | 11:00Z | C received; Bcc absent at C; self copies in me mailbox |
| CS-04 | Subject handling | pass | 11:02–11:05Z | empty→prompt+Cancel; 170-char and Persian subjects intact at C |
| CS-05 | Body formatting | blocked | 11:06Z | editor is a plain `<textarea>` (buttons insert text markers); body-entry harness unreliable |
| CS-06 | Signature / from identity | pass | 11:06Z | From=account email; signature is a static `-- Signature` placeholder line only |
| CS-07 | Attachments | not-supported | 11:12Z | UI attach + tile + remove work; backend rejects **all** attachments (`AttachmentsUnsupported`), nothing sent |
| CS-08 | Attachment reminder | blocked | 11:05Z | logic exists (`preSend` regex) but body text never committed via harness → no prompt seen |
| CS-09 | Inline images | not-supported | 11:06Z | no insert-image control (Attach only) |
| CS-10 | External-recipient warning | pass | 11:06Z | warning dialog with Cancel/Send-anyway (warnExternal on); cancelled, never sent (non-deliverable `.invalid.example`) |
| CS-11 | Importance / read receipt | not-supported | 11:06Z | no such controls in composer or Send-options menu |
| CS-12 | Send later / schedule | not-supported | 11:06Z | menu item exists; selecting it only toasts “Send later…” (stub) |
| CS-13 | Window modes | pass | 11:10Z | inline tested throughout; Keep-draft dialog on close-with-content; pop-out/minimize not driven |
| CS-20 | Autosave draft A+B | pass | 11:00Z | draft in A Drafts and B Drafts with marker subject |
| CS-21 | Reopen/edit draft updates in place | pass | 11:08Z | B showed same single draft with edited subject |
| CS-22 | Edit in B → A updates | pass | 11:44Z | B edit (`BEDIT`) appeared in A after periodic sync (~10 min; delayed by pre-sync-on-open build — see note) |
| CS-23 | Send a draft from A | pass | 11:09Z | Drafts entry removed; Sent 1; C 1 |
| CS-24 | Discard a draft | **fail** | 11:10Z | Discard closes composer but server draft **remains** in A+B Drafts (no delete call) |
| CS-25 | Draft with attachments survives | not-supported | 11:12Z | attachment silently stripped on autosave (backend validation); send-time rejection is explicit |
| CS-30 | Reply | pass | 11:22Z | To=sender, `RE:` subject, server quote at C, threaded |
| CS-31 | Reply all | pass | 11:29Z | To=sender-only; self-Cc correctly excluded; Cc-preserved subcase impossible pair-only |
| CS-32 | Forward | pass | 11:25Z | empty To initially, `FW:` subject, original quoted at C |
| CS-33 | Reply to Persian mail | pass | 11:27Z | Persian quote intact at C (`cs33fa01` present) |
| CS-34 | Reply to meeting/calendar/empty | pass | 11:30Z | meeting reply → toast “This message cannot be replied to or forwarded.”; empty-body subcase not separately fixtured |
| CS-35 | Reply in multi-message thread | blocked | — | no multi-turn single-conversation thread producible (C-reply harness blocker, DL-06 precedent) |
| CS-40 | Undo send | not-supported | 11:31Z | backend always returns `undo_seconds: 0`; toast Undo action is a stub (re-toasts “Message sent.”) |
| CS-41 | No undo: one copy each | pass | 11:32Z | “Message sent.” toast; A Sent 1; C 1 |
| CS-42 | Undo-delay values obeyed | blocked | 11:31Z | setting input not committable via harness; backend ignores it anyway (hardcoded 0) |
| CS-43 | Invalid recipient | pass | 11:30Z | error shown, fields retained, nothing sent |
| CS-44 | Synthetic send failure | blocked | — | attachment-rejection path verified (error + draft kept + no retry); true transport fault needs mock/fault injection |
| CS-45 | Unknown-outcome guard | blocked | — | recovery path exists in code; not induced (no fault injector) |
| CS-46 | Close during undo / quit | blocked | — | no undo window exists; app quit not permitted (operator session) |
| CS-47 | Keyboard | blocked | 10:59Z | Escape-in-recipient discards composer (see Failures-class developer note CS-02); Mod+Enter chord not delivered by harness |

## Failures

### CS-24 Discard a draft  [class: app-bug]
- **First seen:** run e2e-20261216-cs04, attempts 1 and 2 both failed (CS-10 draft survival + dedicated CS-24 draft).
- **Preconditions:** autosaved draft `[E2E e2e-20261216-cs04] CS-24 discard me seq24` present in A Drafts and B Drafts (B row 2:40 PM).
- **Steps:** 1) Open composer (Ctrl+N), add recipient `a.sedighi@bluteam.ir`, subject `[E2E e2e-20261216-cs04] CS-24 discard me seq24`; wait >900 ms autosave. 2) Confirm draft exists in B Drafts (OWA) and app search (`draft=True`). 3) Click Discard (×). 4) In “Keep draft?” dialog click **Discard**. 5) Re-check A Drafts search and B Drafts list.
- **Expected (Outlook):** the draft is removed in both A and B; Drafts counts drop by one.
- **Observed (app):** composer closes, but the draft **remains** in both A Drafts (`search` total=1, `draft=True`) and B Drafts. Code inspection confirms the mechanism-level fact (stated as observed behavior, not root-cause): both Discard handlers in `composer.tsx` call only `setDiscardOpen(false); onClose();` — no draft-delete request is issued anywhere (no discard/delete-draft mutation exists in the UI data layer). The same survival was seen for the CS-10 probe draft.
- **Evidence:** `/tmp/opencode/e2e/e2e-20261216-cs04/evidence/04/notes.md` (CS-24 sections); ledger lines `CS-24` (create_draft + manual B `delete_draft` at cleanup).
- **Scope hint:** does *any* user path delete a server draft (list-level Delete on a draft row goes to Deleted Items as mail — different operation)? What should Discard-then-keep-autosave semantics be vs. Outlook OWA, where discarding a compose removes its draft?
- **Does it reproduce offline?** Yes — mock transport: save a draft, discard via dialog, assert no DELETE/move call was made and the draft persists. Model: composer autosave + discard dialog.

### CS-02/CS-47 Escape in a recipient field discards the whole composer  [class: ux]
- **First seen:** run e2e-20261216-cs04, once (CS-02 Persian-name search probe); related discard-dialog behavior re-observed in CS-10/CS-13 flows.
- **Preconditions:** new composer with two valid recipient chips (Ashkan + display-name self) and an in-progress recipient query (`اشکان` typed, suggestions open/empty).
- **Steps:** 1) Focus To field, type query. 2) Press Escape (intending to close suggestions — the field's own handler does exactly that). 3) Observe.
- **Expected (Outlook):** Escape closes the suggestion popup only; the composition and chips remain.
- **Observed (app):** the window-level keyboard controller treats Escape-in-typing-field as the composer `dismiss` action first (`keyboard-controller.tsx`: typing-field Escape → `runAction('dismiss','composer')`), opening “Keep draft?”; the subsequent harness Tab+Enter activated **Discard**, closing the composer entirely. In the real UI the dialog is a safety net, but the first Escape already escalates a popup-dismiss into a composition-dismiss prompt — a misfire risk while composing.
- **Evidence:** notes CS-02 section; `keyboard-controller.tsx` typing-field Escape branch; `recipient-field.tsx` own Escape handler (preempted).
- **Scope hint:** do other fields (subject/body) have the same escalation? Does the dialog’s initially focused button vary (Tab+Enter landed on Keep once and Discard-equivalent once in this run — focus order needs a deterministic check)?
- **Does it reproduce offline?** Yes — unit-level: dispatch Escape keydown with target inside the recipient input while suggestions are open; assert composer state/dialog.

## Blocked, skipped, env
| ID | Status | Reason / what unblocks |
|---|---|---|
| CS-05 | blocked | Body editor is a plain controlled `<textarea>`; formatting buttons mutate text (bullets/links as text markers). Harness text entry into that textarea is unreliable (dropped/doubled), so rendered formatting at C could not be verified. Unblocks with a bridge or keyboard-faithful entry; dev note: no rich-text (contenteditable) editor exists to test. |
| CS-08 | blocked | Reminder logic exists (`preSend` regex on body, incl. Persian `پیوست`) but the probe body never committed via harness, so no prompt was observed. Re-run with reliable body entry. |
| CS-35 | blocked | Requires a multi-turn conversation in one folder. Producing turn 2 needs a true C→me reply, which the OWA harness cannot send (DL-06 precedent: 4 click methods failed; draft persisted). Unblocks with a working reply path. |
| CS-42 | blocked | `undoSeconds` input (Settings→Mail, 0–30) could not be committed via WebDriver (controlled number input; type/key/ArrowUp all left persisted value 0 — value verified unchanged at end, so nothing to restore). Backend also hardcodes 0. Re-test after harness fix; expect not-supported until backend implements a delay. |
| CS-44/CS-45/CS-46 | blocked | No fault injector (mock Exchange / network fault) in this harness; app quit is the operator's session. Partial evidence gathered: backend `Rejected` path (attachments) shows error, retains draft, never auto-retries; `stopForRecovery` copy for unknown outcomes exists in code. Unblocks with the area-09-style fault harness. |
| CS-47 (send chord) | blocked | Mod+Enter (`Ctrl+Enter` via WebDriver) did not trigger send in Area 03 (3 attempts) — chord delivery vs. shortcut regression indistinguishable here. Button send verified throughout. |
| CS-22 (timeliness) | blocked (subcase) | B-edit reached A only via the periodic sync (~9–10 min), because this build predates sync-on-open (same root as Area 03 DL-12). Content correctness passed; timeliness re-test on a sync-on-open build. |
| CS-01 (toolbar/contact), CS-13 (pop-out/minimize), CS-34 (empty-body), CS-02 (separators/paste-multi, Persian-name suggestions) | blocked (subcases) | No mail-view New button exists (shortcut/palette/tray entries verified by code); People-view mail compose not navigated; pop-out opens a separate Tauri window outside the WebDriver session; empty-body reply fixture not produced; multi-address paste needs clipboard events the harness lacks; Persian query `اشکان` returned no suggestions (people search may be Latin-only — dev to confirm intent). |

## Timings
| Event | Measured |
|---|---|
| Autosave latency (edit → draft in B) | ≤2.5 s to B Drafts row visibility (900 ms debounce + save) |
| CS-03 C receipt | send-click 11:00:42Z → C search mentions=1 by 11:01:03Z (≤21 s incl. polls) |
| CS-30 reply C receipt | send-click 11:22:29Z → C mentions by 11:22:50Z |
| CS-22 B-edit → A-visible | B edit ~11:33Z → A subject updated by 11:44Z (periodic sync; see Blocked) |
| CS-41 send | click 11:32:10Z → “Message sent.” toast immediate; C by 11:32:31Z |

## Parity notes
- Outlook OWA discarding a compose removes its draft; the app's Discard leaves the autosaved draft behind (CS-24 fail). OWA's draft editor also sends attachments the app rejects outright (CS-07 gap).
- OWA compose offers Importance and richer send options; the app's Send-options menu has only the “Send later…” stub (toast only) and “Send and archive”.
- Bcc handling matched: C copy shows no Bcc and no Cc leak of the Bcc recipient; the app-side Sent copy reads `to/cc/bcc` empty via API (see Observations) even though delivery is proven — an app-store fidelity gap, not a delivery gap.
- `FW:` prefix has no following space (`FW: [E2E …]`), while `RE:` does (`RE: [E2E …]`) — cosmetic inconsistency in `response-draft.ts`.

## Cleanup
Ledger: `/tmp/opencode/e2e/e2e-20261216-cs04/ledger.jsonl` (61 lines). Evidence: `/tmp/opencode/e2e/e2e-20261216-cs04/evidence/04/notes.md`.

Removed:
- **Mail B:** Inbox bases (CS-30/31/32/33, CS-03 self-copy); Sent copies (CS-03, CS-04×3, CS-08, CS-10-edited, CS-30/31/33 RE, CS-32 FW, CS-41); Drafts CS-24 + CS-25 (clicked Delete in B Drafts; see remains).
- **Mail C:** Sent bases (CS-30/31/32/33); Inbox received copies (CS-30/31/33 RE, CS-32 FW, CS-04 seq04 + seq04P, CS-08, CS-10-edited, CS-41).
- **Settings:** none changed net (`undoSeconds` stayed 0, `warnExternal=true`, `syncPaused=false` — verified).

Remains (for the operator):
- **B Deleted Items:** ~13 cs04 copies (app search total=18: 13 in Deleted Items + CS-24/CS-25 drafts still flagged Drafts in app — the B Drafts Delete clicks moved them but app still lists them as drafts; verify in B Drafts and delete CS-24 + CS-25 (`…seq25 BEDIT`) drafts individually, then purge Deleted Items copies).
- **C Inbox:** CS-03 received copy (below the virtualized head; purge-by-subject missed it).
- **C Deleted Items:** the C Sent/Inbox copies deleted this run now sit there; purge individually.
- **C Drafts:** pre-existing noise from earlier runs (DL-06 reply draft, 11:18 PM `(No subject)`, f88c 8:38/8:49 PM drafts) — untouched; delete individually.
- **B Drafts pre-subject ghost:** the `(No subject)` 2:29 PM draft (participants Ashkan+Mehdi) positively identified during CS-20 as this run's pre-subject autosave of the CS-03 compose — delete individually.
- No calendar events/folders/rules created. `lease-write` released (verified free 11:44Z). Tester tabs: none opened.

## Observations
- **Silent attachment strip on autosave:** attaching a file and letting autosave run saves the draft *without* the attachment and shows no rejection (only the send-time error is explicit). A user could believe a draft includes an attachment it lacks — CS-25. (Send-time handling itself is exemplary: explicit error, fields/draft retained, nothing sent, no retry.)
- **Recipient fields read empty for own-originated items:** `get_message`/`get_conversation` return `to/cc/bcc=[]` for app-sent messages and app drafts (CS-03 Sent copy, CS-10/CS-25 drafts, DL-22 in Area 03), while delivery to C is proven and B rows show participants. Consequence visible to users: Edit-draft reopens with an empty To field (CS-21). Same family as Area 06 MC-30 (attendees lost). Dev should check whether the store/sync re-read strips recipient fields for own items.
- **Textarea body entry via automation is unreliable in both directions:** text sometimes drops entirely, sometimes duplicates (DL-20 body arrived doubled). CS-08/CS-05 and all body-token checks inherit this; several C copies show `(No message text)` for bodies typed this way. Reported as harness limits, not app failures — but devs reproducing CS-05/CS-08 should use manual/bridge entry.
- **Rapid compose-after-send race (recurring):** starting a new compose within ~12 s of a Send click twice lost the new composition silently (DL-23, CS-04 Persian attempt 1). Retry alone always worked. Worth a dev look alongside DL-23's flaky block — the pattern now has two independent sightings.
- **Pre-subject autosave ghosts:** autosave fires before the subject exists, creating `(No subject)` drafts in both stores (positively identified at CS-20). Combined with CS-24 (Discard never deletes), these ghosts accumulate in users' Drafts.
- **`cc` duplication (DL-07 carryover):** `get_message` returned Cc to me twice for the To+Cc+Bcc self-mail — left as a minor data-quality note.
- **Settings commit via harness:** the Undo-delay number input ignored type/key/ArrowUp commits (persisted value stayed 0, verified). Same controlled-input class as the textarea issue; no setting was left changed.
