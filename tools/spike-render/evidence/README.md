# R2 evidence — preliminary WebKitGTK run (2026-12-09)

> **R2 is not passed.** This run used 50 **synthetic** sanitized bilingual
> fixtures. PLAN-platform R2 requires 50 real HTML emails from `dump/`, and this
> checkout has none. The evidence below proves that the harness works and gives
> an early engine comparison; it must be repeated with the real sample.

## Run

| | |
|---|---|
| Host | Debian 13 (trixie), no GTK/WebKitGTK, no DISPLAY, no sudo |
| Native engine | WebKitGTK **2.54.3** (GTK 3.24.49), Xvfb in a disposable container |
| Chrome side | Debian Chromium **156.0.8078.129**, Playwright driver |
| Containers | `spike-render-tools:trixie` (Debian trixie slim, 444 MB) |
| Command | `cd tools/spike-render && npm run evidence` |
| Capture size | 67 jobs × 2 engines = **134 screenshots**, all captured (67/67 each) |
| Fixtures | 50 synthetic: 20 Persian, 20 English, 10 mixed; 30 paper, 20 adaptive |

The host itself cannot start Playwright's Chromium or WebKit builds, and cannot
build Tauri/WebKitGTK, because system libraries are missing. The container is the
supported route here and installs nothing on the host.

## Results

| Group | Pairs | Mean diff | Median | Max | Over 3% |
|---|---:|---:|---:|---:|---:|
| Full shell (`matrix`, 8) | 8 | 2.93% | — | 4.33% | 4 |
| Targeted states (2) | 2 | 3.15% | — | 3.30% | 1 |
| Mail body (50) | 50 | 1.31% | — | 2.08% | **0** |
| Adaptive dark sample (7) | 7 | 1.33% | — | 1.69% | **0** |
| Overall | 67 | 1.56% | 1.42% | 4.33% | 5 |

The shell diffs concentrate in text anti-aliasing and line-break positions, not
in structure: the diff image shows the same panels, widths and positions. The
body diffs are lower because text dominates and layout is simple. Ratios are
triage signals, not a pass/fail gate.

Layout checks read from Chromium: all eight matrix jobs have
`dir=rtl`/`lang=fa` for Persian, 50 rows, one selected row, the agent panel
visible, and the matching bundled font (Inter in English, Vazirmatn in Persian).

## Findings

1. **WebKitGTK renders the shell and mail correctly at this level.** RTL mirror,
   light/dark, comfortable/compact, bundled fonts, sandboxed body, blocked remote
   content and paper/adaptive mail all rendered. No blank frames, fallback fonts
   or broken bidi order were observed.
2. **Real engine difference found and worked around:** a top-level mail table
   with `width:600px; max-width:100%` is shrunk to the reader width by Chromium
   but keeps 600 px in WebKitGTK, clipping its right edge in a 420–520 px reader.
   `src/frame.css` now fits top-level paper-mode tables (`width:100%`, cap 600 px,
   fixed layout) and the newsletter title wraps identically in both engines.
   Nested tables are untouched. This is the kind of difference R2 is meant to
   catch; the workaround needs checking against real mail.
3. **Sanitizer configuration matters:** the first run dropped `bgcolor` on the
   newsletter's call-to-action cell, leaving white text on white paper. The
   fixture sanitizer now keeps `bgcolor`. This was a fixture/sanitizer bug, not
   an engine bug, but it shows why the production Rust allowlist must be tested
   against real mail.
4. **Fonts:** Inter and Vazirmatn load from bundled WOFF2 files inside the
   sandboxed iframe (the spike host must send CORS for the opaque-origin iframe;
   production serves these through `mail://`). No remote font request was made.
5. **Minor differences remaining:** WebKitGTK paints slightly different text
   metrics and a visible thin scrollbar where Chromium uses overlays; both are
   cosmetic at this stage.
6. **Signature/contact lines in Persian mail** sit at the inline-start of their
   line when they start with Latin text. Both engines agree. This is normal bidi
   behaviour but should be reviewed on real Persian signatures.

## What is still missing (R2 blockers)

- **No real sample.** 50 real HTML emails from `dump/` are required, sanitized
  with the production Rust `ammonia` config, not the JS approximation used here.
- **No Tauri window.** The native route is a minimal GTK3/WebKit2 host, not
  Tauri. Tauri needs the same WebKitGTK plus Rust packaging; the rendering engine
  is the same, but window chrome, CSP wiring and the `mail://` protocol are not
  covered.
- **Fixed body height.** The body iframe is 440 px in the shell and 800×900 in
  `body.html`; production auto-sizes through the protocol handler.
- **One platform.** Windows WebView2 and macOS WKWebView are untouched.
- **No screen reader, keyboard, axe or visual-regression baselines.** This spike
  covers rendering, not the whole DESIGN.md §17 checklist.

## Files

- `screenshots/matrix-*-chromium.png`, `*-webkitgtk.png` — full shell, English
  light and Persian dark.
- `screenshots/state-en-blocked-remote-*.png` — privacy banner and sanitized
  remote-image placeholder.
- `screenshots/state-fa-mixed-thread-webkitgtk.png` — RTL shell with a
  mixed-direction thread and quoted English history.
- `screenshots/body-dark-e01-fa-webkitgtk.png` — adaptive Persian mail in dark
  mode.
- `screenshots/body-e21-fa-paper-webkitgtk.png` — rich paper newsletter with
  inline image and CTA.
- `screenshots/diff-matrix-en-light-comfortable.png` — worst pixel diff.
- `capture-chromium.json`, `capture-webkitgtk.json` — per-job status, layout
  checks and the native engine version.
- `report.md` — generated report with the same caveat.

Full output (all 134 screenshots, diff images, `review.html`) is in
`tools/spike-render/artifacts/` and is gitignored.

## Re-running

```bash
cd tools/spike-render
npm install
npm run check
npm run evidence              # build + capture both engines + report
SPIKE_SKIP_BUILD=1 npm run evidence
```

For a browser preview on a normal host:

```bash
npm run serve
# http://127.0.0.1:4173/src/index.html?fixture=e07&lang=fa&theme=dark
```
