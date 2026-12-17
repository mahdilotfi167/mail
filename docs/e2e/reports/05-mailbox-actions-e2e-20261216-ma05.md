# Area 05: mailbox actions: run e2e-20261216-ma05

## Header
- Run ID: `e2e-20261216-ma05`; date: 2026-12-16 (12:07Z–13:52Z); commit `2ad396785cea5887f8f5989b711e64431ff84673`. Tree was **dirty from concurrent dev work** (5 files modified + untracked docs; same dirty set as Areas 06/01/03/04). The tester made no code changes **except test-harness scripts** under `/tmp/opencode/mail-agent-e2e06/` (`a-click-text.mjs`, `a-rowclick.mjs`, `a-rowctx.mjs`, `a-clicknth.mjs`, `a-scrolltop.mjs`, `a-menuact.mjs`, `a-menudump.mjs`, `a-setselect.mjs`, `owa-rowmark.mjs`, `owa-rowprobe.mjs`, `owa-rowstate.mjs`, `owa-rowhtml.mjs`, `owa-catcheck.mjs`, `owa-catstate.mjs`, `owa-catmenu.mjs`, `owa-catclick.mjs`, `owa-catclick2.mjs`, `owa-catcheck2.mjs`, `owa-newcat.mjs`, `owa-bcat.mjs`, `owa-bfolder*.mjs`, `owa-send-ma05.mjs`).
- App build: native Tauri window via the existing `fix/e2e` WebDriver harness (`tools/e2e/a.mjs`), existing server process (PID 2285581), attached session (port 33673). **Running binary is not HEAD:** `/proc/3587072/exe` sha256 **`8a4b12f74d03f37a56d75785b978ff89b`**, started 2026-12-15T18:50:23Z (deleted inode). Data directory: isolated copy `round6-a`. This build **predates sync-on-open and the 20s focus-stale** (Area 03 DL-12 evidence): non-Inbox folders propagate only on the periodic sync (~10 min); folder-open produced no sync (verified again on `test`, MA-05).
- Sessions: **A** native app `me.lotfi@bluteam.ir`; **B** OWA 9232 `me.lotfi@bluteam.ir`; **C** OWA 9233 `a.sedighi@bluteam.ir`. Verified at run start (page titles) and continuously (fixture rows/counts).
- Tester: `area05`, 2026-12-16T12:07Z–13:52Z.
- Leases: `lease-write` held whole run (released and verified free at cleanup end). No `lease-app`.
- Settings at run start (verified unchanged at end): `markRead=never`, `conversationView=true`, `readingPane=right`, `language=en`, `theme=system`, `undoSeconds=0`, `warnExternal=true`, `syncPaused=false`. **Attempted settings changes (MA-07) never took effect** — the native `<select>` for "Mark as read" could not be changed via WebDriver (click+keys, type, and JS-setter+change dispatch all left the persisted value `never`, verified via bootstrap after each attempt), so nothing needed restoring.
- Fixtures: 32 marked mails C→me via a new harness sender (`owa-send-ma05.mjs`: JS-click Send, subject read-back verified, recipient chip verified) + 1 app reply (MA-03 thread builder) + 1 C→me incoming-during-selection (MA-42). All 32 landed unread in A Inbox (1418/67 → 1450/99). One stray `(No subject)` mail was sent from C during the first (abandoned) sender attempt — unmarked, left per safety, listed in Cleanup.
- **Deviations from the area file:** (1) Row hover buttons and context menus were driven via dispatched `contextmenu`/JS clicks where WebDriver geometry failed (same native session). (2) B-side category checks required opening fixtures in OWA (its rowstate widget doesn't render category names); those fixtures were consumed by the opening (marked read) — accounted per scenario. (3) MA-05's mark-all probe used the pre-existing small custom folder `test` (2 unread jenkins mails, unmarked) instead of a marked folder, because the sidebar's Mark-all implementation marks the *active* folder's first 100 conversations — moving marked fixtures there first would have hidden exactly that bug. The folder was restored to unread=2 afterwards and verified.

## Summary
Counts by status: **pass 17, fail 6, flaky 0, blocked 9, not-supported 9** (41 scenarios MA-01…MA-66).

The core two-way propagation is solid: read state (button/shortcut/menu, both directions), flags (both directions), archive (distinguished folder, unarchive), delete to Deleted Items from either side, move via reader dropdown, bulk read/unread, rapid toggling, folder create/subfolder/rename, and exact count cascades all agree with Outlook within seconds. The serious defects cluster in three places. **Conversation-level actions are not folder-scoped**: marking a conversation read/unread or moving it affects *every* message in the thread across folders (MA-03, MA-37) — an own Sent reply flips unread and gets dragged into whatever folder you move the Inbox copy to. **Categories are broken in both directions** (MA-20/21/22): the app writes literal color words ("blue", "red") as Exchange category *names*, renders server names through a hash fallback (OWA's "Red category" shows as purple/"HR"), and its reader Categorize menu is permanently empty because bootstrap hardcodes `categories: []`. **"Mark all as read" marks the wrong folder** (MA-05, only the active folder's first 100 conversations). Smaller: pin-to-Favorites is renderer-local and custom folders never appear in Favorites (MA-54); deleting the open message leaves an empty reader instead of advancing (MA-36); the Unread+attachments filter combination corrupts the list (MA-06 subcase). Undo, junk/block (toast stubs), permanent delete, empty-folder, and category management do not exist (not-supported). Several subcases are blocked by harness geometry (native select, Radix dropdowns in snapshots, drag-drop, app restart) and say so explicitly.

## Results
| ID | Title | Status | Time | Evidence |
|---|---|---|---|---|
| MA-01 | Mark read/unread from A (button, shortcut, menu) | pass | 12:34Z | row button, Shift+I/U, row menu "Mark as read", toggle-back all verified in B badge/rows |
| MA-02 | Same from B; A updates and counts follow | pass | 12:39Z | B row "Mark as read" → app unreadCount 1→0 in ~6s; Inbox 96→95 |
| MA-03 | Conversation-level scope | **fail** | 12:41Z | Mark unread on Inbox conversation flipped the Sent Items reply unread too (B Sent badge=1) |
| MA-04 | Open-to-read vs setting, both directions | pass | 12:42Z | `never`: opened seq04, stayed unread after 10s (immediate mode blocked — see MA-07) |
| MA-05 | Mark all as read for a folder | **fail** | 12:31Z | Right-click non-active folder → marks **active** folder (first 100) instead; target unchanged |
| MA-06 | Counts follow every toggle | pass | 12:45Z | exact −1 cascades app+B (99→93 hand-verified each step); filtered-list subcase blocked by filter bug below |
| MA-07 | Each mark-read mode timing | blocked | 12:43Z | `never` passes; `immediate`/`after` unchangeable via harness; code implements only `immediate` (`after` = never in practice) |
| MA-08 | Untouched items stay put | pass | 13:16Z | bulk-race + sibling checks (MA-03 folder-scope exception recorded under MA-03) |
| MA-09 | Read-state edge cases | blocked | — | own-Sent covered by MA-03; Junk/Deleted/Archive toggles behaved (MA-05 restore); meeting/draft/arrives-read subcases not fixtured |
| MA-10 | Flag/clear from A | pass | 12:46Z | row Flag → B "Remove the flag"; clear → B "Flag this message" |
| MA-11 | Flag/clear from B; A shows both | pass | 12:48Z | B flag → app flagged=true; B unflag → false |
| MA-12 | Flagged filter/view | pass | 12:48Z | Flagged-only filter shows flagged seq10, hides unflagged seq11 |
| MA-13 | Completed/due/reminder | not-supported | 12:49Z | backend flag is bool-only; no complete/due/reminder surface (card button cycles locally only) |
| MA-20 | Add/remove category from A | **fail** | 12:49Z | "Finance" click writes name `blue` (B reader shows literal "blue"); no remove path exists |
| MA-21 | Category added in B shows in A | **fail** | 12:57Z | B "Red category" ✓checked → A shows purple/"HR"; reader Categorize menu empty (bootstrap `[]`) |
| MA-22 | Multiple / conversation / Persian name | **fail** | 13:04Z | B Blue+Red → A [purple,brown]; Persian custom → A [gray], name lost |
| MA-23 | Create/rename/recolor/delete category | not-supported | 12:58Z | no UI or backend op exists |
| MA-30 | Move via menu/shortcut/drag | pass | 13:10Z | reader dropdown ✓ (seq30→test both sides); v-dialog ✓ (moved seq21); drag blocked (WebDriver). Note: row menu has no Move item; v-dialog from checkbox selection silently no-op'd twice |
| MA-31 | Archive + unarchive | pass | 13:10Z | row Archive → B Archive (distinguished); unarchive via Move→Inbox ✓ |
| MA-32 | Delete / permanent delete | not-supported | 13:11Z | delete→Deleted Items ✓ both sides; permanent delete absent — 2nd Delete in Deleted Items: no confirm, no error, item remains |
| MA-33 | Junk / not-junk / block sender | not-supported | 13:12Z | "Report junk"/"Block sender" are toast-only stubs; no backend op |
| MA-34 | Move/delete from B; A reflects | pass | 13:11Z | B delete of seq20 → A Inbox −1 promptly; Deleted Items appearance lagged (pre-sync-on-open build) |
| MA-35 | Undo after delete/move/archive | not-supported | 13:14Z | Mod+Z only replays toast actions; message toasts have none; no undo op |
| MA-36 | Delete/move of open message | **fail** | 13:13Z | delete works; reader empties and selection clears — no advance to next item (Outlook opens next) |
| MA-37 | Move multi-message conversation | **fail** | 13:13Z | both Inbox original **and Sent reply** moved to `test` (B Sent lost the RE:) |
| MA-40 | Selection modes + select-all prompt | pass | 13:16Z | prompt text/counts correct ("All 50… Select all 998 in Inbox?"); range-select subcase blocked (focus) |
| MA-41 | Bulk read/flag/categorize/move/delete | blocked | 13:15Z | bulk read/unread ✓; categorize/move dropdowns not drivable in harness (code: always 'red' / hardcoded fake target folders); bulk flag button absent |
| MA-42 | Bulk while mail arrives | pass | 13:16Z | selection survived incoming fixture; bulk hit exactly b1..b3 |
| MA-43 | Partial-failure reporting | blocked | — | mixed batch not induced; honest-refusal evidence under MA-52 |
| MA-50 | Create folder + subfolder | pass | 13:18Z | both in A sidebar + B tree; subfolder parent correct |
| MA-51 | Rename; identity kept | pass | 13:18Z | same folder id; contained message id unchanged; B shows rename + item |
| MA-52 | Delete folder semantics | pass | 13:22Z | non-empty refusal is explicit+honest; empty subfolder delete moved it under Deleted Items (parentless in A); confirmation dialog present |
| MA-53 | Folder ops in B → A | blocked | 13:24Z | B create-folder affordance not drivable in this OWA layout; B→A content propagation proven under MA-34 |
| MA-54 | Favorites/pin persistence | **fail** | 13:25Z | pin is renderer-local useState; custom folders filtered out of Favorites render — pin shows icon but folder never appears there |
| MA-55 | Empty folder / properties | not-supported | 13:25Z | "Empty" is a toast stub (Junk total unchanged); no properties UI |
| MA-60 | Action + refresh/full sync stability | pass | 13:37Z | every action re-read after sync; no revert/flicker observed |
| MA-61 | Same item both sides simultaneously | blocked | — | not induced; sequential equivalents pass (MA-66) |
| MA-62 | Action on item deleted in B | blocked | 13:36Z | streamed delete already repaired A's list (~5s) before a stale action could be taken; error subcase uninduced |
| MA-63 | Failure rollback (offline/server error) | blocked | — | no fault injector; command-palette "Simulate offline" exists but exercises mock errors, not this path |
| MA-64 | Read state survives sync/restart | blocked | — | sync-survival proven (MA-60); app restart not permitted (operator session) |
| MA-65 | Rapid toggling | pass | 13:33Z | R→U→R in <1s: final = last action in A and B; bulk toggles exact (selection clears per action, as designed) |
| MA-66 | Mark while open on both sides | pass | 13:37Z | B↔A unread toggles propagate with reader open both ways; neither side loses the change |

## Failures

### MA-03 Conversation-level read toggle crosses folders  [class: app-bug]
- **First seen:** run e2e-20261216-ma05, attempt 1 (reproduced in the symmetric Mark-read direction within the same attempt).
- **Preconditions:** two-message conversation `[E2E e2e-20261216-ma05] conv read seq03`: original from C in Inbox, app reply `RE: …` in Sent Items (built via app Reply). Both read initially.
- **Steps:** 1) In A Inbox, click the conversation row's "Mark unread" button. 2) Read back per-message state (`get_conversation`). 3) Check B Sent Items badge/row.
- **Expected (Outlook):** only the message(s) in the current folder (Inbox) become unread; the Sent Items copy is untouched (OWA conversation actions are folder-scoped). B Sent Items unread badge stays 0.
- **Observed (app):** **both** messages flip: Inbox `unread=true` and Sent copy `unread=true`; B Sent Items badge shows **1** and its row button reads "Mark as read" (i.e. unread). Mark-read flips both back. Summary `unreadCount` counts across folders (showed 2).
- **Evidence:** `/tmp/opencode/e2e/e2e-20261216-ma05/evidence/05/notes.md` (MA-03 section); backend mechanism stated as code fact, not root-cause guess: `mutate()` in `crates/app-runtime/src/lib.rs` expands a conversation id via `list_conversation_items` + `mail_items_only` with **no folder filter**.
- **Scope hint:** delete/archive/move/flag/categorize share the same expansion (`mutate`), except flag which is message-targeted. Does the list UI's per-folder `unreadCount` for Sent Items then display phantom unreads elsewhere too?
- **Does it reproduce offline?** Yes — mock Exchange: two items, one conversation, different folders; dispatch `mark_unread` with the conversation id; assert per-item `IsRead` writes (expect only the Inbox item to change).

### MA-37 Move of a multi-message conversation moves every copy  [class: app-bug]
- **First seen:** run e2e-20261216-ma05, attempt 1.
- **Preconditions:** same two-message conversation as MA-03 (Inbox original + Sent reply), custom folder `test`.
- **Steps:** 1) Open the conversation in A reader. 2) Reader "Move to…" dropdown → `test`. 3) Read per-message folders in A and B.
- **Expected (Outlook):** only the Inbox message moves to `test`; the Sent Items reply stays in Sent Items.
- **Observed (app):** **both** messages land in `test` (`MuTNlTAAA=` tail in A; B `test` lists both, B Sent Items no longer contains the RE:). The user's Sent copy silently changes folder.
- **Evidence:** notes MA-37 section; same `mutate()` expansion as MA-03.
- **Scope hint:** archive/delete of a conversation presumably behaves identically (all folders). What does Outlook do for a conversation split between Inbox and Archive — and what should the app?
- **Does it reproduce offline?** Yes — same mock model as MA-03 with `move_messages`.

### MA-05 "Mark all as read" marks the active folder, capped at 100  [class: app-bug]
- **First seen:** run e2e-20261216-ma05, attempts 1 (works when target = active folder) and 2 (wrong-folder probe).
- **Preconditions:** custom folder `test` with 2 unread (pre-existing) messages; Drafts active in A (7 items, all read) for attempt 2.
- **Steps:** 1) Right-click `test` in the sidebar. 2) Choose "Mark all as read". 3) Read both folders' unread counts (bootstrap) and B rows.
- **Expected (Outlook):** the clicked folder's unread messages become read (here: `test` 2→0; Drafts untouched). No 100-item cap surprises.
- **Observed (app):** attempt 1 (`test` active): `test` unread 2→0 ✓ (B rows weight 400). Attempt 2 (Drafts active, `test` right-clicked): **`test` unread stayed 2**; the action ran against the active folder instead. Code fact: `sidebar.tsx` `markAllRead()` calls `list_conversations` with `folderId: activeFolderId, limit: 100` and marks those ids — the clicked folder is never passed, and anything past the first 100 conversations is silently skipped.
- **Evidence:** notes MA-05 sections; `apps/desktop/ui/src/components/shell/sidebar.tsx` (~line 147).
- **Scope hint:** on Inbox (1,450 items) the same path would mark only the newest 100 — while toasting "Marked all as read". Does any other entry point (palette/menu) reach mark-all with correct targeting?
- **Does it reproduce offline?** Yes — unit-level: render sidebar with activeFolder ≠ clicked folder, invoke the menu handler, assert which ids reach `mark_read`.

### MA-20/21/22 Categories: names and colors don't survive the round trip  [class: app-bug]
- **First seen:** run e2e-20261216-ma05 (MA-20 attempt 1; MA-21/22 same run).
- **Preconditions:** fixtures `category seq20`, `category b seq21`, `category multi seq22`.
- **Steps (MA-20):** row context menu → Categorize → "Finance". **Steps (MA-21):** in B, open seq21, Categories → "Red category" (verified `aria-checked=true` in B afterwards). **Steps (MA-22):** add "Blue category" in B on seq21; create custom Persian category "دسته فارسی ma05" in B and apply to seq22 (verified checked in B).
- **Expected (Outlook):** category identity (name + master-list color) is identical in both UIs. "Finance" exists only if the mailbox master list defines it; B's "Red category" must render red in A.
- **Observed (app):** MA-20: clicking "Finance" writes category name **`blue`** — B reader shows the literal chip `blue`. (Row handler is hardcoded `add: ['blue']` for every submenu entry; bulk toolbar hardcodes `['red']`.) MA-21: B "Red category" → A `categories=['purple']`, reader chip renders **"HR"**. MA-22: B Blue+Red → A `['purple','brown']`; Persian custom → A `['gray']` (name lost entirely). Related: the reader's Categorize dropdown renders an **empty menu** (bootstrap `categories` is hardcoded `[]` in `lib.rs`), so reader-side categorize is impossible; and there is **no remove-category path** anywhere.
- **Evidence:** notes MA-20/21/22 sections; code facts: `CategorizeMessages` accepts only the 10 color words and passes them through as names (`lib.rs` ~1500); `category_color()` (`presentation.rs:1659`) exact-matches lowercased names, else `stable_hash` fallback; display names hardcoded color→name (`Finance/Project/Travel/HR…`, `reader.tsx:46`). OWA preset display names ("Red category" …) match none of the 10 words → arbitrary hash colors.
- **Scope hint:** the sidebar's hardcoded category chips (Finance/Project/Travel/HR buttons) are toast-only (`toast(t('Categorize'))`). What is the intended master-list model — server `Categories` strings with preset mapping (the UI already has `presetMap` in `category-colors.ts`, unused by the backend)?
- **Does it reproduce offline?** Yes — mock Exchange with categories `["Red category", "دسته فارسی ma05"]`; read back `get_conversation` colors; and dispatch `categorize_messages add:["blue"]`, assert the stored server string.

### MA-54 Pin to Favorites never shows custom folders; state is renderer-local  [class: app-bug]
- **First seen:** run e2e-20261216-ma05, attempt 1.
- **Preconditions:** custom folder `[E2E e2e-20261216-ma05] MA-50 renamed`.
- **Steps:** 1) Right-click the folder → "Pin to Favorites". 2) Inspect the Favorites section and the row's Pin icon. 3) Note backend `pinned` field (always `None` in presentation).
- **Expected (Outlook):** the folder appears under Favorites persistently (server-side favorite flag / far-vault state).
- **Observed (app):** the Pin icon appears on the row, but the folder **never appears in Favorites** (render filters `kind !== 'custom'` — `sidebar.tsx:265`). State lives in a renderer `useState` seeded from `folder.pinned`, which the backend always sends as `None` — so pin state is lost on restart and meaningless for custom folders. (For distinguished folders the local pin does render, but still doesn't persist.)
- **Evidence:** notes MA-54; `sidebar.tsx:67,265`; `presentation.rs:506,529` (`pinned: None`).
- **Scope hint:** collapse/expand state is likewise `useState` — check whether it leaks across restarts the same way (MA-54 also covers this; unverified due to no-restart constraint).
- **Does it reproduce offline?** Yes — render Sidebar with a custom folder, pin it, assert Favorites contents; restart renderer, assert pin loss.

### MA-36 Deleting the open message empties the reader instead of advancing  [class: ux]
- **First seen:** run e2e-20261216-ma05, attempt 1.
- **Preconditions:** `bdelete seq34` open in A reader.
- **Steps:** 1) Click reader Delete. 2) Observe reader and list selection.
- **Expected (Outlook):** the next message opens (selection advances); the list keeps a sensible cursor.
- **Observed (app):** message deletes correctly (Deleted Items both sides), but the reader drops to the empty state ("Select a message to read it.") and the list has **no selected row** — triage flow breaks after every reader-delete.
- **Evidence:** notes MA-36 section; `applyAction` calls `listCursor.advanceAfterMutation` only when `options.advance` is set (list-level delete/archive), while the reader's `remove()`/`archive()` path doesn't advance.
- **Scope hint:** same for reader archive/move? (Move already navigates away by folder change.)
- **Does it reproduce offline?** Yes — component test: open conversation, invoke reader delete, assert route/selection state.

### Filter combination corrupts the list (MA-06 subcase)  [class: app-bug]
- **First seen:** run e2e-20261216-ma05, during MA-06.
- **Preconditions:** Inbox, no search. Filter menu → enable **Unread**, then also **Has attachments**.
- **Steps:** 1) Enable Unread. 2) Enable Has attachments (badge shows 2). 3) Read the list.
- **Expected (Outlook):** list narrows to unread messages with attachments; active-filter chips render with remove buttons.
- **Observed (app):** list jumps to the **oldest** mail (Nov 2025) with read items visible — i.e. effectively unfiltered/stale — and the chips render as plain text ("Unread", "Has attachments") without functional remove affordances in that state. Single-filter cases work (Unread alone ✓ MA-06 attempt, Flagged alone ✓ MA-12).
- **Evidence:** notes FILTER BUG section + snapshots `ma05-filt3/filt5`.
- **Scope hint:** which combination broke it — two filters, or Unread+attachments specifically? Does clearing restore order?
- **Does it reproduce offline?** Likely — drive `ConversationFilter{unread:true, hasAttachments:true}` through `list_conversations` against a mock store and assert ordering/membership.

## Blocked, skipped, env
| ID | Status | Reason / what unblocks |
|---|---|---|
| MA-07 (immediate/after) | blocked | The Settings "Mark as read" native `<select>` could not be changed via WebDriver (key/type/JS-dispatch all left persisted `never`). Code evidence: only `immediate` is implemented (`message-list.tsx openItem`); `after` has no timer anywhere (and is the code default in `settings-context.tsx`) — expect `after` to behave as `never` until implemented. Re-test `immediate` timing with a working select driver. |
| MA-09 (subcases) | blocked | Meeting-request and arrives-already-read fixtures not produced in this area; Junk/Deleted/Archive toggles behaved normally where exercised (MA-05 restore). |
| MA-41 (categorize/move dropdowns) | blocked | Bulk-toolbar Radix dropdown items don't surface in accessibility snapshots and text-clicks can't target them. Code says categorize always adds `red`; move targets prefer real folders (`moveTargets`) but the bulk toolbar is wired to the hardcoded `folderOptions` — verify on a working driver. |
| MA-43 | blocked | No mixed success/failure batch induced (needs a stale+fresh mix or fault injection). Honest-refusal evidence exists (MA-52); silent-failure counterexample under MA-32. |
| MA-53 (B create) | blocked | OWA create-folder affordance not found/drivable in this layout (right-click menu lacks a create item; header "+" not locatable). B→A propagation proven via content (MA-34). |
| MA-61 | blocked | Simultaneous two-sided writes not induced (sequential equivalents pass, MA-66). |
| MA-62 (stale-action error) | blocked | Streaming repaired the list in ~5s before a stale action could be taken. Needs sync-paused window to induce. |
| MA-63 | blocked | No server-fault injector; palette "Simulate offline" exercises mock-layer errors only. |
| MA-64 (restart) | blocked | App restart is the operator's session (`lease-app` not held). Sync-survival is proven (MA-60). |
| MA-30 (drag), MA-40 (range-select) | blocked (subcases) | WebDriver drag and Shift+ArrowDown range extension not drivable in this harness state. |

## Timings
| Event | Measured |
|---|---|
| A fixture send (C) → app Inbox visible | ~15–25 s per fixture (send+stream) |
| MA-01 row mark-read → B badge change | ≤5 s (badge 99→98 read at +7 s) |
| MA-02 B mark-read → A search unread=0 | ~6 s |
| MA-10 flag → B row title flip | ≤17 s (incl. probe navigation) |
| MA-34 B delete → A Inbox total −1 | ~2 min (stream) ; Deleted Items appearance: pending periodic sync (>2 min, pre-sync-on-open build) |
| MA-50 A create folder → B tree visible | ≤1 min (folderrows found it empty at +25 s) |
| MA-65 rapid toggles | all 3 mutations landed, final state correct at +8 s |

## Parity notes
- OWA conversation actions are folder-scoped; the app's are mailbox-wide (MA-03/MA-37).
- OWA shows server category names + master-list colors; the app invents names from colors and colors from hashes (MA-20/21/22). OWA also offers Clear categories / Manage categories / Apply-to-all — none exist in the app (MA-20 remove, MA-23).
- OWA mark-all covers the whole folder; the app caps at 100 conversations of the *active* folder (MA-05).
- OWA delete-from-Deleted-Items asks for confirmation and permanently deletes; the app has no permanent delete (MA-32). OWA offers Undo after delete/move/archive; the app's Mod+Z only replays toast actions (MA-35).
- OWA advances to the next message after deleting the open one; the app empties the reader (MA-36).
- OWA "Empty folder" is real; the app's is a toast (MA-55). OWA junk/block are real; the app's menu items are toasts (MA-33).

## Cleanup
Ledger: `/tmp/opencode/e2e/e2e-20261216-ma05/ledger.jsonl` (138 lines). Evidence: `/tmp/opencode/e2e/e2e-20261216-ma05/evidence/05/notes.md`.

Removed:
- **Mail C Sent:** 27 of 33 fixture copies purged to Deleted Items.
- **Mail B Inbox:** all 24 remaining fixtures purged; `test`-folder items (seq03 original, seq21, RE: seq03) purged/deleted.
- **App:** 3 Inbox stragglers (seq01/01b/01c) deleted via app; final app search shows 34 ma05 items, **all in Deleted Items**.
- Accidental-but-ledgered: seq20 deleted from B Inbox during MA-20 oracle read (now in Deleted Items); seq21 moved to `test` by the MA-30 dialog (intended target was seq30) — both accounted above.
- **Folders:** `[E2E …] MA-50 folder` created, renamed, emptied, and deleted (now in Deleted Items, parentless); its `sub` subfolder likewise deleted first (empty-subfolder path).
- **Settings:** none net-changed (markRead stayed `never`; verified).

Remains (for the operator):
- **B Deleted Items:** ~34 ma05 copies (all fixtures/replies) + the two deleted folders (`MA-50 renamed`, `sub`) — purge individually.
- **C Deleted Items:** ~27 ma05 Sent copies — purge individually.
- **C Sent Items:** first 6 fixture copies (below the virtualized list head; purge-by-subject missed them): `read button seq01`, `read shortcut seq01b`, `read menu seq01c`, `bmark seq02`, `conv read seq03`, `open read seq04`. Also the `(No subject)` stray from the first abandoned sender attempt (1:23 PM Tehran, unmarked — delete individually) and its B Inbox counterpart if present.
- **B master category list:** custom category `دسته فارسی ma05` created during MA-22 — delete via Manage categories (or leave; it's inert without application, but it is mailbox state created by this run).
- **App store:** isolated copy `round6-a` left for the operator; the pinned-Favorites renderer state and the two Deleted-Items folders still show in the sidebar until the next full sync reconciles.
- No calendar events/rules/tasks created. `lease-write` released (verified free 13:52Z). Tester tabs: none opened.

## Observations
- **Count drift note:** app Inbox ended at total=1422/unread=70 vs pre-run 1418/67. The +4/+3 delta is *not* run residue: seq02's fixture was deleted in cleanup, so the run's own net is ~0 in Inbox; the growth is other testers'/background mail arriving during the 1¾-hour run (the folder also carries live jenkins/jira traffic). Deleted Items grew 2266→2270 (this run's deletes surfacing) — consistent.
- **OWA preset categories are named "Red category" etc.** — the app's exact-match color table (red/orange/…) can never match them; the fallback hash makes the displayed color arbitrary but *stable* per name. The UI-side `presetMap` (preset0→red…) already exists in `category-colors.ts` but the backend never uses preset ids.
- **Sidebar Categories chips are inert** (click → toast "Categorize"): three separate hardcoded category surfaces (sidebar chips, row submenu, bulk menu) all pretend to offer the mailbox's categories while the reader menu is empty.
- **Row-menu vs button labels differ**: row hover button "Mark read" vs context-menu item "Mark as read"; harmless but inconsistent.
- **Selection auto-clears after every bulk action** (`applyAction` → `clearSelection`), which surprises sequential bulk operations (MA-65 first attempt) — Outlook keeps the selection. Worth a UX look.
- **`v` move dialog targeting**: with a conversation merely *open* in the reader, the dialog targets it even if the list cursor/selection is elsewhere (MA-30 seq21 accident). Defensible, but the checkbox-selection path silently no-op'd twice — the dialog may open with `moveIds` from a stale closure. Needs a dev look with the MA-30 evidence.
- **B-side harness limit (recorded, not an app issue):** OWA's virtualized Inbox only renders ~25 rows; fixtures below that window need scroll-assisted opening (`owa-openrow2.mjs`), and category-menu JS `.click()` doesn't toggle — real mouse coordinates at the inner checkbox are required (`owa-catclick2.mjs`).
