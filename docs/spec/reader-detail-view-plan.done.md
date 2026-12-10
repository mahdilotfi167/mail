# Plan: email detail view that feels native

Status: implemented (phases 0–5). Scope: the reader (`apps/desktop/ui/src/components/mail/reader.tsx`,
`mail-body-frame.tsx`, `attachment-tile.tsx`) and the native data behind it
(`crates/sanitize`, `crates/app-runtime/src/{sync,presentation,lib}.rs`, `crates/ews`, `crates/store`).

Implementation notes (differences from the proposal):

- `cid:` sources are rewritten to `data-cid` rather than `data-attachment-id`;
  the UI matches them to attachment `contentId`. Remote sources become
  `data-remote-src` with no `src`.
- Exchange `UniqueBody` is used only when the deterministic splitter also finds
  a boundary and the server text looks like a prefix of the full body. This is
  stricter than "use the server value whenever it is non-empty" so a bad server
  value can never hide quoted history.
- The remote-image proxy rejects loopback, private, link-local and multicast
  addresses (SSRF guard), refuses redirects, and caps each image at 5 MB.
- The Tauri commands are implemented in `apps/desktop/src-tauri/src/commands/attachments.rs`.
  This environment has no WebKitGTK development package, so the Tauri shell
  itself was not compiled here; `cargo test --workspace` (which excludes it)
  and the UI gates were run.
- The Tauri `on_navigation` guard is documented in ADR-0008 as the end state
  for a programmatically created window. The current config-created main window
  relies on interception plus native command validation and the unchanged
  `script-src 'self'`, because changing window creation could not be compiled
  or verified in this environment.
- The read-only live Exchange check for `item:UniqueBody` is still pending the
  user's go-ahead; the mock and unit tests cover the request and parsing.

Goal: a message should read like part of the app. It should use the app's fonts, direction rules,
theme and components, and the user should not feel they are looking at a foreign web page in a box.

---

## 1. What is actually wrong (root causes)

Each problem the user reported, traced to its cause in the code:

| # | Symptom | Root cause |
|---|---|---|
| 1 | Mail text has no app font | The body is rendered in `<iframe sandbox="" srcdoc>` with CSP `font-src 'none'`. The frame is an opaque origin and can't load the app's bundled Inter/Vazirmatn, so `font-family: var(--font-content)` resolves to fallbacks. Sender `font-family` values are also not normalized. |
| 2 | Images not rendered; attachments have no real UI | (a) `crates/sanitize` removes **every** `<img>` (not in `ALLOWED_TAGS`), so inline `cid:` images and signatures vanish. (b) Production sync never writes attachment metadata. `replace_attachments` is called only in tests, and `fetch_body` drops the `Attachments` its `GetItem` already returns. (c) There is no IPC to fetch, open or save attachment bytes. `AttachmentTile` actions only show a toast. |
| 3 | Links do nothing | The iframe has no `allow-popups` or `allow-top-navigation`, so clicks are blocked. Without scripts in the frame, the host can't intercept clicks either (WebKit also blocks parent listeners on sandboxed frames: WebKit bug 218086). Nothing ever calls the system browser, and there is no opener plugin. |
| 4 | To/Cc not shown by the UI, only inside quoted content | `SyncFolderItems` cannot return recipient arrays (the same limitation as `FindItem`). The store's `to_json`/`cc_json` stay empty. `fetch_body` does a `GetItem AllProperties` that **does** include `ToRecipients`/`CcRecipients`, but it keeps only the body. The reader also derives "to me" from the empty `latest.to`. |
| 5 | Each message repeats the whole history | We render the full `Body`. We never ask Exchange for `item:UniqueBody`, and we have no quoted-history splitter. Even the collapsed-card preview shows quoted header text ("…Sent: Tuesday, December 8…"). |
| 6 | Theme not applied to content | Rich HTML is always shown in "paper" mode (forced white). The only alternative is the experimental `richMailInDark` toggle, which does nothing today; its status line is just printed under the body. Sanitization also strips all `style` attributes, so there are no colors left to adapt intelligently. |
| 7 | Headers live in content, not in the UI | Same as #4 and #5. The embedded `From:/Sent:/To:/Cc:/Subject:` blocks of quoted replies are shown as raw text. |

Also noticed (not reported, fixed along the way):
- The AI summary block shows **fixture bullets** ("Sara asks two questions…") on real threads.
- "Move to…" items and "Categorize" only show toasts.
- Reply, Reply all and Forward always target the latest message, even from an earlier card.
- `View source` prints a fabricated header.
- The iframe has a fixed height (520/620 px) and scrolls inside the page. That causes nested scrolling.

---

## 2. Key architectural decision: render in a Shadow DOM, not an iframe

**Decision:** render sanitized mail into a **Shadow DOM** inside the reader (`<mail-content>` host
element), instead of an `srcdoc` iframe. Keep the sandboxed iframe only for a "View original" dialog.

Why:
- **Fonts and direction:** `@font-face` is document-global and CSS custom properties inherit into
  shadow trees. Mail text automatically gets Inter for Latin and Vazirmatn for Persian (through the
  existing `unicode-range` split), plus our tokens.
- **Links, hover status, selection, "Ask AI on selection", find-in-page and zoom** all work with
  ordinary event delegation. None of these can work in a script-less sandboxed frame.
- **No fixed height or nested scrollbars:** content flows in the page, and threads scroll as one surface.
- **Theme:** the color transform (§7) operates on the live DOM with the app's current tokens.
- **Style isolation both ways:** mail CSS can't leak into the app, and Tailwind can't leak into mail.

### Security model replacing the iframe sandbox (defense in depth)

The iframe was the last line of defense. Its removal is compensated by five independent layers:

1. **Native allowlist** (`crates/sanitize`, ammonia): no scripts, `<style>`, forms, frames, SVG,
   event handlers, `class` or `id`. URL schemes are restricted. This is unchanged and is extended
   only with the narrow additions below.
2. **Webview re-sanitization:** DOMPurify runs with the *same* allowlist. Parsing happens into an
   inert `<template>`, and DOMPurify hooks do the attribute rewriting. A native bug can't reach the
   DOM unfiltered.
3. **App CSP** (`tauri.conf.json`) stays `script-src 'self'`. Inline handlers and `javascript:`
   never execute even if both sanitizers fail. Tighten `img-src` to `'self' data: blob:` by
   **removing `https:`**. Remote images then can't load directly even if markup slips through; they
   only arrive as `blob:` from the native proxy (§6.3). Before removing it, check that nothing else
   in the app needs `https:` images; grep currently finds none.
4. **CSS allowlist:** `style` attributes come back, but only through ammonia's
   `filter_style_properties`, which is available in the locked ammonia 4.2.6. Then a value validator
   rejects `url(`, `expression(`, `var(`, `position`, `z-index`, `transform`, `filter` and huge
   negative margins. Allowed properties: color, background-color, font-weight, font-style,
   text-decoration, text-align, direction, padding/margin (bounded), border* (bounded),
   width/max-width (bounded), vertical-align, line-height, white-space and list-style-type.
   The host gets `contain: content; overflow: clip; position: relative;`, so nothing can paint over
   the app chrome (no UI redressing).
5. **Navigation guard:** link clicks always `preventDefault()` and go through a native command. A
   Tauri `on_navigation` guard on app windows rejects any non-app URL as a final net.

This is a documented change to ADR-0002 ("sandboxed iframe without scripts") and DESIGN §7.4.3.
Write **ADR-0008 "In-app mail rendering"** with this threat model before merging Phase 1.

---

## 3. Data contract changes

### Native (`presentation.rs`) → UI (`api/types.ts`)

```ts
interface MailMessage {
  // existing fields…
  sentAt?: Iso;
  replyTo: Contact[];                 // message:ReplyTo
  isMe: boolean;                      // sender is the account
  content: MailContent;               // replaces direct use of `body` in the reader
  body: MailBody;                     // kept: full sanitized body, for "View original" and replies
}

interface MailContent {
  html?: string;                      // sanitized HTML of the *unique* part only
  text?: string;                      // plain text of the unique part (previews, AI)
  split: 'server' | 'heuristic' | 'none';
  quoted: QuotedMessage[];            // the history found below the unique part, newest first
}

interface QuotedMessage {
  headers: { from?: Contact; sent?: string; to: Contact[]; cc: Contact[]; subject?: string };
  html?: string; text?: string;
  inThreadMessageId?: Id;             // set when this quote duplicates a message we already show
}

interface Attachment {
  // existing fields…
  inline: boolean;                    // is_inline and referenced by a cid in the body
  contentId?: string;
}
```

In the body HTML, `cid:` image sources are rewritten natively to `<img data-attachment-id="…">`.
Remote image sources become `<img data-remote-src="https://…">` with no `src`. The UI never receives
a live remote URL in `src`.

### New IPC

| Op | Input | Output | Notes |
|---|---|---|---|
| `get_attachment_bytes` | accountId, messageId, attachmentId | raw bytes (`tauri::ipc::Response`) + mime | A dedicated Tauri command, not JSON, so there is no base64 bloat. Bytes are held in an in-memory LRU (cap 64 MB). EWS `GetAttachment` already exists in `crates/ews`. |
| `save_attachment` / `save_attachments` | ids | saved path(s) | Native save / folder dialog (`tauri-plugin-dialog`). |
| `open_attachment` | ids, `confirmedDangerous?` | – | Writes to a private 0700 temp dir that is wiped on exit, then `opener.open_path`. Refuses dangerous types without the confirmation flag. |
| `open_external_url` | url | – | Rust re-validates: `http`/`https` only, no credentials in the URL, length cap. Then `opener.open_url`. |
| `load_remote_images` | messageId, urls | bytes per url | Native proxy: no cookies, no referrer, `image/*` only (sniffed with `infer`, already locked), 5 MB per image, 10 s timeout. Only allowed after the user chose "Show pictures" or the sender is trusted. |
| `set_trusted_image_sender` | email | – | Persists "Always show from {sender}". |

`mailto:` links never leave the app. They open the composer.

### Store

Migration **V4**:
- `ALTER TABLE bodies ADD COLUMN unique_html TEXT, unique_text TEXT, parts_json TEXT, version INTEGER NOT NULL DEFAULT 1;`
- `DELETE FROM bodies;` Bodies are fetched on demand, so this only forces a re-fetch. The re-fetch
  repopulates recipients, attachments and unique parts. The search index rebuilds as bodies return.
- No `sync_state` reset is needed.

---

## 4. Phase 0: correct data (small, highest value)

Fixes #4, enables #2 and #5.

1. `crates/ews`:
   - Add an `ItemShape::message_detail()` shape: `AllProperties` + HTML body + additional properties
     `item:UniqueBody`, `message:ReplyTo`, `item:DateTimeSent`, `item:Attachments`.
   - Parse `UniqueBody` (same shape as `Body`) and `ReplyTo` into `Item`.
2. `sync.rs::fetch_body`, renamed to `fetch_details`. In **one transaction**, persist:
   - the full sanitized body and the sanitized unique body;
   - `to`/`cc`/`bcc`/`reply_to` merged into the item row (an `upsert_item` that keeps sync-owned fields);
   - `replace_attachments` with `is_inline` and `content_id`.
3. `ensure_body` re-fetches when `bodies.version < CURRENT`.
4. `presentation.rs`: map `reply_to`, `sent_at` and `is_me`.
   Reader: compute "to me / to X, Y" from real recipients. "me" is substituted by account email.
5. The mock (`tools/mock-exchange`) must honour `item:UniqueBody`, return `Attachments` on GetItem,
   and serve `GetAttachment` content, including an inline `cid` image fixture.

Tests:
- `ews`: request contains the new FieldURIs; response parsing of `UniqueBody` and `ReplyTo`.
- `sync`: opening a message persists recipients and attachments (mock).
- Store migration V4: bodies are cleared, items are untouched.
- `app-runtime`: `get_conversation` returns `to`/`cc`, and the attachments flag `inline`.
- Live check (read-only, needs the user's go-ahead): one `GetItem` with `UniqueBody` on the
  "Release TRANSFERS" thread, to confirm the server returns it (Exchange 2010+ feature).

---

## 5. Phase 1: in-app renderer, fonts, direction and links

Fixes #1 and #3.

### 5.1 `MailContent` component (replaces `MailBodyFrame` in the reader)

- `components/mail/content/mail-content.tsx`: a host `<div>` with `attachShadow({mode:'open'})`.
  It injects one `<style>` (from `content/mail-content.css?inline`) plus the processed fragment.
  It re-renders when the content, theme, zoom or remote-image permission changes.
- `content/pipeline.ts`: pure, ordered DOM passes over an inert fragment, each unit-tested:
  1. `purify`: DOMPurify with the shared allowlist.
  2. `normalizeFonts`: drop sender `font-family` (keep monospace families → `var(--font-mono)`);
     clamp `font-size` to 12–22 px equivalents; drop `line-height` < 1.2.
  3. `applyDirection` (§5.2).
  4. `rewriteImages`: `data-attachment-id` → placeholder with intrinsic size, filled with a
     `blob:` URL from `get_attachment_bytes`; `data-remote-src` → "image hidden" placeholder until
     allowed.
  5. `annotateLinks`: compute the real domain and whether the visible text looks like a different URL
     (deception flag), add `title`, and mark external links.
  6. `fitWideContent`: wrap tables wider than the column in a horizontal-scroll wrapper; images get
     `max-width:100%; height:auto`.
  7. `adaptColors` (§7).
- Plain-text mail goes through the same pipeline after `textToHtml`. It splits paragraphs, linkifies
  URLs and emails (shared regexes from `i18n/direction.ts`), and preserves line breaks.
- Zoom applies `font-size` scaling on the host, not CSS `zoom`, so layout and selection stay correct.

### 5.2 Per-language font and direction (mixed Persian/English)

The existing rule is the single source of truth: `detectDirection` (majority of strong letters,
tie → first strong, URLs, emails and code ignored).
- For every block element with its **own** text (`p, div, li, td, th, h1–h6, blockquote, dd, dt`),
  compute the direction from that text and set `dir`. Content wins over the sender's markup.
  Outlook often wraps Persian in `dir="ltr"`, or sets `text-align:right` on an LTR body.
- A sender's explicit `dir` is kept only for blocks with no strong letters, such as numbers and
  tables of figures.
- Physical alignment that contradicts the computed direction (`text-align:left` on RTL text, or the
  reverse) is rewritten to `start`. `center` and `justify` are kept.
- Lists take the direction of the majority of their items, so bullets sit on the correct side.
- Inline runs of the opposite script (an English product name inside Persian) are wrapped in
  `<bdi>` when they contain neutral characters at the edges, such as "3.12 Prod". This stops
  numbers and punctuation from jumping.
- Fonts follow automatically: Latin uses Inter and Arabic script uses Vazirmatn through
  `unicode-range`. In the `fa` UI locale, `--font-ui` already prefers Vazirmatn. Content uses
  `--font-content` in both locales.

### 5.3 Links

- One delegated `click` and `auxclick` handler on the shadow root. It always calls `preventDefault()`.
  - `mailto:` → `openComposer` prefilled (to, cc, subject, body from the query).
  - `http(s):` → if the deception flag is set, show a **confirm popover** anchored to the link:
    "This link goes to **real-domain**, not shown-domain." with *Open anyway* and *Cancel*.
    Otherwise call `open_external_url` directly.
  - Anything else → ignored (the sanitizer already drops it).
- **Hover status bubble** (DESIGN §7.4.3): fixed at the bottom inline-start of the reader. It shows
  the full URL with the domain in weight 700, in `<bdi dir="ltr">`.
- Context menu on links: Open, Copy link address, Copy text.
- Keyboard: links are focusable, and Enter activates them with the same rules.
- Link style: `--content-brand-primary`, underline offset 2 px. Drop the "↗" glyph and show an
  external icon only in the status bubble.

### 5.4 Native side

- Add `tauri-plugin-opener` and `tauri-plugin-dialog` (official, and already in PLAN-platform §2).
  Register them in `src-tauri/src/lib.rs` and grant only the commands used, in
  `capabilities/main.json`.
- Add the `open_external_url` command with validation and tests.

Tests (vitest/jsdom, where `attachShadow` is available):
- Persian paragraph with `dir="ltr"` in the source → rendered `dir="rtl"`. Mixed paragraph →
  majority. English block inside a Persian mail stays LTR. A numbers-only cell keeps the sender's `dir`.
- `font-family: Tahoma` is removed, and `font-family: Consolas` → mono.
- Clicking a normal link calls `open_external_url` once. A deceptive link opens the confirmation
  first. `mailto:` opens the composer. `javascript:` (if injected past the sanitizer) does nothing.
- XSS corpus (`onerror`, `<svg onload>`, `style="background:url()"`, `position:fixed` overlay):
  output contains none of them. This runs in both the Rust sanitizer tests and the UI tests.

---

## 6. Phase 2: splitting and headers as UI

Fixes #5 and #7.

### 6.1 Native splitter (`crates/sanitize/src/quote.rs`)

It runs on the **raw** HTML before sanitization, because `id` and `class` markers are stripped later.
It returns `Split { unique_html, quoted: Vec<QuotedPart> }`, and each part is then sanitized
separately. It is deterministic, with no ML. Markers, strongest first:

1. **Outlook / OWA:** `div#divRplyFwdMsg`, `div#appendonsend`, and a `div` whose top border style
   starts a header block. An `<hr>` immediately followed by a header block also counts. That is the
   exact shape in the reported thread.
2. **Gmail:** `.gmail_quote`, `.gmail_attr`. **Apple / Thunderbird:** `blockquote[type=cite]`,
   `.moz-cite-prefix`.
3. **Text markers:** `-----Original Message-----`; `On … wrote:`; `در … نوشت:`; runs of lines that
   start with `>`.

A **header block** is 3 or more consecutive lines labelled with known keys in English and Persian
(and Arabic later):
`From/Sent/Date/To/Cc/Subject` and `از/فرستنده/ارسال شده/تاریخ/به/گیرنده/رونوشت/موضوع`.
Each one is parsed into structured headers. Name lists are split on `;` and `,`, and
`Name <addr>` is respected. Nested chains (the quote inside a quote) become successive `QuotedPart`s.

Choosing the unique part:
- If Exchange returned `UniqueBody`, its text is non-empty, and its text is a prefix-like subset of
  the full body text → `split = server`, and use it.
- Otherwise use the heuristic split → `split = heuristic`.
- If neither finds a boundary → `split = none`, and show the full body.
- A guard keeps the full body if the unique part would be < 1% of it and empty of letters. A
  mis-split must never hide the only real content.

### 6.2 Thread de-duplication (`presentation.rs`)

For each quoted part, find the conversation message that it duplicates. The match uses the same
normalized sender, a sent time within ±3 minutes of that message's `sent_at`, and a normalized-text
similarity above 0.8 on the first 500 characters. If it matches, set `inThreadMessageId`. The UI
then **hides the quote entirely**, because that message already has its own card. Quotes with no
match are history we don't have, such as a thread forwarded to us. They are shown.

### 6.3 Presentation

- Under the unique content, unmatched history shows as a quiet pill: "··· 2 earlier messages".
  Expanding it shows **compact quoted cards**: avatar, name, time, To/Cc chips, then the content.
  It is never shown as raw "From: … Sent: …" text.
- If *all* quotes are in-thread, nothing is shown. The user sees only what each person actually wrote.
- Collapsed-card previews and list previews come from `content.text`, not the server preview. The
  server preview is replaced in the store once the details are fetched.
- Forwarded messages: the forwarded header block becomes a "Forwarded message" card. It is always
  shown, because it is the content.

Tests: a fixture corpus in `crates/sanitize/tests/fixtures/`. It includes the reported Persian
Outlook thread (anonymized), an OWA reply, a Gmail reply, Apple Mail, Thunderbird, plain text with
`>`, a forward, a reply with no quote, and an inline reply interleaved with the quote. The inline
reply must split to `none`: never hide interleaved answers. Each fixture has a golden expected split.

---

## 7. Phase 3: smart theme adaptation (deterministic)

Fixes #6. This is pure TypeScript in `content/colors.ts` and `content/theme-classify.ts`, with no
dependencies. The OKLCH↔sRGB conversion is about 60 lines. It runs as the last pipeline pass, using
the resolved app tokens.

### 7.1 Classify the mail's own design

Walk the sanitized DOM and collect declared text colors, background colors (`background-color`,
`bgcolor`) and the area each background covers (estimated from element nesting and width attributes).
Then decide:

| Class | Rule | Light app | Dark app |
|---|---|---|---|
| **Plain** | no backgrounds; text colors are neutral (OKLCH chroma < 0.04) | inherit theme text | inherit theme text |
| **Accented** | no large backgrounds; some chromatic text or highlights | keep hues and fix contrast | lightness remap (7.2) |
| **Light-designed** | dominant canvas L > 0.80 with backgrounds | as authored, canvas blended to the app surface | **flip** (7.2) |
| **Dark-designed** | dominant canvas L < 0.35 | as authored, in a rounded card | as authored |
| **Fragile** | many distinct backgrounds (> 12), or text baked into images dominates | paper card | paper card + "Try dark version" |

### 7.2 Flip and remap

- Convert each color to OKLCH. Keep the **hue**, scale chroma by 0.85, and remap **lightness only**:
  backgrounds `L' = 0.16 + (1 − L) × 0.20` and text `L' = 0.70 + (1 − L) × 0.25`.
- **Snap neutrals to tokens:** a near-white canvas → `--surface-default-primary`; light gray panels
  → `--surface-default-secondary`; near-black text → `--content-default-primary`; gray text →
  `--content-default-secondary`. Default blue links → `--content-brand-primary`. This snapping is
  what makes the mail look like part of the app instead of an inverted image.
- **Contrast guard:** after the remap, compute the WCAG contrast of every text color against its
  nearest resolved ancestor background. Nudge L until it is ≥ 4.5:1 (or 3:1 for text ≥ 18 px).
- **Images** are never altered. Transparent PNG/GIF images under 200 px on a flipped background get
  a soft light backing (`--surface-reader-paper`, radius 6, padding 4). Dark-ink logos stay visible.
  The mime comes from the attachment metadata or the proxy response.
- The same input always gives the same output, so the result is cacheable per (message, theme).

### 7.3 Controls

- A per-message toggle in the card header ("Original colors", `Sun` icon), remembered per sender.
- The Settings option "Show rich mail in dark mode" becomes **"Mail appearance: Match app theme
  (recommended) / Original"**. Remove the status line printed under the body.

Tests: table-driven color math (round-trips, the contrast guard always reaches ≥ 4.5), plus
classification of fixture mails (plain Persian reply → Plain; branded newsletter → Light-designed;
dark promo → Dark-designed).

---

## 8. Phase 4: attachments and images

Fixes #2.

- **Inline images** (`cid:`) render in place from `get_attachment_bytes` → `blob:` URL, with a
  skeleton at intrinsic or estimated size so the layout doesn't jump. Inline attachments that the
  body references are **not** listed again as files.
- **Image attachments**, non-inline, appear as a **thumbnail strip/grid**: 96 px tiles with
  `object-fit: cover`, loaded lazily when they come into view. A click opens a **lightbox** with
  zoom, ← → through all images in the thread, Save and Open with.
- **File attachments** get a redesigned `AttachmentTile`:
  - Colored type badges (PDF red, sheets green, docs blue, archives amber, calendar brand).
  - The name is middle-truncated with the extension kept. Size is shown.
  - Primary click opens with the default app. Hover reveals Save and More (Save as…, Copy, Ask AI).
  - A download progress ring appears for large files.
  - Dangerous types keep the existing warning and confirmation.
  - `.ics` opens the meeting card flow.
- **Save all** saves into a chosen folder, and name collisions get ` (2)` suffixes.
- **Placement:** attachments belong to *the message that carries them*. They sit in that message's
  card, under its content, not at the top of the thread. The thread header shows a "3 attachments"
  chip that scrolls to them.
- **Remote images:** the existing banner keeps "Show pictures" / "Always show from {sender}".
  Allowing loads through `load_remote_images` (the proxy). Trust persists per sender. Placeholders
  keep their size so the text doesn't reflow, and they show a small "image" glyph.

Tests: an inline `cid` image renders from bytes (with a mocked command) and is absent from the file
list. The lightbox opens and navigates. Save and Open call the right commands. Dangerous Open needs
confirmation. Remote images stay hidden until allowed, then load through the proxy command only.
Rust tests cover the proxy (rejects non-images, size caps, no cookie or referer headers) and
attachment caching.

---

## 9. Phase 5: thread layout and header UI

Ties everything together, and finishes #4 and #7.

**Thread header** (top of reader): subject (`text-xl`, its own `dir`), category chips, flag, a
participant facepile ("Mehdi, Morteza, Hossein +2"), the message count and the attachment chip.
It sticks, condensed, after scrolling past. The current single-sender block, which wrongly treats
the latest sender as the whole thread's sender, is removed.

**Message card** (each message, including the latest; one consistent component):
- *Collapsed:* avatar 32, name (bold if unread), a one-line summary "to Devops · cc Mehdi +2",
  a unique-text preview, a paperclip if attachments, and the time.
- *Expanded header:* name, then the address in `<bdi dir="ltr">` (mono on hover), and the External
  badge. Below it: "to **Devops**, **Hossein Khoshbin** · cc **me**, MohammadReza Akbari, +2 ⌄".
  The disclosure opens a **details grid** (From, Reply-To, To, Cc, Bcc, Date in Gregorian plus
  Jalali for `fa`, Subject only if it differs from the thread subject, Importance). Each person is a
  `RecipientChip` with its hover card (copy, email, search).
- *Actions per card:* Reply, Reply all and Forward target **this** message, plus More (View
  original, Original colors, Copy text, Print this message).
- *Body:* `MailContent` (unique part), then the quoted-history pill, then the attachments.
- A single-message thread renders the card flat, with no border, so it reads like a classic reader.

**Thread behaviour:** unread messages and the latest are expanded. With > 4 messages, the middle
ones collapse into a "N earlier messages" divider, Gmail-style. Expanding animates the height
(respecting reduced motion). `n`/`p` move between cards, Enter toggles, and Expand all / Collapse
all live in More.

**Other polish:**
- Selection inside content offers the floating "Ask AI" button (DESIGN §7.4.3). That is now possible
  because the content is in the page.
- "View original" opens a dialog with the old sandboxed `MailBodyFrame` and the full sanitized body,
  as an escape hatch when smart rendering misjudges a layout.
- Replace the fixture AI summary with the real agent call, or hide the block until one exists.

Tests: card header shows To/Cc chips from data; "me" substitution works; per-card reply targets that
message; collapse rules; the sticky header appears after scroll. There is also a keyboard navigation
test.

---

## 10. Sequencing, gates and effort

| Phase | Depends on | Size | User-visible result |
|---|---|---|---|
| 0 Data | – | S | To/Cc correct; attachments listed |
| 1 Renderer + fonts + direction + links | 0 (soft), ADR-0008 | M | Native-looking text, correct RTL, links open |
| 2 Splitting + header cards | 0 | M | No repeated history; headers as UI |
| 3 Theme | 1 | M | Mail follows dark/light smartly |
| 4 Attachments + images | 0, 1 | M | Inline images, gallery, open/save |
| 5 Thread layout | 1, 2 | M | Cohesive cards, per-message actions |

Each phase ends with the usual gates: `cargo test --workspace`, UI typecheck and vitest, a debug
build, a relaunch, and a manual check on the live inbox.

Visual checks run against the mock in light and dark at 1100 px and 1500 px widths, plus an RTL UI
locale pass. The mock gains a Persian Outlook-style reply chain fixture modelled on the reported
thread.

## 11. New dependencies (need network; the build is offline today)

- Rust: `tauri-plugin-opener`, `tauri-plugin-dialog` (official Tauri v2 plugins).
- npm: `dompurify` (ships its own types).
- No color, CSS or quote-parsing libraries: those are small and owned, so they stay deterministic
  and tested.

## 12. Risks

- **Newsletter fidelity:** `<style>` blocks are stripped, so class-based layouts lose styling.
  Mitigation: "View original". A later option is to inline `<style>` rules natively before
  sanitizing (e.g. a CSS-inliner crate) when that pass can be sandboxed and bounded.
- **UniqueBody quality varies** for mail from non-Exchange clients. The heuristic fallback and the
  "never hide the only content" guard cover it.
- **Heuristic splits can misfire** on inline replies. The rule is to split to `none` when a quote
  marker is followed by more original text. The fixture corpus guards this.
- **Large threads:** content is rendered only for expanded cards, and the pipeline result is
  memoized per (message, theme, zoom, image permission).
- **WebKitGTK differences:** verify Shadow DOM font fallback and `adoptedStyleSheets`. The plan uses
  a `<style>` element, so there is no dependency on the latter.
