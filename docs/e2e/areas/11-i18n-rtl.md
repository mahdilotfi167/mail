# Area 11: internationalization and RTL

Class **R**, with one small fixture batch from C. Sessions: A, B, C. Lease: `lease-write` only while C creates fixtures.

## Purpose

Persian and English both work everywhere: interface language, layout mirroring, mixed-direction text in mail and in inputs, numbers and dates, calendar systems, and search and display of Persian content, with Outlook as the reference for message content.

## Read first

[fixtures](../runbooks/fixtures.md) · [oracle-and-timing](../runbooks/oracle-and-timing.md) · [safety](../runbooks/safety.md) · [reporting](../runbooks/reporting.md)

## Rules for this area

- Switching the interface language is a setting change. Record the starting values (language, digits, calendar), and restore them at the end.
- Some "text" comparisons need normalization of directional marks and digit scripts. Compare visible text and direction, not code points ([oracle-and-timing](../runbooks/oracle-and-timing.md)).

## Fixtures

From C, marked: Persian-only subject and body; English subject with Persian body and the reverse; a line mixing Persian, English, digits and punctuation; a subject that starts with a number or symbol; Arabic-letter variants (ي/ی, ك/ک); text with ZWNJ; a bidi-control-character subject; emoji and non-BMP characters; Persian file names on attachments; Persian category name; very long Persian line; a table and list in Persian HTML; a message with explicit `dir=rtl` and one with `dir=ltr`.

## Scenarios

### Interface

| ID | Scenario |
|---|---|
| I18-01 | Switch to Persian: every visible string on every main view is translated; no raw English keys, no `{placeholders}`, plurals and counts read right |
| I18-02 | The layout mirrors: rail, sidebar, list, reader, splitters, toolbars, chevrons, back/forward icons, scrollbars, progress, tooltips and popovers anchor correctly |
| I18-03 | Icons that carry direction (arrows, undo, reply, send) mirror; icons that do not, don't |
| I18-04 | Keyboard behavior in RTL: arrow keys, tab order, shortcut labels, `Ctrl` hints |
| I18-05 | Dialogs, menus, command palette, shortcut help, settings and onboarding in RTL |
| I18-06 | Switch back to English: nothing keeps stale direction or text; switch while a message, composer or dialog is open |
| I18-07 | Language persists across restart; the first-run default follows the system language as designed |

### Numbers and dates

| ID | Scenario |
|---|---|
| I18-10 | Digit setting (Latin, Persian, auto) applied consistently to counts, dates, times, badges, sizes and inputs |
| I18-11 | Date and time formats: relative labels, weekdays, months, 12/24-hour, in both languages, in lists, headers, tooltips, calendar |
| I18-12 | Calendar system (Gregorian, Persian/Jalali): month grid, week start, event dates, invite times; correct across year boundaries and leap days |
| I18-13 | Time zone display for events and mail near midnight and across the zone's offset (UTC+03:30) |

### Mail content

| ID | Scenario |
|---|---|
| I18-20 | List rows: Persian, English and mixed subjects, senders and previews align and truncate correctly with a correct ellipsis side |
| I18-21 | Reader: body direction per paragraph, mixed lines, lists and tables, quotes, signatures; matches how Outlook shows the same message |
| I18-22 | Headers: sender names, recipient lists, and subject with bidi control characters display in order and cannot spoof the visible address |
| I18-23 | Attachment names, category names, folder names and contact names in Persian |
| I18-24 | Meeting card in Persian and RTL: title, times, zone, attendees, buttons |
| I18-25 | Plain-text and HTML mail with `dir` attributes, `lang`, and CSS direction settings: the app neither forces nor ignores them wrongly |
| I18-26 | Emoji, combining marks, non-BMP characters, ZWNJ preserved |

### Input

| ID | Scenario |
|---|---|
| I18-30 | Typing Persian and mixed text in the composer, search box, recipient field, subject, assistant box: caret movement, selection, direction auto-detect, IME composition, paste |
| I18-31 | Subject and body typed in Persian are received intact by C and shown in correct direction there (send once, marked) |
| I18-32 | Search with Persian, Arabic-letter variants and digit variants (index behavior is area 02; this checks input handling) |
| I18-33 | Direction toggle in the composer and its effect in the sent message |

### Assistant and markdown

| ID | Scenario |
|---|---|
| I18-40 | Persian markdown in the assistant: lists, code, tables and mixed text align and wrap; code stays LTR |
| I18-41 | Assistant input direction follows typed text; panel mirrors with the app |

## Out of scope

Anything not language-specific is in its own area.
