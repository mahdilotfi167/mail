# Agent contracts and integration API

Status: **ready for workspace enrollment**. Crates are standalone and pass
`cargo test` and strict Clippy. They intentionally do not depend on `core`,
`store`, `mcp` or Tauri, so the bridge can wire them without a cycle.

## Crates and package names

| Directory | Package | Library name | Depends on |
|---|---|---|---|
| `crates/agent-api` | `mail-agent-api` | `agent_api` | serde, serde_json, futures, tokio-util, uuid, sha2, async-trait |
| `crates/agent` | `mail-agent-agent` | `mail_agent` | `agent-api` |
| `crates/agent-engine-native` | `mail-agent-engine-native` | `mail_agent_engine_native` | `agent-api`, Tokio |
| `crates/agent-conformance` | `mail-agent-conformance` | `mail_agent_conformance` | `agent-api`, `mail-agent-agent`; engine only as a dev-dependency |
| `crates/llm` | `mail-agent-llm` | `mail_agent_llm` | `agent-api`, reqwest |

Add those five directories to the root workspace members. No root file was
edited by this work.

## What is implemented

- **Engine-neutral loop:** `agent_api::AgentEngine`, `RunContext`, `TurnInput`,
  `AgentEvent`. `mail_agent_engine_native::NativeEngine` is the only engine
  implementation.
- **Durable approvals:** a pending approval is saved state (messages, the call,
  input hash, review, run counters). `NativeEngine::resume` reloads only the
  store, redeems decisions, executes approved writes, and continues inference.
  It survives a JSON round-trip of the whole store.
- **Single-use permits:** `AuthorizationService` implements `Gate` and
  `PermitVerifier`. `ApprovalStore::issue_permit` atomically resolves the
  approval and inserts the permit; `consume_permit` atomically marks it used.
  A second use fails with `PermitError::AlreadyConsumed`.
- **Integrated review API:** the gate persists the review it issued at
  `check`; `register_pending` verifies the engine's copy against that stored
  review and never trusts an engine-made review. The approval sheet must show
  `Review` from `AuthorizationService`/`ApprovalStore`.
- **Read tools:** `list_folders`, `list_messages`, `search_mail`,
  `read_message`, `read_conversation` over `MailReadProvider` (local-first
  reads are the app's implementation). Results are wrapped in
  `<<<UNTRUSTED_DATA ...>>>` delimiters and tagged with their account.
- **Write tools:** `WriteExecutor::specs` supplies D4 tool specs;
  `ToolRegistry` validates arguments, checks the gate, consumes the permit,
  and only then calls `WriteExecutor::execute`. A write with no permit never
  reaches the executor.
- **Context:** `ScopedContextPolicy` builds the system prompt, compacts old
  turns, drops provider blobs, and replaces results from another account.
- **Durable encrypted storage:** `mail_agent::SqliteConversationStore` opens one
  SQLCipher database with `StoreKey` from `mail-agent-store` and implements both
  `ConversationStore` and `ApprovalStore`. Messages, run counters, pending
  approvals and permits live there; `agent_*` tables can share the account
  database with the mailbox store. Wrong or missing keys fail before any read.
  The `MemoryStore` snapshot is a test reference only; production never writes
  a plaintext conversation snapshot.
- **Audit:** redacted, hash-chained `MemoryAudit` and durable `JsonlAudit`.
  `verify_chain` catches edits or deletions.
- **Bounded run:** step, tool-call, token, cost and wall-clock limits; a
  cancellation token drops the model stream and in-flight tools.
- **Providers:** `mail_agent_llm::OpenAiCompatModel` speaks OpenAI Chat
  Completions, OpenRouter, Ollama, LM Studio and vLLM. It streams text,
  reasoning, tool-call argument fragments, final calls, usage and cost.
  Recorded-SSE tests cover this. Rig is not compiled here: the environment has
  no OpenSSL development headers and the container was at its disk limit when
  `rig-reqwest` pulled `aws-lc`. The `ChatModel` seam is the only thing a Rig
  adapter needs; no provider type escapes `crates/llm`.

## Authorization sequence (D4)

1. The engine validates a call, then calls `Gate::check(call, &scope)`.
2. `AuthorizationService` classifies the tool (`ToolClassify`), applies
   `AuthorizationPolicy`, asks `ReviewSource::prepare` for a `ReviewDraft`,
   builds the `Review` (id, canonical input hash, expiry, change keys,
   recipients, diff, risk), and **saves the `PendingApproval` in
   `ApprovalStore` before returning `NeedsApproval`**. The engine saves a
   projection in `ConversationStore` and yields.
3. The approval window builds `ApprovalDecision` from the `Review`
   (`expected_input_hash`, sorted `expected_change_keys`) with
   `ApprovalActor::TrustedWindow`. A `Webview`, `Cli` or `Automation` actor is
   rejected.
4. `Gate::redeem(call, decision)` checks: pending, not expired, trusted actor,
   same call id/name/input hash, same change keys, `ReviewSource::revalidate`
   (a fresh read of change keys). On approval it atomically issues a
   `PermitRecord` and `Permit`; on denial it records the denial and returns
   `GateError::Denied`.
5. `ToolHost::execute(call, Some(permit), cancel)` calls
   `PermitVerifier::consume`. The durable record is burned first; the
   `WriteExecutor` receives a `ConsumedPermit` whose `claims()` carry account,
   tool, input hash and change keys. It must never retry a write.

Failure mapping in the loop: `Denied`, `Expired`, `StaleChangeKey` and
`InputMismatch` become structured tool results; `UntrustedActor` leaves the
approval pending so a trusted window can still decide; a store failure fails
the run closed.

## What the bridge needs to implement

### Store

Use the ready-made `mail_agent::SqliteConversationStore` for the account
database:

```rust
use mail_agent::{SqliteConversationStore, StoreKey};

let key = StoreKey::from_bytes(secrets.load("agent-db-key")?);
let store = Arc::new(SqliteConversationStore::open(account_dir.join("mail.db"), &key)?);
let conversations: Arc<dyn ConversationStore> = store.clone();
let approvals: Arc<dyn ApprovalStore> = store.clone();
```

The same instance is both traits; do not open two independent connections in
one process. The key comes from `mail-agent-secrets`; never put it in SQLite.
The schema is versioned in `agent_schema`, and the tables are `agent_*` so the
mailbox store can share the file. If you prefer a different engine, implement
`agent_api::ConversationStore` and `agent_api::ApprovalStore` directly (one
object may implement both, as `MemoryStore` does).

- `ConversationStore::apply` is atomic per call. Effects:
  `StartRun { state: Box<RunState> }`,
  `AppendMessage { message: Box<Message> }`,
  `SetRunStatus`, `SetRunUsage`,
  `PutApproval { approval: Box<PendingApproval> }`, `ResolveApproval`.
- `ApprovalStore` needs `put_pending`, `get_pending`, `list_pending`,
  `find_pending_for_call`, `resolve_pending`, `issue_permit`, `get_permit`,
  `consume_permit`. `issue_permit` and `consume_permit` must be one
  transaction each.
- The engine keeps **no** private durable state. An `engine_state` table is
  optional and disposable.

### Mail reads

Implement `mail_agent::MailReadProvider` (methods mirror the operation
catalog). The bridge can adapt the existing local-first store and EWS reads;
the agent never calls Exchange directly.

### D4 review and writes

```rust
struct MailReviewSource { /* account + mailbox */ }

#[async_trait]
impl ReviewSource for MailReviewSource {
    async fn prepare(&self, call: &ToolCall, scope: &ToolScope)
        -> Result<ReviewDraft, ReviewError> {
        // Parse `call.arguments`, call Mailbox::prepare, map recipients,
        // change keys, diff, item count and warnings into ReviewDraft.
    }
    async fn revalidate(&self, review: &Review) -> Result<(), ReviewError> {
        // Re-read each change key. Return ReviewError::StaleChangeKey if any
        // differs. This runs immediately before the permit is issued.
    }
}

struct MailWriteExecutor { /* account + mailbox */ }

#[async_trait]
impl WriteExecutor for MailWriteExecutor {
    fn specs(&self) -> Vec<ToolSpec> { /* D4 tool specs from the catalog */ }
    async fn execute(&self, call: &ToolCall, permit: &ConsumedPermit,
        cancel: CancellationToken) -> ToolOutcome {
        // `permit.claims()` proves account, operation, input hash and change
        // keys. Call Mailbox::write with those claims. One attempt only.
    }
}
```

Build the service once per account/runtime:

```rust
let gate = Arc::new(AuthorizationService::new(
    store.clone(),                 // Arc<dyn ApprovalStore>
    Arc::new(MailReviewSource::new(...)),
    Arc::new(DefaultPolicy::default()),
    Arc::new(StaticClassifier::new(read_tool_specs().into_iter().chain(write_specs))),
    audit.clone(),                 // Arc<dyn AuditSink>
    clock.clone(),                 // Arc<dyn Clock>
));
let tools = Arc::new(
    ToolRegistry::new(scope.clone(), reader, gate.clone(), audit.clone())
        .with_writer(Arc::new(MailWriteExecutor::new(...))),
);
let ctx = RunContext {
    thread, scope, store, tools,
    gate: gate.clone(),
    context: Arc::new(ScopedContextPolicy::new()),
    model, audit, clock,
    limits: RunLimits::default(),
    cancel: CancellationToken::new(),
};
```

`gate` also implements `PermitVerifier`. `ToolRegistry` consumes the permit
before calling `WriteExecutor`; pass claims to `Mailbox::write`.

### Versions and identifiers

`agent_api::AccountId` is its own validated opaque type. Convert from
`mail_agent_core::AccountId` with
`agent_api::AccountId::parse(core.as_str())` (the bridge should do this once at
the boundary). Threads, runs, calls, approvals and permits are opaque strings;
store them as text.

### Public type notes for `agent_bridge`

- `GateDecision::NeedsApproval(Box<Review>)`.
- `AgentEventKind::ApprovalRequired { approval: Box<PendingApproval>, review: Box<Review> }`.
- `Effect::StartRun { state: Box<RunState> }`,
  `Effect::AppendMessage { message: Box<Message> }`,
  `Effect::PutApproval { approval: Box<PendingApproval> }`.
- `ToolScope::run: Option<RunId>`; the native engine sets it so the gate can
  save the approval before returning it. Keep it `None` for direct D4 use.
- `ApprovalStore::find_pending_for_call` was added so a repeated `check` for
  the same call reuses the existing review instead of showing two sheets.
- `Gate::check` persists the pending approval; `Gate::register_pending` is a
  consistency check, not an insert.

## Verification

From a workspace containing these crates:

```bash
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --workspace
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo clippy -p mail-agent-api -p mail-agent-agent \
  -p mail-agent-engine-native -p mail-agent-conformance -p mail-agent-llm \
  --all-targets -- -D warnings
```

Current results: 28 tests (2 validator, 3 encrypted-store, 20 conformance,
3 provider), strict Clippy clean. Conformance covers approve, deny, webview actor rejection,
expiry, stale change keys, input mismatch, restart/resume, single-use permits,
parallel reads, step budget, cancellation, unknown tools, invalid arguments,
read-only policy, account-scoped compaction, a slow approval wait that does
not consume the wall-clock budget, tampered JSONL audit, true SQLCipher reopen
with a pending approval, wrong-key rejection, and a consumed permit that stays
consumed after another reopen.
