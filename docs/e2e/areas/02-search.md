# Area 02: search

Class **W** (creates marked fixtures through sending). Sessions: A, B, C. Lease: `lease-write` while creating fixtures; searching itself is read-only.

## Purpose

Searching in the app returns what Outlook Web returns for the same query, in both languages, over every scope the app offers, with sensible paging, ordering and state handling.

## Read first

[sessions](../runbooks/sessions.md) · [fixtures](../runbooks/fixtures.md) · [oracle-and-timing](../runbooks/oracle-and-timing.md) · [safety](../runbooks/safety.md) · [reporting](../runbooks/reporting.md)

## Fixtures

Create from C, once, in one batch, then wait until all are visible in B and A:

- messages that differ only in a rare English word, a rare Persian word, a word in the subject only, the body only, the sender name, a recipient, an attachment name;
- messages with and without attachments, read and unread, flagged and not, in Inbox and in other folders (move some from B), old and new if the account has older mail;
- a thread with the target word in a middle message only;
- enough matching messages (more than one result page) to exercise paging. Volume is unlimited; use what the paging needs.

## Before testing

Determine and record whether the app searches locally, on the server, or both, and over what window of mail. Scenarios below that depend on this are judged against what Outlook returns for the same scope; where the app deliberately searches less (for example a local window), the report must say which results were outside it.

## Scenarios

| ID | Scenario | Oracle |
|---|---|---|
| SR-01 | English word in subject, body and sender: same hit set, same top results | B |
| SR-02 | Persian word and mixed-script query: same hit set; digit forms and Arabic/Persian letter variants (ي/ی, ك/ک), ZWNJ and diacritics | B |
| SR-03 | Case, partial words, quoted phrase, multiple words, punctuation, very long query | B |
| SR-04 | Search scope: current folder, all folders, Inbox only, whichever the app offers | B |
| SR-05 | Filters the app offers (unread, flagged, has attachment, date, from, to, category); compare each to Outlook's | B |
| SR-06 | Hit highlighting or match context, if shown | B |
| SR-07 | Ordering: relevance versus date; stable ordering across re-runs | B |
| SR-08 | Paging: more than one page of hits, no duplicates, no skipped hits, total matches | B |
| SR-09 | No results: empty-state text; query with only special characters | B |
| SR-10 | Result actions: open, reply, select, bulk action from a result list; state returns to the list afterwards | n/a |
| SR-11 | Search while new mail arrives (C sends a matching message): the list updates or tells the user | B |
| SR-12 | Search state: leaving search, changing folder, pressing Escape, keyboard shortcut to focus search, history/suggestions if offered | B |
| SR-13 | Search over messages that were moved, deleted, or are in Deleted Items | B |
| SR-14 | Search for people from the search box if offered (distinct from area 07) | B |
| SR-15 | Search latency: time to first result for a local and a server query; app stays responsive | measured |
| SR-16 | Offline or server error during search: clear message, no stale results presented as current | n/a |

## Out of scope

People directory (07), command palette actions (10).

## Report notes

Record, per query, the number of hits in A and B and the first five subjects in order, as a table in Observations.
