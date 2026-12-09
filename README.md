# AI Mail Agent

A Chrome Manifest V3 extension that adds an AI assistant to your configured Outlook Web App server. There is no default server.

The side panel can use the existing signed-in Outlook tab to list folders and messages, read mail, and save new drafts. It does not collect your Outlook password or pass the session cookie to the AI provider. Exchange is currently unreachable; this integration was tested offline, not against the live mailbox.

## What is included

- **Side panel chat** with streaming, Stop, Retry, Markdown, optional provider-supplied reasoning, a model picker, and an estimated context meter. Actual token use and cost are displayed when reported by the provider.
- **OpenRouter** via an API key or browser OAuth (PKCE); **OpenAI-compatible APIs** via an HTTPS or loopback HTTP base URL and optional key; and **Codex** via ChatGPT device authorization with background polling and token refresh.
- **Provider setup** with model discovery, exact model IDs, per-provider profiles, site permissions, disconnect, and a connection test that checks both text and a harmless function call. The test makes real requests and may consume provider allowance. Plain chat does not require function calling.
- **Agent settings** for global instructions, time zone, and calendar and digit preferences. Chat history persists in IndexedDB and can be deleted per conversation or cleared in Settings.
- **English and Persian** UI with RTL layout, Vazirmatn/Inter/JetBrains Mono bundled locally, mixed-direction text handling, and localized dates and numbers through `Intl`.
- **Light, dark, and system themes** using role-based color tokens. The palette is covered by a contrast unit test.

Provider settings, keys and tokens are stored in trusted extension storage, not exposed to the OWA page, and not encrypted at rest. The selected provider receives your chat, global instructions, and mailbox data the assistant reads during the turn. Chat history, including tool results, is stored locally. Switching providers does not clear a thread; start a new one if you do not want its previous messages or replies sent to the new provider. To revoke an OpenRouter key at its source, use the OpenRouter dashboard; Disconnect only removes local credentials and unshared site permissions.

Follow-up requests include completed tool calls and results from recent turns for the same provider endpoint and confirmed mailbox. History from before this feature stays visible locally, but its raw tool results are not forwarded because their source cannot be verified. Older turns can fall outside the model's context without being deleted from chat history. Historical results cannot authorize new writes.

## Connect your mailbox

1. In **Extension options → Exchange**, save your server URL (for example `https://email.bluteam.ir`) and allow Chrome site access. The assistant requires this setup. Both HTTP and HTTPS are accepted; use HTTPS when available to protect your session and mail in transit.
2. Click **Open Outlook**, sign in normally, and keep the tab open in any Chrome window in the same profile. Click **Check Outlook connection** in the side panel or Options. If there are several matching tabs, the extension uses the most recently used one.
3. Ask the assistant to list folders or read a message. Drafts are saved only after you approve. A draft approval does **not** authorize sending it.
4. All mailbox tools are available by default, including indexed search, calendar, contacts, plain-text attachments, and automatic replies. Use a test mailbox first for operations not yet verified on your Exchange server. Every write still needs explicit approval. There is no permanent delete.

An approval is tied to the exact action and configured server, Outlook tab and session. Changing servers, reloading the Outlook tab, signing out, or waiting 15 minutes invalidates the approval. If Outlook cannot confirm a write, check the mailbox before trying again; the extension does not retry the write.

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

`npm run check` type-checks, runs the unit tests, and builds the extension into `legacy/extension/dist/`. In `chrome://extensions`, turn on **Developer mode**, choose **Load unpacked**, and select `legacy/extension/dist/`. Click the toolbar icon to open the side panel, or open **Extension options** from its details page.

For a browser smoke test with a local OpenAI-compatible test server and mocked Outlook traffic, run `npx playwright install chromium` followed by `npm run test:ai`. To use an existing compatible Chromium build, set `CHROMIUM_EXECUTABLE` to its executable path. The smoke test uses no real mailbox, provider account, or keys.

To try the agent against a private mailbox export without Exchange, run `npm run mock:owa`, then set the printed URL (normally `http://127.0.0.1:8787`) in **Options → Exchange** in your normal Chrome. The mock runs on loopback only; writes are lost on restart and do not modify `dump/`. See [Offline Outlook sandbox](docs/owa-mock.md).

`npm run dev` watches both Vite builds. Reload the extension in Chrome after changes. Use `npm run build` for a clean build.

The design tokens live in [`legacy/extension/src/styles/tokens.css`](legacy/extension/src/styles/tokens.css), and the UI strings live in [`legacy/extension/src/i18n/dictionary.ts`](legacy/extension/src/i18n/dictionary.ts).

## OWA protocol evidence

The [first S1 capture](docs/owa-s1-capture.md) and [second capture report](docs/owa-s1-follow-up.md) document observed request formats, response paths, and what still needs a live check. The [sanitized fixtures](legacy/extension/tests/fixtures/owa/) are for offline tests, not for replaying requests against OWA.

See [mailbox integration and live verification](docs/owa-mailbox-integration.md) for what is implemented, what was inferred, and what to verify when Exchange is reachable.
