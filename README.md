# AI Mail Agent

A Chrome Manifest V3 extension that adds an AI assistant to the on-prem Outlook Web App at `email.bluteam.ir`.

This build implements the **UI and UX layer** with mocked provider and mailbox behavior. The OWA bridge, AI provider calls, and write actions are not wired yet. Every interaction — provider authorization, model loading, test connection, approvals, history, language, and theme — is simulated locally so the flows can be reviewed end to end.

## What is included

- **Side panel chat** with an empty state, quick actions, streaming replies, reasoning, tool activity traces, human approval cards, mail reference chips, a context meter, model picker, history drawer, and an OWA session indicator.
- **Codex device-code flow** as a realistic mock: pending card with one-time code and copy action, expiry, check/cancel, connected account, and error states.
- **OpenRouter and custom OpenAI-compatible** setup forms with key visibility, model combobox, catalog loading, site-access copy, save, test, and disconnect.
- **Agent settings** for instructions, time zone, calendar/digits preferences, approval policy, and maximum steps.
- **Data and privacy** disclosure, local chat-history counts, and a clear-history flow.
- **English and Persian** UI with RTL layout, Vazirmatn/Inter/JetBrains Mono bundled locally, mixed-direction text handling, and localized dates and numbers through `Intl`.
- **Light, dark, and system themes** using role-based color tokens. The palette is covered by a contrast unit test.

All state is stored in the extension page's `localStorage` for this preview. The real implementation will move settings to `chrome.storage.local` and chat threads to IndexedDB.

## Local development

Requires Node.js 22.12 or newer and Chrome 127 or newer.

```sh
npm ci
npm run check
```

`npm run check` type-checks, runs the unit tests, and builds the extension into `dist/`. In `chrome://extensions`, turn on **Developer mode**, choose **Load unpacked**, and select `dist/`. Click the toolbar icon to open the side panel, or open **Extension options** from its details page.

`npm run dev` watches both Vite builds. Reload the extension in Chrome after changes; reload the OWA tab too if the content script changes. Use `npm run build` for a clean build.

The design tokens live in [`src/styles/tokens.css`](src/styles/tokens.css), and the UI strings live in [`src/i18n/dictionary.ts`](src/i18n/dictionary.ts).

## OWA protocol evidence

The [first S1 capture](docs/owa-s1-capture.md) and [second capture report](docs/owa-s1-follow-up.md) document observed request formats, response paths, and what still needs a live check. The [sanitized fixtures](tests/fixtures/owa/) are for offline tests, not for replaying requests against OWA.
