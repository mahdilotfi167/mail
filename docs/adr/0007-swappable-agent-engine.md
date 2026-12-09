# 0007 — Engine-neutral `agent-api` and a conformance adoption gate

- **Status:** Accepted
- **Date:** 2026-12-09
- **Deciders:** Project owner
- **Related:** [PLAN-platform.md](../../PLAN-platform.md) §7.1–§7.2, §12, [ADR 0006](0006-agent-build-vs-buy.md)

## Context

The first engine is our own step pipeline (`agent-engine-native`). A future
engine — for example oi-kit from goose, ADK-Rust or codex-core — may handle
multi-agent work or tool retrieval better. Switching should not require
rewriting the UI, the SQLite schema, saved chats, tools, approvals, providers
or the audit log.

At the same time, an engine must never be able to bypass approvals or write
directly to Exchange. The boundary has to be a security boundary, not only a
code-organisation preference.

## Decision

Separate three concerns:

1. **Contracts** — our types and traits in `crates/agent-api`.
2. **Agent services** — our rules in `crates/agent`, implemented as
   `ToolHost`, `Gate` and `ContextPolicy`.
3. **The engine** — the replaceable loop in `crates/agent-engine-native` or a
   later `agent-engine-<name>` crate.

### Crate boundaries

| Crate | Contains | May depend on |
|---|---|---|
| `agent-api` | `Message`, `Part`, `ToolSpec`, `ToolCall`, `ToolOutcome`, `AgentEvent`, `RunId`, `RunStatus`, `RunLimits`, `TurnInput`, `ApprovalDecision`, `Permit`; traits `AgentEngine`, `ConversationStore`, `ToolHost`, `Gate`, `ContextPolicy`, `ChatModel` | `serde`, `futures`, `tokio-util`. No Rig, oi-kit or Tauri. |
| `agent` | Tool registry (mailbox tools from the operation catalog, built-ins, MCP), approval broker, policies, permits, audit log, prompt builder, untrusted-data wrapper, compaction, budgets | `agent-api`, `core`, `store`, `mcp` |
| `agent-engine-native` | Our step pipeline | `agent-api`, `llm` |
| `agent-engine-<name>` | An adapter for a third-party engine | `agent-api`, that engine's crates |
| `agent-conformance` | Engine-independent scenario suite | `agent-api`, mock models |

The app, commands, CLI and MCP server depend only on `agent-api` and `agent`.
Exactly one place — the runtime builder in `crates/core` — chooses an engine
from configuration (`agent.engine = "native"`).

### Contracts

```rust
pub trait AgentEngine: Send + Sync {
    fn id(&self) -> &'static str; // "native", "oikit", ...
    fn run(&self, ctx: RunContext, input: TurnInput) -> BoxStream<'static, AgentEvent>;
    fn resume(&self, ctx: RunContext, run: RunId, decisions: Vec<ApprovalDecision>)
        -> BoxStream<'static, AgentEvent>;
    fn cancel(&self, run: &RunId);
}

pub struct RunContext {
    pub thread: ThreadId,
    pub store: Arc<dyn ConversationStore>,
    pub tools: Arc<dyn ToolHost>,
    pub gate: Arc<dyn Gate>,
    pub context: Arc<dyn ContextPolicy>,
    pub model: Arc<dyn ChatModel>,
    pub limits: RunLimits,
    pub cancel: CancellationToken,
}
```

`ToolHost::execute` is the only way to run a tool. `Gate` returns
`Allow`, `NeedsApproval(Review)` or `Deny(Reason)`, and `redeem` turns a user
decision into a single-use `Permit`. `Mailbox::write` requires a `Permit` at
the type level.

### Rules that keep a switch cheap

1. **Security sits below the engine, not in it.** A new or buggy engine may
   call tools in the wrong order, but it cannot skip an approval.
2. **The store is the source of truth.** An engine loads state from
   `ConversationStore` at each step and writes `Effect`s back. It keeps
   nothing important in memory.
3. **Engine-private state is disposable.** Extra state goes in `engine_state`
   keyed by run and engine ID. It can be deleted at any time; the engine must
   rebuild it from the conversation.
4. **One event vocabulary.** The UI, IPC bindings, audit log and tests use
   only `AgentEvent`. Adapters translate their engine's events into it.
5. **Providers stay separate.** Engines call models only through `ChatModel`.
   Provider choice and engine choice are independent.
6. **Tool definitions are ours.** `ToolSpec` (name, description, JSON Schema,
   read/write class, data-egress flag) is converted into each engine's tool
   format by its adapter. Tools are never written against a library's trait.
7. **The native pipeline is portable.** Its ordered steps —
   cancel/budget → compaction → approval wait → approved writes → reads →
   inference → finish — match the shape used by oi-kit, so they can become
   another engine's operations later.
8. **The conformance suite decides.** Adoption requires passing the whole
   suite, not a demo.

### Switching procedure

A switch adds a new `agent-engine-<name>` crate, changes the configuration
value, and may add an adapter from `ChatModel` to that engine's provider
type. It must not change the UI, IPC, SQLite schema or saved chats, tools,
approval broker, policies, audit log, providers, MCP or evals.

### Adoption gate

`agent-conformance` runs the same scripted scenarios against any
`AgentEngine`:

- approve, deny and expiry;
- stale change keys;
- resume after a restart, including a run that paused for approval;
- parallel reads;
- cancel mid-stream;
- budget stop;
- unknown tool and invalid arguments;
- compaction that keeps mailbox results scoped to their account;
- prompt-injection evals;
- resuming a thread started by the native engine.

CI runs the suite against the stub engine and the native engine. An engine is
adopted only when every scenario passes. A failure is fixed or the engine is
not adopted; the suite is not relaxed to make an engine pass.

## Consequences

**Positive**

- The UI, store and security rules do not depend on an engine's internals.
- A future engine can be evaluated with a concrete, repeatable gate instead of
  a migration project.
- Saved chats, audit records and approvals remain ours across an engine
  change.
- The boundary makes it obvious when an engine tries to own persistence or
  provider types.

**Negative**

- The trait layer and adapters add code and a small runtime cost.
- The conformance suite must grow with every new engine behaviour; it is
  product infrastructure, not a one-off test.
- A third-party engine may need provider adaptation or may not fit the event
  model without translation.
- Exactly one engine is configured at a time, so a new engine is not a
  gradual per-user rollout in v1.

**Follow-ups**

- Keep `agent-api` free of `rig`, oi-kit and Tauri; CI checks the dependency
  graph.
- Add the two Phase S scenarios first (plain reply, approve-a-write), then
  extend to the full list before considering a second engine.
- Store only versioned, opaque provider fields in message blobs; never
  deserialize an engine's private state.
- When an engine is adopted, add an ADR that names the engine, its version and
  the conformance evidence.

## Alternatives considered

- **Hard-wire the native engine.** Rejected: the cost of a later switch would
  fall on the UI, store and security code, which is exactly what this ADR is
  meant to avoid.
- **Adopt a third-party engine now.** Rejected for v1: no Rust engine matches
  the product's approval/permit model, and persistence would move into a
  library without a conformance gate.
- **Support several engines at once.** Rejected for v1: it multiplies the test
  matrix and product surface before one engine is proven.
- **Put the engine inside `agent`.** Rejected: services and the loop have
  different change rates, and mixing them makes the security boundary harder
  to see and to test.

## References

- [PLAN-platform.md §7.1 — swappable agent engine](../../PLAN-platform.md#71-swappable-agent-engine)
- [PLAN-platform.md §7.2 — native engine](../../PLAN-platform.md#72-native-engine-our-loop)
- [PLAN-platform.md §12 — testing strategy](../../PLAN-platform.md#12-testing-strategy)
- [ADR 0006 — build vs buy](0006-agent-build-vs-buy.md)
