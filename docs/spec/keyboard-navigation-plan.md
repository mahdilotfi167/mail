# Spec: keyboard navigation and a small, reliable set of shortcuts

Status: proposal, not started.

Scope: the web UI (`apps/desktop/ui`) and a few lines of the Tauri shell
(`apps/desktop/src-tauri`). No new dependencies.

Goal, in the product owner's words: **limited** key bindings. Up and Down move through mail, Shift
extends selection, a few shortcuts cover common actions and the AI. The point is a keyboard
experience that works every time, not a long list.

DESIGN §11 already specifies about 30 shortcuts. This spec deliberately ships **fewer** and makes
them work, because most of the DESIGN list is not wired today (section 1).

---

## 1. What is true today (verified in code)

I ran the existing matcher against real key events before writing this.

| Fact | Evidence |
|---|---|
| **`Ctrl+K` and `Ctrl+N` never fire.** `matchesShortcut` compares `event.code === 'K'`, but the real code is `'KeyK'`. The registry writes `Mod+K` and `Mod+N`, so the command palette and "New message" shortcuts cannot work. `Mod+KeyJ` (written correctly) does match. | node check: `Mod+K` vs Ctrl+K → `false`; `Mod+N` → `false`; `Mod+KeyJ` → `true` (also with a Persian layout) |
| **`j`, `k`, `e` and `r` fire events that nobody listens to.** `mailagent:next-message`, `mailagent:prev-message` and `mailagent:reply-shortcut` are dispatched, but there is **no listener** in the codebase. Only `mailagent:archive-current` and `mailagent:compose-new` are handled. The "Previous/Next" arrow buttons in the reader dispatch the same dead events. | grep for `addEventListener('mailagent:…')` |
| **The message list has no keyboard navigation.** Rows are `role="option"` with a roving `tabIndex`, but nothing moves the focus or selection with arrow keys. Tab goes through every row button. `x` toggles a row only when that row already has focus. | `message-row.tsx`, `message-list.tsx` |
| The reader has its own window-level handler for `n`/`p`/Enter (move between cards in a thread) and `Ctrl +/−/0` (zoom). It does not check `event.code`, so it breaks on a Persian layout (`n` becomes `ن`). | `reader.tsx` |
| The "Keyboard" settings page is a **stub**: "Shortcut scheme" and "Single-key shortcuts" have no effect (`checked` is hard-coded, `onChange` does nothing) and the list shows the first 12 entries. | `settings-view.tsx` |
| There is **no way to disable** single-key shortcuts, and `isTypingTarget` does not cover the **mail body** (a Shadow DOM) or a focused dialog, so single keys can fire while the user selects text or fills a form. | `shortcuts.ts`, `global-shortcuts.tsx` |
| Dead registry entries: `delete`, `flag`, `move`, `categorize`, `select`, `mark-read`, `mark-unread`, `forward`, `reply-all`, `ask-ai`, `send`, `go-tasks` and `go-agent` have no handler. `Ask AI` toggles the panel but does not pass the message. Send has no `Mod+Enter` handler (only the approval sheet has one). | `global-shortcuts.tsx` vs `shortcuts.ts` |
| The shortcut registry, help dialog, palette hints and `Kbd` component already exist and share one file. The architecture is right. The wiring is what is missing. | `lib/shortcuts.ts`, `shortcuts-dialog.tsx`, `command-palette.tsx`, `ui/kbd.tsx` |
| The tray and the app menu are separate from this: the tray has Open, New message, Unread, Pause sync and Quit. There is no application menu. | `src-tauri/src/tray.rs` |
| The web view's own accelerators (Ctrl+R reload, F5, Ctrl+P, Ctrl+F, zoom) are Chromium-only on Windows. Tauri exposes `browser_accelerator_keys(false)` for WebView2. WebKitGTK and WKWebView have no equivalent switch. | `tauri-2.13` `webview_window.rs`, `tauri-utils` config docs |

Consequence: the first deliverable is **making the existing registry work**. New features come
second.

---

## 2. Decisions

1. **One dispatcher.** A single `KeyboardController` (a hook, mounted once) owns every global key.
   Components do not add `window` key listeners. They register **actions** and read **focus
   state**. This removes the reader's private listener and the five ad-hoc event names.
2. **Actions, not events.** A small command bus: `runAction(id)` and `registerAction(id, handler,
   {when})`. The palette, the toolbar buttons, the context menus and the keys all call the same
   action. That is what makes a shortcut and a button behave identically.
3. **Physical keys (`event.code`) for everything that is a letter or a digit**, so Persian and other
   layouts work. Characters (`event.key`) only for `?` and `Escape`/`Enter`. This also fixes the
   registry typos by normalizing tokens once, in one place (section 3).
4. **Context decides, not the user.** Each action declares where it applies: `list`, `reader`,
   `composer`, `agent`, `dialog`, `global`. Single-key shortcuts run only in `list` and `reader`
   context, and never while text is being entered, selected for copying, or while a dialog is open.
5. **Ship a small set** (section 4). Everything else in DESIGN §11 stays documented as "later".
6. **Standard scheme by default; an Outlook-like scheme is a simple remap** of the same actions
   (section 7). Single-key shortcuts can be turned off, and the choice is saved.
7. **Never fight the platform.** We do not bind keys the OS or text fields own (copy, paste, select
   all in a text field, undo, Tab order). We do not try to block browser keys on WebKit.

---

## 3. Phase 0: make what exists work (small, ships alone)

| Task | Detail |
|---|---|
| Fix the matcher | Normalize registry tokens (`K` → `KeyK`, `N` → `KeyN`, `Comma`, `Slash`, `Digit1`…). Add a unit test over **every registry entry** that builds a synthetic event from the entry and asserts `matchesShortcut` accepts it and rejects a near miss (extra modifier). This test is what would have caught the bug. |
| `?` and `Slash` | `Shift+Slash` is how `?` is typed on most layouts. Match on `code`, not the printed character, so it works on a Persian keyboard. |
| Handle Mod/Ctrl correctly | `Mod` is Cmd on macOS and Ctrl elsewhere. Do not accept the other one (Ctrl+K on a Mac is not the palette). |
| Replace the dead events | Wire `next-message`, `prev-message`, `reply-shortcut` to real actions (section 5), and delete the dead dispatches. |
| Typing-target guard | Extend `isTypingTarget`: inputs, textareas, selects, `contenteditable`, **elements inside a Shadow DOM** (use `event.composedPath()[0]`), `role="textbox"`/`combobox`, and any open dialog or popover. |
| Reader listener | Move `n`/`p`/Enter/zoom into actions. Use `code`, so it works on a Persian layout. |

Tests: the registry round-trip test above, and a Persian-layout test (`code: 'KeyJ'`, `key: 'ر'`).

---

## 4. The shortcut set

Eighteen shortcuts, in three groups. Anything not listed here is not bound.

### 4.1 Move and open (list context)

| Action | Keys | Notes |
|---|---|---|
| Next / previous conversation | **↓ / ↑**, also `J` / `K` | Moves the **cursor** (focus ring) and, in single-select, opens it in the reader after a 120 ms pause so fast scrolling does not fetch every message. |
| Extend selection | **Shift+↓ / Shift+↑** | Selects a range from the anchor. |
| Select / unselect this row | `X` or `Space` | Does not move. |
| Select all in the list | `Mod+A` | Only when the list has focus, not in a text field. |
| Open / move into the reader | **Enter** or **→** (**←** in RTL) | |
| Back to the list | **Esc** or **←** (**→** in RTL) | In order: close dialog/popover → clear selection → leave the reader → clear search. |
| First / last | `Home` / `End` | |
| Page up / down | `PageUp` / `PageDown` | One screen. |

Arrow keys follow the **writing direction**: in the `fa` locale the "into reader" and "back" arrows
swap, like every other mirrored control in the app (`data-mirror-rtl`). Up and Down never change.

### 4.2 Act on mail (list and reader context)

Acts on the **selection** if there is one, otherwise on the **open or focused** conversation.

| Action | Keys |
|---|---|
| Reply / Reply all / Forward | `R` / `A` / `F` |
| Archive | `E` |
| Delete | `#` (Shift+3) or `Delete` |
| Mark read / unread | `Shift+I` / `Shift+U` |
| Flag | `S` |
| Move to… | `V` |
| Compose a new message | `C` or `Mod+N` |

### 4.3 App, search and AI (global)

| Action | Keys |
|---|---|
| Command palette | `Mod+K` |
| Search mail | `/` (and `Mod+F`, see 6.3) |
| Toggle the AI panel | `Mod+J` |
| **Ask AI about the selected message or text** | `Mod+Shift+J` |
| Go to Inbox / Drafts / Sent / Calendar / People | `G` then `I` / `D` / `T` / `C` / `P` |
| Switch view: Mail, Calendar, People | `Mod+1` / `Mod+2` / `Mod+3` |
| Settings | `Mod+,` |
| Shortcut help | `?` |
| Send (composer) / Approve (approval window) | `Mod+Enter` |
| Deny (approval window) | `Esc` |

Tasks and Agent view shortcuts (`Mod+4`, `Mod+5`) and the "Select all" `X` meaning in DESIGN are
dropped. `Mod+4` and `Mod+5` have no valuable target yet, and `X` stays "toggle this row", as in
Gmail.

### 4.4 Composer and AI panel

- Composer: `Mod+Enter` sends, `Esc` asks to keep the draft (the existing flow), `Mod+B/I/U` are
  left to the editor.
- AI panel input: `Enter` sends, `Shift+Enter` adds a line, `Esc` returns focus to the list. The
  existing behavior stays.
- Ask AI (`Mod+Shift+J`) opens the panel with the **selected text** if any, otherwise the open
  message, as a mail reference chip. This also needs the reader to expose its selection (the content
  is in the page now, so `window.getSelection()` and the shadow root's `getSelection` work).

---

## 5. Architecture

### 5.1 Pieces

```
lib/shortcuts.ts          registry: id, keys, group, context, platform overrides  (exists, extended)
lib/keymap.ts             normalize + match + sequence engine (`g` then `i`)       (new, pure, unit-tested)
app/actions.tsx           ActionProvider: register/run actions, `when` conditions  (new)
components/shell/keyboard-controller.tsx   the only keydown listener              (replaces global-shortcuts.tsx)
components/mail/list-cursor.ts            cursor, anchor, range, scroll-into-view (new hook for message-list)
```

### 5.2 The cursor model

The list has three separate things today that must be kept apart:

| Concept | Meaning | Stored in |
|---|---|---|
| **Cursor** | the row with the focus ring and `tabIndex=0` | `message-list` state (`cursorId`) |
| **Selection** | the checked rows used for bulk actions | `app-context` (`selectedIds`, exists) |
| **Open** | the conversation shown in the reader | the route (`conversationId`, exists) |

- ↓/↑ moves the cursor, scrolls it into view through the virtualizer (`scrollToIndex`), and, when
  there is no multi-selection, **opens** it after the 120 ms delay.
- Shift+↓/↑ sets an anchor on the first press and selects the range anchor↔cursor. Any plain
  arrow clears the range. This reuses the existing `toggleSelected(id, 'range', allIds)`.
- After an archive, delete or move, the cursor goes to the **next row, or the previous one at the
  end of the list**, so the user can triage with `E E E`. Today the app navigates to the folder
  root. This is the most valuable part of the keyboard work.
- The list is virtualized, so the cursor works on **row ids**, not DOM nodes. A row off-screen is
  scrolled into view, then focused.
- Focus management: the list container is the single tab stop (`role="listbox"`,
  `aria-activedescendant` points at the cursor row), instead of a tab stop per row. This is the
  standard pattern for virtualized lists and keeps Tab usable.

### 5.3 Sequences

`G` then a letter needs state. The engine keeps a pending prefix for 900 ms (as the current code
does), shows a small hint chip ("g …", with the allowed next keys) so the user is not guessing, and
cancels on any other key. It is skipped entirely when single-key shortcuts are off.

### 5.4 Where a key is ignored

A key is ignored (left to the browser) when any of these holds:

- the event target is a text-entry element, a `contenteditable`, or inside a shadow root's
  text-entry element;
- a modal dialog, menu or popover is open, except `Esc`, `Mod+K` and `Mod+Enter` inside that dialog;
- the user has a **text selection** inside the reader and the key is a single letter (so selecting
  and pressing `C` to copy is never hijacked: `Mod+C` has a modifier anyway, but `C` alone would
  compose);
- IME composition is active (`event.isComposing`), which matters for Persian and CJK input;
- `event.repeat` is true for destructive actions (hold-down must not delete a whole folder).

### 5.5 Accessibility

- Every shortcut is also a visible control with the shortcut shown in its tooltip, via the existing
  `Kbd`/`formatShortcut`.
- `?` opens the help dialog, which is **generated from the registry** (no second list).
- The cursor row announces through `aria-activedescendant`, and a polite live region announces
  "Archived. 12 left." after an action.
- Focus is always visible (existing ring). The help dialog and the palette trap and restore focus.
- Respect `prefers-reduced-motion` for the scroll-into-view (use `behavior: 'auto'`).

---

## 6. Phase 1 to 3

### Phase 1: the list cursor and mail actions (largest value)

- `list-cursor.ts`, the `aria-activedescendant` listbox, ↓/↑/Shift, Home/End/PageUp/PageDown,
  Enter/→/←/Esc with RTL swapping.
- Actions `reply`, `reply-all`, `forward`, `archive`, `delete`, `mark-read`, `mark-unread`, `flag`,
  `move` and `compose`, acting on selection-or-open. Each calls the same mutation the buttons use.
  `Flag` shows today's "not supported yet" message honestly until real flagging exists.
- The "next row after archive" behavior, with the live-region announcement.
- Undo: `Mod+Z` runs the existing toast "Undo" action when one is showing (otherwise it is ignored).

### Phase 2: global actions and AI

- The `KeyboardController`, `ActionProvider` and `keymap.ts`. Move the palette, Settings, views,
  `g`-sequences and `/` into actions. Delete `global-shortcuts.tsx` and the dead events.
- Ask AI with selection, `Mod+J`, `Mod+Shift+J`.
- Help dialog from the registry, with search.
- `Mod+Enter` in the composer.

### Phase 3: Settings → Keyboard and platform polish

- **Scheme:** Standard or Outlook-like (section 7). **Single-key shortcuts:** on or off. Both
  persisted, so this depends on the persisted-settings prerequisite in the AI spec (§5.2). If that
  has not landed, store them in `localStorage` for now, behind one function.
- The list shows the **whole** registry grouped, searchable, read-only. No remapping UI in v1
  (open question 2).
- **Windows:** build the main window with `browser_accelerator_keys(false)` so F5, Ctrl+R, Ctrl+P
  and browser zoom keys do not reload or print the app. The window is created from `tauri.conf.json`
  today, so this needs the window to be built in code. Verify it on a Windows build before relying
  on it.
- **macOS:** a standard application menu (Mail Agent, File, Edit, View, Message, Window, Help) with
  the same accelerators, as DESIGN §14 says. It also gives us Cmd+C/V/X/A, Cmd+Q, Cmd+W and Cmd+M
  for free. The menu items call `runAction(id)` through the existing `mailagent://shell-intent`
  event.
- **Linux:** no menu bar. Keys come from the web view only.
- **Zoom:** keep the reader's `Mod +/−/0`, now as actions, and keep it local to the reader.

---

## 7. Schemes

One action list, two key maps. The Outlook-like map changes only the keys, never the actions.

| Action | Standard | Outlook-like |
|---|---|---|
| Reply / Reply all / Forward | `R` / `A` / `F` | `Mod+R` / `Mod+Shift+R` / `Mod+F` |
| Archive | `E` | `Backspace` (Outlook's Archive) |
| Mark read / unread | `Shift+I` / `Shift+U` | `Mod+Q` / `Mod+U` |
| Move to… | `V` | `Mod+Shift+V` |
| Flag | `S` | `Insert` |
| Search | `/` | `Mod+E` (and `F3`) |
| New message | `C` or `Mod+N` | `Mod+N` |
| Single-key shortcuts | on (user can turn off) | **off** |

`Mod+F` in the Outlook-like scheme forwards, as it does in Outlook, so find-in-page is not bound
there. Arrow, Enter, Esc, palette, AI and `G` sequences are the same in both. In the Outlook-like
scheme the `G` sequences are disabled because they are single keys.

---

## 8. Tests

- **Pure:** `keymap.ts` normalization and matching, the **registry round-trip over every entry**,
  sequence timing with fake timers, scheme remapping, RTL arrow swapping.
- **Component (Vitest + Testing Library, against the mock API):** with `userEvent.keyboard`:
  - `↓↓↑` moves the cursor and opens the right conversation (use fake timers for the 120 ms delay);
  - `Shift+↓↓` selects three rows, then `E` archives all three and the cursor lands on the next row;
  - `X` toggles, `Esc` unwinds in order, `Enter` focuses the reader;
  - with focus in the search box, the composer, the AI input or a dialog, `E`, `R`, `J` do nothing;
  - with text selected inside the reader, `C` does not compose;
  - `isComposing` events are ignored, and a Persian-layout event (`code: 'KeyE'`, `key: 'ث'`)
    archives;
  - `Mod+K` opens the palette, `Mod+Enter` sends from the composer, and `?` opens the help.
- The jsdom virtualizer reports no layout, so the existing list tests only render the first rows
  (`initialRect` is set for this). Drive the cursor through row **ids** and assert on
  `aria-activedescendant`, not on DOM position.
- **Manual (WebKitGTK, WebView2, WKWebView):** the three accelerator behaviors in section 1 and the
  Linux hold-to-repeat delete guard. These cannot be unit-tested.
- **Gates:** `npm run typecheck -w apps/desktop/ui`, `npm test -w apps/desktop/ui -- --maxWorkers=1`,
  `npm run check:devtools -w apps/desktop`, then a debug build and a manual walk.

---

## 9. Dispatch plan for coding agents

| Agent | Tasks | Depends on | Parallel with |
|---|---|---|---|
| **A. Fix** | Phase 0 | – | – (do first, it is small) |
| **B. List** | Phase 1 | A | C |
| **C. Core** | Phase 2 (controller, actions, keymap, help) | A | B, once the action ids are agreed |
| **D. Shell** | Phase 3 native bits (Windows accelerators, macOS menu) | C | B |
| **E. Settings** | Phase 3 UI | C, persisted settings | D |

Contract to agree: the action ids (reuse the registry ids), the `when` context names (`list`,
`reader`, `composer`, `agent`, `dialog`, `global`), and the `mailagent://shell-intent` payload for
menu items.

Merge order: 0 → 1 → 2 → 3. After Phase 0 the palette and "New message" keys work. After Phase 1 a
user can triage a whole inbox without the mouse. Phase 3 is optional polish.

---

## 10. Risks

| Risk | Mitigation |
|---|---|
| Single keys fire while the user is typing or selecting (data loss on `#`). | The guard in 5.4, the user switch to turn them off, and no key repeat on destructive actions. Delete also shows the existing Undo toast. |
| Virtualization breaks cursor and scroll. | The cursor is an id, scrolled via the virtualizer. Tested with `aria-activedescendant`. |
| Opening on every arrow press hammers the server. | The 120 ms settle delay, and the reader already uses cached data. |
| Persian layout and IME differences. | `event.code`, `isComposing`, and a test per case. |
| The web view steals keys (F5, Ctrl+R, Ctrl+P). | Disable accelerators on Windows. Elsewhere accept it, and `preventDefault()` the few we know. |
| Conflicts with the macOS menu accelerators. | The menu and the controller share the registry. A test asserts no two actions share a key in one scheme. |
| The list of shortcuts grows again. | The registry is the source of truth for the help, the palette and the settings page. A unit test fails if a handler exists without a registry entry, or the reverse. |

## 11. Out of scope

- Custom key remapping, vim-style modes and multi-key chords beyond `G`.
- Global (system-wide) shortcuts, for example "compose from anywhere".
- Tasks, Agent-view and calendar-grid navigation (arrow keys in week view). Worth a follow-up with
  the calendar work.
- Rich-text editor shortcuts beyond what TipTap provides.
- Touch gestures and mobile hardware keyboards.

## 12. Open questions for the product owner

1. Should **Up/Down immediately open** each conversation in the reader (fast, like Outlook with the
   reading pane on), or only move the cursor until Enter (calmer)? (Recommended: open after 120 ms
   when there is one selected conversation.)
2. Is **no key remapping** acceptable for the first release? (Recommended: yes.)
3. Should the single letter shortcuts (`E`, `R`, `J`…) be **on by default**? DESIGN says yes. They
   are the fastest but the easiest to hit by accident. (Recommended: on, with the guard in 5.4, and
   offered once in the help dialog.)
4. Is `Backspace` for archive in the Outlook-like scheme right, or should it follow Outlook's Delete?
5. Do you want the macOS application menu in this round, or later with the Windows work?
