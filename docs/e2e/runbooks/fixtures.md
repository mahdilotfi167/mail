# Runbook: fixtures

Every area creates what it needs. This runbook says how, so fixtures look the same everywhere and can be cleaned up.

## Naming

`[E2E <runId>] <area>-<scenario> <short purpose> <seq>`

Example shape: marker, scenario ID, a few words, a sequence number. Subjects must be unique within the run so a search or a list scan identifies exactly one item. Put a second unique token in the body (`token: <8 random chars>`) so a body or preview can be matched without trusting the subject.

Folders, meetings, tasks, contacts and categories use the same prefix. Folder names may need to be short; keep the marker and the area number.

## Creating mail

| From | How | Notes |
|---|---|---|
| C (a.sedighi) to me | Outlook Web compose in C's tab | Default way to produce inbound mail. Always confirm the recipient chip resolved to `me.lotfi`. |
| B (me.lotfi) to C | Outlook Web compose in B's tab | Use when the scenario needs "mail from me" without involving the app. |
| A to C | the app's composer | Only in scenarios that test the app's sending. |

Prefer creating inbound fixtures in Outlook. They are independent of the app under test.

Content variety is part of the fixture design. Areas ask for the kinds they need; the building blocks are:

- plain text, HTML with link and formatting, mixed Persian and English, long lines, very large bodies (hundreds of KB), deep quoting, inline image, small attachments of several types (text, image, PDF), multiple recipients with Cc/Bcc, high importance, categories, a thread of several turns.
- Generate files in `/tmp/opencode/e2e/<runId>/files/` and record their SHA-256 in the report when bytes matter.

## Creating meetings

Created from Outlook Web (C or B) unless the scenario tests creation in the app. Invite only the pair. Start at least 7 days out, at an hour nobody works, so no real calendar is disturbed. Cancel or delete during [cleanup](cleanup.md); meetings leave residue in several folders (Inbox requests, Deleted Items, Sent, calendar).

## Reusing fixtures

A fixture may be reused across scenarios inside one area if the scenarios do not change it. A scenario that changes state (read, flag, move) uses its own copy. Do not reuse fixtures from earlier runs unless the report records their exact identity and the scenario needs no more than that.

## Identifying an item reliably

Outlook Web groups messages into conversations by default, so a list row may stand for several messages. Identify a message by marker subject plus body token, not by row position. If an area needs per-message identity in Outlook and the conversation view hides it, say so in the report as an oracle limitation instead of guessing.

## Volume guidance

Create the fixtures an area needs in one batch at the start, wait for them to settle ([timing](oracle-and-timing.md)), then run read-side checks. Avoid fixture creation interleaved with the thing under test unless streaming is what is being tested.
