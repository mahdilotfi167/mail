# R2 rendering spike — WebKitGTK mail rendering

Standalone spike for **PLAN-platform.md R2**: “Does WebKitGTK render the UI and
real mail correctly?” It is intentionally isolated under `tools/spike-render/`
and changes no extension or root files.

> ## Status: preliminary only — R2 is NOT passed
>
> This checkout has no `dump/` sample, so the spike runs on **50 synthetic,
> sanitized, bilingual fixtures** (20 Persian, 20 English, 10 mixed). That is
> enough to build and exercise the harness, but it is **not** evidence that
> WebKitGTK renders the 50 real emails correctly. R2 stays open until the real
> sample is imported and reviewed (see “What is still missing”).

## Result of the committed preliminary run

See [evidence/README.md](evidence/README.md) for the full note. On 2026-12-09,
the disposable container captured **67 jobs in both engines** (Chromium
156.0.8078.129 and native WebKitGTK 2.54.3):

| Group | Pairs | Mean diff | Max | Over 3% |
|---|---:|---:|---:|---:|
| Full shell (8) | 8 | 2.93% | 4.33% | 4 |
| Targeted states (2) | 2 | 3.15% | 3.30% | 1 |
| Mail body (50) | 50 | 1.31% | 2.08% | 0 |
| Adaptive dark (7) | 7 | 1.33% | 1.69% | 0 |

The shell renders RTL, both themes, both densities, bundled fonts, the sandboxed
body, blocked remote content and paper/adaptive mail. The run also found a real
WebKitGTK difference: a 600 px top-level mail table was not constrained by
`max-width:100%` and clipped in a narrow reader. `src/frame.css` now fits
top-level paper tables; nested tables are untouched. This is still **preliminary**
because the fixtures are synthetic.

## What it does

- Copies the extension's design assets into the spike: role tokens
  (`src/tokens.css`, extended with DESIGN.md §2.3–2.4 and §3.2) and the bundled
  Inter / Vazirmatn / JetBrains Mono WOFF2 files.
- Renders a DESIGN.md-shaped shell: 56 px rail, 240 px folder sidebar, 380 px
  message list, reader, and 400 px agent panel, with light/dark and
  comfortable/compact density.
- Renders mail in a **sandboxed iframe** (`sandbox=""`, no scripts, no forms, no
  same-origin) behind a strict CSP, in the two DESIGN.md §7.4.3 modes:
  - **adaptive**: simple mail follows the theme (including dark mode);
  - **paper**: rich mail always renders on white `surface-reader-paper`.
- Exercises mixed Persian/English direction with `dir`, `unicode-bidi:
  plaintext`, `<bdi>`, ZWNJ, Persian digits and quoted history.
- Captures the same jobs in **Chromium** and in **native WebKitGTK** and writes
  pixel-diff metrics plus a manual-review contact sheet.

## Quick start (browser preview)

Requires Node >= 22 and a machine with working browser libraries.

```bash
cd tools/spike-render
npm install
npm run fixtures        # regenerate synthetic fixtures
npm run serve           # http://127.0.0.1:4173/src/index.html
```

Open, for example:

```
http://127.0.0.1:4173/src/index.html?fixture=e07&lang=fa&theme=dark&density=comfortable&agent=1
http://127.0.0.1:4173/src/body.html?fixture=e17&theme=light&body=paper
```

Query parameters: `fixture` (`e01`–`e50`), `lang` (`en|fa`), `theme`
(`light|dark`), `density` (`comfortable|compact`), `body` (`auto|adaptive|paper`),
`agent` (`1|0`), `controls` (`1|0`), `static` (`1|0`). The dev bar in the
bottom corner changes them live; screenshots use `controls=0&static=1`.

## Evidence run on this host (disposable container)

The host has **no GTK3/WebKitGTK, no DISPLAY, and Playwright's Chromium/WebKit
binaries cannot start** (`libatk-1.0.so.0` and many other libraries are
missing). `sudo` needs a password, so nothing is installed on the host.

Instead, one command builds a disposable Debian trixie container with Chromium,
WebKitGTK 4.1 and Xvfb, captures both engines, and writes the report:

```bash
cd tools/spike-render
npm run evidence
# or: SPIKE_SKIP_BUILD=1 npm run evidence
# partial: SPIKE_ONLY=webkitgtk npm run evidence
```

The container mounts this directory at `/work`; installs and screenshots live
only inside the image and `artifacts/`.

Artifacts after a run:

| Path | Contents |
|---|---|
| `artifacts/chromium/` | Chromium screenshots (`matrix/`, `body/`, `body-dark/`) + `capture.json` |
| `artifacts/webkitgtk/` | Native WebKitGTK snapshots + `capture.json` (engine version, failures) |
| `artifacts/diffs/` | pixel diffs above the noise floor |
| `artifacts/report.md` | summary, metrics, explicit R2 caveat |
| `artifacts/report.json` | machine-readable metrics |
| `artifacts/review.html` | side-by-side contact sheet for manual review |

## Manual checks

1. **Full shell, both themes and directions** — `artifacts/review.html`, the
   `matrix/` and `state/` cards. Look for mirrored rail/sidebar/agent order, the 3 px
   brand selection bar, tabular times, clipped RTL text and font fallback.
2. **Mail bodies** — the remaining cards and `artifacts/webkitgtk/body/`:
   quoted threads, newsletter tables, report tables, code blocks, long
   identifiers, Persian paragraphs with Latin terms.
3. **Blocked remote content** — `e23`, `e24`, `e25`, `e27` (see
   `src/manifest.json`). The reader shows the privacy banner
   and the sanitized body shows a placeholder instead of the remote image.
4. **Paper vs adaptive** — newsletters, reports and code-heavy mail are paper
   (white in dark mode); letters and quoted threads are adaptive and follow the
   theme. One newsletter is captured in dark paper mode.
5. **Fonts** — no network font requests; check `artifacts/*/capture.json` for
   console errors and compare Inter/Vazirmatn glyph shapes in the contact sheet.

## Engine details

- **Chromium**: system `chromium` inside the container, driven by Playwright via
  `CHROMIUM_EXECUTABLE`. This is the “compare with Chrome” side.
- **WebKitGTK**: GTK3 + WebKit2 4.1 (`gir1.2-webkit2-4.1`), rendered under
  Xvfb, captured with `webkit_web_view_get_snapshot()`. The engine version is
  written to `artifacts/webkitgtk/capture.json`.
- Playwright's own WebKit build is supported by `npm run compare` on machines
  with the required libraries, but it is only an approximation of WebKitGTK and
  is **not** used as the native evidence here.

## Deviations from the production design (deliberate, spike-only)

- Plain HTML/CSS/JS instead of React 19 + Tailwind + shadcn; this spike tests
  engines, tokens, fonts and direction, not the app framework.
- No Tauri window. The native route is a minimal GTK/WebKit2 host. Tauri adds
  Rust/IPC/packaging and cannot be built on this host without the same system
  libraries; the rendering question is answered by the same engine.
- The mail iframe has a **fixed height** (`440px` in the shell, `800×900` in
  `body.html`). Production auto-sizes via the `mail://` protocol handler and a
  size message; scripts are forbidden in the frame, so the spike keeps the
  viewport stable for comparison instead.
- Sanitization is a JS allowlist approximation (`sanitize-html` at generation
  time), not the Rust `ammonia` configuration that production will use.
- Fixtures are synthetic and are not seeded from `dump/`.
- At window widths below 1500 px the agent panel is hidden to keep the reader
  above its 420 px minimum; screenshots use 1600×900.

## What is still missing for R2

1. Import 50 **real** HTML emails from `dump/`, sanitize them with the production
   allowlist, and replace the synthetic fixture set.
2. Re-run `npm run evidence` on that sample.
3. Review Persian/English mixed threads, fonts, bidi and quoted history side by
   side in Chromium and WebKitGTK. Pixel ratios alone are not a pass condition.
4. Repeat the visual check in WebView2 (Windows) and WKWebView (macOS) before
   relying on the shell decision.
5. Add the screenshot suite to CI once real fixtures and a Linux runner with
   WebKitGTK exist.

## Checks

```bash
npm run check     # fixture count, ids, sanitizer allowlist, no remote images
npm run fixtures  # regenerate fixtures.js + manifest.json deterministically
npm run jobs      # regenerate the 67-job matrix (8 shell + 2 states + 50 body + 7 dark)
```

`src/fixtures.js` and `src/manifest.json` are generated and checked in so the
harness works without running the generator; `artifacts/` and `node_modules/`
are ignored.

## Provenance

- Tokens: `src/styles/tokens.css` (extension) + DESIGN.md §2.3–2.4, §3.2.
- Fonts: `src/styles/fonts/` (extension), licenses copied alongside the WOFF2
  files under `assets/fonts/`.
- Direction helper ported from `src/i18n/direction.ts`.
- Fixture content is original synthetic text; no mailbox data is included.
