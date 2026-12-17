# Area 03: delivery and streaming

Class **W**. Sessions: A, B, C. Lease: `lease-write` for the whole run (exact-count assertions need a quiet window).

## Purpose

Mail moving between the pair arrives where it should, quickly, exactly once, in order, and the app shows it without a manual refresh: new-mail signals, counts, list updates, and what happens when the stream is not available.

## Read first

[sessions](../runbooks/sessions.md) · [safety](../runbooks/safety.md) · [oracle-and-timing](../runbooks/oracle-and-timing.md) · [fixtures](../runbooks/fixtures.md) · [reporting](../runbooks/reporting.md)

## Known design limits (not failures)

- Inbox is the folder that streams, with a poll of about 30 seconds as the floor. Measure and report; fail only past the declared period.
- Other folders (Sent Items, Deleted Items, Archive, Junk, custom) update in three ways, from fastest to slowest:
  1. **On opening the folder:** the app syncs that folder, so a change made on the server shows within a few seconds of opening it.
  2. **On returning to the window:** a full sync runs if the last one is more than 20 seconds old (after a short debounce).
  3. **Periodic full sync:** about every 10 minutes, jittered. This is the floor, not the expectation.
  A folder that is not open in a window that is not focused is allowed to be stale until one of these happens.
- Syncing is skipped while sync is paused, except for an explicit "Sync now". A failed folder sync must not show an error to the reader; the periodic sync still runs.
- A build made before sync-on-open does not have items 1 and 2. If the build predates it (state the binary hash in the report header), mark DL-12 to DL-16 `blocked`, not `fail`.
- Sending and composing details belong to area 04; this area only needs sends to exist. Use Outlook (B, C) as the sender whenever the scenario is about arrival in A.

## Scenarios

### Inbound to the app (C or B sends, A receives)

| ID | Scenario | Oracle |
|---|---|---|
| DL-01 | Plain mail from C: appears in A within budget with no refresh: row, unread state, sender, subject, preview, counts in folder and sidebar | B |
| DL-02 | Same while the app is on another folder, in Settings, in the calendar, with the window unfocused or minimized | B |
| DL-03 | Same while a message is open in the reader and while the list is scrolled away from the top: list position and selection are preserved | n/a |
| DL-04 | Burst of marked mails, several at once and several spaced: all present, in order, no duplicates, no overlap or gap in the list while rows arrive | B |
| DL-05 | Mail with a large body and with attachments: row appears first, body and attachments become available without error | B |
| DL-06 | Mail in a thread: grouped into the existing conversation, count badge increments, row moves to top | B |
| DL-07 | High-importance mail, categorized mail, mail with Cc/Bcc to me: indicators correct | B |
| DL-08 | Mail arriving while the app is offline then returning online: catch-up with no duplicates and no re-read of everything | B |
| DL-09 | New-mail signals: unread count, notification dot, OS notification (the request is area 14), in-app toast if any, content preview setting honored | n/a |
| DL-10 | A message deleted or moved in B while visible in A: A reflects it (record the time per folder, and say whether the folder was open, closed or the window unfocused) | B |
| DL-11 | A message edited or recalled on the server side if Outlook supports it | B |
| DL-12 | Open-folder sync: with A on the Inbox, make a marked change in B in Sent Items, Deleted Items and one custom folder (move a marked mail in, delete one, mark one read). Do not touch A. Then open each folder in A: the change is there within a few seconds, with no manual refresh. Record the time from opening to visible, per folder. Also check that scroll position and selection survive the refresh | B |
| DL-13 | Return-to-window sync: leave A unfocused for more than 20 seconds, make a marked change in B in a non-Inbox folder, bring A back and stay on the folder that changed. It updates after a short delay, with no manual action. Repeat with less than 20 seconds away and record whether the non-Inbox folder updated (it may wait for the periodic sync; report what happens) | B |
| DL-14 | Rapid folder switching: click through eight folders in a few seconds, then back to the first. No freeze, no flicker or blank list, no error toast, no stuck "syncing" indicator, and the final list matches Outlook. Count server calls in the sync log if it is on; the same folder opened repeatedly should not produce a call per click | B |
| DL-15 | Open-folder sync when it cannot run: while sync is paused, while offline, and while the server errors. Opening a folder shows the cached list at once, no error interrupts reading, and the folder updates after recovery | B |
| DL-16 | Folder counts after open-folder sync: the sidebar unread and total for the folder equal Outlook's once settled, and no other folder's counts jump | B |

### Outbound from the app (A sends, C receives)

| ID | Scenario | Oracle |
|---|---|---|
| DL-20 | Plain mail from A to C: C receives subject, body, sender name, time; A's Sent has exactly one copy | C, B |
| DL-25 | Sent copy latency: after each send from A, record when the copy first appears in A's Sent Items with Sent closed and then opened, and when it appears in B's Sent Items. Opening Sent in A must show it within a few seconds. The same applies to the copy left by a meeting answer (compare with MC-18 in area 06) | B |
| DL-21 | Mail to C with Bcc to me (B): both copies arrive, C's headers show no Bcc | C, B |
| DL-22 | HTML and Persian body: C sees it unmangled and correctly directed | C |
| DL-23 | Two sends in quick succession: both arrive, no merge, no duplicates | C |
| DL-24 | Reply from C to A's message arrives in A, threaded under the original | B |

### Timing and robustness

| ID | Scenario | Oracle |
|---|---|---|
| DL-30 | Latency table: send-to-visible in the receiving Outlook, visible-in-Outlook-to-visible-in-A, for Inbox; repeat several times and report min, median, max. Add rows for one non-Inbox folder, with the folder closed (periodic or focus sync), opened (open-folder sync) and after returning to the window | measured |
| DL-31 | Streaming connection loss and recovery: the app falls back to polling and later resumes with no missed mail | B |
| DL-32 | Long idle (tens of minutes) then new mail: still delivered promptly | B |
| DL-33 | App started after mail arrived: first sync shows everything exactly once | B |
| DL-34 | Counts under churn: after a burst and several reads, the sidebar and folder totals equal Outlook's once settled | B |
| DL-35 | Server returns an error during sync: status indicator and banner appear, clear when recovered; no partial rows | n/a |

## Out of scope

Composer behavior and send failures (04), read-state actions (05), meeting mail (06).

## Report notes

Put the latency table in Timings with every measurement, not only the summary.
