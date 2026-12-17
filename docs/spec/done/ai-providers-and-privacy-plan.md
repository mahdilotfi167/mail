# Spec: AI provider connection, Codex browser sign-in, and automatic secret hiding

Status: Codex is implemented as a desktop provider and shows no "experimental"
badge in the UI. Browser callback, device-code fallback, token rotation, catalog
and Responses streaming are covered by local mocks. Live compatibility and
wide-release review are still pending (§8.6) and remain a release gate. Section
1 records the state when this plan was written.

Provider settings UX (supersedes the original form where they differ): there is
no provider display name and no "Use this provider" button. Models load by
themselves once a provider can be reached and are picked from a searchable
dropdown, with a refresh button. An OpenAI-compatible server whose catalog
fails falls back to a typed model ID. Clicking a provider that is authorized
and has a saved model selects it; saving a provider selects it. Each
provider's credentials and model stay saved while another is selected.

Scope: the model layer (`crates/llm`, `crates/sanitize`), the runtime (`crates/app-runtime`), the
Tauri shell (`apps/desktop/src-tauri`) and the UI (`apps/desktop/ui`). The legacy extension
(`legacy/extension/src/providers`, `components/providers`, `components/options`) is the behavior and
UX reference, not code to copy.

Goal, in the product owner's words:

1. Connect **OpenAI Codex**, **OpenRouter** and **any OpenAI-compatible endpoint**, with the same
   functionality and the same UI/UX as the extension.
2. Use a **browser callback** for Codex sign-in, which the extension could not do.
3. **Remove the AI mode selection** (local only / cloud with sanitized / cloud without sanitized).
4. Hide **only secrets and passwords** (and similar) by default. Everything else goes to the model
   unchanged.

---

## 1. What is true today (verified in code)

| Fact | Where |
|---|---|
| The three modes exist **only in the UI**. The native `update_settings` accepts just `theme`, `language`, `calendar`, `digits`, `density` and `readingPane`. `aiMode` and `providers` are rejected with "This setting is not supported by the native preview", and the UI swallows that error. No Rust code reads `aiMode`. Nothing implements "redaction" at all. | `crates/app-runtime/src/settings.rs`, `ui/src/app/settings-context.tsx` |
| The mode appears in: Settings → AI (three cards), onboarding step 4 (three cards), the agent panel header icon, `PrivacyBadge`, the composer badge, the mock API and mock data. | `settings-view.tsx`, `onboarding-view.tsx`, `agent-panel.tsx`, `privacy-badge.tsx`, `composer.tsx`, `api/types.ts` (`aiMode`), `api/mock*.ts` |
| The providers list in Settings is a **fixture** (`prov-cloud` / OpenRouter, `configured: true`). "Test connection" does nothing. | `api/mock-data.ts`, `settings-view.tsx` |
| The only real model is chosen by two **environment variables** (`MAIL_AGENT_LOCAL_MODEL`, `MAIL_AGENT_LOCAL_MODEL_URL`) when the mailbox connects. It is always built as `OpenAiCompatConfig::local` (loopback only). Without them the assistant is "not configured" or the safe fixture model. | `crates/app-runtime/src/lib.rs` (`local_agent_for`, `local_model_config`) |
| The model is fixed for the life of the sign-in: `AgentService` holds one `model: Arc<dyn ChatModel>`. There is a per-thread override map (`demo_models`) but no way to change the default. | `agent_service.rs` (`model`, `model_for`) |
| `crates/llm` speaks only **OpenAI Chat Completions** over SSE. It has `local_only` (loopback IP literal, no proxy) and rejects redirects, credentials in URLs, and remote `http`. It has constructors for OpenRouter, Ollama and LM Studio. There is **no Responses API**, so Codex cannot work yet. | `crates/llm/src/{config,openai_compat}.rs` |
| Secrets go through `SecretStore` (OS keychain). The key docs already name a service `llm/openrouter`. Nothing stores a provider key yet. | `crates/secrets` |
| Preferences live in memory in the runtime (`preferences: Mutex<Value>`, reset to defaults on every start). The UI caches them in `localStorage`. Provider profiles and keys need real persistence. | `lib.rs`, `settings.rs` |
| The agent already wraps tool output in `UNTRUSTED_DATA` markers for prompt-injection defense. That is unrelated to hiding secrets. | `crates/agent/src/tools.rs` |
| `mail-agent-sanitize` already prepares text for the model (`sanitize_text_for_model`: strips invisible and bidi-override characters, normalizes Arabic presentation forms). | `crates/sanitize/src/lib.rs` |
| `tauri-plugin-opener` is installed, and `open_external_url` exists with validation. | `apps/desktop/src-tauri` |

Consequence: removing the three modes loses **no native behavior**. It is a UI and docs cleanup
plus real provider and secret-hiding work.

---

## 2. Decisions

1. **No privacy modes.** One always-available control instead: **"Hide secrets before sending to
   AI"**, on by default (section 4). Where data goes is shown honestly by the provider chip (host
   name), not by a mode.
2. **A provider is a profile**, exactly like the extension: three kinds (`codex`, `openrouter`,
   `custom`), one saved profile per kind, one selected. Local servers (Ollama, LM Studio, vLLM) are
   `custom` with presets. This is what the extension did, so the UX carries over.
3. **Secrets in the keychain, metadata in a file.** API keys and OAuth tokens go to `SecretStore`.
   Non-secret fields (kind, base URL, model ID, display name) go to `providers.json` in the app data
   dir, next to `session.json`. Neither is ever sent to the webview. The UI only gets a display-safe
   status.
4. **The runtime owns every auth flow.** The webview asks to start, polls a status, and opens
   nothing itself. This replaces the extension's background worker.
5. **Codex uses a loopback browser callback first, device code as the fallback**, because the
   official client registers only two redirect ports (section 5).
6. **One shared OAuth module** (`crates/llm/src/auth/`: PKCE, state, loopback listener, token
   refresh single-flight). The Exchange Online spec reuses it. Whoever lands first owns it.
7. **Hot-swappable model.** The agent resolves the model per turn instead of capturing it at
   sign-in.
8. **Hide secrets at one choke point**, a `ChatModel` decorator, so no code path (chat, summaries,
   tool results, titles) can skip it.

---

## 3. Phase 0: remove the modes (small, ships alone)

Do this first. It is independent of everything else and removes a misleading control.

| Change | Files |
|---|---|
| Delete `aiMode` from `Settings`, defaults, mock data, mock API and `onboarding_complete`. | `api/types.ts`, `app/settings-context.tsx`, `api/mock.ts`, `api/mock-data.ts`, `settings.rs` |
| Settings → AI: remove the three cards. Keep Providers (section 6), default model, budget. | `settings-view.tsx` |
| Onboarding: remove step 4 ("Choose how AI works"). Steps go from 5 to 4. Provider setup (old step 5) stays with a Skip link. | `onboarding-view.tsx` |
| Replace `PrivacyBadge` with `ProviderChip`: provider name, model, and a tooltip "Sends to {host}" or "Runs on this computer" (loopback). No colors that imply a mode. | `privacy-badge.tsx`, `agent-panel.tsx`, `composer.tsx` |
| Update the docs: DESIGN §8.4 and the onboarding step list, the Settings → AI row, the ghost-text sentence ("only when the privacy mode allows"); PLAN-platform §7 "Privacy modes" row and open question 5. | `DESIGN.md`, `PLAN-platform.md` |
| Drop the now-dead Persian strings only after the UI no longer uses them. | `i18n/dictionary.ts` |

Keep `local_only` in `crates/llm`. It stays a **per-endpoint safety property** for Ollama and
LM Studio presets (loopback only, no proxy), not a global mode.

Tests: the existing UI and runtime suites must pass with the field removed. Add one onboarding test
for the 4-step flow.

---

## 4. Phase 1: hide secrets automatically

### 4.1 What is hidden

A single, narrow rule set. Names, email addresses, phone numbers, amounts, dates, order numbers and
all prose are **never** touched.

| Category | Matches (examples) | Replacement |
|---|---|---|
| Private keys | `-----BEGIN … PRIVATE KEY-----` through `END` | `[hidden: private key]` |
| Passwords in text | `password: …`, `pwd=…`, `passphrase …`, and the Persian labels `رمز عبور`, `کلمه عبور`, `گذرواژه`, `پسورد` followed by `:` or `=` | the value only: `password: [hidden: password]` |
| API keys and tokens | `sk-…`, `sk-or-v1-…`, `ghp_…`, `github_pat_…`, `xox[baprs]-…`, `AKIA…`, `AIza…`, JWTs (`eyJ….….…`), `Authorization: Bearer …` | `[hidden: token]` |
| Credentials in URLs | `scheme://user:pass@host`, and the **value** of `token=`, `access_token=`, `key=`, `sig=`, `signature=`, `X-Amz-Signature=` in a query string | value replaced, link kept |
| Payment cards | 13 to 19 digits that pass the Luhn check, with spaces or dashes, after Persian and Arabic digits are normalized | `[hidden: card number]` |
| One-time codes | 4 to 8 digits next to `code`, `OTP`, `verification`, `کد تایید`, `رمز یکبار مصرف` | `[hidden: code]` |

Each hidden value gets a stable numbered placeholder inside one request (`[hidden: token #2]`) so
the model can say "the token in the second section". The text is **not restored** in the answer.
Secrets do not come back, and there is nothing to leak through the model's output.

Open question 1 decides whether the card and one-time-code rows are in. The rest are the minimum
that the owner's wording ("secrets, passwords") clearly covers.

### 4.2 Where it runs

- New module `crates/sanitize/src/secrets.rs`. It uses the `regex` crate (linear time, already in
  the lockfile and the offline registry). It runs after the existing `sanitize_text_for_model`
  normalization, so Persian digits and presentation forms are already folded.
- New `RedactingModel<M: ChatModel>` decorator in `crates/llm`. It rewrites the outgoing
  `ChatRequest` (system prompt, every text part of every message, tool-call arguments and tool
  results) and then calls the inner model. `build_agent` wraps whichever model it gets. Chat,
  summaries, titles and tool results all go through `ChatModel::stream`, so nothing bypasses it.
- Local history is **not** rewritten. The user keeps what they typed and read. Because the rewrite
  is deterministic, the same history is hidden the same way on every later turn.
- Applies to **every provider**, including loopback ones. A single rule is easier to explain and to
  test than "everything but local".

### 4.3 Control and feedback

- Settings → AI → **Privacy**: one switch, "Hide secrets before sending to AI", on by default, with
  a short list of what it hides and a link "What is not hidden".
- When something was hidden in a turn, the agent panel shows a quiet line under the message:
  "2 secrets hidden". It never shows the values.
- The audit log records counts per category, never the values (it already forbids bodies and
  addresses).
- If a user asks "what is the Wi-Fi password in that email?", the assistant answers that it was
  hidden, and the user reads it in the message. Open question 2 asks whether to offer "Show to AI
  once".

### 4.4 Tests

- Table-driven positives and **negatives**. Git SHAs, UUIDs, 16-digit numbers that fail Luhn, order
  and invoice numbers, IBAN-like strings (if not in scope), and long hex hashes must not change.
- Persian cases: `رمز عبور: abc123`, digits written in Persian numerals, RTL text around a token.
- Idempotence: running it twice gives the same output. Length cap and a worst-case input run in
  bounded time.
- Decorator test with a recording fake `ChatModel`: assert the inner model **never** sees a seeded
  secret in any message part or tool result, and that the toggle off passes text through unchanged.

---

## 5. Phase 2: provider storage, hot swap and the custom endpoint

### 5.1 Runtime

- `providers.json`: `{ selected, profiles: { codex?, openrouter?, custom? } }` with
  `{ kind, name, baseUrl?, model, preset? }`. No secrets. Written atomically. Validated on load.
- Secret keys: `llm/openrouter / default / api-key`, `llm/custom / default / api-key`,
  `llm/codex / default / session` (JSON: access, refresh, expiry, account id, plan, email).
- `ModelRegistry` in `app-runtime`: builds a `ChatModel` from a profile, wraps it with
  `RedactingModel`, and holds the current one behind an `RwLock`. `AgentService.model` becomes
  `RwLock<Arc<dyn ChatModel>>` with `set_model`. A running turn keeps the `Arc` it started with.
- Custom endpoint validation reuses `OpenAiCompatConfig::endpoint_url`: HTTPS for remote hosts,
  plain `http` only for loopback, no credentials, no fragment. The key is optional, so local servers
  work.
- The environment-variable path stays as a developer override that wins when set.
- New IPC ops (added to `Request` in `lib.rs`, mirrored in the mock):

| Op | Purpose |
|---|---|
| `provider_list` | Display-safe profiles and status (`signed-out`, `pending`, `connected`, `error`, `not-configured`). Never a key or token. |
| `provider_save` | Validate, store the key in the keychain, write the profile. |
| `provider_remove` | Delete the profile and its secrets. Chat history is untouched. |
| `provider_models` | Load the catalog for a profile (section 5.3). |
| `provider_test` | Tiny generation plus a **tool-call probe** (section 5.3). |
| `provider_select` | Make a profile the active one. Hot-swaps the model. |

### 5.2 Preferences must persist

`settings.rs` keeps preferences in memory and rejects unknown fields. This and the keyboard spec both
need a persisted `settings.json` with an extended allowlist. It is a small prerequisite. Whichever
spec lands first does it, and the other reuses it. Provider data does **not** go in that file.

### 5.3 Behavior parity with the extension

Port these rules from `legacy/extension/src/providers/*`:

- **Model catalog:** `GET {base}/models`, normalized to `{ id, name, description, contextWindow,
  tools }`. OpenRouter results are filtered or sorted by `supported_parameters` containing `tools`,
  and a model without tool support shows a warning, because the agent needs tools. The model is
  picked from the catalog; only an OpenAI-compatible server whose catalog fails accepts a typed ID.
  A failed catalog never erases the saved selection.
- **Test connection:** disabled until the form is saved and clean ("Save your changes before
  testing the connection."). It forces a tool call and passes when the model makes it, because
  prose is optional with a forced call. Success text: "Connection works. The model called the
  test tool. You're ready to chat."
- **Transport hardening:** no redirects, no cookies, bounded response sizes and deadlines, and no
  automatic retry of anything that costs money or rotates a token. This already holds in
  `crates/llm`. Apply the same to the new calls.
- Errors are typed codes with fixed messages (`auth`, `catalog`, `network`, `response`,
  `codexEmptyCatalog`, …). Never a response body, key or prompt.

---

## 6. Phase 3: the settings UI (same UX as the extension)

Port `provider-select`, `provider-panel`, `provider-aside`, `model-combobox` and the status pill
into `apps/desktop/ui/src/components/settings/providers/`, using this repo's tokens and primitives
(`Badge`, `Dialog`, `Popover`, `Select`). Do not copy the extension's CSS.

| Piece | Behavior |
|---|---|
| **Provider select** | Group label "Connect your AI". Rows: **OpenAI Codex subscription** ("Authorize your ChatGPT account to use its Codex access. No API key."), **OpenRouter** ("Choose from OpenRouter's model catalog using your own API key."), **OpenAI-compatible** (hosted APIs, Ollama, LM Studio, your own gateway). Each row has an icon tile, a one-line description and a check on the selected one. |
| **Status pill** | `Not connected`, `Awaiting approval`, `Authorized`, `Configured`, `Error`. |
| **Codex card** | States `signed-out → pending → connected / error`. **Signed out:** "Authorize with OpenAI" (opens the browser, section 7). **Pending (browser):** "Finish signing in in your browser", with Cancel. **Pending (device code):** the one-time code with Copy, "Open OpenAI authorization", Check authorization, Cancel. **Connected:** email and plan, "Save settings", Disconnect. |
| **OpenRouter card** | "Sign in with OpenRouter" (OAuth, section 8) above "or connect with a key". Key field with Show/Hide. |
| **Custom card** | Provider base URL ("Include the API prefix, such as `/v1`. We add `/chat/completions`."), optional key, presets row: Ollama, LM Studio, vLLM, Custom. |
| **Model combobox** | Searchable, shows context window and a "no tools" warning, free-text ID allowed, "Load models" and "Retry models". |
| **Actions row** | Primary: "Authorize with OpenAI", "Save settings" or "Save provider", with a "Working…" state. Secondary: "Test connection". Inline notices only, never alerts. |
| **Aside** | "What leaves your computer?": your chat, instructions and the mailbox data the assistant reads go to the selected provider, **with secrets hidden unless you turn that off**. "Start a new chat if you do not want earlier messages sent to a different provider." Provider notes per kind. "Keys and tokens are stored in your operating system's keychain and are never included in exports." |
| **First-run card** | The agent panel shows "Connect your AI" with a button to Settings when no provider is selected. |

Strings ship in English and Persian. Reuse the extension's copy where it still applies (it lives in
`legacy/extension/public/_locales`). Change "browser" and "Chrome local storage" wording.

Tests (Vitest, against the mock API): select each provider, save and test, switch providers without
losing the other's settings, disconnect, the dirty-form rule for Test, the Codex state machine
(including cancel and expiry), and the tool-warning on a model without tools.

---

## 7. Phase 4: OpenRouter sign-in

Same result as the extension (a user-owned API key), now with a real callback.

1. Generate a PKCE verifier and challenge (S256) and a `state`.
2. Bind a one-shot listener on `127.0.0.1:<free port>`.
3. Open `https://openrouter.ai/auth?callback_url=http://localhost:<port>/callback&code_challenge=…&code_challenge_method=S256&key_label=Mail Agent`
   in the system browser. The OpenRouter docs say localhost callbacks work on **any port**.
4. Receive the `code`, verify `state`, then `POST https://openrouter.ai/api/v1/auth/keys` with
   `{ code, code_verifier, code_challenge_method: "S256" }`. The response key goes to the keychain.
5. Headless fallback: omit `callback_url`. OpenRouter shows the code on screen and the user pastes
   it. The code is single-use and expires after 10 minutes.

Revoking the key happens on OpenRouter's dashboard. "Disconnect" only removes the local copy. Say so
in the UI, as the extension did.

---

## 8. Phase 5: Codex browser sign-in

### 8.1 What the official client does (from `openai/codex`, `codex-rs/login/src/server.rs`)

| Item | Value |
|---|---|
| Authorize URL | `https://auth.openai.com/oauth/authorize` |
| Token URL | `https://auth.openai.com/oauth/token` |
| Public client ID | `app_EMoamEEZ73f0CkXaXp7hrann` (the same one the extension uses) |
| Callback path | `/auth/callback` on a **fixed port**: default **1455**, fallback **1457**. The source says the fallback is kept in sync with OpenAI's redirect URI allow-list, so random ports do not work. |
| PKCE | S256, plus a random `state` |
| Scope | `openid profile email offline_access api.connectors.read api.connectors.invoke` |
| Extra query parameters | `id_token_add_organizations=true`, `codex_cli_simplified_flow=true`, `originator=codex_cli_rs` |

Pin these in one `codex/protocol.rs` constants file with a contract test, and **re-read the current
upstream source in the spike before shipping**. The redirect host form (`localhost` or `127.0.0.1`)
must match exactly what is registered. Do not take it from memory or from this document.

### 8.2 Flow

1. Try to bind `127.0.0.1:1455`, then `127.0.0.1:1457`. If both are busy, switch to the **device
   code flow** (section 8.4) and tell the user why.
2. Open the authorize URL with the system browser (`open_external_url`). Also show the URL in the
   panel, with Copy, in case no browser opens.
3. The listener accepts only `GET /auth/callback`, only with a correct `Host` header (blocks DNS
   rebinding), and only once. Any other path gets 404. A wrong or missing `state` gets 400 and does
   **not** consume the flow. A provider `error` is shown to the user.
4. Exchange the code at the token URL, with the PKCE verifier and the exact `redirect_uri`.
5. Show a small static page, "You can close this tab and return to Mail Agent", and close the
   listener. The tokens never appear in a URL, log or webview.
6. Decode the `id_token` claims **for display only** (email, plan, `chatgpt_account_id`). No
   signature check, as in the extension.
7. Overall timeout of 5 minutes. Cancel from the UI closes the listener at once.

### 8.3 Tokens and refresh

- Store `{ access, refresh, expiresAt, accountId, plan, email }` as one keychain item.
- Refresh **5 minutes before expiry**, **single flight** behind one `tokio::sync::Mutex`, because the
  refresh token rotates and a race forces a new sign-in. Persist the new pair **before** using it.
- A 401 gets one forced refresh and one retry. A permanent refusal (`invalid_grant`,
  `refresh_token_expired`, `refresh_token_reused`, `refresh_token_invalidated`, `invalid_token`)
  clears the session and shows "Authorize again". A network failure keeps the session.
- Tokens go **only** to the fixed OpenAI hosts. Never read `~/.codex/auth.json`. Never send these
  tokens to OpenRouter or a custom host.

### 8.4 Device code fallback

Keep the extension's device flow for machines where the ports are busy or no browser is available:
start a device grant, show the user code and `https://auth.openai.com/codex/device`, poll with the
server's interval, then exchange. It needs "device-code login" enabled in the ChatGPT account or
workspace, and the UI says so, as the extension did.

### 8.5 The model: `CodexModel` (Responses API)

The backend is `https://chatgpt.com/backend-api/codex/responses`. It is **not** Chat Completions, so
this is a second `ChatModel` implementation in `crates/llm`.

- Headers: `Authorization: Bearer <access>`, `ChatGPT-Account-Id`, `OpenAI-Beta:
  responses=experimental`, `originator: codex_cli_rs`, `version: <pinned client version>`,
  `Accept: text/event-stream`.
- Body: `store: false`, `stream: true`, system text hoisted into top-level `instructions`, and the
  sampling fields the backend rejects (`temperature`, `top_p`, `max_output_tokens`, …) removed.
- Stream the Responses events (text deltas, reasoning summaries, function-call items and arguments,
  completion and usage) into the existing `ModelEvent` vocabulary. **Parallel tool calls and
  argument fragments must match the conformance suite** (`crates/agent-conformance`).
- Catalog: `GET …/codex/models?client_version=<pinned>`. Hidden models are dropped. The list is
  **not** an entitlement check, and the model ID stays editable.
- Pin the client version (the extension used `0.174.0`) and update it deliberately. A failed or
  empty catalog gives a clear message ("Codex backend changed or your plan lacks this model"), never
  a silent failure.

### 8.6 Live validation (required before non-experimental release)

PLAN-platform R6 already says: if Codex alone fails, keep it out of v1.

| Spike | Prove | Needs |
|---|---|---|
| **C1** | The browser flow completes against the real OpenAI endpoints with our listener, on ports 1455 and 1457. | A ChatGPT account the owner is willing to use. **Ask first.** |
| **C2** | One streamed `responses` call **with a tool definition**, including a parallel tool call, produces valid `ModelEvent`s. This is the unproven part in the extension plan too. | Same account. |
| **C3** | Refresh rotation under two concurrent requests keeps the session. | Mock first, then live. |

Do not run C1 to C3 without the owner's go-ahead. They use a real account and a real subscription.
The experimental build is tested against local HTTP fixtures first (section 9).
Passing those tests does not establish that the real endpoints accept the
client or that a given subscription has access.

The UI no longer labels Codex experimental, but the backend is still unofficial and
ToS-sensitive, as PLAN.md recorded. OpenAI also documents an official "Sign in with ChatGPT" path for open-source apps.
Re-check its current terms before a wide release.

---

## 9. Test strategy

- **Mocks, not live services.** Add `tools/mock-llm` (axum, like `tools/mock-exchange`): a fake
  OpenAI-compatible server, a fake OpenRouter (`/auth/keys`, `/models`), a fake OpenAI auth server
  (authorize, token, device endpoints) and a fake Codex Responses stream. The extension's
  `scripts/test-ai.mjs` is a starting point for fixtures.
- **Rust:** PKCE vectors, the listener (wrong state, wrong path, wrong Host, double callback, port
  busy, timeout, cancel), refresh single-flight under concurrency, secret-hiding corpus, decorator
  tests, `providers.json` validation, and a check that **no secret is ever serialized into an IPC
  response, log line or error string**.
- **UI:** the Vitest cases in section 6, plus a Playwright walk against the mock in light and dark,
  in English and Persian (RTL).
- **Gates** (same as the rest of the repo): `cargo test --locked --workspace -- --test-threads=1`,
  `npm run typecheck -w apps/desktop/ui`, `npm test -w apps/desktop/ui -- --maxWorkers=1`,
  `npm run check:devtools -w apps/desktop`, a debug build, and a manual check against the mock.

---

## 10. Dispatch plan for coding agents

| Agent | Tasks | Depends on | Parallel with |
|---|---|---|---|
| **A. Cleanup** | Phase 0 | – | everything |
| **B. Secret hiding** | Phase 1 (`secrets.rs`, `RedactingModel`, tests) | – | A, C |
| **C. Runtime** | 5.1 and 5.2 (registry, hot swap, `providers.json`, IPC ops, persisted settings) | – | A, B |
| **D. OAuth core** | `crates/llm/src/auth` (PKCE, listener, refresh lock), OpenRouter flow, `tools/mock-llm` | C types | B, E |
| **E. UI** | Phase 3 against the mock API | the IPC contract from C | D |
| **F. Codex** | Spike C1–C3, then 8.2–8.5 | D, owner go-ahead | E |

Contract to agree before starting: the `provider_*` op shapes, the display-safe status type, the
`mailagent://provider-auth` event payload `{ provider, phase, userCode?, expiresAt?, error? }`, and
the placeholder format `[hidden: <category> #n]`.

Suggested merge order: 0 → 1 → 2 → 3 (custom endpoint and OpenRouter key, so the assistant works
with a real model for the first time) → 4 (OpenRouter sign-in) → 5 (Codex).

---

## 11. Risks

| Risk | Mitigation |
|---|---|
| The Codex backend or its client ID rules change. | Isolated in `codex/`, pinned version, contract tests, clear error text, labeled experimental, droppable without touching the other providers. |
| Port 1455 and 1457 are both in use. | Automatic switch to device code, with an explanation. |
| A local malware process or another page calls our listener. | Loopback only, one shot, `state` and `Host` checks, PKCE, 5-minute life, no secrets in the response. |
| Secret hiding misses a secret or hides something harmless. | A published, tested rule list, a visible counter, and a clear "what is not hidden" page. It is a safety net, not a guarantee. |
| The user expects the AI to read a hidden password. | The "hidden" answer is explicit. Open question 2. |
| No keychain on a Linux machine without a Secret Service daemon. | Same failure mode as the Exchange password today: fail closed with a clear message, never write a key to disk in plain text. |
| Settings persistence lands late. | Provider data does not depend on it (own file). Only the secret-hiding toggle does, and it defaults to on. |

---

## 11a. Other specs that still assume privacy modes

Written in parallel, and **not** edited by this spec. Each needs a follow-up edit so that the
three documents agree. This spec wins, because it records the product owner's decision.

| Spec | Lines | What to change |
|---|---|---|
| `ai-feature-plan.md` | 56, 137, 167, 168, 208 | Replace "Privacy modes (Local only / Redacted cloud / Standard)" with the single secrets-hiding switch (section 4). "Remote providers refused" and "features that cannot run in Local only" go away. Keep the per-request "what leaves the machine" log. |
| `agent-architecture-and-memory-plan.md` | 44, 198 | "Unless the person's privacy mode allows it" becomes "unless a provider is configured, with secrets hidden". The embedding-API row no longer depends on a mode. Embeddings go through `RedactingModel`-style hiding too. |
| `learn-command-plan.md` | 7, 99, 231 | `--cloud` no longer needs "Redacted cloud mode". It needs a configured provider and the secrets switch on. |
| `PLAN-platform.md` §7.6 and open question 5, `DESIGN.md` §8.4 and the onboarding list | – | Covered in Phase 0 above. |

---

## 12. Out of scope

- Anthropic, Gemini and Azure providers (a later `custom` preset or a new kind).
- Per-feature model choice and the monthly budget cap (the UI row stays a placeholder).
- Restoring hidden text in answers, name or address masking, and any "send nothing" mode.
- Mobile sign-in. The loopback listener is a desktop mechanism.
- Exporting or syncing provider settings across machines.

## 13. Open questions for the product owner

1. Beyond secrets and passwords, should the first release also hide **payment card numbers** and
   **one-time codes**? (Recommended: yes, both. They are narrow and clearly secrets.) Anything else
   for the "and …": national ID numbers, IBANs?
2. When a hidden value is the answer to the user's question, should we offer "Show to AI once", or
   keep it strictly hidden? (Recommended: strictly hidden for v1.)
3. Is it acceptable to ship Codex as **experimental** while the backend is unofficial?
4. May the Codex spikes C1 to C3 use a real ChatGPT account, and whose?
5. Should the "Hide secrets" switch be visible and changeable, or fixed on? (Recommended: visible,
   with a warning when turned off.)
