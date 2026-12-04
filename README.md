# AI Mail Agent

A Chrome Manifest V3 extension that adds an AI assistant to the on-prem Outlook Web App at `email.bluteam.ir`.

This build connects to real AI providers and streams chat responses directly in the side panel. Mailbox access, attachments, calendar integration, and agent tools (including write approvals) are not wired yet. The assistant can work with text you paste, but cannot read or modify Outlook.

## What is included

- **Side panel chat** with streaming, Stop, Retry, Markdown, optional provider-supplied reasoning, a model picker, and an estimated context meter. Actual token use and cost are displayed when reported by the provider.
- **OpenRouter** via an API key or browser OAuth (PKCE); **OpenAI-compatible APIs** via an HTTPS or loopback HTTP base URL and optional key; and **Codex** via ChatGPT device authorization with background polling and token refresh.
- **Provider setup** with model discovery, exact model IDs, per-provider profiles, site permissions, disconnect, and a connection test that checks both text and a harmless function call. The test makes real requests and may consume provider allowance. Plain chat does not require function calling.
- **Agent settings** for global instructions, time zone, and calendar and digit preferences. Chat history persists in IndexedDB and can be deleted per conversation or cleared in Settings.
- **English and Persian** UI with RTL layout, Vazirmatn/Inter/JetBrains Mono bundled locally, mixed-direction text handling, and localized dates and numbers through `Intl`.
- **Light, dark, and system themes** using role-based color tokens. The palette is covered by a contrast unit test.

Provider settings, keys and tokens are stored in trusted extension storage, not exposed to the OWA page, and not encrypted at rest. Each chat request sends the current conversation and global instructions to the selected provider. Switching providers does not clear a thread; start a new one if you do not want its previous messages sent to the new provider. To revoke an OpenRouter key at its source, use the OpenRouter dashboard; Disconnect only removes local credentials and unshared site permissions.

## Connect a provider

1. Open the side panel and choose a provider, or open **Extension options → Providers**.
2. Connect with a key or sign in. For local services such as Ollama, enter the API prefix (e.g. `http://127.0.0.1:11434/v1`).
3. Use **Load models**, or enter the exact model ID in the model picker. Save and optionally run **Test connection**, then return to the side panel to chat.

For **Codex**, enable device-code sign-in in your ChatGPT account or workspace first. Approve on OpenAI’s site with the displayed one-time code, then choose and save a model. Codex uses an unofficial backend that may change; its device and streaming contracts are tested offline, but live sign-in and model entitlements depend on your account. OpenRouter and custom endpoints do not depend on that backend.

If Codex authorizes but lists no models, reload the unpacked extension and try **Load models** or **Retry models**. You can also enter the exact ID of a model available in your Codex account. Model discovery is separate from authorization, so an empty catalog does not mean you need to sign in again.

## Local development

Requires Node.js 22.12 or newer and Chrome 127 or newer.

```sh
npm ci
npm run check
```

`npm run check` type-checks, runs the unit tests, and builds the extension into `dist/`. In `chrome://extensions`, turn on **Developer mode**, choose **Load unpacked**, and select `dist/`. Click the toolbar icon to open the side panel, or open **Extension options** from its details page.

For a browser smoke test with a local OpenAI-compatible test server, run `npx playwright install chromium` followed by `npm run test:ai`. To use an existing compatible Chromium build, set `CHROMIUM_EXECUTABLE` to its executable path. The smoke test does not use a mailbox, live provider accounts, or real keys.

`npm run dev` watches both Vite builds. Reload the extension in Chrome after changes; reload the OWA tab too if the content script changes. Use `npm run build` for a clean build.

The design tokens live in [`src/styles/tokens.css`](src/styles/tokens.css), and the UI strings live in [`src/i18n/dictionary.ts`](src/i18n/dictionary.ts).

## OWA protocol evidence

The [first S1 capture](docs/owa-s1-capture.md) and [second capture report](docs/owa-s1-follow-up.md) document observed request formats, response paths, and what still needs a live check. The [sanitized fixtures](tests/fixtures/owa/) are for offline tests, not for replaying requests against OWA.
