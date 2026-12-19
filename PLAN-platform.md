# Plan: Mail Agent platform — Tauri apps on a Rust core

This plan follows [PLAN.md](PLAN.md), which covers the Chrome extension. The goal now is a family of **standalone Exchange clients**, desktop first, then mobile. Each client talks to Exchange directly over **EWS**, keeps a local mailbox store, and includes a built-in AI agent that keeps working when no window is open.

**Decision:** **Tauri v2** shells on a shared **Rust core**. Rust owns networking (including NTLM), credentials, EWS, sync, storage, search, the agent loop, and MCP. The webview is only a UI. Code reuse from the extension is **not** a goal; the extension is treated as a reference for behavior, safety rules, and protocol evidence.

> Status: proposal. Items marked **Spike** are unverified and must pass before the dependent phase starts. Defaults in brackets in §14 apply unless changed.
>
> **UI and visual design:** [DESIGN.md](DESIGN.md) is the specification for every screen, component, token, state and interaction. Coding agents implement the UI from it.

---

## 1. Why this architecture

| Requirement | How Tauri + Rust core meets it |
|---|---|
| Multi-platform, desktop first, mobile later | Tauri v2 builds Linux, Windows, macOS, Android and iOS from one project. A Rust core compiles into the app on every platform. Child processes (sidecars) are not an option on iOS, so a Node or Bun helper is ruled out. |
| EWS from an app | Exchange sends no CORS headers, so the webview cannot call EWS. All traffic must go through Rust anyway. |
| NTLM / Kerberos on-prem | `sspi-rs` (Devolutions) implements NTLM, Kerberos and Negotiate, and uses native SSPI on Windows. Rust owns the HTTP connection, so it can keep the authenticated connection alive. **Spike R1.** |
| Agent and sync without a window | They run as Tokio tasks in the core, not in the webview. |
| Secrets never in JavaScript | Exchange credentials and provider keys stay in Rust. The webview only sees results it is allowed to see. |
| CLI and MCP server | The same core ships as a single small binary with nothing else to install. |
| Small, always-on app | Installers are about 10 MB, with lower idle memory than Chromium-based shells. |

**Accepted costs:**
- **The agent loop is ours.** No Rust library matches the AI SDK. We use a library (Rig) only for provider clients and streaming, and write the loop, approvals and saved state ourselves (§7).
- **Weaker document extraction** for PDF and Office files in Rust (§7.7).
- **Three webview engines:** WebKitGTK on Linux, WebView2 (Chromium) on Windows, and WKWebView on macOS and iOS. Persian/RTL text and mail HTML need testing on each. **Spike R2.**
- **The team needs Rust skills**, and compile times are longer.

**Fallback:** if R1 (NTLM) or R2 (WebKitGTK rendering) fails, use Electron with a TypeScript core. The earlier comparison is recorded in `docs/adr/0002-shell.md`.

**EWS remains valid on-prem.** Microsoft is retiring EWS only in Exchange Online, with phased blocking from October 2026 and full shutdown on April 1, 2027. EWS stays supported on Exchange Server 2016, 2019 and Subscription Edition. Exchange Online would need a **Microsoft Graph** backend behind the same core interface; that comes later and is optional.

---

## 2. What we keep from the extension

Code is not ported. These are carried over as **specifications and evidence**:

| From | Carried over as |
|---|---|
| `src/owa/protocol.ts` (22 operations, zod schemas, write list, error codes) | The **operation catalog** spec: names, inputs, limits, and which operations are writes. Re-expressed as Rust types with `serde` + JSON Schema (`schemars`) for the model's tool definitions. |
| `src/agent/chat.ts`, `mailbox-tools.ts`, `history.ts` | Agent behavior: system prompt rules, the untrusted-data wrapper, single-use approval tickets bound to change keys, no automatic write retries, tool-history scoping, and context compaction. |
| `src/providers/*` | Provider behaviors to reimplement: OpenRouter (key + PKCE), OpenAI-compatible, and Codex device-code (experimental), plus catalog normalization rules. |
| `src/styles/tokens.css`, `src/i18n/*`, contrast test | Design tokens, the en/fa dictionary, RTL and direction rules, Jalali formatting. These can be copied into the new frontend. |
| `scripts/owa-mock/*`, `dump/` | The mock Exchange server is rebuilt to speak **EWS SOAP**. The export (3,195 mail items and 522 events from `email.bluteam.ir/EWS/Exchange.asmx` over **NTLM**, build `15.2.2562.57`) is the seed data and benchmark set. Its search normalization (Persian/Arabic letters, digits, ZWNJ) is ported to Rust. |
| `docs/owa-*`, `tests/fixtures/owa` | Historical protocol evidence. New EWS fixtures are captured separately. |

The extension stays in its current state as the lightweight "OWA companion" and is maintained only for fixes (§11, phase E).

---

## 3. Platform matrix

| Target | Shell | Notes | Priority |
|---|---|---|---|
| **Linux desktop** | Tauri (WebKitGTK) | Owner's machine; first to ship | **P0** |
| **Windows desktop** | Tauri (WebView2) | Likely corporate users; native SSPI for integrated login | **P0** (from D2) |
| macOS desktop | Tauri (WKWebView) | Signing and notarization in D7 | P1 |
| CLI + MCP server | Plain Rust binary on the core | Comes almost free once the core exists | P1 |
| Android, iOS | Tauri mobile | Background work is limited by each OS (§6.6) | P2 |
| Self-hosted relay | Rust server on the core (`axum`) | For push to mobile and shared automations | P3, optional |

---

## 4. Technology choices

| Concern | Choice | Notes |
|---|---|---|
| Shell | **Tauri v2** (pinned), official plugins: `updater`, `notification`, `deep-link`, `single-instance`, `window-state`, `autostart`, `opener`, `log` | Tray through Tauri's built-in tray API |
| Async runtime | **Tokio** | Tauri already uses it |
| HTTP | **reqwest** with `rustls` + `rustls-platform-verifier` (OS trust store), a custom auth layer for NTLM/Negotiate, and system proxy and PAC support | Corporate CAs come from the OS store; per-account pinned CA optional |
| NTLM / Kerberos | **`sspi-rs`** | Native SSPI on Windows enables single sign-on without a stored password. **Spike R1** |
| XML / SOAP | **`quick-xml`** with `serde`, hand-written request builders, and response parsing limited to known elements | Size limits; no DTD or entity expansion |
| Storage | **SQLite via `rusqlite`** (bundled, FTS5 enabled), `refinery` migrations, optional `sqlite-vec` for semantic search | One database per account |
| Encryption at rest | **SQLCipher** (`rusqlite` `bundled-sqlcipher`), with the key stored in the OS keychain | **Spike R3**: check builds on all platforms, including mobile |
| Secrets | **`keyring`** crate (Secret Service on Linux, Credential Manager on Windows, Keychain on macOS and iOS), Android Keystore through a small mobile plugin | On Linux without a keyring, fall back to a passphrase vault and warn the user |
| HTML sanitization | **`ammonia`** in Rust, plus a strict CSP in the viewer iframe | Mail is sanitized before it reaches the webview |
| LLM providers (**buy**) | **Rig (`rig-core`) model layer only**: provider clients and single-call streaming (`model.stream(CompletionRequest)`), wrapped behind our own `ChatModel` trait. Rig's `Agent` / `AgentRun` is **not** used | Rig covers OpenAI Chat Completions and Responses, custom base URLs (Ollama, LM Studio, vLLM), Anthropic, OpenRouter and more, and streams text, reasoning, tool-call argument fragments and usage. It is pre-1.0 and changes often, so pin the exact version and keep it behind the trait. **Fallback:** `genai`, using the same trait |
| Agent loop (**build**) | Our own loop in `crates/agent-engine-native`, behind the engine-neutral `AgentEngine` trait (§7.1) so that it can be replaced later | Approvals, permits, policies, the untrusted-data wrapper, compaction, budgets and the audit log are product logic and security guarantees. Saved runs use our own SQLite schema, never a library's serialization format |
| MCP | **`rmcp`** (official Rust SDK), client and server, stdio and streamable HTTP | |
| Documents | `pdf-extract`/`lopdf` (PDF text), `calamine` (XLSX/ODS), `docx-rs` or a small zip+XML reader (DOCX), `mail-parser` (MIME and `.eml`) | Size and time caps on every extraction (§7.7) |
| Embeddings | Provider embeddings, or local ones through `fastembed`/ONNX (desktop only) | Optional; used by "Ask your mailbox" |
| Type bridge | **`tauri-specta`** + `specta` to generate TypeScript types and command bindings from Rust | One source of truth for IPC; check the version is compatible with the pinned Tauri |
| Frontend | **React 19 + TypeScript + Vite + Tailwind v4 + shadcn** (Radix variant), TanStack Router, Query and Virtual | Familiar stack; tokens, fonts and the en/fa dictionary copied from the extension. Layout, components, tokens and states are specified in [DESIGN.md](DESIGN.md) |
| Composer | **TipTap** (ProseMirror) | Per-paragraph RTL; produces HTML for EWS |
| Logging and errors | `tracing` + `tracing-subscriber`, `thiserror` in libraries, `anyhow` only in binaries | Mail content is never logged |
| Tests | `cargo test`, `insta` snapshots, `wiremock` for HTTP, `proptest` for sync, Vitest for UI logic, WebDriver (`tauri-driver`) E2E on Linux and Windows | macOS has no WebDriver support for WKWebView; use Rust-level tests there |

---

## 5. Architecture

### 5.1 Layers

```
┌──────────────────────── Tauri app (desktop / mobile) ────────────────────────┐
│ Webview (React)  — UI only. No secrets, no network to Exchange or providers.  │
│   mail · calendar · people · agent panel · settings · approval sheets         │
│   mail bodies in a sandboxed iframe served by a custom protocol (mail://)     │
├───────────────▲──────────────────────────────────────────────────────────────┤
│               │ commands (request/response) + Channels (streams) + events     │
│               │ generated TS bindings (tauri-specta); capabilities per window │
├───────────────┴──────────────────────────────────────────────────────────────┤
│ app crate (src-tauri): commands, tray, windows, deep links, notifications,    │
│   approval broker UI wiring, platform glue (keychain, background, updater)    │
├──────────────────────────────────────────────────────────────────────────────┤
│ core crates (no Tauri dependency)                                             │
│   mailbox ── ews (SOAP, autodiscover, auth) ── graph (later)                  │
│   store (SQLite, FTS5, vectors, migrations)   sync (engine, outbox, push)     │
│   agent (loop, tools, approvals, policies, automations, memory)              │
│   llm (providers, streaming, tool calls)       mcp (client + server)          │
│   docs (extraction)   secrets (trait)   net (HTTP + auth + proxy + TLS)       │
└──────────────────────────────────────────────────────────────────────────────┘
          ▲ the same core crates are used by apps/cli (CLI + MCP server) and the optional relay
```

**Rules**
- Core crates **must not** depend on `tauri`. The platform supplies secrets, notifications, paths and the clock through traits. This keeps the CLI, relay and tests simple.
- The webview never receives credentials, provider keys, or raw EWS XML. It receives normalized data (`MailSummary`, sanitized `MailBody`, and so on).
- Every command checks its input with `serde` types and validation. Capabilities allow each window only the commands it needs. For example, the mail-viewer iframe gets **none**.

### 5.2 The mailbox interface

```rust
#[async_trait]
pub trait Mailbox: Send + Sync {
    fn account_id(&self) -> &AccountId;
    fn capabilities(&self) -> &Capabilities; // server search, incremental sync, push, rules, delegates...
    async fn read(&self, op: ReadOp, ctx: &OpCtx) -> Result<ReadResult, MailError>;
    async fn prepare(&self, op: &WriteOp, ctx: &OpCtx) -> Result<Review, MailError>; // re-reads change keys, builds the review
    async fn write(&self, op: WriteOp, permit: Permit, ctx: &OpCtx) -> Result<WriteResult, MailError>;
}
```

- `ReadOp` and `WriteOp` are enums generated from the operation catalog (§2). `write` cannot be called without a `Permit`, so the type system blocks unapproved writes.
- A `Permit` is single-use. It is bound to the account, operation, a hash of the input, the change keys and an expiry, and is issued only by the approval broker (§8).
- Reads go through a local-first layer. It answers from the store when the data is fresh enough and calls EWS when it isn't, then writes the result back to the store.

### 5.3 Inside the app

- **One core runtime per app**, started in Tauri's `setup` and stored in managed state. It holds the account registry, sync workers, the agent scheduler and the MCP server.
- **Streaming to the UI:** agent output, sync progress and search results use **Tauri Channels**, which are ordered and designed for high throughput. Global notices such as "new mail" or "approval requested" use events.
- **Mail viewer:** a custom URI scheme (`mail://<account>/<item>/body`) serves sanitized HTML with a strict CSP (`default-src 'none'; img-src mail: data:; style-src 'unsafe-inline'`). It is shown in an `<iframe sandbox>` without scripts. Remote images go through `mail://proxy/...` only after the user allows them, and the proxy strips cookies and referrers.
- **Isolation pattern:** Tauri's isolation pattern is enabled, so an isolation script checks every IPC message from the main frontend.

---

## 6. Exchange integration (EWS)

### 6.1 Client

- `Envelope::new(op).version(v).time_zone(tz).impersonate(None)` builds the SOAP envelope with `t:RequestServerVersion` (detected from `ServerVersionInfo`; default `Exchange2016`) and `t:TimeZoneContext`.
- One module per operation in `crates/ews/src/ops/`, each with a request builder, a response parser, limits, and fixtures.
- **Parsing:** streaming `quick-xml`, keeping only allowlisted elements. Response size is capped by both byte count and item count.
- **Errors:** map `ResponseClass` / `ResponseCode` (such as `ErrorServerBusy` with `BackOffMilliseconds`, `ErrorInvalidSyncStateData`, `ErrorItemNotFound`, `ErrorIrresolvableConflict`, `ErrorChangeKeyRequiredForWriteOperations`) and HTTP 401/403/440/5xx to one `MailError` enum. **Never retry a write automatically.**
- **Throttling:** at most 3 requests in flight per account (configurable), honor `BackOffMilliseconds`, batch `GetItem` up to 50 IDs.
- **Time zones:** the full CLDR → Windows zone table (generated at build time).

### 6.2 Authentication

| Mode | How | Notes |
|---|---|---|
| NTLM (target server) | `sspi-rs` NTLM over a kept-alive `reqwest` connection (NTLM authenticates the connection, not each request) | **Spike R1** checks connection reuse, re-challenge handling, and behavior through a proxy |
| Negotiate / Kerberos | `sspi-rs` Negotiate; on Windows, native SSPI with the logged-in user's credentials | No password stored on domain-joined Windows |
| Basic | Header over HTTPS only | Warn the user, and require an explicit opt-in for HTTP |
| OAuth (Microsoft 365, through Graph) | System browser + loopback, or a deep-link redirect | Graph backend only; later |
| TLS | OS trust store; optional per-account "trust this CA" pinned to the account host | Common on-prem need |

Credentials are kept in the keychain (§4) and loaded into the network layer only. They are zeroized after use (`zeroize`).

### 6.3 Autodiscover

Try SOAP Autodiscover, then POX Autodiscover, then the `autodiscover.<domain>` and SRV records, and finally manual EWS URL entry. **Spike R4** tests this against the target domain.

### 6.4 Operations by phase

| Phase | Operations |
|---|---|
| D1 read | `GetFolder`, `FindFolder`, `FindItem` (paged, restrictions), `GetItem` (batched), `GetAttachment`, `ResolveNames`, `FindPeople`, `ConvertId` |
| D2 sync | `SyncFolderHierarchy`, `SyncFolderItems`, `Subscribe` (streaming) + `GetStreamingEvents`, pull subscription fallback, `GetUserAvailability` |
| D4 write | `CreateItem` (message SaveOnly / SendAndSaveCopy, calendar, contact, task), `ReplyToItem` / `ReplyAllToItem` / `ForwardItem`, `UpdateItem`, `SendItem`, `MoveItem`, `CopyItem`, `DeleteItem` (`MoveToDeletedItems` only in v1), `CreateAttachment`, `AcceptItem` / `TentativelyAcceptItem` / `DeclineItem`, `CreateFolder` / `UpdateFolder` / `MoveFolder` |
| D4 settings | `GetUserOofSettings` / `SetUserOofSettings`, `GetInboxRules` / `UpdateInboxRules`, `GetUserConfiguration` (categories list), `UpdateUserConfiguration`, `GetRooms` / `GetRoomLists` |
| Later | Delegates, shared and public folders, `ExportItems` / `UploadItems` for backup |

### 6.5 Local store

- One SQLCipher database per account: `folders`, `items` (headers, flags, change key, conversation ID), `bodies` (sanitized HTML + plain text, loaded on demand), `attachments` (metadata; bytes in a content-addressed cache with a size cap), `events`, `people`, `sync_state`, `outbox`, `chats`, `audit_log`, `memory`, `policies`, `embeddings`.
- **FTS5** over subject, participants, body text and attachment text. Normalization (Persian ی/ي, ک/ك, digits, ZWNJ, diacritics, ported from `scripts/owa-mock/search.mjs`) is applied at both index **and** query time. **Spike R5** measures quality.
- **Sync window:** all headers; bodies for the last 90 days (configurable); older bodies are fetched on demand.
- Migrations are versioned and tested against snapshot databases.

### 6.6 Background behavior by platform

| Platform | Mechanism |
|---|---|
| Desktop | The app keeps running in the tray when windows close (optional autostart). Sync uses streaming notifications, and the agent scheduler runs continuously. |
| Android | A foreground service for active sync (user opt-in, with a persistent notification) or periodic WorkManager jobs, through a small Kotlin plugin |
| iOS | Background app refresh (`BGTaskScheduler`) only, so timing is up to the OS. Reliable push needs the **optional relay** (§3) to send APNs pushes. Scheduled automations on iOS run on the relay or the desktop app. |

---

## 7. Agent design (Rust)

### 7.0 Build or buy

| Layer | Decision | Reason |
|---|---|---|
| Provider clients, streaming formats, tool-call fragments, reasoning, usage | **Buy:** Rig's model layer behind our `ChatModel` trait (fallback: `genai`) | Generic work that changes with every provider API update. Others maintain it |
| Agent loop, tool exposure, approvals, permits, policies, compaction, budgets, persistence, audit | **Build:** `crates/agent` (services) and `crates/agent-engine-native` (the loop), behind `crates/agent-api` | This is where the security guarantees live. It is a small amount of code, and most of it is our rules |
| MCP protocol | **Buy:** `rmcp` | Official SDK |
| Hosted agent platforms and vendor agent SDKs | **Rejected** | Mostly not Rust, often cloud-bound (breaks Local only mode), and tied to one model vendor |

**When to revisit:**
- If we need multi-agent orchestration or vector-based tool retrieval quickly, consider Rig's `Agent` for those features only. Even then, persistence stays in our schema.
- If Rig's breaking changes cost real effort across two or three upgrades, switch the `ChatModel` implementation to `genai`. Nothing outside `crates/llm` should change.
- Third-party Rust agent cores (oi-kit from goose, ADK-Rust, codex-core) are tracked for future experiments in [docs/future/agent-engines.md](docs/future/agent-engines.md). §7.1 makes the loop replaceable so that such a switch stays cheap.

### 7.1 Swappable agent engine

The loop is our own for now, but it must be replaceable later (for example by oi-kit) **without touching the UI, storage, tools, approvals, providers or saved chats**. The design separates three things:

- **Contracts:** our types and traits.
- **Agent services:** our rules, which no engine can bypass.
- **The engine:** the replaceable loop that drives a run.

#### Crates

| Crate | Contains | Depends on |
|---|---|---|
| `agent-api` | Canonical types and traits only: `Message`, `Part` (text, reasoning, tool call, tool result, opaque provider blob), `ToolSpec`, `ToolCall`, `ToolOutcome`, `AgentEvent`, `RunId`, `RunStatus`, `RunLimits`, `TurnInput`, `ApprovalDecision`, and the traits `AgentEngine`, `ConversationStore`, `ToolHost`, `Gate`, `ContextPolicy` | `serde`, `futures`, `tokio-util`. **No** Rig, oi-kit or Tauri |
| `agent` | The services: tool registry (mailbox tools from the operation catalog, built-ins, MCP), the approval broker, policies, permits, the audit log, the prompt builder, the untrusted-data wrapper, compaction rules and budgets. They are exposed as implementations of `ToolHost`, `Gate` and `ContextPolicy` | `agent-api`, `core`, `store`, `mcp` |
| `agent-engine-native` | Our loop (§7.2) | `agent-api`, `llm` |
| `agent-engine-<name>` (later) | An adapter for a third-party engine, for example `agent-engine-oikit` | `agent-api`, the third-party crates |
| `agent-conformance` | An engine-independent scenario suite that every engine must pass | `agent-api`, mock models |

The app, the commands, the CLI and the MCP server depend only on `agent-api` and `agent`. Exactly one place (the runtime builder in `crates/core`) chooses an engine, through configuration: `agent.engine = "native"`.

#### Contracts (sketch)

```rust
pub trait AgentEngine: Send + Sync {
    fn id(&self) -> &'static str;                       // "native", "oikit", ...
    fn run(&self, ctx: RunContext, input: TurnInput) -> BoxStream<'static, AgentEvent>;
    fn resume(&self, ctx: RunContext, run: RunId, decisions: Vec<ApprovalDecision>) -> BoxStream<'static, AgentEvent>;
    fn cancel(&self, run: &RunId);
}

pub struct RunContext {
    pub thread: ThreadId,
    pub store: Arc<dyn ConversationStore>,  // our SQLite schema, the source of truth
    pub tools: Arc<dyn ToolHost>,           // the only way to execute a tool
    pub gate: Arc<dyn Gate>,                // approvals, policies, permits
    pub context: Arc<dyn ContextPolicy>,    // prompt, compaction, scoping
    pub model: Arc<dyn ChatModel>,          // §7.3
    pub limits: RunLimits,                  // steps, tokens, cost, wall clock
    pub cancel: CancellationToken,
}

#[async_trait]
pub trait ToolHost: Send + Sync {
    fn specs(&self, scope: &ToolScope) -> Vec<ToolSpec>;
    /// Writes without a valid permit fail here, whatever the engine does.
    async fn execute(&self, call: &ToolCall, permit: Option<Permit>, cancel: CancellationToken) -> ToolOutcome;
}

#[async_trait]
pub trait Gate: Send + Sync {
    async fn check(&self, call: &ToolCall, scope: &ToolScope) -> GateDecision; // Allow | NeedsApproval(Review) | Deny(Reason)
    async fn redeem(&self, call: &ToolCall, decision: &ApprovalDecision) -> Result<Permit, GateError>;
}

#[async_trait]
pub trait ConversationStore: Send + Sync {
    async fn load(&self, thread: &ThreadId) -> Result<Conversation, StoreError>;
    async fn apply(&self, thread: &ThreadId, effects: Vec<Effect>) -> Result<(), StoreError>; // AppendMessage, UpdateToolCall, SetRunStatus, ...
    async fn pending_approvals(&self, thread: &ThreadId) -> Result<Vec<PendingApproval>, StoreError>;
}
```

#### Rules that keep a switch cheap

1. **Security sits below the engine, not in it.** Tools run only through `ToolHost::execute`. Writes need a `Permit` from the `Gate`, and `Mailbox::write` requires a `Permit` by type (§5.2). A new or buggy engine can therefore call tools in the wrong order, but it cannot skip an approval.
2. **The store is the source of truth.** An engine loads state from `ConversationStore` at each step, writes changes back as `Effect`s, and keeps nothing important in memory. Any engine must be able to continue a thread created by another engine at a **turn boundary or a pending-approval boundary**. Continuing mid-stream is not required.
3. **Engine-private state is disposable.** If an engine needs extra state, it goes in an `engine_state` table keyed by run and engine ID. It can be deleted at any time; the engine must rebuild it from the conversation.
4. **One event vocabulary.** The UI, the IPC bindings, the audit log and the tests use only `AgentEvent`. Adapters translate their engine's events into it.
5. **Providers stay separate.** Engines call models only through `ChatModel`. An adapter can wrap our `ChatModel` as the third-party engine's provider type, or put that engine's providers behind `ChatModel`. Either way, provider choice and engine choice stay independent.
6. **Tool definitions are ours.** `ToolSpec` (name, description, JSON Schema, read/write class, data-egress flag) is converted into each engine's tool format by its adapter. Our tools are never written directly against a library's tool trait.
7. **The native loop uses the same step-pipeline shape** (§7.2) that oi-kit uses: an ordered list of steps, each of which may pass, apply effects, or yield. Our steps (budget, compaction, approval wait, gate check) can then be ported as another engine's operations with little change.
8. **The conformance suite decides.** `agent-conformance` runs the same scripted scenarios against any `AgentEngine`: approve, deny, expiry, stale change keys, resume after restart, parallel reads, cancel, budget stop, an unknown tool, invalid arguments, compaction that keeps mailbox results scoped to their account, the injection evals, and resuming a thread started by the native engine. An engine is adopted only if it passes everything.

**What a switch would change:** a new `agent-engine-<name>` crate, one configuration value, and possibly an adapter from `ChatModel` to that engine's provider type. **What it would not change:** the UI, the IPC, the SQLite schema and saved chats, the tools, the approval broker and policies, the audit log, the providers, MCP and the evals.

### 7.2 Native engine (our loop)

`agent-engine-native` implements `AgentEngine` (§7.1) as an ordered **step pipeline**. Each pass reloads the conversation from `ConversationStore`, and the first step that applies produces `Effect`s, which are saved before the next pass. A step can also **yield**, which pauses the run for the app. The default order is: cancel/budget check → compaction (via `ContextPolicy`) → approval wait (yields while any write call is pending) → execute approved writes → execute reads → inference → finish.

- Events (`AgentEvent`) include `TextDelta`, `ReasoningDelta`, `ToolCallStarted` / `ToolCallArgs` / `ToolCall`, `ToolResult`, `ApprovalRequired`, `Usage`, `Finish` and `Error`. They are streamed to the UI over a Channel, and the related `Effect`s are saved as they arrive.
- **Inference step:**
  1. Build a request: `ContextPolicy` supplies the system prompt and compacted history, and `ToolHost::specs` supplies the tools allowed for this thread or skill.
  2. Call `ChatModel::stream`.
  3. Collect the final tool calls from completed parts, never from joined fragments.
  4. Pass each call to `Gate::check`. Allowed reads run concurrently (up to 3) through `ToolHost::execute`. Calls that need approval are saved as pending, and the run yields with `ApprovalRequired`. Denied calls get a structured denial result.
- **Suspend and resume:** a pending approval is just saved state (the messages, the pending calls with their input hashes, and the step and budget counters). `AgentEngine::resume` receives the decisions, `Gate::redeem` turns approvals into `Permit`s, and the pipeline continues from the store, even after a restart. Library state is never deserialized.
- **Persistence format:** our own versioned schema (`chat_messages`, `tool_calls`, `pending_approvals`, `runs`, plus the disposable `engine_state`) with migrations, behind `ConversationStore`. Provider-specific fields that must be echoed back are stored as opaque, versioned blobs on the message. Examples are reasoning signatures and Responses item IDs. If they become unusable after an upgrade, the history is resent without them.
- **Limits:** a maximum number of steps, a token budget, a cost budget, and a wall-clock timeout. Cancelling uses a `CancellationToken`, which drops the model stream.
- **Context management:** the extension's compaction and scoped-history rules are reimplemented. Tool results older than N turns are summarized, and mailbox results stay tied to the account they came from.
- **Errors:** a failed read tool returns a structured error to the model. An unknown tool or invalid arguments returns corrective feedback once, then ends the run. Writes are never retried automatically.

### 7.3 Providers (Rig behind our trait)

```rust
#[async_trait]
pub trait ChatModel: Send + Sync {
    fn info(&self) -> &ModelInfo; // context window, supports tools/reasoning/vision
    async fn stream(&self, req: ChatRequest, cancel: CancellationToken)
        -> Result<BoxStream<'static, Result<ModelEvent, LlmError>>, LlmError>;
}
```

- `ChatModel`, `ChatRequest`, `ModelEvent` and `LlmError` are defined in `agent-api` (so engines can use them without depending on `crates/llm`). They are **our** types. `crates/llm` converts them to and from Rig's `CompletionRequest` and streaming events. No Rig type appears outside `crates/llm`; a CI check (`cargo tree` / a lint script) enforces this.
- **Through Rig:** OpenAI Chat Completions (also used for Ollama, LM Studio, vLLM and other compatible servers through a custom base URL), OpenAI Responses, Anthropic Messages, and OpenRouter (with cost reporting).
- **Custom implementation:** Codex (experimental). It needs ChatGPT device-code login, account headers, `store: false` and its request restrictions. Implement it as a Rig custom provider if that is straightforward, or directly on `reqwest` behind the same trait.
- **HTTP:** providers use our shared `crates/net` client (proxy, OS trust store, timeouts) through Rig's pluggable HTTP client. Spike R6 checks this.
- **Auth:** API keys; OpenRouter PKCE through the system browser with a deep link or loopback redirect; Codex device-code with refresh behind a single-flight lock. Keys come from the keychain and are passed to the client only when it is built.
- **Contract tests:** recorded SSE streams per provider, replayed through `ChatModel`, covering text, parallel tool calls, reasoning, errors and usage. They run on every Rig upgrade.
- Local-model presets (Ollama, LM Studio) are offered first in onboarding.

### 7.4 Tools

- All tools are registered in the `agent` crate's registry and exposed only through `ToolHost`, as engine-neutral `ToolSpec`s (§7.1).
- Mailbox tools are generated from the operation catalog. Each has a name, a description (taken from the extension's well-tested wording), a JSON Schema from `schemars`, and a read or write label.
- Other built-in tools: `search_local` (FTS + vectors with citations), `read_attachment_text`, `get_current_view` (from the UI), `create_task`, `remember` / `recall` (memory), and `schedule_followup`.
- **MCP tools** come from user-configured servers, each with an allowlist and a per-server "can send data out" flag that requires approval.
- Every tool result containing mail data is wrapped in untrusted-data delimiters, and IDs and change keys are kept out of user-visible text (same rules as the extension).

### 7.5 Approvals and policies

- The approval broker and policies implement the `Gate` trait (§7.1). This is the same for every engine.
- The **approval broker** (in the core, with UI in the app) receives each write call, calls `Mailbox::prepare` to build a review (recipients, a diff, external-recipient warnings, the number of items affected), and shows an approval sheet. It issues a `Permit` only after a user action in a trusted window.
- **Policies** are data, not prompt instructions. For example: "Allow `set_categories` and `mark_read` for automation *Newsletter digest*, Inbox only, at most 50 items per run." Sending mail, deleting, rules, automatic replies and invitations are **never** policy-approvable in v1.
- Every decision is written to the **audit log** with its policy, input hash and result. The log is viewable and exportable.

### 7.6 Features

| Feature | Description | Writes? |
|---|---|---|
| Agent panel | Chat with mailbox tools, approvals, history, model picker, context and cost meter, reasoning view | Approved |
| Ask your mailbox | Hybrid retrieval (FTS5 + vectors) over mail and attachments, with citations that open the message | No |
| Thread summaries | Implemented by [PLAN-triage-categories.md](PLAN-triage-categories.md) (ADR 0009): the triage card on long threads, conditioned on `needsSummary`, cached with the triage result; short threads get no summary | No |
| Smart compose | Suggestions, tone and length controls, fa↔en translation, proofreading, inline completion (works with local models) | Draft only |
| Triage | Implemented by [PLAN-triage-categories.md](PLAN-triage-categories.md) (ADR 0009): conversation-level, seven labels, separate consented model, typed actions, categories and rules | Categories/flags under policy |
| Action extraction | Turns mail into tasks and events, finds deadlines, nudges about unanswered mail | Approved |
| Meeting assistant | Prep notes from related threads and attachments; scheduling replies using free/busy | Approved |
| Attachment Q&A | Summaries and questions over PDF, DOCX and XLSX; table export to CSV | No |
| Automations | A scheduler, natural-language rules with a dry-run preview, daily and weekly digests | Through policies |
| Memory and skills | Per-account memory the user can edit; reusable skills (prompt + allowed tools + policy) | No |
| MCP client and server | Use external MCP tools; expose this mailbox to other agents, with every write approved inside the app | Approved in-app |
| Privacy modes | **Local only** (no data leaves the machine), **Redacted cloud** (addresses and numbers masked before sending, then restored), **Standard** | — |

### 7.7 Document extraction limits

Extraction runs in a blocking task pool with a size limit (default 20 MB), a page limit, and a time limit. Unsupported or failed files return a clear "could not extract" result instead of partial guesses. Scanned PDFs (OCR) are out of scope for v1, or are optionally handled by a vision-capable model with approval.

---

## 8. Security model

Everything in PLAN.md §3.4 still applies, plus:

- **Webview is untrusted.** It shows hostile mail content (inside a sandboxed iframe) and could be compromised. It has no secrets and only the commands its capability allows. It cannot issue permits; approval clicks are accepted only from the dedicated approval window or sheet, which runs in its own capability scope.
- **Tauri hardening:** a strict CSP, the isolation pattern, minimal capabilities per window, no remote URLs granted IPC, external links opened in the system browser after confirmation, and navigation locked to bundled content.
- **Mail rendering:** `ammonia` sanitization in Rust, a sandboxed iframe with no scripts and a separate origin, remote content blocked by default (allowed per sender or per message), the real link target shown on hover, and removal of bidi-override and zero-width characters (PLAN.md §4.2).
- **Secrets:** stored in the OS keychain, zeroized in memory, and never logged or sent to the webview.
- **Prompt injection:** untrusted wrappers, per-skill minimal tool sets, tool output can never add tools, and a warning plus diff when content from one thread is sent to a new or external recipient.
- **Supply chain:** `cargo-deny` (licenses, advisories, duplicate crates), `cargo-audit` in CI, `npm audit` for the frontend, and pinned versions.
- **Telemetry:** off by default. Crash reports are opt-in and contain no mail content.
- **Enterprise:** a policy file (an OS-specific path, or the registry on Windows) can preset servers, disable cloud providers, force Local-only mode, allowlist models, and disable the MCP server.

---

## 9. Repository layout and scaffolding

### 9.1 Target layout

The new apps live in a fresh Cargo + npm workspace. The extension moves to `legacy/extension/` unchanged.

```
mail-agent/
├─ PLAN.md                         # extension plan (historical)
├─ PLAN-platform.md                # this file
├─ Cargo.toml                      # [workspace] members, shared deps, lints, profiles
├─ rust-toolchain.toml             # pinned stable toolchain + components
├─ deny.toml                       # cargo-deny config
├─ package.json                    # npm workspaces: apps/desktop/ui, legacy/extension
├─ crates/
│  ├─ core/                        # domain types, operation catalog, errors, Mailbox trait, Permit
│  ├─ net/                         # reqwest client, auth layer (sspi-rs), proxy, TLS, throttling
│  ├─ ews/                         # SOAP envelope, ops/, autodiscover, notifications, tz table
│  ├─ store/                       # SQLite/SQLCipher, migrations, repos, FTS5, normalize, vectors
│  ├─ sync/                        # sync engine, outbox, conflicts, push, scheduler hooks
│  ├─ llm/                         # ChatModel trait + Rig-backed impls (only crate that depends on Rig), Codex, auth flows
│  ├─ agent-api/                   # engine-neutral types + traits (AgentEngine, ToolHost, Gate, ConversationStore, ContextPolicy)
│  ├─ agent/                       # services: tool registry, approval broker, policies, permits, audit, prompts, compaction, automations, memory
│  ├─ agent-engine-native/         # our step-pipeline loop (the default engine)
│  ├─ agent-conformance/           # engine-independent scenario suite every engine must pass
│  ├─ mcp/                         # rmcp client + server glue
│  ├─ docs/                        # PDF/DOCX/XLSX/MIME text extraction
│  ├─ sanitize/                    # ammonia config, bidi/zero-width cleanup, html→text
│  └─ secrets/                     # SecretStore trait + keyring impl
├─ apps/
│  ├─ desktop/                     # Tauri app (desktop + mobile targets)
│  │  ├─ src-tauri/
│  │  │  ├─ Cargo.toml
│  │  │  ├─ tauri.conf.json        # CSP, isolation pattern, bundle targets, updater
│  │  │  ├─ capabilities/          # main.json, approval.json, viewer.json (empty), mobile.json
│  │  │  ├─ src/
│  │  │  │  ├─ lib.rs              # builder, plugins, setup → core runtime in managed state
│  │  │  │  ├─ commands/           # accounts, mail, calendar, search, agent, settings
│  │  │  │  ├─ protocol.rs         # mail:// scheme (sanitized bodies, attachments, image proxy)
│  │  │  │  ├─ tray.rs  approvals.rs  background.rs  bindings.rs (tauri-specta export)
│  │  │  └─ gen/                   # generated mobile projects (android/, apple/)
│  │  ├─ isolation/                # isolation pattern script
│  │  └─ ui/                       # React app (Vite); layout and conventions in DESIGN.md §16.1
│  │     ├─ src/bindings.ts        # generated by tauri-specta (checked in, verified in CI)
│  │     ├─ src/routes/            # mail, calendar, people, agent, settings, onboarding
│  │     ├─ src/components/        # ui/ (shadcn), mail/, composer/, agent/, calendar/
│  │     ├─ src/styles/            # tokens.css (from extension), fonts
│  │     └─ src/i18n/              # en/fa dictionary (from extension), Jalali formatting
│  └─ cli/                         # `mail-agent` binary: sync, search, ask, mcp serve
├─ tools/
│  ├─ mock-exchange/               # Rust (axum) EWS SOAP mock seeded from a dump; NTLM test mode
│  ├─ capture/                     # recording proxy → sanitized EWS fixtures
│  └─ evals/                       # agent scenarios, mock models, injection cases
├─ legacy/extension/               # current Chrome extension, unchanged
├─ docs/  (adr/, ews-*.md, existing owa-*.md)
└─ tests/fixtures/{ews,owa}/
```

### 9.2 Scaffolding steps (Phase S)

Each step is its own commit and keeps CI green.

1. **Move the extension.** `git mv` the extension into `legacy/extension/` and confirm its `npm run check` still passes there. Add the root npm workspace.
2. **Cargo workspace.** Add the root `Cargo.toml` with `[workspace.dependencies]` (tokio, reqwest, serde, quick-xml, rusqlite, thiserror, tracing, …), `[workspace.lints]` (`unsafe_code = "deny"` except in specific crates, `clippy::pedantic` warnings), `rust-toolchain.toml` and `deny.toml`. Create empty crates with `lib.rs`, one test each, and README notes on what each crate owns.
3. **Tauri app.** Create `apps/desktop` with the Tauri v2 CLI using React + TS + Vite. Set the CSP, isolation pattern and per-window capabilities. Wire `tauri-specta` with one `ping` command and one Channel stream. Copy `tokens.css`, fonts, en/fa dictionary and theme handling from the extension. Add the new tokens from DESIGN.md §2.3–2.4, the type scale (§3.2), browser dev mode with mocked bindings (§16.4) and the component gallery route. The shell (rail, folder sidebar, empty list, empty reader; DESIGN.md §5.1) renders in en/fa and light/dark.
4. **Core runtime.** Add a `Runtime` in `crates/core` with account registry, `SecretStore` and paths, managed in Tauri state, plus graceful shutdown and `tracing` logs to a file.
5. **Mock Exchange.** Create `tools/mock-exchange` as an axum server with `/EWS/Exchange.asmx` (`GetFolder` and `FindItem` only), Basic auth, and an NTLM test mode. It is seeded from `dump/` or a synthetic fixture set. Port the Persian search normalization.
6. **EWS skeleton.** Add the envelope builder, `GetFolder` request and parser, error mapping, and a `wiremock` test plus a test against the mock.
7. **Store skeleton.** Add the SQLite (SQLCipher) connection, the migration runner, the `folders` and `items` tables, and an FTS5 smoke test with Persian text.
8. **Agent boundary.** Add `agent-api` with the traits and types from §7.1, and an `agent-conformance` crate with two scenarios (plain reply, approve-a-write) that run against a stub engine. Add a CI check that only `agent-engine-*` crates may depend on an engine library and only `crates/llm` may depend on Rig.
9. **CI.** Add `ci.yml` (Linux: `cargo fmt --check`, `clippy -D warnings`, `cargo test`, `cargo deny`, UI typecheck + Vitest, Tauri build, `tauri-driver` smoke test against the mock, and the legacy extension's `npm run check`). Add `release.yml` (a Linux, Windows and macOS matrix producing unsigned artifacts).
10. **ADRs.** `0001-repo-layout`, `0002-shell` (Tauri vs Electron, with the fallback trigger), `0003-rust-core`, `0004-ews-hand-written`, `0005-sqlite-sqlcipher`, `0006-agent-build-vs-buy` (Rig model layer behind `ChatModel`, our own loop and persistence, `genai` fallback), `0007-swappable-agent-engine` (the `agent-api` boundary, the switching rules in §7.1, and the conformance suite as the adoption gate).

**Phase S is done when:** the desktop app launches on Linux and Windows, the UI calls Rust through generated bindings and receives a stream, the EWS client reads the inbox folder from the mock, the agent conformance scenarios pass against a stub engine, CI is green, and the legacy extension still builds and passes its tests.

---

## 10. Spikes (before or alongside Phase S)

| ID | Question | Pass condition | If it fails |
|---|---|---|---|
| **R1** | Can `reqwest` + `sspi-rs` authenticate to `email.bluteam.ir` EWS with **NTLM**, keep the connection authenticated, and survive server-side resets? | `GetFolder(inbox)` and then 20 `FindItem` calls succeed with one handshake per connection, both directly and through the user's usual proxy | Try a lower-level `hyper` connection with manual NTLM handling. If that also fails, **switch to Electron** (ADR 0002) |
| **R2** | Does WebKitGTK render the UI and real mail correctly? | Persian/English mixed threads, RTL layout, bundled fonts, the contrast tokens, and 50 real HTML emails from `dump/` look right compared with Chrome | Fix CSS where possible. If the problems are serious and fundamental, revisit the shell |
| **R3** | Does SQLCipher (`bundled-sqlcipher`) build and run on Linux, Windows, macOS, Android and iOS with acceptable performance? | It builds in CI and runs an FTS query over 3k items in under 50 ms on desktop | Use plain SQLite with column-level encryption (AES-GCM with a keychain-held key) |
| **R4** | Does Autodiscover work for the target domain? | The email address resolves to the EWS URL | Use manual URL entry (already required in the extension) |
| **R5** | Persian search quality with FTS5 and our normalization | Recall on a 30-query labelled set is at least that of the current mock search | Add a custom tokenizer or a trigram index |
| **R6** | Our native engine on Rig's model layer (behind `AgentEngine` and `ChatModel`) | Run through `agent-conformance`, not ad-hoc tests. (a) Text, reasoning and **parallel tool calls** stream correctly from OpenRouter, an Ollama model and Codex (experimental). (b) A run paused for approval is saved in our schema, survives an app restart, and resumes correctly after both approve and deny. (c) Provider calls go through our `crates/net` client (proxy and OS trust store). (d) Cancelling mid-stream stops the request promptly | (a) or (c) fails: implement `ChatModel` on `genai`, or directly on `reqwest` for the affected provider. (b) fails: a bug in our loop, which must be fixed before D3. If Codex alone fails, keep it out of v1 |
| **R7** | Sync throughput and push notifications | Headers for all folders (~3.2k items) sync in under 60 s; a new mail arrives through streaming notifications in under 10 s through the corporate network | Use pull subscriptions every 60 s, or polling |

R1 and R2 come first; they decide whether Tauri stays.

---

## 11. Delivery phases

The UI scope of each phase is listed in [DESIGN.md §16.6](DESIGN.md#166-build-order-matches-platform-phases), and a phase's screens count as done only when they pass [DESIGN.md §17](DESIGN.md#17-acceptance-checklist).

| Phase | Scope | Exit criteria |
|---|---|---|
| **S: Scaffold** | §9.2 | See §9.2 |
| **D1: Connect and read** | Account setup (Autodiscover/manual, NTLM/Negotiate/Basic, CA trust), keychain, folder tree, virtualized message list, sanitized reader, attachments open/save, en/fa, theme | Read the real mailbox on Linux. Wrong passwords and expired sessions show clear messages. No credential ever reaches the webview (checked by a test) |
| **D2: Sync, search, Windows** | Store + sync + push, offline reading, FTS search with filters, notifications, tray, unread badge; Windows build with native SSPI | Warm start under 1.5 s; new mail appears in under 10 s; search over 3k items under 100 ms; works offline |
| **D3: Agent** | Our agent loop with saved and resumable runs, `ChatModel` on Rig (OpenAI-compatible and OpenRouter first, then Anthropic and Codex), mailbox tools (local-first reads), approval broker, chat history, audit log, provider onboarding with local-model presets | The extension's agent scenarios and injection evals pass against the mock, and read-only against the live server. Approve, deny, expiry and stale-change-key cases are verified |
| **D4: Full client writes** | Composer, reply/forward, send, outbox with conflict handling, move/flag/categories/soft delete, folders, calendar views + events + responses, contacts, automatic replies, inbox rules | One week of daily use by the owner with no data loss. Every write path is tested against the mock and checked once on a live test mailbox |
| **D5: AI features** | Summaries, smart compose, translation, triage, action extraction, attachment Q&A, Ask your mailbox, meeting prep | Each feature has an eval set and works in Local-only mode, with latency and cost shown |
| **D6: Automations and ecosystem** | Scheduler, natural-language rules with dry run, digests, policies, memory, skills, MCP client, MCP server, CLI | An external MCP client can search mail, and a write through MCP shows the in-app approval. A digest runs with all windows closed |
| **D7: Ship desktop** | macOS build, signing (Windows Authenticode, macOS notarization), self-hosted update feed, installers (AppImage, deb, rpm, MSI/NSIS, dmg), enterprise policy file, docs, privacy statement | Signed builds update from version N-1 to N on all three desktop platforms |
| **M: Mobile** | Android first, then iOS: account setup, read, search, compose, agent panel; background sync within OS limits; optional relay for push | Daily use on Android with sync under the OS's limits; iOS MVP in TestFlight |
| **E: Extension** | Fixes only. Optionally, an "Open in desktop app" deep link | Unchanged tests pass |

---

## 12. Testing strategy

- **Rust unit and snapshot tests** (`insta`) for envelope building, parsers, error mapping, time-zone tables, normalization, sanitization and policy evaluation.
- **EWS contract tests:** sanitized SOAP fixtures captured from the live server through `tools/capture` (allowlisted elements only), kept separate from synthetic error fixtures (`ErrorServerBusy`, invalid sync state, conflicts).
- **Mock Exchange tests:** full user scenarios against the axum mock, including NTLM test mode, throttling, session expiry and change-key conflicts.
- **Sync property tests** (`proptest`): random server-side create, update, move and delete sequences must converge with the local store. Migrations are tested against snapshot databases.
- **Provider contract tests** with recorded SSE streams per adapter.
- **Agent evals** (`tools/evals`): scripted scenarios with expected tool sequences and forbidden actions (injection, exfiltration through MCP, policy limits), run with mock models in CI and with real models nightly (opt-in).
- **UI:** Vitest for formatting, direction and state logic. The en/fa dictionary placeholder check and the contrast test are copied from the extension and extended with the new token pairs (DESIGN.md §2.5). Visual regression, axe and keyboard tests follow DESIGN.md §16.5, and every screen must pass the checklist in DESIGN.md §17.
- **E2E:** `tauri-driver` (WebDriver) on Linux and Windows against the mock. The flow: add account → sync → search → read → agent drafts a reply → approve → appears in Drafts → send → appears in Sent Items, plus deny and expiry cases.
- **Security tests:** the viewer iframe cannot run scripts or make network requests; hostile mail fixtures (scripts, forms, CSS exfiltration, remote images, bidi spoofing) cause no requests; each capability file allows only the expected commands; no secret appears in IPC payloads or logs.
- **Performance budgets** checked in CI on dump-sized data: smooth list scrolling, search under 100 ms, and idle memory under 250 MB with 10k cached items.

---

## 13. Risks and mitigations

| Risk | Mitigation |
|---|---|
| NTLM in Rust is unreliable (connection reuse, proxies, re-challenges) | Spike R1 first, with a lower-level `hyper` option and Electron as the documented fallback |
| WebKitGTK differences on Linux (RTL, fonts, mail HTML) | Spike R2; CSS kept simple; mail sanitized to a safe subset; WebDriver tests on Linux |
| Rig is pre-1.0 and has frequent breaking changes | Exact version pin, Rig types confined to `crates/llm`, recorded-stream contract tests on every upgrade, saved state in our own schema, and `genai` as a drop-in fallback behind the same trait |
| Bugs in our own agent loop | A small loop with property and scenario tests, mock models in CI, and the agent evals (injection and policy limits) as a release gate |
| Our loop falls behind third-party engines (for example oi-kit) | The `agent-api` boundary and the conformance suite (§7.1) keep a switch to one adapter crate and a config value. Candidates are tracked in [docs/future/agent-engines.md](docs/future/agent-engines.md) |
| Large scope (a full mail client and an agent) | Phased delivery with exit criteria; the agent (D3) comes before full writes (D4); reuse of shadcn for the UI |
| Mobile background limits | Clear per-platform behavior (§6.6), with the optional relay for push and scheduled automations |
| Native builds (SQLCipher, sqlite-vec) across five targets | Spike R3, pinned toolchains, CI on every target, and a column-encryption fallback |
| Rust compile times slow UI iteration | `cargo` incremental builds with `sccache`, a dev profile with `opt-level = 1` for dependencies, and a UI dev mode against a mocked command layer |
| Sensitive mail cached locally | SQLCipher, a configurable cache window, "Remove local data" per account, and a documented threat model |
| Automations making many writes | Narrow policies, per-run caps, write classes that are never allowed, dry run first, and the audit log |
| EWS retired in Exchange Online | The target is on-prem. The `Mailbox` trait keeps a Graph backend possible |
| Codex backend is unofficial | It stays labeled experimental; OpenAI-compatible, OpenRouter and local models are the supported paths |

---

## 14. Open questions (default in brackets)

1. **Product and repo name:** keep `outlook-ext` or rename? [Rename to `mail-agent`; keep the git history.]
2. **Frontend framework:** React (familiar, shadcn) or something lighter such as Solid or Svelte? [React.]
3. **First desktop OS:** [Linux in D1, Windows from D2, macOS in D7.]
4. **Encrypted local store in v1:** [Yes, SQLCipher, depending on Spike R3.]
5. **Default AI mode for new installs:** [Ask during onboarding; recommend Local only; no default cloud provider.]
6. **MCP server transport:** [stdio from the CLI binary first; localhost HTTP with a token later.]
7. **Microsoft 365 / Graph support:** [After desktop GA, only if requested.]
8. **Mobile push:** is a self-hosted relay acceptable? [Optional; Android works without it; iOS needs it for timely push.]
9. **Python `ews-agent` workspace and the dump exporter:** [Keep them separate; use the exports only as mock and benchmark data.]
10. **Distribution:** private builds or public releases? [Private through D6; decide before D7.]

---

## 15. First concrete steps

1. **Spike R1:** a throwaway Rust binary using `reqwest` + `sspi-rs` that authenticates to `email.bluteam.ir` with NTLM and runs `GetFolder` plus 20 `FindItem` calls on one connection, directly and through the usual proxy.
2. **Spike R2:** a minimal Tauri window on Linux showing the copied tokens and fonts, an RTL layout, and 50 sanitized emails from `dump/`, compared side by side with Chrome.
3. If both pass, do Phase S steps 1–4 (move the extension, Cargo workspace, Tauri shell with generated bindings, core runtime).
4. Phase S steps 5–10 (mock Exchange, EWS and store skeletons, the agent boundary, CI, ADRs), then start D1 against the mock and the live server in parallel.
