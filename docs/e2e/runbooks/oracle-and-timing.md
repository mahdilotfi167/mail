# Runbook: oracle and timing

## The oracle

Outlook Web in B or C is the ground truth. A scenario passes only when the app agrees with it. Where Outlook and the app legitimately differ by design (listed in each area file), the area file says so; otherwise a difference is a failure.

Rules for reading the oracle:

- **Compare like with like.** Same folder, same account, same sort, same moment. Counts move while mail arrives; take both readings close together and repeat once on mismatch before calling it a failure.
- **Reading the oracle can change it.** Outlook Web marks a message read when it is selected or opened, after its own delay. A tester who opens an unread fixture in B to look at it has changed the very state being tested. For read-state scenarios, look at the list row and the counts instead of opening the message, or open a different message, or note the oracle's mark-as-read rule and account for it. The same holds for the app: opening in A can mark read.
- **Use a different session than the one that wrote.** To check an app write, read it in B (or C for the recipient). To check an Outlook write, read it in A.
- **Read visible UI facts**, not private state. Prefer what a user sees: subject, sender name, time, unread dot, counts, folder membership, attachment names, rendered text. Where Outlook exposes its own startup data and counts, counts may be read from there, but never its auth data.
- **Normalize before comparing**: time zones (the server zone is Tehran, UTC+03:30; Outlook shows local time of the profile), digit scripts, directional marks, whitespace, relative dates ("Yesterday"), and conversation grouping.
- **Conversation view hides messages.** Outlook groups by conversation; the app may group differently. Compare the set of messages in a thread, not row positions.
- **Do not trust one reading of a list that is virtualized.** Scroll and re-read until the count is stable.

## Reading app state

Besides the screen, a tester may read content-free diagnostics:

- the app's sync log when `MAIL_AGENT_SYNC_LOG=1` (no content is logged: counts, folder syncs, failure classes);
- read-only `mail_command` operations through the bridge for aggregate counts;
- a read-only copy of the local store for health checks (rows without sender, duplicates, folder counts, cursor presence). Work on a copy, never the live file, and never print keys.

## Wait budgets

Defaults. An area file may tighten or relax them.

| Event | Budget | Notes |
|---|---|---|
| Outlook to app, Inbox, app running | 15 s | Streaming notifications with a short poll as backup. |
| Outlook to app, other folders | a few seconds after opening the folder; otherwise one full-sync period | Non-Inbox folders sync when the folder is opened, when the window regains focus after more than 20 seconds, and on the periodic full sync (about 10 minutes). They are not pushed. Record which of the three applied, and the actual time. Fail an opened folder that is still stale after about 10 seconds; fail a closed folder only past the period. Builds made before sync-on-open only have the periodic sync: check the binary hash in the report header (see area 03). |
| App write to Outlook, visible in B | 15 s after the app confirms | |
| Send to delivery in the other Outlook | 90 s | Mostly server time; measure and report, do not blame the app unless the app never confirmed sending. |
| Meeting response round trip | 90 s | Includes the organizer's copy updating. |
| Folder or counts after restart | one sync cycle | |

Always measure. Record the elapsed time of each cross-session propagation in the report; trends matter even when the budget passes.

## Quiet windows

Streaming and count checks fail spuriously if other testers write at the same time. For scenarios that assert exact counts or "exactly one new item", hold `lease-write` ([safety](safety.md)) so nobody else sends to or from these mailboxes. Scenarios that assert only on marked fixtures do not need a quiet window.

## Flakes

Re-run a failing scenario once before reporting it, with a fresh fixture if it consumed one. Report both attempts. A scenario that fails once and passes once is `flaky`, listed separately from `fail`.

## Environment problems

Server slow or unreachable with no app involvement is `env`, not `fail`. Say how it was established (Outlook itself slow, a second client slow).
