# Future experiment: third-party Rust agent engines

Status: **parked.** The current plan ([PLAN-platform.md §7](../../PLAN-platform.md#7-agent-design-rust)) uses our own native engine on Rig's model layer. This note records the alternatives so that we can test them later. The `agent-api` boundary and the conformance suite (§7.1) are designed to make a switch cheap: one adapter crate and one configuration value.

Facts below come from project docs and crates.io as of **2026-12-08**. None of these libraries has been run in this project yet.

## Candidates

### 1. oi-kit (from goose) — primary candidate

- **What it is:** the reusable Rust crates behind the goose agent. It is maintained in [`aaif-goose/goose`](https://github.com/aaif-goose/goose); goose is part of the Agentic AI Foundation at the Linux Foundation. License: Apache-2.0.
- **Crates:** `oi-kit-agent` (the agent loop), `oi-kit-provider-types` (`Provider` trait, messages, usage), providers (OpenAI, Anthropic, Gemini, Azure, Databricks, Ollama, OpenAI-compatible, with declarative JSON provider definitions), and `oi-kit-context-management` (compaction). Python and Kotlin bindings cover providers, streaming and compaction, but not the agent runtime.
- **History:** published as `goose-agent` (the "GDK") from August 2026, and renamed to `oi-kit-*` on 2026-11-19 (goose PR #13447). Latest seen: `oi-kit-agent 0.1.0-alpha.16` (2026-11-25), MSRV 1.95. **Alpha:** the API may change between releases.
- **Why it fits our design:**
  - The loop is a **state machine of ordered steps** (`Operation`). Each step may pass, apply effects, or **yield** to the application. Our native engine uses the same shape on purpose (PLAN-platform §7.1, rule 7).
  - **Behavior is derived from the saved conversation.** The machine reloads the session between passes and never caches it. Resuming after a restart is natural.
  - **We own storage.** We implement `SessionLoader` and `EffectHandler`; it has no embedded database. Effects include `AppendMessage`, `ReplaceConversation`, `PatchToolRequestMeta` and `SetMessageVisibility`, and custom effects are supported.
  - **Approval pauses are a documented pattern:** an operation before inference that yields while any tool call is still open.
  - Tools are typed `rmcp` tools (`SyncTool`, `AsyncTool`, or a `ToolProvider` for tools discovered per session). We already use `rmcp`.
  - It also builds for `wasm32-unknown-unknown` without Tokio.
- **Open questions to answer in the experiment:**
  1. Can its `Provider` wrap our `ChatModel`, or can its providers sit behind `ChatModel`, with our `crates/net` HTTP client (proxy, OS trust store)?
  2. Can a Codex (ChatGPT device-code) provider be added?
  3. Does it build and run on Android and iOS inside Tauri?
  4. Can our `Gate` be enforced as an operation, while `ToolHost::execute` still refuses writes without a permit?
  5. Can it continue a thread created by our native engine, and the reverse, at turn and pending-approval boundaries?
  6. How often does its API break across releases?

### 2. ADK-Rust (zavora-ai) — watch

- [`zavora-ai/adk-rust`](https://github.com/zavora-ai/adk-rust), Apache-2.0, version 3.0.0 (2026-11-30), 51 crates, about 1M total downloads. Gemini is the default provider; OpenAI, Anthropic, Ollama, OpenRouter and others are behind features.
- 3.0 adds **governance** (one authorized path for every tool call, default-deny policies, approvals that survive restarts and are bound to a call fingerprint, run budgets and spend caps, an action ledger against duplicate non-idempotent calls, a signed audit log) and **durability** (resume from checkpoint after a crash, cron and webhook wake-ups).
- **Concerns:** it is a whole platform with its own stores and a large dependency tree, so our security model would have to fit its model. The harness and kernel crates are Beta.
- **When to look again:** if we want a ready-made scheduler and wake-up kernel for automations (phase D6), or for ideas on governance and the action ledger.

### 3. codex-core (OpenAI) — not a fit

- The engine behind Codex CLI, in the `codex-rs` workspace (about 70 crates), Apache-2.0. It is described as intended for embedding, but it is built for coding agents (sandboxes, shell, file patches), and its public API is not stable.
- **When to look again:** only if it is published as a stable, general-purpose crate.

### 4. Rig `Agent` / `AgentRun`

- Already a dependency (model layer only). Its `AgentRun` can be driven step by step and serialized for durable approvals. We don't use it, because saved runs would use Rig's format (PLAN-platform §7.0).

## How to run the experiment

1. Create `crates/agent-engine-<name>` that implements `agent_api::AgentEngine` using the candidate. Do not change any other crate. If that turns out to be impossible, record which contract got in the way. It might be a design flaw in `agent-api`.
2. Map our types to and from the candidate's types: `Message`/`Part`, `ToolSpec` to its tool format, its events to `AgentEvent`, and `Effect`s through `ConversationStore`. Engine-private state goes only in the disposable `engine_state` table.
3. Run the full `agent-conformance` suite and the agent evals (injection, policy limits) against it.
4. Run the cross-engine tests: start a thread with the native engine, then continue it with the candidate at a turn boundary and a pending-approval boundary, and the reverse.
5. Measure binary size, compile time, memory use, and a mobile build.
6. Write the result as an ADR (`docs/adr/00NN-agent-engine-<name>.md`): adopt, keep watching, or reject.

## Adoption criteria

- It passes 100% of `agent-conformance` and the evals, including the cross-engine tests.
- It requires **no** changes outside its adapter crate, apart from additive, backward-compatible changes to `agent-api`.
- It works with our `ChatModel` and HTTP client, or offers something equivalent through the adapter.
- It builds on every target we ship at the time (Linux and Windows at least; Android and iOS once phase M starts).
- Its API has been stable across at least two releases, or it has reached a non-alpha release.
- It brings a clear benefit over the native engine: features we would otherwise build, less code to maintain, or better behavior in the evals.
