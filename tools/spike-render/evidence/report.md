# R2 rendering spike — preliminary report

Generated: 2026-12-08T20:42:42.626Z

> **Status: PRELIMINARY. R2 is not passed.**
>
> These captures use 50 **synthetic** sanitized bilingual fixtures. R2
> requires 50 **real** HTML emails from `dump/` and a comparison with
> Chrome. No `dump/` sample exists in this checkout, so this report only
> proves that the harness runs and gives an early signal.

## Engines

- **chromium**: done, 67 jobs
- **webkitgtk**: done, WebKitGTK 2.54.3, 67 jobs

## Fixtures

- 50 synthetic emails: 20 Persian, 20 English, 10 mixed.
- 30 paper (newsletter, report, technical/code), 20 adaptive (letter, quoted thread).
- 4 fixtures contain a blocked remote image; 28 have attachments.
- Shapes: letter, quoted thread, newsletter, report table, technical/code.

## Layout checks (Chromium)

| job | dir | lang | theme | rows | selected | agent | Inter | Vazirmatn |
|---|---|---|---|---:|---:|---|---|---|
| matrix/en-light-comfortable | ltr | en | light | 50 | 1 | on | yes | no |
| matrix/en-light-compact | ltr | en | light | 50 | 1 | on | yes | no |
| matrix/en-dark-comfortable | ltr | en | dark | 50 | 1 | on | yes | no |
| matrix/en-dark-compact | ltr | en | dark | 50 | 1 | on | yes | no |
| matrix/fa-light-comfortable | rtl | fa | light | 50 | 1 | on | no | yes |
| matrix/fa-light-compact | rtl | fa | light | 50 | 1 | on | no | yes |
| matrix/fa-dark-comfortable | rtl | fa | dark | 50 | 1 | on | no | yes |
| matrix/fa-dark-compact | rtl | fa | dark | 50 | 1 | on | no | yes |

A matrix row with `dir=rtl`, 50 rows, one selected row and the agent
visible is the shell half of the check. Fonts are bundled; Vazirmatn
may read `no` in an all-English document because its `unicode-range`
faces load lazily.

## Pixel comparison (Chromium reference)

### webkitgtk

- 67 pairs; mean 1.56%, median 1.42%, p90 2.19%, max 4.33%.
- Pairs above 1%: 53; above 3%: 5; above 5%: 0.
- Full shell (8): mean 2.93%, max 4.33%.
- Targeted states (2): mean 3.15%, max 3.30%.
- Mail body (50): mean 1.31%, max 2.08%, over 3%: 0.

Pixel ratios include expected rasterizer, font-hinting and anti-aliasing
differences. Treat them as a triage signal, not a pass/fail gate; open
`review.html` and the diff images to judge layout, clipping, bidi and font
fallback problems.

## Worst pairs

| job | engine | ratio | diff |
|---|---|---:|---|
| matrix/en-light-comfortable | webkitgtk | 4.33% | [png](diffs/matrix__en-light-comfortable--chromium-vs-webkitgtk.png) |
| matrix/en-dark-comfortable | webkitgtk | 4.18% | [png](diffs/matrix__en-dark-comfortable--chromium-vs-webkitgtk.png) |
| matrix/en-light-compact | webkitgtk | 3.56% | [png](diffs/matrix__en-light-compact--chromium-vs-webkitgtk.png) |
| matrix/en-dark-compact | webkitgtk | 3.42% | [png](diffs/matrix__en-dark-compact--chromium-vs-webkitgtk.png) |
| state/en-blocked-remote | webkitgtk | 3.30% | [png](diffs/state__en-blocked-remote--chromium-vs-webkitgtk.png) |
| state/fa-mixed-thread | webkitgtk | 2.99% | [png](diffs/state__fa-mixed-thread--chromium-vs-webkitgtk.png) |
| matrix/fa-light-comfortable | webkitgtk | 2.19% | [png](diffs/matrix__fa-light-comfortable--chromium-vs-webkitgtk.png) |
| matrix/fa-dark-comfortable | webkitgtk | 2.14% | [png](diffs/matrix__fa-dark-comfortable--chromium-vs-webkitgtk.png) |
| body/e16-en-adaptive | webkitgtk | 2.08% | [png](diffs/body__e16-en-adaptive--chromium-vs-webkitgtk.png) |
| body/e18-en-adaptive | webkitgtk | 2.00% | [png](diffs/body__e18-en-adaptive--chromium-vs-webkitgtk.png) |
| body/e12-en-adaptive | webkitgtk | 1.98% | [png](diffs/body__e12-en-adaptive--chromium-vs-webkitgtk.png) |
| body/e45-mixed-paper | webkitgtk | 1.86% | [png](diffs/body__e45-mixed-paper--chromium-vs-webkitgtk.png) |
| matrix/fa-light-compact | webkitgtk | 1.86% | [png](diffs/matrix__fa-light-compact--chromium-vs-webkitgtk.png) |
| body/e14-en-adaptive | webkitgtk | 1.82% | [png](diffs/body__e14-en-adaptive--chromium-vs-webkitgtk.png) |
| body/e15-mixed-adaptive | webkitgtk | 1.78% | [png](diffs/body__e15-mixed-adaptive--chromium-vs-webkitgtk.png) |

## What this still needs for R2

1. 50 real HTML emails from `dump/`, sanitized with the production allowlist
   (Rust `ammonia` config), not the JS approximation in this spike.
2. Re-run the same jobs against the real sample.
3. A human side-by-side review of Persian/English mixed threads in Chrome
   and WebKitGTK, especially fonts, bidi ordering and quoted history.
4. The same check at Windows WebView2 and macOS WKWebView before shipping.
