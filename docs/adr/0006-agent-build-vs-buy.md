# 0006 — Buy the provider layer, build the agent loop and persistence

- **Status:** Accepted
- **Date:** 2026-12-09
- **Deciders:** Project owner
- **Related:** [PLAN-platform.md](../../PLAN-platform.md) §7.0–§7.3, [ADR 0003](0003-rust-core.md), [ADR 0007](0007-swappable-agent-engine.md)

## Context

The agent needs to talk to several model providers and stream text,
reasoning, tool-call arguments and usage. It also needs approvals, permits,
policies, budgets, compaction, resumable runs, an audit log and a saved
conversation that survives upgrades and restarts.

Provider APIs change constantly; approval and persistence semantics are
product security guarantees. Those two concerns have very different
maintenance profiles and should not share an owner.

There is no Rust library that matches the browser AI SDK for the full agent
loop, and third-party agent cores are not designed around this product's
permit model or SQLite schema.

## Decision

Split the problem:

| Layer | Decision |
|---|---|
| Provider clients, wire formats, streaming events, tool-call fragments, reasoning, usage | **Buy:** Rig's model layer behind our own `ChatModel` trait |
| Agent loop, tool exposure, approvals, permits, policies, compaction, budgets, persistence, audit | **Build:** `crates/agent` services and `crates/agent-engine-native` |
| MCP protocol | **Buy:** `rmcp` |

### Provider layer

- `ChatModel`, `ChatRequest`, `ModelEvent`, `ModelInfo` and `LlmError` are our
  types in `agent-api`. No Rig type appears outside `crates/llm`.
- `crates/llm` converts our request and stream events to and from Rig. Only
  this crate may depend on `rig-core`; CI enforces this with
  `cargo metadata`.
- Rig is used for its model layer only: provider clients and single-call
  streaming. Rig's `Agent`/`AgentRun` is **not** used, and no library state is
  serialized into our database.
- The exact Rig version is pinned. It is pre-1.0 and changes often, so
  contract tests with recorded SSE streams run on every upgrade.
- Provider HTTP goes through our shared `crates/net` client so proxy, OS trust
  store and timeouts apply. Spike R6 checks this.
- Covered providers: OpenAI Chat Completions (also Ollama, LM Studio, vLLM
  and other compatible servers through a custom base URL), OpenAI Responses,
  Anthropic Messages and OpenRouter (including cost reporting).
- Codex is experimental and may be implemented as a Rig custom provider or
  directly on `reqwest` behind the same trait. It needs device-code login,
  account headers, `store: false` and its request restrictions.
- Provider keys are stored in the keychain and passed to the client only when
  it is built. OAuth flows use the system browser with a deep link or loopback
  redirect; Codex refresh is single-flight.

### Agent loop and persistence

- The loop is ours because it is where the security guarantees live: every
  tool runs through `ToolHost`, every write needs a `Permit` from the `Gate`,
  and `Mailbox::write` requires a permit by type.
- Saved runs use our versioned SQLite schema (`chat_messages`, `tool_calls`,
  `pending_approvals`, `runs`, plus disposable `engine_state`). A pending
  approval is saved state, not a live library future. A run survives restart
  and resumes after approve or deny.
- Provider-specific fields that must be echoed back are stored as opaque,
  versioned blobs. If they become unusable after an upgrade, history is
  resent without them.
- Budgets cover steps, tokens, cost and wall-clock time. Cancellation drops
  the model stream promptly.
- The extension's compaction and scoped-history rules are reimplemented. Tool
  results older than N turns are summarized; mailbox results stay tied to the
  account they came from.

### When to revisit

- If Rig's breaking changes cost real effort across two or three upgrades,
  replace the `ChatModel` implementation with `genai`. Nothing outside
  `crates/llm` should change.
- If multi-agent orchestration or vector-based tool retrieval becomes an
  immediate need, consider Rig's `Agent` for those features only. Persistence
  stays in our schema and the loop stays behind `AgentEngine`.
- If a provider needs behaviour that neither Rig nor a thin custom provider
  can express, implement that provider directly on `reqwest` behind
  `ChatModel`. That is a local change, not a new architecture.

## Consequences

**Positive**

- Provider churn is isolated in one crate and absorbed by contract tests.
- Approval, permit, audit and persistence semantics stay under our control and
  are testable without a model.
- A provider can be swapped without changing the UI, tools, store or agent
  loop.
- The same core supports local models, cloud models and a future CLI.

**Negative**

- We own the loop, compaction, budgets and resumable-run logic. That is more
  code to test than delegating to a library.
- Rig is pre-1.0; pinned upgrades still need time and recorded stream tests.
- Codex may need a custom transport, which is maintenance the other providers
  do not need.
- The abstraction adds a conversion layer between our types and Rig's.

**Follow-ups**

- Keep the `cargo metadata` boundary check in CI: only `crates/llm` may depend
  on Rig, and no core crate may depend on `tauri`.
- Add recorded-stream contract tests for text, parallel tool calls, reasoning,
  errors and usage before enabling a provider by default.
- Run R6 through `agent-conformance`, not ad-hoc tests. R6 covers streaming,
  approval pause/resume across restart, HTTP through `crates/net`, and
  cancellation.

## Alternatives considered

- **Use Rig's `Agent`/`AgentRun` directly.** Rejected: persistence would be a
  library format, approvals and permits would sit outside our gate, and a
  Rig upgrade could change saved chats.
- **Use a hosted agent platform or vendor SDK.** Rejected: usually cloud
  bound, not Rust, and incompatible with Local-only mode.
- **Write every provider client directly on `reqwest`.** Rejected for v1:
  more generic work than the product needs, and every provider API change
  becomes ours.
- **Use `genai` as the primary provider layer.** A reasonable library, but the
  plan selects Rig for its current provider and streaming coverage. Kept as
  the fallback behind the same trait.
- **Port the extension's Vercel AI SDK agent.** Rejected: it is TypeScript,
  designed for the browser, and would move the security boundary into the
  webview.

## References

- [PLAN-platform.md §7.0 — build or buy](../../PLAN-platform.md#70-build-or-buy)
- [PLAN-platform.md §7.3 — providers](../../PLAN-platform.md#73-providers-rig-behind-our-trait)
- [PLAN-platform.md §10 — spike R6](../../PLAN-platform.md#10-spikes-before-or-alongside-phase-s)
- [ADR 0007 — swappable agent engine](0007-swappable-agent-engine.md)
