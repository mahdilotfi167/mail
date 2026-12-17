# Area 01: mailbox read

Class **R** (read-only). Sessions: A, B. Leases: none, but see the unread-message caution.

## Purpose

What the app shows when it only reads must equal what Outlook Web shows for the same mailbox: folders, counts, message list, each message, threads, bodies, attachments listed, and the health of the local store behind them.

## Read first

[sessions](../runbooks/sessions.md) · [app-control](../runbooks/app-control.md) · [oracle-and-timing](../runbooks/oracle-and-timing.md) · [safety](../runbooks/safety.md) · [reporting](../runbooks/reporting.md)

## Fixtures

Read mostly the mailbox as it is, plus a small marked set made once from C ([fixtures](../runbooks/fixtures.md)): one of each body kind (plain, HTML with remote image, HTML with inline image, Persian, mixed direction, very large, deeply quoted, forwarded), one attachment-bearing mail, and one multi-turn thread. Mark them read in B before the run so opening them in A changes nothing.

**Caution:** opening an unread message can mark it read, in A or in Outlook. Check the app's "Mark as read" setting and open only read or marked messages.

## Known design limits (not failures)

- Calendar, Contacts, Tasks and Notes are not mail folders and are not stored locally.
- Deleted Items holds some rows with no sender (calendar items, contacts, plain mail, drafts). Do not count these in the sender-health scenarios; do record the numbers.
- Non-Inbox folders refresh when opened, when the window regains focus after more than 20 seconds, and on the periodic full sync, not by push. See [oracle-and-timing](../runbooks/oracle-and-timing.md).

## Scenarios

| ID | Scenario | Oracle |
|---|---|---|
| RD-01 | Folder tree: same mail folders, same nesting and order, no non-mail folders | B folder pane |
| RD-02 | Unread and total counts per folder, including nested folders and Inbox, after both sides settle | B |
| RD-03 | Inbox list: newest 50 rows match in order, subject, sender name, time, unread state, attachment icon, importance | B |
| RD-04 | Older pages: scroll the Inbox to the oldest stored message; no gaps, no duplicates, count equals the folder total within the sync window the app declares | B total |
| RD-05 | List rows for each folder (Sent, Drafts, Archive, Junk, Deleted, custom): membership and ordering | B |
| RD-06 | Sender display: name, address on hover/detail, "Unknown sender" never appears for real mail; own mail shown as me | B |
| RD-07 | Recipients: To, Cc, and Bcc on own sent items; names and addresses | B |
| RD-08 | Date and time: correct zone (server Tehran), today/yesterday labels, tooltips, calendar system if set | B |
| RD-09 | Reader for each body kind: text, formatting, links, lists, tables, signatures | B reading pane |
| RD-10 | Quoted history and forwarded header are split and collapsible; nothing is hidden that Outlook shows as new text | B |
| RD-11 | Remote content: external images are blocked with a "Show pictures" control; per-message and trusted-sender behavior | B |
| RD-12 | Inline images and cid references render once revealed | B |
| RD-13 | Very large body (hundreds of KB): opens without freezing, no truncation at the end | B |
| RD-14 | Malformed or hostile HTML (scripts, forms, base tags, CSS that escapes its frame) is neutralized and cannot restyle or capture the app | B shows safe version |
| RD-15 | Conversation: same set of messages, order, own replies included, across folders | B |
| RD-16 | Message header details: subject, importance, categories, flag state, message count badge | B |
| RD-17 | Attachment list: names, sizes, types, count, inline vs normal, icons | B |
| RD-18 | Attachment preview or open path available for text and image types (native open is area 14) | B |
| RD-19 | Meeting-related mail displays as a card without hiding the body (details of the lifecycle belong to area 06) | B |
| RD-20 | Empty folder, folder with one message, message with empty subject, empty body, no sender | B |
| RD-21 | Reading pane position and conversation toggle in settings change the layout without changing the data | n/a |
| RD-22 | Unified or multi-account views, if more than one account is present | n/a |
| RD-23 | Store health on a **copy** of the local store: zero Inbox rows without sender, no duplicate item IDs, no rows from non-mail folders, folder counts equal item counts, no stale queued writes | local store |
| RD-24 | Mark-as-read setting: opening a message obeys the chosen mode (never, immediately, after delay, on leave); verify in B | B |
| RD-25 | Reading-state side effects: opening a conversation does not change read state of messages the user did not open | B |

## Out of scope

Searching (area 02), writing (04, 05), settings screens (08), localization correctness (11).

## Report notes

Include the counts compared in RD-02 and RD-23 as a table in Timings or Observations, so a later run can compare.
