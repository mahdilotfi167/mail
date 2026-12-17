# Area 15: parity audit

Class **R**. Sessions: A, B, C (browse only). Leases: none. Run first.

## Purpose

Produce a complete map of what Outlook Web offers against what the app offers, so the other areas can be extended and the dev backlog is ordered. This area does not test behavior in depth; it establishes presence, absence and difference.

## Read first

[sessions](../runbooks/sessions.md) · [safety](../runbooks/safety.md) · [reporting](../runbooks/reporting.md)

## Rules for this area

- Browse and observe. Do not apply, send, delete, flag or move. Opening menus is fine; confirming anything is not.
- Do not open unread unmarked mail.
- Walk Outlook Web systematically, not from memory: every toolbar button and its menu, every context menu on a message, folder, event and contact, the settings tree, the compose window, the calendar, People, Tasks, and keyboard shortcut help. Record each feature once.

## Method

1. Inventory Outlook Web (B) feature by feature: location, name, what it does, what it needs (Exchange feature, license, role).
2. For each feature, look for the same capability in the app (A): present and working, present and partial, present but only a stub (control exists, does nothing or fakes data), or absent.
3. Check the app for controls with no Outlook counterpart (assistant, automations, triage); record them as app-only.
4. Where a feature depends on a server capability the server lacks (for example a disabled feature on this Exchange build), say so, with how it was established.

## Output

The report for this area replaces the scenario table with an inventory:

| Column | Content |
|---|---|
| Group | Mail, Compose, Folders, Search, Calendar, Meetings, People, Tasks, Notes, Settings, Rules, Accessibility, Keyboard, Mobile-like layouts, Other |
| Feature | Outlook feature name |
| Outlook | Where it is and what it does |
| App | `parity`, `partial`, `stub`, `missing`, `app-only`, `n/a by design` |
| Area | Which area file owns testing it (01 to 14) |
| Scenario | Existing scenario ID, or a proposed new one |
| Notes | Differences seen, with evidence path |

## Required groups to cover

- **Mail list:** views, sorting, filtering, grouping, density, preview lines, categories, flags, pins, conversation settings.
- **Reading:** reading pane modes, message actions (reply, forward, redirect, print, view source, mark, move, rule from message, translate, immersive reader), attachments handling, link and image protection, junk and phishing indicators, read receipts.
- **Compose:** formatting, signature, attachments, cloud links, inline images, importance, receipts, delay delivery, schedule, drafts, mentions, templates, spelling, accessibility checker.
- **Folders:** create, rename, move, delete, empty, favorites, search folders, archive, junk, retention.
- **Search:** scopes, filters, suggestions, history, advanced query syntax.
- **Calendar:** views, event types, recurrence, scheduling assistant, rooms, reminders, categories, sharing, multiple calendars, time zones, holidays and birthdays.
- **People:** contacts, groups, directory, favorites, merge, import and export.
- **Tasks and notes:** lists, due dates, recurrence, flagged mail integration.
- **Settings:** accounts, mail, calendar, people, rules, automatic replies, forwarding, junk, sweep, layout, notifications, language and region, accessibility, general, offline.
- **Keyboard:** Outlook shortcuts versus the app's.
- **Notifications and sync:** desktop and in-page notification behavior, new-mail latency, offline.

## Deliverables

- The inventory table.
- A ranked gap list: for each `missing` or `stub` feature, a one-line user impact and a suggested priority (high: used daily; medium: weekly; low: rare).
- A list of proposed scenarios to add to other area files, each naming its target file.
- A list of controls in the app that look real but are stubs (hard-coded values, no-op toggles, fake data), with where they are. These are `app-bug` items, not gaps.
