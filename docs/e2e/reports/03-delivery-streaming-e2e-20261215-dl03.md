# Area 03: delivery and streaming: run e2e-20261215-dl03

## Header
- Run ID: `e2e-20261215-dl03`; date: 2026-12-15 (19:07Z–20:07Z); commit `2ad396785cea5887f8f5989b711e64431ff84673`. Tree was **dirty from concurrent dev work** (5 files modified: `apps/desktop/ui/src/api/types.ts`, `apps/desktop/ui/src/components/mail/message-list.tsx`, `apps/desktop/ui/tests/narrow-mail-layout.test.tsx`, `crates/app-runtime/src/lib.rs`, `crates/app-runtime/src/scheduler.rs`, plus untracked docs). The tester made no code changes **except test-harness scripts** under `/tmp/opencode/mail-agent-e2e06/` (send/reply helpers for this run).
- App build: native Tauri window via the existing `fix/e2e` WebDriver harness (`tools/e2e/a.mjs`), existing server process (PID 2285581) and attached session (port 33673, session `28fa6fd4-…`). **Running binary is not HEAD:** `/proc/3587072/exe` sha256 **`8a4b12f74d03f37a56d978ff89b…`** (full: `8a4b12f74d03f37a56d75785b9492d49f8809e91973d3ccd88b9e85b978ff89b`), started 2026-12-15T18:50:23Z; the on-disk binary was later replaced (sha256 `4a2ab651631898d2f7764b88eea1432125939ef0f2d0ccc4fd8747573e01d95b`, deleted-inode replaced). Data directory: isolated copy `round6-a` under `/tmp/opencode/e2e/live-20261213-wuyaWZ/` (not the real store). **Deviation from the area file/runbook:** the planned debug HTTP bridge and Playwright MCP servers do not exist; the native window was driven instead, as in Areas 06/01. The running binary **predates sync-on-open** (that handler exists only in the uncommitted dirty diff: `message-list.tsx` folder-open effect + `lib.rs` `SyncAction folder`) and predates the 20 s focus-stale threshold (HEAD has 120 s). Per the area file ("A build made before sync-on-open … mark DL-12 to DL-16 `blocked`, not `fail`"), DL-12…DL-16 and the open-folder subcases of DL-25/DL-30 are blocked on this build; empirical corroboration is recorded under DL-12.
- Sessions: **A** native app, account `me.lotfi@bluteam.ir`, real Inbox verified. **B** OWA on 9232, verified `me.lotfi@bluteam.ir` (oracle). **C** OWA on 9233, verified `a.sedighi@bluteam.ir`. C's Chrome CDP hung for ~1 min at ~19:30Z (compositor errors in its journal) and recovered without restart or sign-in change; identity re-verified after.
- Tester: `area03`, 2026-12-15T19:07Z–20:07Z.
- Leases: `lease-write` held for the whole run (flock holder, released at cleanup end; verified free). No `lease-app` (no restart; the operator's native session was left running).
- Settings at run start: `markRead=never`, `conversationView=true`, `readingPane=right`, `language=en`, `notifications=false`, `notificationPreview=false`, `syncInboxSeconds=30`, `syncAllSeconds=600`, `syncPaused=false`. Stream state fluctuated `connecting` ↔ `connected` during the run (Settings status line showed "Up to date · Live (streaming)" at 19:39Z); poll fallback delivered throughout.
- Deviations: window minimize/unfocused and Settings/calendar parking subcases of DL-02 not driven (no window control in harness); network-offline (DL-08/DL-15) substituted with the app's own Sync-pause; DL-33 (restart) not run — needs a `lease-app` window; DL-35 not run — no synthetic server-error injector exists (and outside-address provocation is forbidden). App-side sends required working around the harness composer (see Failures/Observations): recipient chip via `type`+Enter, Send via footer button selector; Ctrl+Enter chord did not fire (observation for area 04).

## Summary
Counts by status: **pass 14, fail 0, flaky 1, blocked 12, not-supported 1** (28 scenarios DL-01…DL-16, DL-20…25, DL-21…24, DL-30…35; DL-17–19 do not exist in the area file).

Inbox streaming/polling is healthy on this build: every inbound fixture from C arrived in the app with no manual refresh, median ~3.3 s send-click → sync-upsert (well inside the 15 s budget and the ~30 s poll floor), exactly once, in order, including bursts, paused-sync catch-up (+0.7 s after Resume), and long-session probes. Outbound from the app works: plain, Bcc-self, and quick-succession sends reached C with exactly one Sent copy in A. The serious gaps are **build-shaped, not regressions**: sync-on-open and the 20 s return-to-window full sync do not exist in the running binary (DL-12…16 blocked by the area-file rule, with empirical stale-folder evidence), and two harness limits (C-side true-reply send, app textarea body entry) block DL-06/DL-07-indicators/DL-22/DL-24 without implicating the app. One flaky (DL-23) is most consistent with a harness race during back-to-back composition. Nothing failed against Outlook as oracle.

## Results
| ID | Title | Status | Time | Evidence |
|---|---|---|---|---|
| DL-01 | Plain mail C→A, no refresh | pass | 19:08Z | synclog upsert +9.3 s; `evidence/03/dl01-snapshot.json` |
| DL-02 | Arrival while on another folder | pass | 19:10Z | arrived while app on Sent Items (+3.1 s); Settings/calendar/minimized subcases not driven (see Blocked notes) |
| DL-03 | Arrival with reader open / list scrolled | blocked | 19:11Z | reader-open subcase passed (open message unchanged); scrolled-away subcase not achieved — PageDown moved selection, list stayed at top |
| DL-04 | Burst + spaced, order, no dupes | pass | 19:12–19:15Z | 6/6 present once, ordered; burst spacing limited by compose time (~24 s/send) |
| DL-05 | Large body + attachments arrive | pass | 19:23–19:26Z | row first, 87 KB body + 87 KB attachment available; `evidence/03/dl05-conv.json` |
| DL-06 | Thread grouping on arrival | blocked | 19:27–19:34Z | C true-reply unsendable in harness (4 click methods); draft remains in C |
| DL-07 | Importance / Cc / Bcc indicators | blocked | 19:37Z | mail arrived once (To+Cc+Bcc to me); high-importance + category subcases not producible in harness |
| DL-08 | Offline → online catch-up | pass | 19:40–19:41Z | sync-paused: absent at +35 s; Resume → upsert +0.7 s, exactly once |
| DL-09 | New-mail signals | pass | 19:41Z | unread count/sidebar updated; notifications disabled ⇒ correctly silent; no toast observed |
| DL-10 | Delete/move in B reflected in A | pass | 19:41Z | B-delete → app deletes=1, search 0, sidebar 80→79; move subcase not driven |
| DL-11 | Edit/recall on server | not-supported | 19:42Z | OWA harness exposes no Recall/Edit for these mailboxes |
| DL-12 | Open-folder sync | blocked | 19:43Z | build predates sync-on-open (area-file rule); empirically stale on open, zero sync events |
| DL-13 | Return-to-window sync | blocked | — | build threshold is 120 s (HEAD), not 20 s; unfocus not driven |
| DL-14 | Rapid folder switching | blocked | 19:43Z | same build reason; 3 folders switched with no freeze/blank, but zero sync calls (feature absent) |
| DL-15 | Open-folder sync while paused/offline/error | blocked | — | depends on DL-12 feature |
| DL-16 | Counts after open-folder sync | blocked | — | depends on DL-12 feature |
| DL-20 | Plain A→C, one Sent copy | pass | 19:48Z | C received; A Sent exactly 1 |
| DL-25 | Sent-copy latency | pass | 19:48–19:50Z | Sent visible via send receipt immediately; C <~15 s; open-folder subcase blocked with DL-12 |
| DL-21 | A→C with Bcc to me | pass | 19:50Z | C copy + B copy arrived; no Bcc leak in C |
| DL-22 | Persian body A→C | blocked | 19:51–19:53Z | body-entry harness failure; app saved empty-body Sent copy (see Observations) |
| DL-23 | Two quick sends | flaky | 19:48–19:50Z | attempt 1: 2nd send vanished; retry alone: both delivered exactly once |
| DL-24 | C reply threads under A original | blocked | — | same C-reply harness blocker as DL-06 |
| DL-30 | Latency table | pass | 19:08–19:55Z | Timings section (every measurement) |
| DL-31 | Stream loss → poll fallback → resume | pass | 19:07–19:54Z | arrivals landed during `connecting`; `connected` observed later; forced-loss not induced |
| DL-32 | Long idle then mail | pass | 19:55Z | app up 66 min; probe upsert +2.6 s |
| DL-33 | Start after mail arrived | blocked | — | needs restart (`lease-app` window); not run |
| DL-34 | Counts under churn | pass | 19:54Z | app Inbox 1432/81 = B badge 81 at settle |
| DL-35 | Server error during sync | blocked | — | no synthetic error injector; `lastError=null` throughout |

## Failures

### DL-23 Two sends in quick succession  [class: ux]
- **First seen:** run e2e-20261215-dl03, attempt 1 failed, immediate retry (second send alone) passed → `flaky`.
- **Preconditions:** app composer working (DL-20 passed minutes earlier); recipient `a.sedighi@bluteam.ir`.
- **Steps (attempt 1):** 1) Compose `[E2E e2e-20261215-dl03] DL-23 quick first seq23a` in A, Send click at 1797364124915 (19:48:44Z). 2) Immediately (composer closed) Ctrl+N, fill second message `…DL-23 quick second seq23b`, Send click at 1797364136094 (19:48:56Z). 3) Check A Sent + C Inbox.
- **Expected (Outlook):** both messages in C Inbox, distinct, once each; A Sent holds both copies.
- **Observed (app):** first send delivered (A Sent recv 19:48:49Z, C mentions=1). Second send: **no Sent copy, no draft, no error alert** (`seq23b` search total=0 in app; C mentions=0 at +40 s). Composer had closed, indistinguishable from success. Retry of the second send alone minutes later delivered normally (recv 19:50:00Z, C mentions=1, A Sent total DL-23=2).
- **Evidence:** `/tmp/opencode/e2e/e2e-20261215-dl03/evidence/03/notes.md` (DL-23 section); ledger lines for DL-23.
- **Scope hint:** is a compose started within ~12 s of a previous Send dropped somewhere between the UI and the runtime (e.g. send-in-flight guard discarding the new draft), or did the harness race the previous send's/autosave's completion? The tester cannot distinguish these from outside; a dev should check whether rapid Ctrl+N + Send can lose a composition silently.
- **Does it reproduce offline?** Likely yes with a mock transport: two `send` calls ~10 s apart with instrumented draft creation. Model rapid successive compose→send cycles and assert both receipts exist.

## Blocked, skipped, env
| ID | Status | Reason / what unblocks |
|---|---|---|
| DL-03 (scrolled subcase) | blocked | Reader-open subcase passed (DL-02 stayed open, DL-03 prepended). Scroll-away precondition could not be established: PageDown keys moved the *selection* (reader changed to an older message) instead of scrolling the list viewport. Unblocks with a harness that can scroll the virtual list without moving selection, or a bridge. |
| DL-06, DL-24 | blocked | C-side true-reply cannot be sent by the OWA harness: reply compose opened from the DL-06 base would not send via toolbar mouse-click, JS click, last-of-two Send buttons, or `owa-sendnow` (the draft persisted in C Drafts). Body text also landed in the wrong editor on the first attempt. Unblocks with a working OWA reply path (bridge or fixed compose automation); then DL-06 = B→C base + C reply → app grouping/badge/top-row, DL-24 = A→C + C reply threading. |
| DL-07 (importance/category subcases) | blocked | OWA compose harness exposes no Importance control (searched buttons/menuitems: "no importance button found") and no category application was attempted. Cc/Bcc/To-to-me subcase delivered (single merged copy; `get_message` shows to=[me], cc=[me, me-duplicate], bcc=[] — Exchange merges same-recipient copies; see Parity notes). Unblocks with importance/category-capable compose (bridge/manual OWA). |
| DL-12, DL-14, DL-15, DL-16 | blocked | Running binary (sha256 `8a4b12f7…`, started 18:50:23Z) predates sync-on-open: the handler exists only in the uncommitted dirty tree (`message-list.tsx` open-folder effect, `lib.rs` `SyncAction folder`). Per area file these are `blocked`, not `fail`. Empirical corroboration: opening Deleted Items/Archive/Junk at 19:43Z produced **zero** folder-sync events in the sync log and stale lists (DL-01, deleted in B at 19:41Z, absent from Deleted Items top rows; Deleted total stayed 2228 vs server +1 until the periodic sync-all). Re-run on a build containing sync-on-open. |
| DL-13 | blocked | Same build reason, plus threshold mismatch: HEAD code is 120 s stale-while-unfocused, area expects 20 s (dirty diff changes it to 20 s). Window unfocus also not drivable in harness. Re-run on post-fix build. |
| DL-22 | blocked | App composer body could not be filled reliably through the harness (Persian and ASCII `textarea` entry both failed to commit in the retry; DL-20's body entered doubled). Attempt 1 was sent with an empty body and empty `to[]` in the saved Sent copy, and C never received it. This is primarily a harness limit (controlled-textarea `/value` + React `onChange`), **but** the empty-body/empty-recipient Sent copy is app-observable and worth a dev check (see Observations). Unblocks with a bridge or keyboard-faithful body entry. |
| DL-33 | blocked | Requires restarting the app (`lease-app`); the running instance is the operator's session and was not to be disturbed. Run in an exclusive window (area 09 overlap). |
| DL-35 | blocked | No synthetic server-error injector exists in this harness; provoking errors with outside addresses is forbidden by safety rules. `lastError` stayed `null` and no banner/error appeared all run. Unblocks with a mock/fault-injection bridge. |
| DL-02 (Settings/calendar/minimized), DL-08/DL-15 (true network offline), DL-10 (move subcase) | blocked (partial) | Subcases not driven: no window minimize/focus control, no app-scoped network block, no OWA move helper in harness. The driven subcases (other-folder parking, sync-pause catch-up, B-delete reflection) passed. |

## Timings
Send-click = mouse-click timestamp recorded by the harness (`Date.now()` at click). App-visible = sync-log folder event with `upserts≥1` for the Inbox (content-free diagnostic from the app process journal, `MAIL_AGENT_SYNC_LOG=1`), cross-checked with app `search` totals. All times UTC.

| # | Scenario | Send-click (epoch ms) | App upsert (epoch ms) | Δ send→app | Notes |
|---|---|---|---|---|---|
| 1 | DL-01 plain | 1797361721924 | 1797361731251 | **9.3 s** | ms=438, newUnread=1 |
| 2 | DL-02 (app on Sent) | 1797361823257 | 1797361826333 | **3.1 s** | sidebar 68 while view stayed Sent |
| 3 | DL-03 (reader open) | 1797361883096 | 1797361885984 | **2.9 s** | open reader unchanged |
| 4 | DL-04a burst | 1797361922356 | 1797361926325 | **4.0 s** | |
| 5 | DL-04b burst | 1797361945814 | 1797361951362 | **5.5 s** | |
| 6 | DL-04c burst | 1797361969257 | 1797361981029 | **11.8 s** | slowest; still <15 s budget |
| 7 | DL-04d burst | 1797361992733 | 1797361996031 | **3.3 s** | |
| 8 | DL-04e spaced | 1797362047738 | 1797362051004 | **3.3 s** | |
| 9 | DL-04f spaced | 1797362108328 | 1797362111017 | **2.7 s** | |
| 10 | DL-05 large (retry) | 1797362722932 | 1797362726094 | **3.2 s** | row first; body read after |
| 11 | DL-05 attachment | ~1797362777000 (approx) | 1797362781318 | **≈4 s** | click time not timestamped by that helper |
| 12 | DL-07 To+Cc+Bcc | 1797363462908 | 1797363466260 | **3.4 s** | single upsert event |
| 13 | DL-08 catch-up | resume-click 1797363680224 | 1797363680934 | **0.7 s** | after Resume; mail sent 19:40:33Z while paused, absent at +35 s |
| 14 | DL-32 idle probe | 1797364558613 | 1797364561242 | **2.6 s** | app up 66 min |

Inbound summary (rows 1–12, 14): min 2.6 s, median 3.3 s, max 11.8 s — all within the 15 s Outlook→app budget; several arrivals beat the 30 s poll floor, consistent with streaming being live part of the time plus luck-of-phase polling the rest.

Outbound (A→C):
| # | Scenario | Send-click | A Sent visible | C visible | Notes |
|---|---|---|---|---|---|
| O1 | DL-20 plain | ~19:48:06Z (recv stamp) | by 19:48:28Z search (receipt-based, `draft=false`) | by 19:48:28Z (≤~22 s incl. harness sleeps) | exactly 1 copy each |
| O2 | DL-23a quick-1 | 1797364124915 (19:48:44Z) | recv 19:48:49Z | mentions=1 by 19:49:15Z | |
| O3 | DL-23b retry | 1797364198579 (19:49:58Z) | recv 19:50:00Z | mentions=1 by 19:50:18Z | attempt 1 lost (see Failures) |
| O4 | DL-21 Bcc-self | 1797364249489 (19:50:49Z) | recv 19:50:53Z | B-copy + C-copy by 19:51:29Z | |
| O5 | DL-22 attempt-1 | 1797364304844 (19:51:44Z) | recv 19:51:46Z (empty body) | **never arrived** (+40 s checks) | see Blocked DL-22 |

Non-Inbox folder rows (DL-30 requirement): Deleted Items change (DL-01 deleted in B 19:41:56Z) was still invisible in A at 19:43Z after opening the folder (stale list, total 2228) — "opened" row = **absent on this build** (sync-on-open not in binary; see DL-12). Periodic sync-all refreshed it later (Deleted total 2229 by 19:56Z at settle; 2249 after cleanup deletes). Return-to-window row: not measured (DL-13 blocked).

## Parity notes
- B (Outlook) shows DL-07 (To+Cc+Bcc all to me.lotfi) as a single row; the app likewise holds one message. `get_message` in the app returns `to=[me]`, `cc=[me, me]` (duplicate), `bcc=[]` although the compose had a Bcc chip — consistent with Exchange merging same-mailbox copies and dropping Bcc on the delivered copy. Worth a dev look only if Cc duplication is unexpected (the duplicate `cc` entry is app-observable).
- Outlook B list rows strip `Canceled:`/`Accepted:` prefixes in some views (seen in Area 01); streaming rows matched after normalization.
- The app's Settings status line distinguishes "Live (streaming)" vs "Connecting…" vs "Checking every 30 s" with a reason field (`settings-view.tsx` Diagnostics) — observed live; DL-31's fallback path is user-visible by design.
- No in-app new-mail toast was observed after any arrival (DL-01…DL-08, DL-32). Either none exists or toasts expired between snapshots; DL-09 records "not observed" rather than absent.

## Cleanup
Ledger: `/tmp/opencode/e2e/e2e-20261215-dl03/ledger.jsonl` (68 lines: 27 sends/writes incl. 1 accidental prior-run resend, 41 cleanup deletes). Evidence: `/tmp/opencode/e2e/e2e-20261215-dl03/evidence/03/` (notes.md, snapshots, DL-05 captures).

Removed:
- **Mail B (me.lotfi):** Inbox — DL-02, DL-03, DL-04a–f, DL-05 (both copies), DL-05-attachment, DL-07, DL-08, DL-32, DL-21 Bcc copy; Sent — DL-06 base, DL-20, DL-21, DL-22, DL-23a, DL-23b. App settle-back confirms: Inbox total 1417 / unread 66 and Sent 310 — exactly the pre-run values.
- **Mail C (a.sedighi):** Sent copies of DL-01, DL-02, DL-03, DL-04a–f, DL-05 (both), DL-05-attachment, DL-07, DL-08, DL-32 deleted.
- **Settings:** sync resumed (`syncPaused=false` verified); no language/theme/mark-read changes.

Remains (harness limits, listed for the operator — same pattern as Areas 06/01):
- **B Deleted Items:** ~21 dl03 copies (app search `e2e-20261215-dl03` total=22, all in Deleted Items) plus the accidental `[E2E e2e-20261215-f88c] RD plain` resend copy. Delete-click from Deleted Items does not permanently purge in this harness. Purge individually in OWA B.
- **C Inbox:** received copies of DL-20, DL-21, DL-23a, DL-23b and the DL-06 base (head-only purge could not reach the A→C copies; DL-22 never arrived in C). Delete individually in OWA C.
- **C Deleted Items:** the 14 deleted C Sent copies now sit there; purge individually.
- **C Drafts:** DL-06 reply draft (`Re: [E2E e2e-20261215-dl03] DL-06 thread base seq07`, 10:58 PM, token `dl06reply01`), a `(No subject)` draft from 11:18 PM created by failed sends (token `dl23…`/DL-23 text in preview), and the two pre-existing f88c noise drafts (8:38 PM / 8:49 PM). Delete individually in OWA C.
- **App Drafts (me mailbox):** `DL-22 persian retry seq22r` autosave draft from the discarded retry composer. Delete in the app or OWA B Drafts.
- No calendar events, folders, categories, or rules created. Tester tabs: none opened (existing operator tabs reused via CDP; left running). `lease-write` released and verified free at 20:07Z.

## Observations
- **Empty-send guard:** DL-22 attempt 1 produced a Sent copy whose stored message has `to=[]` and empty body (`get_conversation`), even though the composer showed a recipient chip at Send time. Either the runtime stripped recipients for this send, or the sync re-read of the Sent copy lost them (cf. Area 06 MC-30, where app-created events lost attendees). Dev should verify what an app send with a Persian/empty body stores; C never received the message.
- **Textarea body entry (harness):** WebDriver `type` into the React-controlled body `<textarea>` committed unreliably — DL-20's body arrived **doubled**, DL-22/DL-23 bodies did not appear in UI text at all, yet DL-20/23b delivered correct subjects. Treat app-composer body results here as harness-limited; area 04 should use a keyboard-faithful path.
- **Ctrl+Enter did not send** through the WebDriver harness (3 attempts, focus inside `[data-composer]`, no overlay; context logic in `keyboard-controller.tsx` should classify as composer). Send-button click worked. Possibly the chord is not delivered as `Mod+Enter` by WebKitWebDriver, or a real shortcut regression — area 04 to confirm.
- **DL-07 `cc` duplicate:** `get_message` returned the same recipient twice in `cc`. Minor data-quality note for dev (dedupe on ingest?).
- **Stream flapping:** bootstrap showed `stream.state=connecting` at 19:07/19:39/19:54Z and `connected` at 19:38Z, with the Settings line claiming "Live (streaming)" mid-run. No mail was missed in any state; DL-31's fallback held. Why the state oscillates on this server is a dev question (subscription lifetime?), recorded here without a guess at cause.
- **Sync-log cadence:** Inbox polls land every ~15–90 s (syncInboxSeconds=30 nominal, with jitter/coalescing); sync-all sweeps visible roughly every ~10 min. During DL-23's lost send, the log showed dense folder events around both Send clicks with no error lines.
- Session C Chrome (9233) froze its CDP endpoint for ~1 min at ~19:30Z (compositor "active for too long" in its journal) and recovered unaided; identities re-verified. No app involvement.
- One accidental resend: `owa-draft-send.mjs` (hard-coded prior-run token) sent the old `[E2E e2e-20261215-f88c] RD plain` draft to me.lotfi during DL-06 attempts (pair-internal only, ledgered, copy deleted to B Deleted Items; remains listed above).
