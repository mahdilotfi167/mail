# Area 10: UI and UX

Class **R**. Session: A. Leases: none, but shell-level changes (theme, language, window size) are restored afterwards.

## Purpose

The shell behaves like a polished mail client: navigation, layout, keyboard, selection, virtual list behavior, motion, theming, window sizes and accessibility, using real data volumes.

## Read first

[app-control](../runbooks/app-control.md) · [safety](../runbooks/safety.md) · [reporting](../runbooks/reporting.md)

## Rules for this area

- Do not open unread unmarked mail; use read or marked messages. Do not run any action that writes (leave that to area 05).
- Resize and zoom through the browser tools; record the exact viewport used. An earlier run found that some tools did not reach the requested viewport. Verify the viewport after resizing.
- Record each UX judgment as an observable fact (what is clipped, what overlaps, how long a state lasted), not as taste.

## Scenarios

### Shell and navigation

| ID | Scenario |
|---|---|
| UX-01 | Rail, sidebar, list and reader layout at a wide window; splitters drag, snap, persist, and have limits; double-click reset |
| UX-02 | Navigation between Mail, Calendar, People, Tasks, Agent, Automations, Settings by click, keyboard and URL; back and forward; deep link opens the right place |
| UX-03 | Folder tree: expand and collapse, nested folders, unread badges, favorites, scrolling in a long tree, context menu |
| UX-04 | Command palette: open, search commands, run, close; results match shortcuts |
| UX-05 | Toasts, banners and dialogs: stacking, auto-dismiss, undo toast timing, focus return after close |
| UX-06 | Empty, loading, error and offline states for every main view |
| UX-07 | Error boundary: a crashed view recovers without a blank screen |

### Virtual list

| ID | Scenario |
|---|---|
| UX-10 | Fast scroll over a long folder: no overlap, no blank gap, no jump, correct row heights, correct sticky date headers |
| UX-11 | Scroll position and selection are preserved across: new mail arrival, folder switch and return, resize, density change |
| UX-12 | Keyboard scrolling (arrows, PageUp/Down, Home/End) keeps the selection visible |
| UX-13 | Date group headers: boundaries, sticky behavior, labels (today, yesterday, weekdays, months) |
| UX-14 | Pull to refresh, load-more at the end, loading indicators |
| UX-15 | Density modes and reading-pane positions (right, bottom, off) with a list of mixed row content (long subjects, attachments, categories, flags, Persian) |

### Selection and bulk

| ID | Scenario |
|---|---|
| UX-20 | Click, ctrl/shift click, range, checkboxes, select all, select-all-in-folder prompt; selection indicators and counts |
| UX-21 | Selection after folder change, after an action, after Escape |
| UX-22 | Context menus and toolbars enable and disable correctly for the selection (no writes performed here) |
| UX-23 | Drag and drop affordances (drag image, drop targets highlight); real pointer dragging may be out of reach for the tool, report if so |

### Keyboard

| ID | Scenario |
|---|---|
| UX-30 | Every documented shortcut, in both schemes, in each context (list, reader, composer, dialog, global); conflicts and focus traps |
| UX-31 | Shortcut help dialog lists exactly the live shortcuts; searching it works |
| UX-32 | Tab order across the shell, visible focus ring everywhere, skip paths, focus restore after closing overlays |
| UX-33 | Single-key shortcuts do not fire inside inputs, editors and the assistant box; IME composition (Persian) is not broken by shortcuts |

### Visual

| ID | Scenario |
|---|---|
| UX-40 | Light, dark and system themes on every view; contrast, no unthemed regions, mail body appearance modes (theme versus original) |
| UX-41 | Window sizes at and below the supported minimum, and above: no clipped or overlapping text, scrollbars sensible, responsive collapse of panes |
| UX-42 | Zoom levels of the browser and the reader zoom control |
| UX-43 | Motion and transitions: smooth, no layout shift, respects reduced motion |
| UX-44 | Long text: very long subject, sender, folder, category and file names truncate with a tooltip or wrap; nothing breaks layout |
| UX-45 | Avatars, icons, colors and badges consistent; no raw translation keys or placeholders visible |
| UX-46 | Perceived performance: time to first paint of the list, folder switch, open message, open composer; record numbers |

### Accessibility

| ID | Scenario |
|---|---|
| UX-50 | Landmarks, headings, accessible names for every control, roles for lists and dialogs |
| UX-51 | State announcements: `aria-pressed`, `aria-selected`, alert role on errors, live regions for new mail and toasts |
| UX-52 | Keyboard-only completion of the main flows (read, reply, move) |
| UX-53 | Screen-reader order of the reader and the thread; hidden content really hidden |
| UX-54 | Color is never the only signal; focus visible in both themes |

### Hygiene

| ID | Scenario |
|---|---|
| UX-60 | Console during all of the above: no uncaught errors or warnings with repeated spam |
| UX-61 | Network requests: no unexpected external hosts, no repeated failing calls |
| UX-62 | Memory and listeners stay flat while navigating repeatedly |

## Out of scope

Right-to-left correctness (11), tray, menu and OS windows (14).
