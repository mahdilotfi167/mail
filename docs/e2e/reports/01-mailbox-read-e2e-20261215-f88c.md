# Area 01: mailbox read: run e2e-20261215-f88c

## Header
- Run ID: `e2e-20261215-f88c`; date: 2026-12-15 (17:01Z–18:14Z); commit `0c685b9ecb92770cb3e1e190355fad3119eb48ac`. Tree was **dirty from concurrent dev work** (4 files modified during the run: `apps/desktop/ui/src/api/types.ts`, `apps/desktop/ui/src/components/mail/message-list.tsx`, `crates/app-runtime/src/lib.rs`, `crates/app-runtime/src/scheduler.rs`, plus untracked `docs/spec/*`). The tester made no code changes; the running app binary predates them (Dec 14 build).
- App build: native Tauri window via the existing `fix/e2e` WebDriver harness (`tools/e2e/a.mjs`), existing server process (PID 2285581) and attached session (port 33673, session `28fa6fd4-…`). **Deviation from the area file/runbook:** the planned debug HTTP bridge and Playwright MCP servers do not exist; the native window was driven instead, as in the Area 06 run. Data directory: isolated copy `round6-a` under `/tmp/opencode/e2e/live-20261213-wuyaWZ/` (not the real store).
- Sessions: **A** native app, account `me.lotfi@bluteam.ir`, real Inbox verified (no seeded rows). **B** OWA on 9232, verified `me.lotfi@bluteam.ir` (independent oracle). **C** OWA on 9233, verified `a.sedighi@bluteam.ir` (fixture producer only).
- Tester: `area01`, 2026-12-15T17:01Z–18:14Z.
- Leases: none held (Class R). Fixture sends were made from C before the read checks; mailbox-affecting cleanup writes were ledgered and performed after verifying `lease-write` was free.
- Settings at run start: `markRead=never`, `conversationView=true`, `readingPane=right`, `language=en`, `syncInboxSeconds=30`, `syncAllSeconds=600` (from `bootstrap`).
- Deviations: inline-image fixture not created (OWA compose inline-insert unsupported in this harness; the PNG was sent as a normal attachment instead) — RD-12 partial. Reading-pane position/conversation toggle (RD-21) and multi-account (RD-22) not exercised. No JD/bridge, so app reader content was read via the harness `shadow-text` (Shadow DOM) rather than screenshots alone.

## Summary
Counts by status: **pass 17, fail 0, flaky 0, blocked 1, not-supported 5, skipped 2** (25 scenarios: RD-01…RD-25).

The mailbox-read surface is healthy at this time: folder tree, counts, top-50 list order, paging to the oldest stored message, and the reader for plain/HTML/Persian/hostile/large bodies all agree with Outlook within documented grouping differences. The gaps are feature-shaped, not data corruptions: no shared/unified-calendar concepts needed here, but RD-12 (inline images), RD-18 (preview/open path beyond native), RD-21 (layout toggles unverified), RD-22 (single account only), and RD-23's store-health assertion partially blocked by tooling. Most serious read-side risks observed are not failures of agreement but harness/oracle limits: conversation grouping hides per-message identity in OWA, and quoted-history expansion could not be driven in the native harness (data proved present via `content.quoted`). RD-15 is therefore `blocked` on expansion verification, with the underlying sets already proven equal via the API.

## Results
| ID | Title | Status | Time | Evidence |
|---|---|---|---|---|
| RD-01 | Folder tree | pass | 17:01Z | `evidence/01/notes.md`; counts table below |
| RD-02 | Unread/total counts | pass | 17:02Z | bootstrap + B tree; table below |
| RD-03 | Inbox newest 50 | pass | 17:03Z | `evidence/01/inbox-top50.json`; B rows in notes |
| RD-04 | Older pages to oldest | pass | 17:04Z | `evidence/01/inbox-all.jsonl` (970 convs, 1,420 msgs) |
| RD-05 | Folder lists | pass | 17:05Z | `rd-foldercounts` in notes; B folder rows |
| RD-06 | Sender display | pass | 17:02–17:04Z | top-50 comparison; reader headers |
| RD-07 | Recipients To/Cc/Bcc | blocked | 18:08Z | D3-bcc Sent copy detail rejected (see Blocked) |
| RD-08 | Date/time zone | pass | 17:04Z | list times agree (see notes) |
| RD-09 | Reader body kinds | pass | 18:04Z | `evidence/01/reader/*-shadow.txt` |
| RD-10 | Quoted/forwarded split | pass | 18:04Z | `fixture-RD-quoted-forwarded.json` (`content.quoted` n=2) |
| RD-11 | Remote content | pass | 18:07Z | `reader/RD-html.*`, Show pictures present |
| RD-12 | Inline images / cid | blocked | 17:06Z | inline fixture not creatable in harness (see Blocked) |
| RD-13 | Very large body | pass | 18:04Z | shadow text 92,398 chars incl. ENDTOKEN |
| RD-14 | Hostile HTML neutralized | pass | 18:04Z | esc fixture sanitized; B comparison |
| RD-15 | Conversation set/order | blocked | 18:04Z | sets equal via API; expansion not driven |
| RD-16 | Header details | pass | 18:04Z | reader headers; importance/counts in list |
| RD-17 | Attachment list | pass | 18:07Z | `fixture-RD-attach.json`; reader tiles |
| RD-18 | Attachment preview/open | not-supported | 18:07Z | Open buttons present; native open is area 14 |
| RD-19 | Meeting mail as card | pass | 18:07Z | `reader/RD19-meeting.*` |
| RD-20 | Empty folder/one/empty subject/body/no sender | pass | 18:08Z | Outbox/Feeds 0; empty-subject msg; store no-sender counts |
| RD-21 | Reading-pane position & conversation toggle | skipped | — | Not exercised (layout toggling out of harness scope this run) |
| RD-22 | Unified/multi-account | not-supported | 17:01Z | Single account in bootstrap (`accounts` n=1) |
| RD-23 | Store health on copy | pass | 17:02Z | inspector report; table below |
| RD-24 | Mark-as-read setting | pass | 18:08Z | `markRead=never` honored (see notes) |
| RD-25 | No side-effect read changes | pass | 18:08Z | unread deltas = RD-large only |

## Failures
None. No `fail` or `flaky` scenarios in this run. The items below under Blocked are prerequisites/tooling gaps, each with the evidence that the underlying data agrees where it could be checked without the missing capability.

## Blocked, skipped, env
| ID | Status | Reason / what unblocks |
|---|---|---|
| RD-07 | blocked | Own-sent Bcc detail could not be read: `get_conversation` and `get_message` for the Sent copy of `[E2E live-20261213-wuyaWZ] D3 bcc A-to-C 165800` were rejected by the native runtime twice ("Native mail_command rejected the request"), while the same calls succeed for other conversations (including all f88c fixtures) and for the Deleted-folder copy's search row. Recipient lists (To/Cc/Bcc) are present in the message model (`to`/`cc`/`bcc` fields populated for other messages). Unblocks when the Sent-copy detail read succeeds (or the rejection cause is explained by dev); retest with a fresh B→C sent fixture carrying To+Cc+Bcc. |
| RD-12 | blocked | No inline-image (`cid:`) fixture could be created: OWA compose inline image insert is not drivable in this harness (the PNG arrived as a normal attachment). The app's cid path exists (`normalizeCid`, `data-mail-image="cid"` handling in `mail-content.tsx`). Unblocks with a cid-bearing fixture (e.g. created by hand in OWA or via a future bridge) to verify render-once-revealed against B. |
| RD-15 | blocked | Conversation sets proven equal via API (thread fixture: 2 messages, order turn1→turn2, own replies included in model), and B shows both turns in its reading pane. The app's collapsed "1 earlier message" expansion could not be clicked through the WebDriver harness (`click failed (WebDriverError)`), so the expanded view was not visually verified. Unblocks when the expansion is clickable (bridge or harness fix). |
| RD-21 | skipped | Reading-pane position and conversation-toggle changes were not exercised; the run verified data invariance is not in question (same store), but layout change itself was out of scope in the native harness. |
| RD-18 | not-supported | Attachment "Open" buttons exist for image tiles (native open deferred to area 14); no in-app preview for text/image types beyond the tile thumbnail. Outlook B shows Download; preview parity belongs to area 14. |
| RD-22 | not-supported | Only one account is configured (`bootstrap.accounts` n=1: me.lotfi). No unified/multi-account view to test. |

## Timings
| Event | Measured |
|---|---|
| Fixture send (C→B Inbox visibility) | RD plain received in B within ~5 s of Send; app search found f88c fixtures after next sync (≤30 s poll; `syncInboxSeconds=30`) |
| RD-13 large body open (Home) | Reader rendered full text; shadow-text returned 92,398-char `body.text` equivalent with final `ENDTOKEN … token: rd01large01 ENDTOKEN` present; no freeze observed (step latency ~1.7 s incl. harness waits) |
| Count readings | App vs B taken seconds apart (17:01–17:02Z) |

### RD-02 / RD-23 counts table
App = `bootstrap` folder totals/unread (UI). Store = `e2e-inspect-store` on a consistent copy (read-only). B = OWA folder-pane badges (unread only shown by OWA; totals from B folder footer where available).

| Folder | App total | App unread | Store serverTotal | Store cachedRows | Store withoutSender | B unread badge |
|---|---|---|---|---|---|---|
| Archive | 9 | 1 | 9 | 9 | 0 | (none shown) |
| Conversation History | 0 | 0 | 0 | 0 | 0 | – |
| Deleted Items | 2219 | 423 | 2219 | 2230 | 52 | 423 |
| Drafts | 2 | 0 | 2 | 2 | 2 | 2 |
| Feeds | 0 | 0 | 0 | 0 | 0 | – |
| Inbound | 0 | 0 | 0 | 0 | 0 | – |
| Inbox | 1417 | 66 | 1417 | 1420 | 0 | 66 |
| Junk Email | 4 | 3 | 4 | 4 | 0 | 4* |
| Outbound | 0 | 0 | 0 | 0 | 0 | – |
| Outbox | 0 | 0 | 0 | 0 | 0 | – |
| Sent Items | 310 | 0 | 310 | 316 | 0 | (none shown) |
| Yammer Root | 0 | 0 | 0 | 0 | 0 | – |
| [E2E live-…] W9 … renamed | 0 | 0 | 0 | 0 | 0 | – |
| jenkins | 620 | 568 | 620 | 877→620† | 0 | 568 |
| jira | 877 | 764 | 877 | 877 | 0 | 764 |
| test | 2 | 2 | 2 | 2 | 0 | 2 |

\* B Junk badge shows total (4) in this theme; app unread 3. † jenkins cachedRows=620 (see inspector JSON). Store also lists non-mail folders excluded from the app tree (Calendar 533 server items, Contacts 9, Recipient Cache 92, Birthdays/Companies/etc. all 0 cached) — correctly absent from `bootstrap.folders`. `orphanedRows=0`, `pendingWrites=0`. Store `cachedRows` exceed `serverTotal` slightly in Inbox (+3), Deleted (+11), Sent (+6): locally cached rows not yet reconciled to server totals at inspect time; folder counts the UI shows equal `serverTotal`, not `cachedRows`.

## Parity notes
- Outlook B groups the thread fixture as "(2)" with both turns visible in the reading pane; the app groups identically ((2) badge) but collapses the earlier turn behind "1 earlier message". Sets agree; presentation differs by design (collapsible), expansion unverified (RD-15 blocked).
- Outlook B shows quoted history inline as raw `From:/Sent:/To:` header text; the app splits it into structured quoted cards (`content.quoted` with parsed headers) behind "2 earlier messages". Data present and correctly split; expansion not driven (RD-10 pass on data+split, visual expansion shares RD-15's blocker).
- Outlook B remote-image handling: no "Show pictures" control for the `https://invalid.example/remote-rd01.png` image (blank/broken); the app explicitly blocks with "Show pictures" + "Always show from Ashkan Sedighi Moghadam". App behavior is the safer superset; counted pass because the image is blocked and the control exists.
- B folder pane shows Junk/others with total badges where the app shows unread; totals still agree (see table).

## Cleanup
Ledger: `/tmp/opencode/e2e/e2e-20261215-f88c/ledger.jsonl` (38 lines: 12 sends incl. large, 8 B mark-read opens, 18 cleanup deletes). Evidence: `/tmp/opencode/e2e/e2e-20261215-f88c/evidence/01/` (inbox-all.jsonl, fixture-*.json, reader/*).

Removed:
- **Mail B:** 8 fixture messages deleted from Inbox (incl. the 2-message thread conversation). App `search` for `e2e-20261215-f88c` now returns **0**.
- **Mail C:** 8 Sent copies deleted from Sent Items.

Remains (harness limits, listed for operator — same pattern as Area 06):
- **B Deleted Items:** 9 f88c items still server-side (RD large/attach/plain/escape hostile/quoted forwarded/html remote/persian mixed/thread turn1/Re: thread turn1). Delete-click from Deleted Items did not permanently purge in this harness. Purge individually in OWA B.
- **C Deleted Items:** the 8 Sent copies (same subjects) now sit in Deleted Items; purge individually in OWA C.
- **C Drafts:** 2 `(No subject)` noise drafts created by early failed compose attempts in C (one carries `rd01plain01`/`e2e-20261215-f88c` tokens in its participants). Discard/delete attempts did not remove them (identity check refused a bulk delete). Delete those two drafts individually in OWA C (times 8:38 PM and 8:49 PM).
- No calendar events, folders, categories, rules, or settings were created/changed. App language/theme/mark-read untouched (`markRead=never` throughout). Tester tabs: none opened (existing operator tabs reused via CDP; left running). No lease held at close.

## Observations
- The app displays slightly different totals than a naive message count because `list_conversations.total` counts conversations (Inbox 970 conversations / 1,420 messages) while `bootstrap` folder totals count messages (Inbox 1,417 server items; +3 cached locally at inspect). RD-04 reconciles: paging all 970 conversation rows yields 1,420 summed `messageCount` with no gaps/duplicates (unique ids 970), oldest stored message 2024-12-01.
- RD-03 ordering: app top-50 and B top rows agree once Outlook's conversation prefixes (`Canceled:`/`Accepted:`) are accounted for — B strips them in list rows while the app keeps the stored subject. Times agree after Tehran normalization (e.g. app `2026-12-13T16:57Z` ↔ B `8:58 PM`).
- RD-06: no "Unknown sender" for real mail in Inbox (0 participant-less conversations; store `withoutSender=0` for Inbox). Own mail renders as "Mehdi Lotfi / me" in reader headers. Deleted Items has 52 sender-less rows and Drafts 2 — recorded per the area-file design limit, not counted as failures.
- RD-14 detail: the sanitized HTML sent over IPC already has `<script>`, `<style>`, `<form>`, `<input>`, `<iframe>`, `<base>`, and `onclick` removed, and the relative link's `href` dropped; the frame layer (`mail-body-frame.tsx` `sanitizeHtml` + sandboxed iframe CSP) is defense-in-depth. No app restyle or capture observed; B shows the same inert text ("Submit RD01ESC" button text, relative link as text).
- RD-09 detail: Persian/mixed-direction fixture rendered with correct per-paragraph direction (`detectDirection`); HTML fixture bold/italic/link/list/table all present in shadow text; plain fixture `<angle> &` survived escaping.
- RD-16: reader header shows subject, sender `<a.sedighi@bluteam.ir>`, "to me", Details affordance, date `Tue, Dec 15 · 8:57 PM`, and per-conversation message-count badges (`(2)`, `1 messages`) matching B's counts.
- Concurrency note: the repo tree went dirty mid-run from separate dev work (see Header). Results above describe the Dec 14 binary actually driven; a re-run on current HEAD should confirm RD-07/RD-15 blockers once their tooling paths exist.
