# 0008 — In-app mail rendering in a Shadow DOM

- **Status:** Accepted
- **Date:** 2026-12-09
- **Deciders:** Project owner
- **Related:** [ADR 0002](0002-shell.md) (amends its mail-viewer rule), [ADR 0003](0003-rust-core.md), [DESIGN.md](../../DESIGN.md) §7.4.3, [reader plan](../spec/reader-detail-view-plan.done.md) §2

## Context

The reader originally displayed sanitized mail in an `<iframe sandbox="">`
with a `srcdoc` document and CSP `font-src 'none'`. That gave the strongest
possible isolation, but it also made the reader feel foreign:

- the frame is an opaque origin, so the bundled Inter/Vazirmatn fonts and the
  app's CSS custom properties are unavailable;
- the frame cannot run scripts, so link clicks cannot be intercepted, and
  WebKit blocks parent listeners on sandboxed frames (WebKit bug 218086);
- selection, find-in-page, per-message zoom and "Ask AI on selection" cannot
  work across the frame boundary;
- the frame needs a fixed height, which creates nested scrollbars.

At the same time the product needs hostile mail HTML to be treated as
untrusted input. Any replacement has to keep the defense the iframe provided
and, ideally, add layers that the iframe could not offer.

## Decision

Render sanitized mail into an open **Shadow DOM** inside the reader
(`<mail-content>`). Keep the sandboxed iframe only for the "View original"
escape hatch.

### Threat model (defense in depth)

Removing the iframe does not remove a layer; it replaces the isolation barrier
with five independent controls:

1. **Native allowlist** (`crates/sanitize`, `ammonia`). No scripts, `<style>`,
   forms, frames, SVG, MathML, event handlers, `class` or `id`. URL schemes are
   restricted; `cid:` and remote image sources are rewritten into inert
   `data-cid` / `data-remote-src` attributes. Inline images are limited to
   bounded `data:image/…` sources.
2. **Webview re-sanitization.** DOMPurify runs with the same allowlist before
   parsing into an inert fragment. Style declarations are re-validated
   declaration by declaration.
3. **App CSP.** `script-src 'self'` is unchanged. `img-src` is limited to
   `'self' data: blob:`; no `https:` image can load directly even if markup
   slips through. Remote images arrive as `data:` from the native proxy.
4. **CSS allowlist.** `style` attributes return only through
   `filter_style_properties`, then a value validator rejects `url(`,
   `expression(`, `var(`, `position`, `z-index`, `transform`, `filter`, legacy
   behaviors and unbounded lengths. The host uses
   `contain: content; overflow: clip; position: relative;`, so content cannot
   paint over app chrome (no UI redressing).
5. **Navigation guard.** Every link click is intercepted in the shadow root,
   `preventDefault()`ed, and routed through native commands.
   `open_external_url` re-validates the scheme, credentials and length, and the
   app CSP has no `script-src` exception. The shell currently creates its main
   window from `tauri.conf.json`; when it moves to a programmatic
   `WebviewWindowBuilder`, the documented end state adds an `on_navigation`
   closure that also rejects any non-app URL.

The native sanitizer is the source of truth. The webview pass exists so a
native bug cannot reach the DOM unfiltered.

### Consequences

- Mail gets the app's fonts, theme tokens, direction rules, selection and link
  handling by construction. The reader no longer needs a fixed body height.
- `class` and `id` are still removed, so class-based newsletter layouts lose
  `<style>`-driven styling. "View original" remains the escape hatch.
- The reader must treat the sanitized fragment as untrusted at every pass:
  new attributes (for example `data-cid`) are allowlisted explicitly and
  validated again in the webview.
- The old iframe rule in ADR 0002 is narrowed: a sandboxed iframe without
  scripts is allowed only for "View original", not for the main reader.
- The quote splitter runs on raw HTML before sanitization, because it relies
  on markers (`id="divRplyFwdMsg"`, `class="gmail_quote"`) that sanitization
  removes. It is deterministic and falls back to the full body when unsure.
