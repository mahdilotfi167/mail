# Area 08: mailbox settings

Class **X**: changes account-wide server state that affects every other area and every correspondent. Sessions: A, B. Leases: `lease-write` and `lease-app`. Run alone.

## Purpose

Mailbox-level features that Outlook exposes (out of office, inbox rules, preferences) and the app's own settings and automations: they read what the server holds, write what the user changes, and restore cleanly.

## Read first

[safety](../runbooks/safety.md) · [oracle-and-timing](../runbooks/oracle-and-timing.md) · [cleanup](../runbooks/cleanup.md) · [reporting](../runbooks/reporting.md)

## Rules for this area

- Record every original value (out-of-office state and text, rules list, preferences) in the report header **before** changing anything, and restore it at the end, even after a failure.
- Automatic replies and rules can reach correspondents beyond the pair. Do not enable an auto-reply or a rule that sends or forwards unless the audience is limited to the pair (for example "reply only to my contacts" restricted to the pair, or rules whose action is only a move/flag/categorize on marked mail). If that cannot be guaranteed, skip the scenario and say so.
- A rule must be scoped by the marker so it cannot touch unmarked mail.

## Known design limits (not failures)

- Some of these features may have no app UI at all. Report `not-supported` with Outlook's behavior.

## Scenarios

### Out of office

| ID | Scenario | Oracle |
|---|---|---|
| ST-01 | Read current state and message, internal and external, schedule | B |
| ST-02 | Enable, disable, edit text, set a schedule; B shows the same | B |
| ST-03 | Change from B; A shows it after refresh | A |
| ST-04 | Persian and rich text content; length limits; audience options | B |
| ST-05 | Behavior when enabled: C sends a marked mail and receives (or not) the auto-reply | C |

### Rules

| ID | Scenario | Oracle |
|---|---|---|
| ST-10 | List existing rules: same order, names, enabled state, conditions and actions | B |
| ST-11 | Create, edit, reorder, disable, delete a marked rule (marker-scoped, move/categorize only) | B |
| ST-12 | Rule fires on new marked mail: result visible in A after sync | A, B |
| ST-13 | Rule types the app cannot express: shown read-only or marked unsupported, never dropped silently on save | B |
| ST-14 | Rule errors from the server are surfaced with a readable message | n/a |

### Preferences

| ID | Scenario | Oracle |
|---|---|---|
| ST-20 | Time zone, date/time format, week start, working hours: app and Outlook agree and follow the same source | B |
| ST-21 | Signature (text and rich) matches Outlook's and is used on compose and reply | B |
| ST-22 | Reading pane, conversation view, density, themes: persist across restart | n/a |
| ST-23 | Mark-as-read mode and delay, undo-send delay, default reply behavior, external-recipient warning | n/a |
| ST-24 | Blocked and safe senders, junk settings, if exposed | B |
| ST-25 | Trusted senders for remote images persist and can be removed | n/a |
| ST-26 | Notification settings: toggles, preview, sounds, do-not-disturb; the toggles do what they claim (delivery itself is area 14) | n/a |

### App-side configuration

| ID | Scenario | Oracle |
|---|---|---|
| ST-30 | Settings pages: every control is wired (changes apply and persist) or visibly disabled; no control that silently does nothing | n/a |
| ST-31 | Shortcut scheme (app versus Outlook) and custom shortcuts, search shortcuts, conflicts | n/a |
| ST-32 | Accounts section: details match the account; remove-data and remove-account actions behave as labeled (use a throwaway local profile, never the real one) | n/a |
| ST-33 | Automations: create, enable, dry run, run history, permission limits, disable; effects on marked mail only | A, B |
| ST-34 | Diagnostics and sync status panel: values are accurate and update | n/a |
| ST-35 | Settings sync between tabs and windows, and after restart | n/a |

## Out of scope

Provider settings (12), sign-in (13), OS-level notification delivery (14).
