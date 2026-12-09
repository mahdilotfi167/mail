# Mail Agent desktop

Tauri v2 + React shell for DESIGN.md phases S–D4. The browser mock is the
development surface; Tauri is only needed for native windows, the tray, the
keyring-backed runtime and packaging.

## Quick start (browser mock)

```sh
cd apps/desktop/ui
npm install
npm run dev:ui          # http://127.0.0.1:5173/?mock=1
```

No mailbox, server or provider is contacted. The mock is deterministic and
synthetic: multiple accounts, ~10,000 conversations, Persian/English mail, a
long thread, a meeting request, attachments, an agent thread with tool lines,
and a pending approval.

`?mock=0` forces the real Tauri bridge; `?mock=1` forces the mock. Without a
parameter the UI chooses the mock when `window.__TAURI_INTERNALS__` is absent.

## Checks

```sh
cd apps/desktop/ui
npm run typecheck
npm run lint:tokens     # role tokens + logical properties (DESIGN.md §16.2)
npm test                # user-flow tests in jsdom
npm run build:ui
npm run test:e2e        # Playwright; needs browser libs (use Docker on a bare host)
```

## Native app

```sh
cd apps/desktop
npm run dev             # tauri dev --features app-runtime
npm run build           # tauri build --features app-runtime
npm run package:linux   # Docker-only deb/AppImage build, no host packages
```

`src-tauri` owns windows, capabilities, the tray and IPC. Every mailbox,
calendar, agent and settings operation is forwarded to
`crates/app-runtime` (`Runtime::open`, `Runtime::dispatch`); **no mailbox logic
lives in `src-tauri`**. The dependency is feature-gated (`app-runtime`) so the
shell can be compiled before a runtime change lands, but packaging enables it.

The approval window is a separate Vite entry (`approval.html`) and capability
(`capabilities/approval.json`). Native commands additionally check the calling
window label. The main window can open or focus the approval window but cannot
decide an approval.

### Production Exchange (preview)

Choose **Production Exchange** and supply the mailbox address, its HTTPS EWS
URL, and the NTLM username. The app reads the password from your OS keychain;
it never asks for it in the webview or reads a repository `.env`. See the
[manual keychain setup](../../docs/d4-exchange-signin-contract.md#credential-source)
for the label and account ID. The endpoint suggestion is not Autodiscover.

### Local assistant (optional)

Production Exchange accounts do not use an AI provider by default. To try a
local OpenAI-compatible server, start the native app with, for example:

```bash
MAIL_AGENT_LOCAL_MODEL='your-installed-model-id' \
MAIL_AGENT_LOCAL_MODEL_URL='http://127.0.0.1:11434/v1' \
mail-agent-desktop
```

Use the model ID shown by your local server, and a model that supports tool
calls for mailbox tools. The URL must use a loopback IP literal. The desktop
does not follow model redirects, use a proxy for this connection, or provide
cloud-provider setup. Enable this only for a trusted local server and model;
the app cannot control what that separate process does with requests. Mock
Exchange continues to use the deterministic assistant fixture.

### Native smoke prerequisites

The runtime uses the OS trust store and keyring. On Linux, native smoke needs a
D-Bus session with a Secret Service (gnome-keyring or equivalent). Use
`npm run smoke:native` after `package:linux`; coordinate with the smoke owner
and the runtime's `connect_mock` flow:

- default endpoint `http://127.0.0.1:8080/EWS/Exchange.asmx`
- the local Exchange mock must run with `--none`

The smoke script currently launches the binary under Xvfb + D-Bus and checks it
stays up; mailbox assertions belong to the smoke subagent once the runtime
implements the operations in `CONTRACT.md`.

## Contract

[`CONTRACT.md`](./CONTRACT.md) is the source of truth for the frontend/native
wire format:

```ts
invoke('mail_command', { request: { op: 'list_conversations', … } })
```

Success resolves to a camelCase JSON object; failure rejects with a readable
string. Dates are ISO UTC and are formatted by the UI through `Intl`. The mock
in `ui/src/api/mock.ts` is the executable reference for every shape.

## Layout

```
apps/desktop/
├─ CONTRACT.md
├─ ui/                  # Vite React app, browser mock, tests, e2e
├─ src-tauri/           # Tauri v2 app, capabilities, tray, IPC forwarding
├─ native/Dockerfile    # Linux packaging toolchain
└─ scripts/             # token check, packaging, native smoke path
```
