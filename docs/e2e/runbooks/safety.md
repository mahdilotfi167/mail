# Runbook: safety

These are binding for every tester. They exist because the sessions are real mailboxes with real mail in them.

## Run ID and marker

Every run has an ID: `e2e-<yyyymmdd>-<4 random chars>`, chosen by the operator or by the first tester and reused by all areas of that pass. The marker is `[E2E <runId>]`.

- **Everything a tester creates carries the marker**: mail subjects, draft subjects, meeting titles, folder names, tasks, contacts, categories, rules, filenames.
- Nothing without the marker is ever changed, moved, flagged, categorized, deleted, answered or sent, with the exceptions below.
- Exception: an autosaved draft that this run created before its subject got the marker. It may be marked or discarded once it is positively identified as this run's (by its draft ID or by the unique body text just typed, never by blank subject or timestamp alone). Log it at once.

## Allowed parties

- Mail, meeting invitations and responses go **only between `me.lotfi@bluteam.ir` and `a.sedighi@bluteam.ir`**. That covers To, Cc, Bcc, attendees, delegates and forwards.
- Before every send, read the resolved recipient list back from the UI and confirm it. If it cannot be verified, do not send.
- Never use an outside address to provoke a server error. Error-path areas use invalid but non-deliverable input that cannot reach anyone, or a synthetic failure produced in the app (see the area file).

## Volume

There is no cap on the number of messages or meetings. Keep volume proportionate: reuse a marked fixture when it proves the same thing. Space bursts only as far as the scenario needs; do not hammer the server with unbounded loops.

## Leases

Shared state needs a single writer. Leases are lock files under `/tmp/opencode/e2e/<runId>/`, taken with `flock` for the **whole scenario**, not per command.

| Lease | Held by | Needed for |
|---|---|---|
| `lease-write` | one writer area at a time | sending, moving, deleting, flagging, categorizing, changing read state, creating/answering meetings, any account-level change |
| `lease-app` | one tester at a time | restart, sign-out, settings that affect every tab, window-level state (area 09, 13, 14; anything that restarts or replaces session A) |

Take `lease-write` before `lease-app` when both are needed. Read-only areas need neither and can run alongside writers, with these cautions:

- A read-only tester does not open unread messages if opening marks them read. Check the app's auto-mark setting and Outlook's reading-pane rule first. Opening a marked fixture is always preferred.
- Writers should expect read-only testers to be looking at the same mailbox; use marked fixtures and do not rely on global counts staying still.

If a lease is held, wait or report `blocked`. Never delete another tester's lock.

## Ledger

Before every write, append one JSON line to `/tmp/opencode/e2e/<runId>/ledger.jsonl`:

```json
{"ts":"<utc iso>","area":"05","scenario":"MA-12","tester":"<name>","session":"A","action":"move","subject":"[E2E …] …","send":false,"recipients":[]}
```

`send:true` for anything that emits mail, including meeting messages. The ledger drives [cleanup](cleanup.md). A write that is not in the ledger cannot be cleaned up safely.

## Never retry a write blindly

If a write's outcome is unknown (timeout, error toast, closed window), look at Outlook (B or C) to see whether it landed **before** doing anything else. Only retry after the oracle shows it did not. Sent Items missing a copy is not proof of failure.

## Hard stops

Stop at once, write what you have, run [cleanup](cleanup.md) for your own artifacts, and report to the operator. Do not wait for an answer and do not try to fix it.

1. A pre-existing item outside the run changed.
2. Mail or an invitation reached anyone outside the pair.
3. B or C is logged out or on the wrong account unexpectedly. Never sign in again yourself.
4. The server returns repeated errors.
5. A secret appeared in output you are about to save.

## Secrets and private content

- Never read, print, log or screenshot passwords, cookies, tokens, the keychain entry, `EWS_PASSWORD`, or sign-in pages.
- Do not dump request headers or full network bodies. Capture status codes, counts, field names and timings.
- Do not record content of unmarked mail in reports. Describe unmarked mail by folder and count only.
- Do not touch `dump/`.
- Attachment download diagnostics can carry session query values in URLs: redact them.

## AI providers

No real provider call and no provider sign-in (Codex, ChatGPT, OpenRouter, others) unless the operator says so for that run. Area 12 uses fixtures and the mock provider by default.

## App data

- Do not point a second app process at a data directory another process has open.
- Back up before anything that can reset local state, and never restore a backup over a live directory.
- Settings you change (language, theme, auto-mark-read, window size) are restored before you finish.
