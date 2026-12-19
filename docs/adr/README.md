# Architecture decision records

This directory records the decisions behind the platform plan in
[PLAN-platform.md](../../PLAN-platform.md). An ADR describes a choice and its
consequences; it does not prove that an unverified spike passed. Current
evidence for the architecture gates (R1–R7) is tracked in
[docs/platform-validation.md](../platform-validation.md).

| ADR | Title | Status |
|---|---|---|
| [0001](0001-repo-layout.md) | Repository layout: one Cargo workspace and npm workspaces | Accepted |
| [0002](0002-shell.md) | Desktop shell: Tauri v2 with a Rust core, Electron as fallback | Accepted, conditional on R1 and R2 |
| [0003](0003-rust-core.md) | Shared Rust core with a thin, untrusted webview | Accepted |
| [0004](0004-ews-hand-written.md) | Hand-written EWS SOAP client on `quick-xml` | Accepted |
| [0005](0005-sqlite-sqlcipher.md) | SQLite with FTS5 and SQLCipher at rest | Accepted, conditional on R3 |
| [0006](0006-agent-build-vs-buy.md) | Buy the provider layer, build the agent loop and persistence | Accepted |
| [0007](0007-swappable-agent-engine.md) | Engine-neutral `agent-api` and a conformance adoption gate | Accepted |
| [0008](0008-in-app-mail-rendering.md) | In-app mail rendering in a Shadow DOM | Accepted |
| [0009](0009-background-triage.md) | Background AI triage, categories and rules | Accepted |
| [0010](0010-agent-context-and-refs.md) | Agent context snapshots and host-assigned citation refs | Accepted |

## Rules

- Numbers are never reused. A replacement decision gets the next number and
  marks the old ADR `Superseded by NNNN`.
- Status is one of `Proposed`, `Accepted`, `Superseded`, or `Rejected`.
  A conditional acceptance names the gate and the fallback trigger.
- Each ADR links the sections of [PLAN-platform.md](../../PLAN-platform.md)
  and any related ADRs that carry the full detail.
- Update the ADR when a gate closes. Do not rewrite history to make a recorded
  limitation disappear; add the new evidence and a follow-up decision.
