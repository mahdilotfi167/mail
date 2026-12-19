# DESIGN.md — UI and visual design specification

This is the UI and appearance specification for the Mail Agent apps described in [PLAN-platform.md](PLAN-platform.md). Write it so a coding agent can build each screen without guessing. If this file and the code disagree, fix the code or update this file in the same change.

- **Applies to:** the Tauri desktop app (`apps/desktop/ui`), and later the mobile layouts (§14). The legacy Chrome extension keeps its own UI and is not changed by this file.
- **Inherits from:** the extension's design system (PLAN.md §4.1, §4.2): role tokens, the palette, fonts, the en/fa dictionary, direction rules and Jalali formatting. This file **extends** it for a full desktop mail client. Anything not restated here follows PLAN.md §4.
- **Stack:** React 19, TypeScript, Vite, Tailwind CSS v4, shadcn/ui (**Radix variant only**; never mix it with Base UI), `lucide-react` icons, TanStack Router, Query and Virtual, TipTap for the composer.

**How to read this file:** "must" is a requirement. "Should" is the default unless there is a written reason. Sizes are CSS pixels at 100% zoom. "⌘" means Ctrl on Linux and Windows.

---

## Contents

1. [Design principles](#1-design-principles)
2. [Foundations: tokens](#2-foundations-tokens)
3. [Typography](#3-typography)
4. [Spacing, shape, elevation, motion](#4-spacing-shape-elevation-motion)
5. [App shell and layout](#5-app-shell-and-layout)
6. [Core components](#6-core-components)
7. [Screens](#7-screens)
8. [AI and agent UX](#8-ai-and-agent-ux)
9. [Approvals and trust UI](#9-approvals-and-trust-ui)
10. [States: loading, empty, error, offline](#10-states-loading-empty-error-offline)
11. [Keyboard and command palette](#11-keyboard-and-command-palette)
12. [Language, direction and formatting](#12-language-direction-and-formatting)
13. [Accessibility](#13-accessibility)
14. [Platform specifics](#14-platform-specifics)
15. [Copy and tone](#15-copy-and-tone)
16. [Implementation guide for coding agents](#16-implementation-guide-for-coding-agents)
17. [Acceptance checklist](#17-acceptance-checklist)

---

## 1. Design principles

1. **Mail first, agent beside it.** The client must be a complete, fast mail client on its own. The agent is a panel and a set of inline helpers, never a gate in front of the mail.
2. **Calm and dense.** A flat, quiet surface with high contrast. Desktop users scan hundreds of rows, so density is a feature: comfortable by default, compact on request.
3. **AI is always labeled.** Anything written or suggested by a model looks different from mail content and from the user's own text (§8.1). The user always knows which text came from a person, from a mail, and from the AI.
4. **Writes are visible and deliberate.** Every change the agent proposes is reviewed in a trusted approval UI (§9). It is never a one-click side effect of reading.
5. **Hostile content stays boxed in.** Mail HTML renders in a sandbox with a clear frame. Remote content is off until allowed. Real link targets are always visible.
6. **Bilingual by construction.** English and Persian, LTR and RTL, Gregorian and Jalali work everywhere from day one. They are not a later localization pass.
7. **Keyboard complete.** Every action works without a mouse (§11).
8. **Same look on every engine.** The UI must look the same in WebKitGTK (Linux), WebView2 (Windows) and WKWebView (macOS). Avoid CSS features that are new or inconsistent across them (§14.2).

---

## 2. Foundations: tokens

### 2.1 Rules

- Components use **role tokens only**, through Tailwind utilities such as `bg-surface-default-secondary`, `text-content-default-secondary` and `border-border-default-primary`. Raw hex values appear in exactly one file: `apps/desktop/ui/src/styles/tokens.css`.
- Start that file by copying `src/styles/tokens.css` from the extension, then add the tokens in §2.3 and §2.4. Map every new token in `@theme inline` the same way as the existing ones (see the extension's `src/index.css`).
- Every text-on-background pair must pass WCAG AA: 4.5:1 for text, 3:1 for icons, control edges and large text. The contrast unit test (copied from the extension's `tests/theme-tokens.test.ts`) must cover the new pairs in §2.5.
- Never use opacity to create text colors, and never use `text-[#…]` or `bg-[#…]`. Tints made with `/NN` opacity on a token are allowed only for decorative fills and borders, never for text backgrounds that carry text.

### 2.2 Inherited tokens (unchanged)

From the extension's palette (PLAN.md §4.1):

| Role group | Tokens |
|---|---|
| Surfaces | `surface-default-primary`, `surface-default-secondary`, `surface-brand-primary`, `surface-brand-secondary`, `surface-positive-*`, `surface-negative-*`, `surface-warning-*`, `surface-special-secondary` |
| Content | `content-default-primary`, `content-default-secondary`, `content-default-tertiary` (placeholders and disabled hints only), `content-brand-*`, `content-positive-*`, `content-negative-*`, `content-warning-*`, `content-special-primary` |
| Borders and focus | `border-default-primary` (control edges), `border-default-secondary` (cards, dividers), `border-brand-primary`, `focus-ring`, `focus-halo` |
| Effects | `overlay`, `pressed`, `skeleton-from`, `skeleton-to` |
| Shape | `radius` 10, `radius-card` 12, `radius-lg` 16, `radius-sheet` 20 |

### 2.3 New desktop tokens

Add to `tokens.css`, in both `:root` (light) and `.dark`:

| Token | Light | Dark | Use |
|---|---|---|---|
| `--surface-sidebar` | `#f2f5f6` | `#161a21` | Navigation rail and folder sidebar background |
| `--surface-sidebar-hover` | `#fafbfc` | `#222831` | Hover on sidebar rows |
| `--surface-hover` | `#f7f9fa` | `#222831` | Hover on rows on the main surface (message list, tables) |
| `--surface-selected` | `#edf4fc` | `#1e2f45` | Selected row, current folder, current day. In light it equals `surface-brand-secondary`; in dark it is a distinct blue so selection is visible |
| `--surface-reader-paper` | `#ffffff` | `#ffffff` | Background behind rich HTML mail ("paper" mode, §7.4.3). Always white |
| `--surface-ai-secondary` | `#f2f1f9` | `#2e2b40` | Background of AI-generated blocks (summaries, suggestions) |
| `--content-ai-primary` | `#5b3db5` | `#cbbaf7` | AI label text and the sparkle icon on `surface-ai-secondary` or the page |
| `--border-ai` | `#c9bff0` | `#4a3f7a` | Hairline border of AI blocks (decorative) |
| `--shadow-popover` | `0 8px 24px rgba(12,16,17,.12)` | `0 8px 24px rgba(0,0,0,.45)` | Menus, popovers, combobox lists, hover cards |
| `--shadow-dialog` | `0 16px 48px rgba(12,16,17,.18)` | `0 16px 48px rgba(0,0,0,.55)` | Dialogs, the approval sheet, the composer window |
| `--now-line` | `#d6002a` | `#ff627f` | Current-time line in calendar views (same values as `content-negative-primary`) |

### 2.4 Category and calendar color palette

Exchange categories and calendars use a fixed palette of 10 colors. Each color has a **tint** (background of a chip or event), a **text** color (readable on the tint and on the page), and a **solid** (dots, the event's start-edge bar; decorative only, always shown with a label).

| Name | Light tint / text / solid | Dark tint / text / solid |
|---|---|---|
| `red` | `#fde8e8` / `#b42318` / `#e5484d` | `#4a1f22` / `#ffb4ad` / `#ff6369` |
| `orange` | `#fdeedc` / `#a14a00` / `#f2850d` | `#47290d` / `#ffc28a` / `#ff9f43` |
| `yellow` | `#fdf5d3` / `#7a5d00` / `#e0b000` | `#3d3205` / `#ffe08a` / `#f5c400` |
| `green` | `#e3f5e6` / `#1d6b34` / `#2fa84f` | `#173a22` / `#9be3ad` / `#4cc66e` |
| `teal` | `#dcf3f1` / `#0b6b66` / `#14a39b` | `#0f3836` / `#8fe0d8` / `#2cc2b8` |
| `blue` | `#e4eefb` / `#1f5fb8` / `#3b82e6` | `#1a2f4d` / `#a9c9f5` / `#5f9df0` |
| `purple` | `#efe9fb` / `#5b3db5` / `#8b6ce0` | `#2e2550` / `#cbbaf7` / `#a58cf0` |
| `pink` | `#fbe7f2` / `#a3236b` / `#e0559f` | `#47182f` / `#f7b1d6` / `#f07ab8` |
| `gray` | `#edf0f2` / `#4a5a63` / `#8a9ba5` | `#2b3340` / `#c3d0d6` / `#8fa3ad` |
| `brown` | `#f3ebe3` / `#7a4b26` / `#b07a4f` | `#3a2a1e` / `#e3c3a5` / `#c99a72` |

- Token names: `--cat-<name>-tint`, `--cat-<name>-text`, `--cat-<name>-solid` (for example `--cat-teal-text`). Expose Tailwind utilities such as `bg-cat-teal-tint` and `text-cat-teal-text`.
- **Mapping from Exchange:** Exchange stores 25 preset colors (`preset0`–`preset24`) for categories. Map them onto these 10 names in `apps/desktop/ui/src/lib/category-colors.ts` (for example, red and dark red map to `red`). `None` maps to `gray`. A new category picks the next unused color.
- **Calendars** use the same palette: the default calendar is `blue`, and additional calendars take the next free color. The user can change it.

### 2.5 Contrast pairs to add to the test

These pairs were checked by hand on 2026-12-08 with the WCAG formula, and the test must keep checking them:

| Pair | Light | Dark |
|---|---|---|
| `content-default-primary` on `surface-selected` | 12.2 | 11.2 |
| `content-default-secondary` on `surface-selected` | 4.53 | 6.39 |
| `content-brand-on-secondary` on `surface-selected` | 5.0 | 6.9 |
| `content-default-secondary` on `surface-hover` | 4.75 | 6.98 |
| `content-default-secondary` on `surface-sidebar` | 4.58 | 8.21 |
| `content-default-secondary` on `surface-sidebar-hover` | 4.84 | 6.98 |
| `content-default-primary` on `surface-warning-secondary` (search highlight) | 12.7 | 10.1 |
| `content-ai-primary` on `surface-ai-secondary` | 6.74 | 7.75 |
| every `cat-*-text` on its `cat-*-tint` | 5.3 – 6.4 | 7.9 – 9.8 |
| every `cat-*-text` on `surface-default-primary` | 6.0 – 7.6 | 9.3 – 12.7 |

**Selection needs more than a background.** In dark mode `surface-selected` differs from the page by only about 1.2:1 and from the sidebar by 1.3:1, below the 3:1 needed for a non-text indicator. Every selected row, folder and rail item must therefore also show the 3 px `border-brand-primary` bar (§5.1, §7.3.2) or a check icon.

**Known trap:** on the light sidebar, a hover color *darker* than `#f2f5f6` drops secondary text below 4.5:1 (for example `#eaeef0` gives 4.30). That is why sidebar hover in light mode goes *lighter* (`#fafbfc`).

### 2.6 Themes

- Light, Dark and System. The default is System. The choice is stored by the core (settings) and mirrored to `localStorage` so a pre-paint script can set the `.dark` class and `lang`/`dir` before React renders, with no flash. This works the same way as the extension's `theme-init.js`.
- The window background color passed to Tauri (`backgroundColor` in the window config) must match `surface-default-primary` of the current theme, so the window doesn't flash white on start in dark mode.

---

## 3. Typography

### 3.1 Fonts

These are the same bundled fonts as the extension (PLAN.md §4.1). Weights **400, 500 and 700 only**; never use 600 (it isn't loaded and renders inconsistently across engines).

- `--font-content`: Inter with a per-character fallback to Vazirmatn. Used for mail lists, mail text, chat and composer.
- `--font-ui`: same as content; under `:lang(fa)` it becomes Vazirmatn first.
- `--font-mono`: JetBrains Mono, then the Persian stack. Used for codes, IDs, headers view and code blocks.
- No remote fonts. Copy the font files and licenses from `src/styles/fonts/`.

### 3.2 Type scale (desktop)

The desktop base size is **14 px** (the extension used 16 px for touch targets). Persian needs more line height for its tall letters and diacritics.

| Token | Size | Line height (en) | Line height (fa) | Weight | Use |
|---|---|---|---|---|---|
| `text-2xs` | 11 | 14 | 16 | 500/700 | **Only** unread counts and badges. Never body text |
| `text-xs` | 12 | 16 | 18 | 400/500 | Metadata, timestamps, helper text |
| `text-sm` | 13 | 18 | 20 | 400/500 | Secondary rows, compact list rows, table cells |
| `text-base` | 14 | 20 | 24 | 400/500 | Default UI text, list rows, form fields |
| `text-content` | 15 | 24 | 26 | 400 | Plain-text mail bodies, chat messages, composer |
| `text-lg` | 17 | 24 | 28 | 500 | Section headings, dialog titles |
| `text-xl` | 20 | 28 | 32 | 500 | Mail subject in the reader, page titles |
| `text-2xl` | 24 | 32 | 36 | 700 | Onboarding and empty-state headlines only |

- Define these in `@theme` as `--text-*` with `--text-*--line-height`. Persian line heights go in a `:root:lang(fa)` block that overrides the line-height variables.
- **Minimum size is 12 px** for anything a user must read. The extension's 9.5–11.5 px sizes must not be copied.
- Unread mail: the sender and subject use weight 700. Read mail uses 400 for the subject and 500 for the sender.
- Numbers in tables, times and counts use `font-variant-numeric: tabular-nums`.

---

## 4. Spacing, shape, elevation, motion

### 4.1 Spacing

A 4 px grid. Use Tailwind's spacing scale (`1` = 4 px). Allowed steps: 4, 8, 12, 16, 20, 24, 32, 40, 48. Page padding is 24 px, panel padding 16 px, and the gap between controls in a row is 8 px.

### 4.2 Control sizes (desktop)

| Control | Comfortable | Compact |
|---|---|---|
| Button (default) | 32 | 28 |
| Button (large, primary actions in dialogs and onboarding) | 40 | 40 |
| Icon button | 32 × 32 (icon 18) | 28 × 28 (icon 16) |
| Text input, select, combobox | 36 | 32 |
| Message list row | 76 (3 lines) | 36 (1 line) |
| Folder row | 32 | 28 |
| Toolbar height | 48 | 40 |

- Nothing interactive is smaller than **24 × 24** (WCAG 2.2 target size), including chip close buttons and checkboxes.
- On touch devices (mobile, and when the OS reports a coarse pointer) use the extension's sizes: minimum 40 px, primary 48 px.
- **Density** is a setting (Comfortable or Compact), applied as a `data-density` attribute on `<html>`. Components read sizes from CSS variables (`--row-h`, `--control-h`, `--icon-btn`), not from hard-coded classes.

### 4.3 Shape

Radii come from the tokens: controls 10 (8 in compact), cards and popovers 12, large panels 16, dialogs and the approval sheet 20. Avatars, pills, unread dots and the agent's sparkle disc are fully round.

### 4.4 Elevation

- **Flat by default.** Panels and cards use `surface-default-primary` with a 1 px `border-default-secondary` and no shadow.
- **Floating layers** (menus, popovers, combobox lists, hover cards, toasts) use a 1 px border **and** `--shadow-popover`, with no dim overlay.
- **Modal layers** (dialogs, the approval sheet, the composer as a dialog) use `--shadow-dialog` over the `overlay` token.
- In dark mode, cards are only about 1.3:1 lighter than the page, so the **hairline border is required** on every card.

### 4.5 Motion

- Durations: 120 ms (hover, press), 180 ms (popover, fade), 220 ms (panel slide, sheet). Easing: `cubic-bezier(.2,0,0,1)` in, `cubic-bezier(.4,0,1,1)` out.
- Panels slide from their inline edge (mirrored in RTL). Rows never animate their position on sort or refresh (it makes scanning hard).
- Streaming text gets no per-character animation. Show a blinking caret at the end while streaming.
- `prefers-reduced-motion: reduce` turns all transitions into instant changes, except opacity fades of 120 ms or less.

---

## 5. App shell and layout

### 5.1 Window anatomy (desktop, LTR)

```
┌────┬──────────────┬──────────────────────┬───────────────────────────────┬────────────────────┐
│Rail│ Folder side- │ Message list         │ Reader                        │ Agent panel        │
│56px│ bar 240      │ 380                  │ flex (min 420)                │ 400 (toggle ⌘J)    │
│    │ (200–360)    │ (300–560)            │                               │ (340–560)          │
│ ✉  │ [Account ▾]  │ [Search… ⌘K]  [⚲]   │ Toolbar: ↩ ↩↩ ↪ │ ⬚ 🗑 ⇢ ⚑ 🏷 ⋯  │ AI · Local  ＋ 🕘  │
│ 📅 │ ▸ Favorites  │ ─ Focused | Other ─  │ Subject (text-xl)             │                    │
│ 👤 │   Inbox   12 │ ● Sender      10:42  │ Sender · to me · 10:42        │ chat thread        │
│ ✔  │   Drafts   3 │   Subject            │ ┌ AI summary ───────────────┐ │ tool lines         │
│ ✨ │   Sent       │   Preview…  📎 ⚑     │ │ ✨ 3 bullet points…       │ │ approval cards     │
│ ⚙︎ │ ▸ Folders    │ ─────────────────── │ └───────────────────────────┘ │                    │
│    │ ▸ Categories │   …                  │ [mail body in sandbox]        │                    │
│ 🙂 │ sync status  │                      │                               │ [composer]         │
└────┴──────────────┴──────────────────────┴───────────────────────────────┴────────────────────┘
```

- **Navigation rail (56 px, `surface-sidebar`):** Mail, Calendar, People, Tasks, Agent (full-screen chat), Automations. At the bottom: Settings, then the account avatar (opens the account switcher). Each item is a 40 × 40 icon button with a tooltip and a visible label in a tooltip only (the rail never expands). The active item uses `surface-selected` and a 3 px `border-brand-primary` bar on its inline-start edge.
- **Folder sidebar (`surface-sidebar`):** account switcher at the top; then Favorites, the full folder tree, Categories, and (when the agent has created them) Smart views. A **sync status line** sits at the bottom (§10.4). It is resizable and collapsible (⌘⇧B, or by dragging below 160 px).
- **Message list:** search field and a filter button at the top, an optional Focused/Other switch (only when triage is on), then the virtualized list.
- **Reader:** the selected message or conversation. With nothing selected it shows the empty state (§10.2).
- **Agent panel:** docked on the inline-end edge, toggled with ⌘J. It remembers whether it was open and its width per window.
- **Splitters** are 1 px `border-default-secondary` lines with an 8 px invisible drag area and `cursor: col-resize`. Double-click resets to the default width. Widths are saved per window. The keyboard can resize a focused splitter with ←/→ in 16 px steps.
- **Reading pane position** setting: Right (default), Bottom, or Off. With Off, opening a message replaces the list, and Esc or Back returns to it.

### 5.2 Responsive behavior (window width)

| Width | Behavior |
|---|---|
| ≥ 1440 | Everything docked as in §5.1 |
| 1200 – 1439 | Agent panel docks only if the reader keeps ≥ 420 px; otherwise it opens as an overlay sheet (`--shadow-dialog`, no dim) over the reader |
| 960 – 1199 | Folder sidebar collapses into a flyout from the rail (a "Folders" button appears at the top of the message list). Agent panel is always an overlay |
| < 960 | Minimum window width. Below it, the window scrolls horizontally; set `minWidth: 960`, `minHeight: 600` in the Tauri window config |

Mobile layouts are in §14.3.

### 5.3 Windows

- **Main window:** the shell above.
- **Composer window:** new messages open in a separate window by default (setting: "Open new messages in a separate window", default on). Replies open inline at the bottom of the reader, with a "pop out" button.
- **Approval window:** the trusted approval UI (§9). It is a separate, always-on-top, non-resizable window with its own capability set.
- **Message window:** double-clicking a message opens it in its own window (reader only, with toolbar).
- Every window restores its last size and position (Tauri `window-state` plugin).

---

## 6. Core components

All components live in `apps/desktop/ui/src/components/`. Primitives in `ui/` are shadcn components restyled with role tokens. Everything below is built on them.

### 6.1 Primitives (from shadcn, Radix variant)

Button, IconButton, Input, Textarea, Select, Combobox, Checkbox, Switch, RadioGroup, Tabs, Tooltip, Popover, HoverCard, DropdownMenu, ContextMenu, Dialog, Sheet, Toast, Separator, Skeleton, ScrollArea, Resizable (panels), Command (palette), Calendar (mini-month, adapted for Jalali, §12.3).

**Button variants:** the same as the extension's `button.tsx`: `primary`, `secondary`, `outline`, `ghost`, `soft`, `destructive`, `link`. Sizes follow §4.2. Only one `primary` button per view or dialog.

**Focus:** every focusable element shows a 2 px `focus-ring` outline with a 2 px offset, on `:focus-visible` only.

### 6.2 Mail components

| Component | File | Spec |
|---|---|---|
| `MessageRow` | `mail/message-row.tsx` | §7.3.2 |
| `ConversationView` | `mail/conversation-view.tsx` | §7.4 |
| `MailContent` | `mail/content/mail-content.tsx` | Shadow-DOM sanitized body, unique content + quoted cards (§7.4.3, ADR-0008) |
| `MessageCard` | `mail/message-card.tsx` | One message in the thread: header, details, body, quoted history and its own attachments (§7.4.2) |
| `QuotedHistory` | `mail/quoted-history.tsx` | "N earlier messages" pill and compact quoted cards |
| `MailBodyFrame` | `mail/mail-body-frame.tsx` | Sandboxed "View original" escape hatch only |
| `RecipientChip` | `mail/recipient-chip.tsx` | Avatar (20 px), display name in `<bdi>`, and on hover a card with the address, the "External" badge (§6.4) and actions (Copy, New message, Show messages) |
| `RecipientField` | `mail/recipient-field.tsx` | A tokenizing input: typing gives suggestions from local contacts and `ResolveNames`. Enter, comma, Tab or semicolon commits a chip. Pasting a list makes several chips. Invalid addresses become chips with a `negative` border and an error tooltip |
| `AttachmentTile` | `mail/attachment-tile.tsx` | 220 × 56: file-type icon, name (middle-truncated, keeping the extension), size, and on hover Open / Save / Ask AI. Dangerous types (`.exe`, `.js`, `.scr`, `.bat`, `.msi`, `.ps1`, `.vbs`, `.lnk`) show a warning icon and need a confirmation to open |
| `CategoryChip` | `mail/category-chip.tsx` | Height 20, `cat-*-tint` background, `cat-*-text` label, a 6 px `cat-*-solid` dot before the name |
| `FlagButton` | `mail/flag-button.tsx` | States Not flagged, Flagged (`content-negative-primary` icon) and Complete (`content-positive-primary` check) |
| `FolderTree` | `mail/folder-tree.tsx` | A `role="tree"` with arrow-key navigation. Each row: icon (§6.5), name, unread count (`text-2xs`, weight 700, `content-brand-primary`), and the drop target highlight while dragging. The current folder uses `surface-selected` plus the 3 px inline-start brand bar (§2.5) |
| `MeetingCard` | `mail/meeting-card.tsx` | §7.4.4 |

### 6.3 Agent components

These are adapted from the extension's `src/components/ai/*`, with the same visuals at the desktop type scale:

| Component | Spec |
|---|---|
| `ChatMessage` | User turns: a right-aligned bubble (inline-end in RTL) with `surface-default-secondary` and radius 16 (4 on the inline-end bottom corner). Assistant turns: no bubble, full width, markdown rendered, with Copy and Retry in a footer shown on hover |
| `ToolLine` | A collapsible row 36 px high: tool icon in a 24 px rounded tile, a past-tense summary ("Searched Inbox for "invoice" · 12 results"), and a chevron. Expanded, it shows sanitized inputs and outputs as label/value rows, never raw JSON. Statuses: running (spinner), done, error (negative border tint and a Retry button) |
| `Reasoning` | A collapsed "Thinking…" row with a shimmer while streaming, then "Thought for 6 s", expandable to the reasoning text in `content-default-secondary` |
| `ApprovalPending` | The inline placeholder in the chat for a write waiting for approval (§9.2) |
| `ApprovalResult` | After a decision: a one-line record ("Approved by you · Draft saved" / "Denied by you"), as in the extension's approval card's resolved state |
| `MailRefChip` | As the extension's `mail-chip.tsx`: a pill with the mail icon, sender, subject and date. Clicking it opens the message in the reader (not OWA). Hover shows a preview card |
| `ContextMeter` | A ring (16 px) with a percentage tooltip: tokens used vs the model window, plus cost when known |
| `ModelPicker` | A combobox in the agent panel header (§7.7) |
| `ProviderChip` | §8.4 |
| `AiBlock` | The container for any AI-written block in the mail UI (§8.1) |
| `SuggestionChips` | Pills with an icon, used in empty states and under the composer |

### 6.4 Badges and status

| Badge | Look | Meaning |
|---|---|---|
| Unread dot | 8 px circle, `surface-brand-primary`, inline-start of the row | Unread |
| `External` | Pill, height 18, `surface-warning-secondary` / `content-warning-on-secondary`, label "External" | Address outside the account's domains |
| `New recipient` | Pill, `surface-special-secondary` / `content-special-primary` | Not in any previous message with this person or thread (used in approvals and the composer) |
| `AI` | Pill, `surface-ai-secondary` / `content-ai-primary`, Sparkles icon 12 px | AI-generated (§8.1) |
| Status pill | A dot plus label: neutral, positive, warning, negative tints from the palette | Connection, provider and sync states (as in the extension's `status-pill.tsx`) |

**Color is never the only signal.** Every badge has a text label or an icon with an `aria-label`.

### 6.5 Icons

`lucide-react` only, 18 px in comfortable mode and 16 px in compact mode, stroke width 1.75. Direction-implying icons (Reply, Forward, Send, chevrons, arrows, Undo/Redo) carry `data-mirror-rtl` and are flipped in RTL with `transform: scaleX(-1)`.

| Concept | Icon |
|---|---|
| Inbox / Drafts / Sent / Archive / Deleted / Junk / Outbox / custom folder | `Inbox` / `FilePen` / `Send` / `Archive` / `Trash2` / `ShieldAlert` / `Upload` / `Folder` |
| Reply / Reply all / Forward | `Reply` / `ReplyAll` / `Forward` |
| Flag / Category / Move / Mark unread | `Flag` / `Tag` / `FolderInput` / `MailOpen` (toggle with `Mail`) |
| Attachment / Calendar / People / Tasks | `Paperclip` / `CalendarDays` / `Users` / `ListChecks` |
| Agent and anything AI | `Sparkles` |
| Approval / policy | `ShieldCheck` |
| Automations | `Workflow` |
| Local-only mode / cloud mode | `HardDrive` / `Cloud` |

Tool icons in `ToolLine` reuse the extension's mapping (`src/components/ai/tool-icons.ts`).

---

## 7. Screens

Each screen lists its layout, contents, interactions and states. All of them must exist in both themes, both languages and both densities (§17).

### 7.1 Onboarding (first run)

A centered single-column flow, max width 520, on `surface-default-primary`. A step indicator ("Step 2 of 5") at the top, a Back button at the inline-start of the footer, and the primary action at the inline-end.

1. **Welcome:** the brand mark in a 64 px brand disc, the headline "Your mail, with an assistant that asks first.", one line of description, and a language toggle (English / فارسی) that switches the UI live. Theme follows the system.
2. **Add account:**
   - Fields: email address, then **Continue**. Autodiscover runs with a progress line ("Looking up your mail server…").
   - On success, show the found server URL (read-only, with "Change") and the sign-in method.
   - On failure, show "We couldn't find your server automatically." and reveal a **Server URL** field with the hint "Usually ends with /EWS/Exchange.asmx".
   - **Sign-in method** (radio cards): "Windows sign-in (no password)" (only shown where available, Negotiate/Kerberos), "Username and password" (NTLM or Basic is detected; it's not chosen by the user). The username field accepts `DOMAIN\user` or `user@domain`.
   - **Certificate prompt** (only on an untrusted certificate): a warning dialog showing the host, the issuer, the validity dates and the SHA-256 fingerprint in mono, with "Trust this certificate for {host}" (secondary) and "Cancel" (primary). Never auto-trust.
3. **First sync:** a progress screen: "Getting your folders… Getting recent mail… 1,204 of ~3,200". The user can click "Continue while syncing", which takes them to the mail view (sync continues in the background, §10.4).
4. **Choose how AI works:** three radio cards, nothing pre-selected:
   - **Local only** (`HardDrive`, labeled "Recommended for private mail"): "Uses a model on this computer, such as Ollama or LM Studio. Nothing leaves your machine."
   - **Cloud, with redaction** (`Cloud`): "Sends mail to the provider you choose, with addresses and numbers masked."
   - **Cloud** (`Cloud`): "Sends the mail the assistant reads to the provider you choose."
   - A link button "Skip, set up AI later". The mail client works without AI.
5. **Connect a provider:** the provider select and panel from PLAN.md §5.4, adapted with local presets first (Ollama, LM Studio, Custom OpenAI-compatible, OpenRouter, Anthropic, OpenAI, Codex (experimental)). "Test connection" must pass, or the user can skip.

Done: "You're all set." with three suggestion chips that open the agent panel with a prompt ("Summarize my unread mail", "What needs my reply?", "What's on my calendar today?").

### 7.2 Folder sidebar

- Account switcher (40 px): avatar, display name and email (truncated, in `<bdi>`), a chevron opening a menu with all accounts, "Add account" and "Account settings". With multiple accounts, a **Unified Inbox** entry appears at the top of Favorites.
- **Favorites:** Inbox, Drafts, Sent, plus user-pinned folders (pin from the context menu).
- **Folders:** the full tree, collapsible. Distinguished folders come first in a fixed order (Inbox, Drafts, Sent, Archive, Deleted, Junk, Outbox), then custom folders sorted by locale collation (`Intl.Collator`).
- Unread counts: Inbox and custom folders show unread counts. Drafts shows the total. Junk shows nothing unless the user turns it on.
- **Context menu on a folder:** New subfolder, Rename, Move, Mark all as read, Pin to Favorites, Empty (Deleted and Junk only, with confirmation; since v1 never hard-deletes, "Empty" moves items to the server's purge flow only if supported, otherwise this item is hidden).
- **Drag and drop:** messages dropped on a folder move (or copy with ⌥/Alt held; the cursor shows a "+" badge). The target row highlights with `surface-selected` and a 1 px `border-brand-primary`. Folders can be dragged to reorder or nest.
- **Smart views** section: Needs reply, Waiting reply, Needs action and FYI, with Newsletter and Notification behind "More". Rows show an AI-tinted icon, a count for Needs reply/action (bold brand) and Waiting reply (muted), the active row uses `surface-selected` plus the 3 px `border-brand-primary` bar, and a status line appears only while triaging, paused, capped or unavailable. With no triage model and no stored results the section collapses to "Set up AI triage".
- **Categories** section: real per-account categories from the Exchange master list (or local fallback) as wrapping toggle chips using `cat-*` tokens (`aria-pressed`); a "＋" opens the `CategoryPicker` create flow and a gear opens Settings → Categories. Empty state: "No categories yet · Create one". Uncatalogued names appear only in settings, never here.

### 7.3 Message list

#### 7.3.1 Header

- **Search field** (§7.6), 36 px, full width of the list. Placeholder: "Search mail". Shows "⌘K" as a hint on the inline-end.
- Below it: the folder name (`text-lg`), the total count in `content-default-secondary`, and on the inline-end a **filter menu** (All, Unread, Flagged, Has attachments, To me, Mentions me) and a **sort menu** (Date, Sender, Subject, Size; ascending or descending). An active filter shows as a removable chip under the header.
- **Focused / Other** tabs are real: Focused contains untriaged mail plus Needs reply, Waiting reply and Needs action; Other contains FYI, Newsletter, Notification and Done. Other shows an unread dot when it holds unread mail. A smart-view or category list is cross-folder and names itself in the header with a removable "Smart view" or "Category" chip.

#### 7.3.2 Row (comfortable, 76 px)

```
┌───────────────────────────────────────────────────────────┐
│ ●  (AV)  Sender name                         📎 ⚑  10:42  │
│          Subject line in weight 700 if unread             │
│          Preview text in secondary…   [Finance] [+2] [AI] │
└───────────────────────────────────────────────────────────┘
```

- **Column 1 (16 px):** the unread dot. On hover or in selection mode, a checkbox replaces the dot (24 × 24 hit area).
- **Column 2 (32 px, comfortable only):** the avatar: initials on a color from the category palette (picked by a hash of the address) or the contact photo if available. Group threads show a stacked avatar.
- **Line 1:** sender (or "To: recipients" in Sent and Drafts; "Draft" label in `content-negative-primary` for drafts), with the conversation count in parentheses when > 1. On the inline-end: attachment icon, flag, importance (`!` icon when high), and the time.
- **Time format:** today → time ("10:42" or "۱۰:۴۲"); this week → weekday; this year → day and month; older → full short date. All of it goes through `Intl` with the user's calendar and digits (§12.3).
- **Line 2:** subject, single line, truncated with an ellipsis.
- **Line 3:** preview (first ~140 characters of sanitized text, single line; with "Show AI summary instead of preview in the list" a ready AI summary with a 12 px `Sparkles` replaces it) in `content-default-secondary`, then up to 2 `CategoryChip`s, "+N" for more, and the `SmartViewPill` (full pill for needs-reply/waiting-reply/needs-action; quiet 14 px icon for fyi/newsletter/notification/done unless "Show all labels in the list" is on; overdue waiting uses the warning tone and "Waiting · 4 d"). Chips and pill never shrink; the preview truncates first. The tooltip prefixes the reason with "AI · ".
- **Compact row (36 px):** one line: dot · sender · subject — preview (flexible) · pill icon only before time · hover actions.
- **Direction:** each text cell uses the shared direction helper (`detectDirection`) on its own content. The row layout itself follows the UI direction.
- **States:** hover `surface-hover`; selected `surface-selected` **plus** a 3 px `border-brand-primary` bar on the row's inline-start edge (required: in dark mode the selected background is only about 1.2:1 from the page, so the bar carries the signal); keyboard focus adds the focus ring inside the row (inset 2 px); a multi-selected row shows a checked checkbox; dragging shows a ghost with "Moving 3 messages".
- **Hover actions** (inline-end, replacing the icons and time while hovered): Archive, Delete, Mark read/unread, Flag. These are 28 px icon buttons with tooltips.
- **Context menu:** Reply, Reply all, Forward, Mark as read/unread, Flag, Categorize (opens the shared `CategoryPicker`), Change label ▸, Mark as done, Move to ▸, Archive, Delete, "Ask AI about this", "Summarize", Open in new window, View source (headers). After Mark as done in a smart view the cursor moves to the next row and the conversation leaves the view until a new message arrives.

#### 7.3.3 List behavior

- Virtualized with TanStack Virtual. Scrolling must stay smooth at 100,000 rows.
- **Selection:** click selects one; ⌘-click toggles; ⇧-click selects a range; ⌘A selects all loaded rows, then a banner "All 50 on this page are selected. Select all 12,345 in Inbox?" Bulk actions appear in a toolbar replacing the header while 2+ rows are selected.
- **Grouping** (setting, default on): headers "Today", "Yesterday", "Earlier this week", "Last week", "Earlier this month", then month names. Group headers are sticky, 28 px, `text-xs` weight 500 in `content-default-secondary`.
- **Conversation view** (setting, default on): rows represent conversations. Off: one row per message.
- **New mail** arriving while the user is scrolled down does not move the list. A pill "3 new messages ↑" appears at the top; clicking it scrolls up.
- Pull more when scrolling near the end (local store first, then the server).

### 7.4 Reader

#### 7.4.1 Toolbar (48 px)

Reply, Reply all, Forward | Archive, Delete, Move to, Flag, Categorize, Mark unread | More (Print, View source, Open in new window, Report junk, Block sender) | on the inline-end: "Ask AI" (`Sparkles`, opens the agent panel with this message attached as context) and previous/next arrows (`k`/`j`).

#### 7.4.2 Header and message cards

- **Thread header:** subject (`text-xl`, weight 500, its own `dir`), category chips, flag, a participant facepile, the message count and an attachment chip that scrolls to the first attachment row. It sticks and condenses after scrolling past it.
- **One message card per message**, including the latest:
  - *Collapsed:* avatar 32, sender (bold when unread), "to … · cc …", a preview from the unique text, a paperclip when files are attached, and the time.
  - *Expanded:* sender, address in `<bdi>` (mono on hover), the External badge, and a recipients line with a details disclosure (From, Reply-To, To, Cc, Bcc, Date, Subject when it differs, Importance). People are `RecipientChip`s with a hover card.
  - *Actions per card:* Reply, Reply all and Forward target that message; More has View original, Original colors, Copy text, Print this message and Collapse.
  - *Body, quoted history and attachments belong to that card.* A single-message thread renders flat, with no border.
- **Warnings**, each a full-width banner (40 px, tinted, with an icon, text and action):
  - Remote content blocked (§7.4.3).
  - "This message is from outside your organization" with the External badge, when the setting is on.
  - Display name / address mismatch: "The sender's name looks like {name}, but the address is {address}." (negative tint). Show it when a display name contains an email address different from the sending address.
- **TriageCard** (§8.2): under the thread header, above the first message card, full reader width, 12 px gap, not sticky; shown only for a real result or an on-demand Summarize control. Fixture text is never shown on a real thread.
- **Attachments:** image attachments form a 96 px thumbnail strip with a lightbox; files use redesigned `AttachmentTile`s with Save all and Ask AI on the inline-end.

#### 7.4.3 Body (`MailContent`)

- Sanitized mail renders in a **Shadow DOM** inside the reader (ADR-0008), not in an iframe. The app's `@font-face` and custom properties inherit into the shadow tree, so mail uses Inter/Vazirmatn and the theme tokens. The shadow boundary keeps mail CSS out of the app and Tailwind out of mail.
- **Defense in depth:** native allowlist (`crates/sanitize`), webview re-sanitization with DOMPurify, `script-src 'self'`, a CSS property/value allowlist, `contain: content; overflow: clip` on the host, and a navigation guard. A sandboxed iframe remains only for "View original".
- **Plain-text mail:** rendered with `--font-content`, `text-content`, preserving line breaks, with per-paragraph direction. Quoted lines (`>` prefixes) become a collapsible quote block.
- **HTML mail:** the unique part is shown by default. A deterministic splitter keeps the unique content and moves quoted history into compact cards; quotes that duplicate another message card are hidden. **Mail appearance** (Settings) and the per-message "Original colors" action choose between matching the app theme and the sender's original palette. The adaptive transform classifies the mail's own design, flips light canvases in dark mode, snaps neutrals to tokens, and enforces WCAG contrast. Images are never recolored.
- **Remote content** (images, fonts, CSS from the internet) is blocked by default. The banner says "Pictures in this message are hidden to protect your privacy." with actions **Show pictures** (this message only) and **Always show from {sender}**. Allowed images load through the native proxy; no cookies, no referrer, image-only, size-capped. Inline `cid:` images come from attachment bytes as `blob:` URLs.
- **Links:** hovering a link shows its real URL in a status bubble at the bottom inline-start of the window (like a browser's status bar), with the domain in weight 700. Clicking a link opens a confirmation popover if the visible text looks like a URL that differs from the real target: "This link goes to {real-domain}, not {shown-domain}." with Open anyway / Cancel. All links open in the system browser after native re-validation; `mailto:` opens the composer.
- **Quoted history** in replies collapses into a "··· N earlier messages" pill. Expanding shows compact quoted cards with avatar, time and To/Cc chips, never raw "From: … Sent: …" text.
- **Zoom:** ⌘+ / ⌘− / ⌘0 scale the content's font size (not CSS zoom), 50–200%.
- Text selection inside the body offers a small floating "Ask AI" button (§8.3).

#### 7.4.4 Meeting invitation card

Shown above the body for meeting requests: a calendar icon, the title, date and time (with the time zone if it differs), location, the organizer, and an attendee count. Actions: **Accept**, **Tentative**, **Decline** (split buttons, each with "Send response now" / "Edit response before sending" / "Don't send a response"). Below them, a mini day view showing conflicts ("Conflicts with: Weekly sync"). Responding opens the approval flow if the action was proposed by the agent; a direct user click doesn't need approval.

#### 7.4.5 Conversation stacking

A conversation shows its messages oldest at top, newest at bottom (setting to reverse). Read messages except the latest are collapsed to a 48 px row (sender, first line, time). Unread ones and the latest are expanded. "Expand all" and "Collapse all" are in the toolbar's More menu.

### 7.5 Composer

#### 7.5.1 Layout

```
┌──────────────────────────────────────────────────────────────┐
│ From  [me@bluteam.ir ▾]                                      │
│ To    [Sara ×] [ali@ext.com  External ×]  [ type…          ] │  Cc Bcc
│ Subject [ Re: Budget review                                 ]│
├──────────────────────────────────────────────────────────────┤
│ B I U S │ • 1. │ ⇤ ⇥ │ ⟵RTL LTR⟶ │ 🔗 🖼 📎 │ ✨ AI ▾          │
├──────────────────────────────────────────────────────────────┤
│                                                              │
│  Editor (TipTap), per-paragraph direction                    │
│  ghost-text suggestion in content-default-tertiary…          │
│                                                              │
│  -- Signature                                                │
├──────────────────────────────────────────────────────────────┤
│ 📎 budget.xlsx 24 KB ×                                       │
│ [Send ▾]   Discard            Saved 10:44 · Local model ⓘ   │
└──────────────────────────────────────────────────────────────┘
```

- **Fields:** From (only with multiple accounts or send-as), To, Cc and Bcc (Cc/Bcc hidden behind buttons until used), Subject. Each field label is in a fixed 64 px column on the inline-start.
- **Toolbar:** Bold, Italic, Underline, Strikethrough | Bulleted, Numbered | Outdent, Indent | **paragraph direction RTL/LTR** (explicit override; by default each paragraph's direction is automatic) | Link, Inline image, Attach | **AI menu** (§8.3).
- **Editor:** TipTap with `--font-content`, `text-content`. Each paragraph gets `dir="auto"` unless overridden. Pasted HTML is sanitized and stripped of fonts and colors except bold, italic, underline, lists, links and simple tables.
- **Attachments:** drop anywhere on the composer (a full overlay "Drop files to attach" appears on drag). Inline images dropped into the editor are embedded. Over the server's size limit: an inline error on the tile.
- **Footer:** the **Send** split button (primary) with a menu: Send later… (date-time picker), Send and archive. **Discard** (ghost, asks to confirm if there's content). On the inline-end: the autosave state ("Saved 10:44" / "Saving…" / "Offline, will save when connected") and the provider chip when AI is used (§8.4).
- **Pre-send checks:** a short blocking dialog when the subject is empty, when an attachment is mentioned ("attached", "پیوست") but none is attached, or when there are External recipients and the setting "Warn before sending outside the organization" is on.
- **Undo send:** after sending, a toast "Sending… Undo" for 5 seconds (configurable 0–30 s); the outbox holds the message until then.

#### 7.5.2 Inline reply

Inline replies open at the bottom of the conversation with the same layout minus the window chrome, with a "Pop out" button. Esc with content asks "Keep draft?" (Keep / Discard).

### 7.6 Search

- Focus with `/` or by clicking the field. Typing shows a dropdown (popover) with:
  - **Suggestions:** people ("From Sara"), folders, and recent searches.
  - **Filter chips** under the field once a search runs: From, To, Date (presets plus a range picker in the user's calendar), Folder, Has attachment, Unread, Flagged, Category.
- **Syntax** (shown in a "Search tips" popover): `from:`, `to:`, `subject:`, `has:attachment`, `is:unread`, `is:flagged`, `before:`, `after:`, `folder:`, `category:`, quotes for exact phrases, and `OR`. Dates accept Jalali and Gregorian (§12.3).
- **Results** replace the message list, titled "Results for "{query}"" with the count. Matches are highlighted with `surface-warning-secondary` behind the text (`content-default-primary` stays readable).
- If the local index doesn't cover the query's range, a row at the end says "Showing results from this computer. **Search the server too**". Server results are merged and marked with a small cloud icon.
- **"Ask AI instead"** row at the end of results: it sends the query to the agent as a question (§8.6).

### 7.7 Agent panel (and full-screen Agent view)

```
┌────────────────────────────────────────┐
│ ✨ Assistant   [Local · llama3.3 ▾] ＋ 🕘│  header 48
├────────────────────────────────────────┤
│  (user bubble)  Summarize unread mail  │
│                                        │
│  ▸ Searched Inbox for unread · 14      │  tool line
│  ▸ Read 5 messages                     │
│  You have 14 unread messages. Three    │
│  need a reply: [Sara · Budget · 9:12]  │  mail ref chips
│  …                                     │
│  ┌ Waiting for your approval ────────┐ │
│  │ 🛡 Save draft reply to Sara       │ │  §9.2
│  │ [Review]                          │ │
│  └───────────────────────────────────┘ │
├────────────────────────────────────────┤
│ [📎 This email ×]                      │  context chips
│ Ask about your mail…              [↑]  │  composer
│ ◔ 12% · Local only                     │
└────────────────────────────────────────┘
```

- **Header:** title, `ModelPicker` (shows provider and model, with the privacy mode icon), **New chat** (⌘⇧N in the panel), **History** (opens a list of past chats with search, grouped by date, each with Rename/Delete).
- **Thread:** follows the extension's patterns (§6.3). Streaming text uses `aria-live="polite"` with the "complete message" being announced when finished, not every token.
- **Composer:** an auto-growing textarea (1–8 lines), Enter to send, ⇧Enter for a new line, a **Stop** button while streaming. Above it sits `AgentContextTray`: 24 px chips with kind icons, `<bdi>` labels and 24 × 24 remove buttons. Auto chips ("This email" or "{n} selected", dashed border) update live and can be pinned; manual chips have a solid border. Removal of an auto chip sticks for the current selection. An unchanged conversation already attached in this chat shows muted as "In chat" and is not attached again. More than 5 selected conversations attach as an index ("{n} selected · titles only"). A ＋ button, typing `@`, or dropping message rows on the panel opens the `ContextPicker` (Mail 5, People 5, Events 5) or adds chips. The tray shows 3 chips then "+N", enforces at most 8 items, and unavailable items are struck through and skipped on send. Nothing is sent until Send; sent chips freeze read-only above the user message.
- **Footer line:** the `ContextMeter` and the `ProviderChip`.
- **Empty state:** the 64 px AI disc (`surface-ai-secondary` with a `content-ai-primary` Sparkles icon), "Ask about your mail", and suggestion chips that change with context:
  - A selection is attached: Compare these, Summarize these, Which of these need a reply?.
  - A message is open or context is attached: Summarize this, Draft a reply, Translate this email, Find related mail.
  - Nothing open: Summarize unread, What needs my reply?, What's on my calendar today?, Find attachments from last week.
- **No AI configured:** the existing provider setup path in Settings → AI; model disclosure follows the code's `ProviderChip` (D15), with no separate privacy modes.
- **Full-screen Agent view** (rail item): the same thread centered at max 760 px, with the history list as a left column (240 px).

### 7.8 Calendar

- **Views:** Day, Work week, Week, Month, Agenda (segmented control in the header). Default: Week. "Today" button, previous/next, and the visible range title ("Azar 1405" or "December 2026", depending on the calendar setting).
- **Left column (240 px):** a mini month (Jalali or Gregorian), then the list of calendars with color dots and visibility checkboxes.
- **Week grid:**
  - Header row with weekday names and dates. Today is highlighted with `surface-selected` and the date in a brand disc.
  - **Week start:** Saturday for Persian, otherwise the system locale's week start (from `Intl.Locale` week info where available, fallback Monday). Setting to override.
  - Hours on the inline-start edge (mirrored in RTL), 48 px per hour (40 in compact). Working hours have `surface-default-primary`; non-working hours `surface-default-secondary`.
  - An **all-day row** at the top.
  - The **now line**: 2 px `--now-line`, with an 8 px dot on the inline-start edge.
- **Event block:** `cat-*-tint` background, a 3 px `cat-*-solid` bar on the inline-start edge, title in weight 500 (`cat-*-text`), time and location in `text-xs` below if there's room. Tentative events use a diagonal stripe pattern of the solid at 15% opacity. Declined events are hidden unless "Show declined" is on (then struck through). Overlapping events share the column width side by side.
- **Interactions:** drag on empty space to create (opens the quick-create popover: title, time, calendar, "More options"); drag an event to move; drag its bottom edge to resize; click to open a details popover (title, time, location, attendees with response icons, notes preview, Join link if present, Edit, Delete).
- **Event editor** (dialog, 640 px): title, start/end with date pickers in the user's calendar and time zone (a time zone selector appears behind a "Time zone" link), all-day, repeat (display-only for existing series in v1; simple daily/weekly/monthly creation), location, attendees (`RecipientField`) with a **scheduling assistant** tab that shows free/busy bars per attendee for the day, reminder, calendar, category, notes (TipTap without the AI menu), and Teams/online link field (plain URL).

### 7.9 People

A two-pane view: a searchable list (avatar, name, title or email) and a detail card (avatar 64, name, title, company, emails, phones, address, notes, and "Recent mail with {name}" showing the last 5 conversations, plus "Upcoming meetings"). Actions: New message, Schedule meeting, Edit, Ask AI ("What's my history with {name}?"). Directory (GAL) results appear in a separate "Directory" section with a building icon and can't be edited.

### 7.10 Tasks

A simple list grouped by Due (Overdue, Today, This week, Later, No date): checkbox, title, due date, a link icon if created from a mail (clicking opens the mail). Quick add at the top. Completed tasks are collapsed at the bottom.

### 7.11 Automations

- **List:** each automation is a card: name, trigger summary ("Every weekday at 8:00" / "When mail arrives from finance@…"), the actions it can take (tool icons), its policy summary ("Can categorize and mark as read, up to 50 per run, Inbox only"), last run status and time, and an enable Switch.
- **Create / edit (dialog or full page):**
  1. **Describe it** in a textarea: "When an invoice arrives from …, categorize it as Finance and add a task."
  2. The agent proposes a structured version: trigger, conditions, actions. Each is shown as an editable row.
  3. **Permissions:** the list of tools the automation may use and the policy limits (per-run cap, folders). Write tools that are never policy-approvable (send, delete, rules, automatic replies, invitations, §7.5 of PLAN-platform) are listed as "Always asks you" and can't be switched to automatic.
  4. **Dry run:** runs against recent mail and shows what it *would* do in a table (message, action, reason). Nothing changes.
  5. **Save.**
- **Run history:** each run with its status, the actions taken (linked to the audit log), and errors.

### 7.12 Activity (audit log)

Under Settings → Privacy & activity, or from the agent panel menu: a table with columns Time, Source (Chat / Automation name / MCP client name), Action (with tool icon), Target (message subject or folder), Decision (Approved by you / Allowed by policy {name} / Denied / Failed), Result. Filters by source, action and decision. A row expands to the full input (sanitized) and result. Export as CSV or JSON.

### 7.13 Settings

A full-screen view with a section list on the inline-start (220 px) and content max 720 px. Sections:

| Section | Contents |
|---|---|
| Accounts | Each account: status, server, sign-in method, sync window, signature, "Remove local data", "Remove account". Add account |
| Appearance | Theme, language, calendar (Auto/Jalali/Gregorian), digits (Auto/Persian/Latin), density, reading pane position, conversation view, rich mail in dark mode (experimental) |
| Mail | Mark as read (immediately / after N seconds / never), external-sender warnings, undo send delay, default reply (Reply / Reply all), open composer in window, remote content (allowed senders list) |
| Categories | Category rows with color swatches, read-only name (rename not supported), AI hint (up to 300 chars), "AI may suggest this" switch, item count, Show messages/Delete, inline New category, uncatalogued names with "Add to my categories", and a bulk Review AI suggestions dialog; local-only color notice when the master list is not writable |
| Rules | Inbox rules from Outlook: name, conditions/actions text, enabled switch with Saved, Delete with confirmation, empty state; rules are created only through the assistant's always-ask approval, named "Mail Agent · …" |
| Notifications | Desktop notifications on/off, show preview (on / sender only / nothing), per folder, sounds, do-not-disturb hours |
| AI | Privacy mode, providers (the provider UX from PLAN.md §5.4, adapted), default model, model per feature (summaries, compose, triage), budgets (monthly cost cap) |
| Agent | Triage card first (Triage model picker with None = off and no fallback, consent dialog naming host/model and data leaving the computer, backfill step with counts, status line, summary language, categories suggest/auto, overdue days, list summary/all labels switches, daily limit readout, pause, backfill/re-run, clear all results), then global instructions, memory, skills, summaries |
| Policies & automations | Policies table, links to Automations |
| Privacy & activity | Data shared with providers (explanation), local data size and cache window, "Remove all local data", the Activity log (§7.12), crash reports opt-in |
| Integrations (MCP) | MCP servers we connect to (name, command or URL, tools allowlist, "can send data out" flag); the MCP server we expose (off by default, how to connect, which clients are paired) |
| Keyboard | Scheme (Standard / Outlook-like), single-key shortcuts on/off, the full shortcut list with search |
| Advanced | Logs (open folder), diagnostics (server version, sync state per folder), enterprise policies in effect (read-only list), reset app |
| About | Version, update channel, "Check for updates", licenses |

Settings save immediately with a small "Saved" confirmation next to the changed control, except credentials and providers, which use explicit Save buttons (as in the extension).

### 7.14 Notifications and tray

- **Desktop notification for new mail:** the title is the sender, the body is the subject (and preview if enabled). Actions where the OS supports them: Archive, Mark as read, Reply (opens the composer). Clicking opens the message. Batches of more than 3 within 10 seconds become one: "5 new messages in Inbox".
- **Approval requests** from automations or MCP clients produce a notification "Approval needed: Send email to Sara" that opens the approval window. They are never actionable from the notification itself.
- **Tray menu:** Open Mail Agent, New message, unread count (as a disabled item), "Pause sync", "Pause automations", Quit. The tray icon shows a dot when there is unread mail or a pending approval (two distinct icon variants; don't rely on color alone).

---

## 8. AI and agent UX

### 8.1 Marking AI content

Every block written by a model, outside the agent chat itself, uses `AiBlock`:

- Background `surface-ai-secondary`, a 1 px `border-ai`, radius 12, padding 12–16.
- A header row: the Sparkles icon and the label "AI summary" / "AI suggestion" / "AI draft" in `content-ai-primary`, `text-xs` weight 500. On the inline-end: the model name in `content-default-secondary`, then Copy, Regenerate, and a feedback menu (Helpful / Not helpful / Report a problem).
- The text inside is `content-default-primary`.
- A footer note in `text-xs`, `content-default-secondary`: "AI can make mistakes. Check important details."

Inside the composer, AI-inserted text is temporarily highlighted with `surface-ai-secondary` until the user edits or accepts it (Tab accepts, Esc rejects for ghost text).

### 8.2 Summaries and AI triage card

- `TriageCard` sits under the thread header and above the first message card. It is an `aside` labelled "AI summary", built on the `surface-ai-secondary` / `content-ai-primary` / `border-ai` tokens.
- A summary is produced only when the thread needs one (more than 1,200 unique characters, 4+ messages, a budget reduction, or a forced Summarize); short threads get a compact card with the label, categories, reason/action needed and actions, and a quiet Summarize text button. The model schema itself omits `summary` for short threads.
- Card content: 24 px label pill button opening Change label (seven labels plus "Use the AI's label" when overridden; Mark as done is separate), applied category chips and suggested chips with Accept/Dismiss, the plain-text summary (per-block `dir`), an "Action needed: …" line when present, up to three probable action chips with plain-text hints under them, and "AI can make mistakes. Check important details.".
- Expanded by default for Needs reply, Waiting reply and Needs action; collapsed to one line for FYI, Newsletter, Notification and Done; Done shows Reopen. On-demand states: pending skeletons + "Reading the conversation…", failed negative-tint row with Try again and Details, off/too old single button ("Summarize" or "Choose a triage model" when no model is chosen), stale banner "Summary is out of date · Update" only when no refresh is queued.
- Probable action chips follow §10.9: busy spinner and 600 ms double-click guard, open the agent panel in a new chat (deduplicated for 30 minutes per conversation+kind), send the fixed localized prompt with the conversation attached and the triage hint inside the untrusted context block, then run normally; writes still wait in the approval window.
- Results use the stored fingerprint: reading, flagging or categorizing does not invalidate; a new, deleted or moved message does. Stale results keep the old label until refreshed.

### 8.3 Compose assistance

- **AI menu** in the composer toolbar: Improve writing, Make shorter, Make more formal, Make friendlier, Fix spelling and grammar, Translate to Persian / English, Write a reply for me (only for replies). It applies to the selection, or the whole body if nothing is selected.
- The result appears as a **diff preview** inside an `AiBlock` under the toolbar: removed text struck through in `content-negative-primary`, added text in `content-positive-primary` with underline. Actions: Replace, Insert below, Try again, Discard.
- **Ghost text:** inline completion in `content-default-tertiary` after a 600 ms pause. Tab accepts, Esc dismisses. Off by default; enabled per setting, and only when the privacy mode allows (§8.4).
- **Selection in the reader:** a floating "✨ Ask AI" button above the selection opens a mini menu: Explain, Translate, Reply to this part, Ask a question.

### 8.4 Provider disclosure (matches the code)

There are no privacy modes in the product (the code deliberately removed them). The `ProviderChip` names the destination and whether data stays on this computer ("Runs on this computer" or "Sends to {host}"), and its "What leaves this computer?" popover says that chat, instructions and mailbox data read by the assistant go to the selected provider, with secrets hidden by a best-effort filter when `hideSecrets` is on (or sent unchanged when off). The triage consent dialog uses the same wording. See ADR 0009 for triage consent.

### 8.5 Triage and smart views

Triage labels conversations, not single messages, using the entire thread. The seven labels are Needs reply, Waiting reply, Needs action, FYI, Newsletter, Notification and Done (`vip` remains only for type compatibility and is never produced). Each label maps to an icon and pill in §10.1 of the plan; the row shows the label as described in §7.3.2 and hovering shows the reason prefixed "AI · ". Deterministic guards coerce impossible labels from who wrote last. The reader card lets the user override the label (persisted until a new message arrives, recorded as feedback), mark Done/Reopen, regenerate, and accept or dismiss suggested categories. Focused = untriaged + Needs reply + Waiting reply + Needs action; Other = FYI + Newsletter + Notification + Done. A waiting-reply conversation becomes Overdue locally when my last message is older than the configured days, changing the pill to the warning tone and enabling Draft a follow-up. Triage never moves mail; "Apply automatically" (off by default) only adds names from the user's list, is capped and logged. Triage is off until the user chooses a triage model in Settings → Agent → Triage; there is no fallback to the assistant's model.

### 8.6 Ask your mailbox and citations

Assistant text may cite with `[[m3]]`, `[[p1]]`, `[[e2]]`, `[[d1]]` (mail, person, event, saved draft). Tokens inside code spans/blocks stay literal. Known refs render inline as 22 px `CitationChip`s (mail: mail icon, sender first name `·` subject truncated at 160 px; person: 16 px avatar + name; event: calendar icon + title + short time; draft: pen icon + subject with Open draft in the hover card). Hover and keyboard focus open a hover card with display details. Clicks run `resolve_refs` first: mail opens the conversation in its current folder (⌘/Ctrl-click opens its own window), person opens `/people/{email}`, event opens the calendar week deep link with the details popover, draft opens the composer; a gone item shows "This message is no longer in your mailbox." and marks the chip unavailable. Unknown refs (not produced by tools or context in this chat) render as muted literal text, never as a chip. While streaming, a trailing unterminated `[[…` token is hidden. When an assistant message cites three or more distinct refs, a collapsed "Sources (n)" disclosure lists the chips in first-citation order. This refines the earlier numbered-citation design.

---

## 9. Approvals and trust UI

### 9.1 Principles

- Approvals are the most security-sensitive UI. The approval window is **rendered by the app, in a separate window with its own capability**, never inside the chat or the mail view (PLAN-platform §8).
- Everything shown comes from the core's `Review` object (PLAN-platform §5.2), not from model text. Model-written explanations are shown separately and labeled as such.
- Approving must be deliberate: **no default button**. Enter does nothing. Approve is ⌘Enter or a click; Deny is Esc or a click.

### 9.2 In the chat

When the agent asks for a write, the chat shows `ApprovalPending`: a card with `border-brand-primary`, the ShieldCheck icon, the action title ("Save a draft reply to Sara"), the text "Waiting for your approval", and a **Review** button that opens (or focuses) the approval window. Once decided, it becomes `ApprovalResult`.

### 9.3 Approval window

A fixed 560 × up to 720 px window, always on top, titled "Approval required".

```
┌──────────────────────────────────────────────────────┐
│ 🛡 Approval required          me@bluteam.ir (avatar) │  app-owned header
├──────────────────────────────────────────────────────┤
│ Send email                                           │  action (text-lg)
│ Requested by: Chat "Budget follow-up" · 10:44        │  source
│                                                      │
│ ⚠ 1 recipient is outside your organization.          │  risk banners
│                                                      │
│ To   Sara Ahmadi <sara@bluteam.ir>                   │
│      Ali R. <ali@ext.com>  External  New recipient   │
│ Subject  Re: Budget review                           │
│ ┌ Message ─────────────────────────────────────────┐ │
│ │ Hi Sara, …                    (scrollable, 240)  │ │  the exact content
│ └──────────────────────────────────────────────────┘ │
│ Attachments  none                                    │
│                                                      │
│ ▸ Agent's explanation                                │  collapsed, labeled
│                                                      │
│ Expires in 14:52                                     │
├──────────────────────────────────────────────────────┤
│ [Deny  Esc]                     [Approve and send ⌘⏎]│
└──────────────────────────────────────────────────────┘
```

- **Header (app-owned):** the shield icon, "Approval required", and the account avatar and address. This header looks the same for every approval so the user learns to recognize it; nothing in it comes from mail or the model.
- **Action title:** a fixed phrase per operation from the dictionary ("Send email", "Save draft", "Move 3 messages", "Delete 2 messages", "Create event and send invitations", "Respond to meeting", "Change automatic replies", "Change categories on 12 messages").
- **Source:** which chat, automation or MCP client asked, and when.
- **Risk banners**, in this order, each with an icon and text:
  - External recipients (warning tint).
  - New recipients not seen in the thread (special tint).
  - Content from another thread included (warning tint): "This message includes text from another conversation: {subject}."
  - Bulk: "This affects {n} messages." (warning tint) when n ≥ 10.
  - Sends invitations: "Attendees will receive an invitation." (neutral).
- **Details** by operation:
  - **Send / draft:** recipients as `RecipientChip`s with badges, the subject, the **exact** body (scrollable, sanitized, rendered as plain text with per-paragraph direction), and attachments.
  - **Move / archive / delete / mark / flag / categorize:** a list of affected messages (sender, subject, date; up to 25 with "and N more"), the destination folder or new values.
  - **Event / meeting response:** title, time with time zone, attendees, and the response text.
  - **Automatic replies:** before and after, side by side.
- **Mail-derived and model-derived text** is always inside a bordered box with a small label ("From the email", "Written by the assistant"). It is never shown in the window chrome.
- **Agent's explanation:** collapsed by default and labeled "Written by the assistant. It may be wrong."
- **Expiry:** a countdown ("Expires in 14:52"). At zero the window shows "This approval expired. Ask the assistant again." and only offers Close.
- **Buttons:** **Deny** (secondary, on the inline-start) and **Approve** (primary, on the inline-end), whose label names the action ("Approve and send", "Approve and move 3"). Approve is disabled for the first **1 second** after the window appears or changes content, to prevent accidental clicks from a double-click elsewhere.
- **Multiple pending approvals** show a stepper at the top ("1 of 3"); each must be decided individually. There is no "approve all".
- **Stale:** if the core reports that the target changed (change key), the window shows "This message changed since the assistant prepared this action." with only Deny/Close.

### 9.4 Policies

When a policy allowed an action without asking, the chat or the automation's run log shows "Allowed by policy {name}" with a link to the policy and to the activity entry. There is no popup.

---

## 10. States: loading, empty, error, offline

### 10.1 Loading

- Use **skeletons** in the shape of the content (rows, header, body lines) with the shimmer from the tokens, never full-screen spinners.
- Show a skeleton only after 150 ms (to avoid flashes for fast loads). Small inline actions use a 16 px spinner inside the button, with the button label kept.

### 10.2 Empty states

Centered, max 360 px: an icon in a 48 px disc (`surface-default-secondary`), a one-line title, an optional line of help, and at most one action.

| Place | Title | Action |
|---|---|---|
| Inbox, nothing at all | "Your inbox is empty." | — |
| Folder with nothing | "No messages in {folder}." | — |
| Filter with no matches | "No messages match these filters." | Clear filters |
| Search with no results | "No results for "{query}"." | Search the server / Ask AI instead |
| Reader, nothing selected | "Select a message to read it." | — |
| Calendar day, no events | (no title; just the empty grid) | — |
| Agent history empty | "No chats yet." | — |
| Automations empty | "Automate routine mail tasks." | New automation |

### 10.3 Errors

- **Inline** errors under the control or in the panel (negative tint banner with an AlertCircle icon), never browser alerts.
- **Banners** across the top of the main area for account-wide problems, 40 px, with an action:
  - "Signed out of {account}." → Sign in again.
  - "Can't reach {server}." → Retry (with "Retrying in 30 s" countdown).
  - "The server's certificate changed." → Review (opens the certificate dialog).
  - "{Provider} isn't responding." (only in the agent panel) → Try again / Change model.
- **Toasts** (bottom inline-end, 4 s, max 3 stacked) for completed actions with Undo where possible: "Moved to Archive · Undo", "Deleted · Undo".
- Error text says what happened and what to do, without codes; a "Details" disclosure shows the technical message for support.

### 10.4 Sync and offline

- The **sync status line** at the bottom of the folder sidebar: "Up to date" (with a check), "Syncing… 340 of 1,200", "Offline · last synced 10:42", "Sync paused", or "Sync problem · Details". 28 px, `text-xs`.
- **Offline:** a slim warning banner "You're offline. You can read and write; changes will be sent when you're back." Actions that need the server (server search, free/busy) are disabled with a tooltip "Needs a connection".
- **Queued changes** show a small clock icon on the affected row until confirmed. **Conflicts** (change key mismatch when the outbox replays) show a banner on the message: "This message changed on the server. Your change wasn't applied." with Retry / Discard.

---

## 11. Keyboard and command palette

### 11.1 Default shortcuts (scheme: Standard)

Single-key shortcuts are on by default and are ignored while typing in a field. They can be turned off in Settings → Keyboard.

| Action | Key |
|---|---|
| Command palette | ⌘K |
| Search | `/` |
| New message | ⌘N or `c` |
| Reply / Reply all / Forward | `r` / `a` / `f` |
| Archive / Delete | `e` / `#` or Delete |
| Next / previous message | `j` / `k` |
| Open / back | Enter / Esc |
| Select | `x` |
| Mark read / unread | ⇧I / ⇧U |
| Flag | `s` |
| Move to… / Categorize | `v` / `l` |
| Mark done / Change label | `d` / `⇧L` |
| Add agent context | `⌘⇧K` |
| Toggle agent panel | ⌘J |
| Ask AI about the current message | ⌘⇧J |
| Send (composer) | ⌘Enter |
| Approve / Deny (approval window) | ⌘Enter / Esc |
| Go to Inbox / Needs reply / Waiting reply / Drafts / Sent / Calendar / People | `g` then `i` / `n` / `w` / `d` / `t` / `c` / `p` |
| Switch views | ⌘1 Mail, ⌘2 Calendar, ⌘3 People, ⌘4 Tasks, ⌘5 Agent |
| Settings | ⌘, |
| Shortcut help | `?` |

An **Outlook-like** scheme maps to Ctrl+R, Ctrl+Shift+R, Ctrl+F, Ctrl+Q (mark read), Ctrl+U (unread), Ctrl+Shift+V (move), Insert (flag), and no single-key shortcuts. Shortcuts are defined in one registry (`src/lib/shortcuts.ts`) used by the handlers, the help overlay and the palette.

Physical keys, not characters: single-key shortcuts use `event.code` (for example `KeyR`), so they work with a Persian keyboard layout.

### 11.2 Command palette

A shadcn `Command` dialog, 640 px wide, at 20% from the top. Groups: **Actions** (everything in §11.1, with their shortcuts shown, plus Pause/Resume triage, Re-run triage on this conversation, Manage categories, New category), **Go to** (folders, smart views, views, settings sections), **People**, **Messages** (top 5 local matches), and a last item **"Ask AI: {typed text}"**. Fuzzy matching on normalized text (Persian letter and digit folding, as in PLAN.md §4.2).

---

## 12. Language, direction and formatting

Everything in PLAN.md §4.2 applies. Desktop additions:

### 12.1 Mirroring

- `lang` and `dir` on `<html>` follow the UI language. Use logical CSS properties only (`ms-`, `me-`, `ps-`, `pe-`, `start-`, `end-`, `text-start`, `border-s`). A lint rule forbids `ml-`, `mr-`, `pl-`, `pr-`, `left-`, `right-`, `text-left` and `text-right` in components (§16.2).
- In RTL the whole shell mirrors: the rail is on the right, the agent panel on the left, splitters and drag handles follow, and the calendar's days run right to left with hours on the right.
- **Swipe and slide** directions mirror (mobile swipe actions, panel slide-in).
- **Not mirrored:** media controls, the clock, charts with time on the x-axis inside AI blocks, phone numbers, email addresses, code, and the mail body (which follows its own direction).

### 12.2 Mixed text

- Each mail subject, preview, sender name and chat block gets its own `dir` from the shared `detectDirection` helper (ported from the extension's `src/i18n/direction.ts`).
- Names, addresses, folder names and subjects inside translated sentences are wrapped in `<bdi>` and passed through the dictionary with Unicode isolates.
- Inputs (search, composer, recipient field, subject) use `dir="auto"`.

### 12.3 Dates, numbers, calendars

- All formatting uses `Intl` with the locale built from the language, calendar and digit settings (for example `fa-IR-u-ca-persian-nu-arabext` or `en-US-u-ca-persian`). Never format dates by hand.
- **Date pickers** and the mini month support both calendars: in Jalali, months are Farvardin…Esfand, the week starts Saturday, and Friday is the weekend. Parsing typed dates accepts Persian or Latin digits and Jalali or Gregorian input, using the same helper as the extension.
- **Relative times** use `Intl.RelativeTimeFormat` ("دیروز", "3 hours ago").
- **Times in the calendar grid** follow the locale's 12/24-hour preference; Persian defaults to 24-hour.
- **Sizes and counts** use `Intl.NumberFormat` with unit formats (KB, MB).

---

## 13. Accessibility

Target: **WCAG 2.2 AA**.

- **Contrast:** enforced by the tokens test (§2.5). Placeholders use `content-default-tertiary` only with a visible label.
- **Focus:** visible on every element (§6.1). Focus order follows the visual order in both directions. Opening a dialog moves focus into it and closing returns it.
- **Landmarks:** the rail (`nav`), the folder tree (`nav` with `aria-label="Folders"`), the message list (`main` region with `aria-label`), the reader (`article`), the agent panel (`complementary`).
- **Message list:** `role="listbox"` with `aria-multiselectable="true"`, using `aria-activedescendant` for the focused row so virtualization doesn't break screen readers. Each row's accessible name reads: "Unread, from Sara, Budget review, 10:42, has attachment, flagged".
- **Folder tree:** `role="tree"` with `aria-expanded` and `aria-level`.
- **Live regions:** sync status changes, toasts and finished AI answers are announced politely. Approval requests are announced assertively in the approval window only.
- **Target size:** at least 24 × 24 (§4.2).
- **Zoom:** the UI works at 200% app zoom (⌘+ at shell level) without losing content; panels collapse following §5.2.
- **Reduced motion and high contrast:** honor `prefers-reduced-motion`. On Windows, `forced-colors: active` must keep focus rings, selection and badges visible (use `forced-color-adjust` only where needed and test it).
- **Screen reader testing:** Orca on Linux, NVDA on Windows, VoiceOver on macOS, for the main flows (read mail, reply, approve).

---

## 14. Platform specifics

### 14.1 Desktop windows

| Platform | Title bar | Notes |
|---|---|---|
| Linux (WebKitGTK) | Native decorations | Client-side decorations vary by desktop and Wayland compositor, so don't draw a custom title bar |
| Windows (WebView2) | Native decorations | Use the theme to set the native title bar to dark in dark mode (Tauri `theme` window option). Mica/acrylic effects: no |
| macOS (WKWebView) | `titleBarStyle: "Overlay"` with a 28 px drag region at the top of the rail and the toolbars, traffic lights inset by 12 px | The rail starts below the traffic lights |

- Menus: on macOS, provide the standard app menu (Mail Agent, File, Edit, View, Message, Window, Help) with the shortcuts from §11. On Linux and Windows, no menu bar; the same commands are in the palette and context menus.
- Native context menus are not used; all context menus are the app's own (consistent styling and RTL).
- Scrollbars: thin (8 px), `border-default-primary` thumb on hover only, in both themes, styled with `scrollbar-width`/`scrollbar-color` and a `::-webkit-scrollbar` fallback for WebKit.

### 14.2 Webview consistency rules

- Test every screen in Chromium **and** WebKit (§16.5). WebKitGTK is the reference for "lowest common denominator".
- Avoid or provide fallbacks for features with patchy support across the three engines: CSS anchor positioning, `@scope`, view transitions, `field-sizing`, the Popover API (use Radix, which positions with JS), `text-wrap: pretty` (fine as progressive enhancement), and container style queries. Container size queries, `:has()`, `color-mix()`, logical properties and `dvh` units are fine.
- Fonts are bundled, so text metrics should match; still compare screenshots of Persian text between engines (Spike R2 in PLAN-platform).

### 14.3 Mobile (phase M)

- A **bottom tab bar** (56 px + safe area): Mail, Calendar, Search, Assistant, More (People, Tasks, Automations, Settings).
- **Mail:** a full-screen list; tapping a row pushes the reader. The folder list is a drawer from the inline-start edge. Swipe a row toward the inline-end to archive (positive tint) and toward the inline-start to delete (negative tint); both mirror in RTL and both can be changed in settings.
- **Composer** and **approval** are full-screen sheets. The approval sheet keeps the same structure as §9.3 with buttons stacked: Approve (primary) above Deny, and the 1-second delay before Approve is enabled.
- **Touch sizes** follow the extension (min 40, primary 48).
- The agent is a full-screen chat, with "Ask about this email" from the reader's toolbar.

---

## 15. Copy and tone

- **Voice:** plain, short and calm. Sentence case everywhere ("Search mail", not "Search Mail"). No exclamation marks, no "please" in buttons, no jokes in errors.
- **Buttons** are verbs that say what happens: "Approve and send", "Move 3 messages", "Remove local data". Not "OK" or "Yes".
- **The assistant** is called "the assistant" in UI text (not "AI", "bot" or a person's name). Features are "AI summary", "AI suggestion".
- **Numbers and names** are inserted with placeholders, never by concatenation (the dictionary handles isolates and plurals with `Intl.PluralRules`).
- **Persian:** follow the glossary and rules in PLAN.md §4.2 (ZWNJ in compounds, Persian punctuation « » ، ؛ ؟). Every new string must be added to both dictionaries in the same change; the dictionary test fails otherwise.
- **Strings live in** `apps/desktop/ui/src/i18n/dictionary.ts` (English source keys, Persian translations), copied from the extension and extended. No user-facing string literals in components (a lint rule flags JSX text that isn't passed through `t()`).

---

## 16. Implementation guide for coding agents

### 16.1 File layout

```
apps/desktop/ui/src/
├─ main.tsx, router.tsx          # TanStack Router: /mail/:folder/:item?, /calendar/:view/:date, /people/:id?, /tasks, /agent/:thread?, /automations, /settings/:section
├─ bindings.ts                   # generated by tauri-specta (do not edit)
├─ bindings.mock.ts              # hand-written mock of the bindings for browser dev and tests
├─ styles/  tokens.css  fonts.css  index.css  fonts/
├─ i18n/    dictionary.ts  i18n.tsx  direction.ts  format.ts  calendar.ts
├─ lib/     shortcuts.ts  category-colors.ts  utils.ts (cn)
├─ components/
│  ├─ ui/         # shadcn primitives restyled with tokens
│  ├─ shell/      # rail, sidebar, splitters, banners, status line, command palette
│  ├─ mail/       # §6.2
│  ├─ composer/   # editor, recipient field, AI menu, attachments
│  ├─ ai/         # §6.3, AiBlock, ProviderChip
│  ├─ approval/   # approval window app (separate entry, §16.3)
│  ├─ calendar/   # grid, event block, editor, mini month
│  ├─ people/  tasks/  automations/  settings/  onboarding/
│  └─ states/     # EmptyState, ErrorBanner, Skeletons
└─ dev/gallery.tsx               # component gallery route (dev builds only)
```

### 16.2 Rules

1. **Tokens only.** No raw colors, no arbitrary font sizes (`text-[13px]`), no arbitrary radii. Use the scale in §3.2 and the tokens in §2. A lint check (a simple grep in CI is enough) rejects `#[0-9a-f]{3,8}` and `text-\[` in `components/`.
2. **Logical properties only** (§12.1), enforced by lint.
3. **Every string through `t()`** (§15).
4. **Data comes from bindings.** Components never call `fetch` and never see raw EWS data; they use TanStack Query hooks around the generated bindings (`useMessages(folderId)`, `useMessage(id)` …) defined in `src/data/`.
5. **Mail HTML is never put into the main DOM** (`dangerouslySetInnerHTML` is forbidden outside `MailBodyFrame`'s plain-text path, and even there only after the core's sanitization). Rich HTML is only shown through the `mail://` iframe.
6. **Density and theme** come from `data-density` and `.dark` on `<html>`; components must not branch on them in JS except where layout logic needs a number (use CSS variables otherwise).
7. **Every component** used in more than one place gets a gallery entry with its states (default, hover, focus, selected, disabled, loading, error, RTL, dark).

### 16.3 Separate approval entry

The approval window is a **separate Vite entry** (`approval.html` → `src/components/approval/main.tsx`) with its own Tauri capability (only the approval commands). It must not import the mail view, the agent panel, or any component that renders mail HTML. It reuses primitives, tokens and the dictionary.

### 16.4 Browser dev mode

`npm run dev:ui` runs the UI in a normal browser at `http://127.0.0.1:5173` with `bindings.mock.ts` (seeded with synthetic mail, never with `dump/` content in committed fixtures). Designers and agents iterate here; Tauri is only needed for platform features. The mock must cover: multiple accounts, 10,000 synthetic messages, Persian and English mail, a long thread, a meeting request, attachments, an agent conversation with tool lines and a pending approval, and each error banner.

### 16.5 Testing appearance

- **Visual regression:** Playwright screenshot tests against browser dev mode for each screen in §7, in Chromium **and** WebKit (WebKit approximates WebKitGTK and WKWebView), in the matrix light/dark × en/fa × comfortable/compact. Store baselines per engine.
- **Accessibility:** `axe-core` scan in the same tests; zero serious or critical violations.
- **Contrast:** the tokens test (§2.5).
- **Keyboard:** a scripted walk through §11.1 for the mail flow and the approval flow.
- **Real webviews:** a smaller set of `tauri-driver` screenshots on Linux and Windows (PLAN-platform §12) to catch engine differences the browser tests miss.

### 16.6 Build order (matches PLAN-platform phases)

| Phase | Screens and components |
|---|---|
| S (scaffold) | Tokens, fonts, i18n, theme switching, the shell skeleton (rail, sidebar, empty list, empty reader), gallery route, browser dev mode |
| D1 | Onboarding steps 1–3, folder sidebar, message list (rows, selection, virtualization), reader with `MailBodyFrame`, attachments, banners for sign-in and certificate errors |
| D2 | Search, filters, sync status line, offline states, notifications, tray, compact density |
| D3 | Agent panel, tool lines, `AiBlock`, provider chip, approval window, activity log, onboarding steps 4–5, AI settings |
| D4 | Composer (window and inline), recipient field, context menus and drag and drop, calendar views and event editor, meeting card, people, tasks, mail settings |
| D5 | Summaries, compose assistance, ghost text, triage labels and Focused/Other, Ask your mailbox citations |
| D6 | Automations (list, editor, dry run, run history), policies, MCP settings |
| M | Mobile layouts (§14.3) |

---

## 17. Acceptance checklist

A screen or component is done when **all** of these hold:

- [ ] Matches the layout, sizes and states in this file, or the difference is written back into this file in the same change.
- [ ] Uses only role tokens, the type scale and logical properties; lint passes.
- [ ] Works in light and dark, English and Persian, comfortable and compact; screenshots exist for all 8 combinations in Chromium and WebKit.
- [ ] Mixed-direction content (a Persian subject in the English UI and the reverse) renders correctly, with `<bdi>` and per-block `dir`.
- [ ] Dates and numbers come from `Intl` and follow the calendar and digit settings.
- [ ] Every action is reachable by keyboard; focus is always visible; shortcuts are in the registry and the palette.
- [ ] Loading, empty and error states exist and match §10.
- [ ] axe reports no serious or critical violations; contrast tests pass.
- [ ] All strings are in both dictionaries.
- [ ] AI-generated content is marked (§8.1); approvals follow §9 exactly.
- [ ] Has a gallery entry with its states.
