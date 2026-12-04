# AI Mail Agent

Chrome Manifest V3 extension scaffold. The side panel and Options page are placeholders, and the OWA content script is inert. Nothing connects to a mailbox or AI provider yet.

## Local development

Requires Node.js 22.12 or newer and Chrome 127 or newer.

```sh
npm ci
npm run check
```

`npm run check` type-checks, runs the unit tests, and builds the extension into `dist/`. In `chrome://extensions`, turn on **Developer mode**, choose **Load unpacked**, and select `dist/`. Click the extension's toolbar icon to open the side panel, or open **Extension options** from its details page.

`npm run dev` watches both Vite builds. Reload the extension in Chrome after changes; reload the OWA tab as well if the content script changes. Use `npm run build` for a clean build.

## OWA protocol evidence

The [S1 capture report](docs/owa-s1-capture.md) documents the observed request formats, response paths, and what still needs a live check. The [sanitized fixtures](tests/fixtures/owa/2026-12-04T15-26-07-754Z/) are for offline tests, not for replaying requests against OWA.
