# Area 07: people, tasks and notes

Class **W**. Sessions: A, B, C. Lease: `lease-write`.

## Purpose

People lookup, recipient resolution, contacts, tasks and notes behave like Outlook's, and changes made on either side reach the other.

## Read first

[safety](../runbooks/safety.md) · [fixtures](../runbooks/fixtures.md) · [oracle-and-timing](../runbooks/oracle-and-timing.md) · [reporting](../runbooks/reporting.md)

## Known design limits (not failures)

- Contacts, tasks and notes are not stored locally and are read from the server. Some may not be supported by the app at all. A missing feature is `not-supported`; record it and note what Outlook offers.
- Contacts created for the run use fake people at example domains and must never become mail recipients. Only the pair may receive mail.

## Scenarios

### Directory and contacts

| ID | Scenario | Oracle |
|---|---|---|
| PT-01 | Directory search by name, address, partial, Persian name: same people as Outlook's People search | B |
| PT-02 | Person details: name, title, company, department, phones, office, manager; fields missing in the directory are blank rather than invented | B |
| PT-03 | Presence of recently used people, favorites, groups and distribution lists | B |
| PT-04 | Create a contact (marked), edit it, delete it; appears in B's contacts and vice versa | B |
| PT-05 | Contact with many fields, photo, multiple addresses, Persian text | B |
| PT-06 | Contact import or export, if offered | B |
| PT-07 | Start a message or meeting from a person card | n/a |
| PT-08 | Recent correspondence with the person matches Outlook | B |

### Recipient resolution

| ID | Scenario | Oracle |
|---|---|---|
| PT-10 | Typing in To, Cc, Bcc resolves the pair correctly from directory, contacts and recent senders; ambiguity handled | B |
| PT-11 | Resolution of display names with spaces, Persian names, nicknames, aliases, duplicates between contacts and directory | B |
| PT-12 | Group expansion and mailing lists | B |
| PT-13 | Unresolvable name: clear state, no silent guess | B |
| PT-14 | Autocomplete ordering and recency, and removal of a stale suggestion | B |
| PT-15 | Latency and failure of resolution (offline, server error) | measured |

### Tasks

| ID | Scenario | Oracle |
|---|---|---|
| PT-20 | List tasks: same set, due dates, status, importance as Outlook Tasks or To Do | B |
| PT-21 | Create, edit, complete, uncomplete, delete a task (marked) from A; verify in B | B |
| PT-22 | Same changes from B; A reflects them | A |
| PT-23 | Due date edge cases: none, overdue, today, far future, time zones | B |
| PT-24 | Task from a mail, recurring task, subtasks, categories, reminders, if offered | B |
| PT-25 | Task views and filters (today, upcoming, completed, flagged mail) | B |

### Notes

| ID | Scenario | Oracle |
|---|---|---|
| PT-30 | Notes folder content and rendering, if the app surfaces notes | B |
| PT-31 | Create, edit, delete a note, if supported | B |

## Out of scope

Calendar (06), recipient chip behavior in the composer (04).
