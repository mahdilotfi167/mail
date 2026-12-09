# 0003 — Shared Rust core with a thin, untrusted webview

- **Status:** Accepted
- **Date:** 2026-12-09
- **Deciders:** Project owner
- **Related:** [PLAN-platform.md](../../PLAN-platform.md) §4–§5, §7–§8, [ADR 0001](0001-repo-layout.md), [ADR 0002](0002-shell.md)

## Context

The desktop app, CLI, MCP server and optional relay all need the same
mailbox, storage, sync, search and agent behaviour. Platform-specific code —
keychains, notifications, file paths, the clock, background execution — must
not be duplicated in every frontend. At the same time, the webview displays
hostile mail HTML and must be treated as untrusted.

If the shell owns domain logic, the CLI and relay either duplicate it or
become thin wrappers around a running GUI. If the core depends on Tauri, it
cannot be tested headlessly or reused on mobile.

## Decision

Use one shared **Rust core** made of crates that never depend on `tauri`. The
Tauri app is an adapter: it wires windows, capabilities, tray, notifications
and platform services to core traits.

The layers are:

- **Webview (React):** UI only. No Exchange or provider network access, no
  secrets, no raw EWS XML. It receives `MailSummary`, sanitized `MailBody`,
  streamed `AgentEvent`s and similar normalized values.
- **App crate (`apps/desktop/src-tauri`):** commands, tray, windows, deep
  links, notifications, approval-sheet wiring, keychain and background glue.
- **Core crates:** `mailbox`/`core`, `ews`, `net`, `store`, `sync`, `agent`,
  `llm`, `mcp`, `docs`, `sanitize`, `secrets` and the engine crates.

Core crates receive platform services through traits rather than direct
dependencies: a `SecretStore`, notification sink, path provider and clock.
The app supplies the real implementations. Tests supply in-memory or fake
implementations.

The runtime is started once in Tauri's `setup` and stored in managed state.
It owns the account registry, sync workers, the agent scheduler and the MCP
server. It has graceful shutdown and writes `tracing` logs to a file. Mail
content and secrets are never logged.

The CLI (`apps/cli`) and the optional relay use the same core crates. They do
not start a webview or require a running desktop app.

### Security boundary

- `Mailbox::write` requires a single-use `Permit` at the type level, so a
  caller cannot write without the approval broker.
- The webview cannot mint permits. Approval clicks are accepted only from the
  dedicated approval window or sheet with its own capability scope.
- Every command validates its input with `serde` types and validation.
- Capabilities grant each window only the commands it needs; the mail-viewer
  iframe gets none.
- Credentials live in the OS keychain, are zeroized in memory and never cross
  IPC.

## Consequences

**Positive**

- Domain logic is testable without a display server or a Tauri build.
- The CLI, relay and later mobile targets reuse behaviour instead of
  reimplementing it.
- A compromised webview still cannot reach EWS, the keychain or an
  unapproved write.
- Core CI stays headless and faster because it does not link GUI libraries.

**Negative**

- More crates and trait boundaries than a single application crate.
- Platform capabilities must be injected explicitly, which adds wiring in the
  app.
- A shell change (for example to Electron) requires new app adapters even if
  the core survives.
- Core crates still carry native dependencies such as SQLCipher, so “no
  Tauri” does not mean “pure Rust, no C toolchain”.

**Follow-ups**

- Add a CI check that no crate under `crates/` depends on `tauri`. The
  workspace CI enforces this with `cargo metadata`.
- Keep `agent-api` free of `rig`, oi-kit and Tauri types so engines and
  providers remain replaceable (see [ADR 0007](0007-swappable-agent-engine.md)).
- Document each platform trait next to its implementation so mobile support
  does not guess at the contract.

## Alternatives considered

- **Put domain logic in the Tauri app crate.** Rejected: the CLI and relay
  would duplicate it, and headless tests would need a GUI stack.
- **A TypeScript core behind Electron or a local server.** Rejected as the
  primary design for the same reasons as [ADR 0002](0002-shell.md); it also
  moves NTLM, storage and the agent into a less suitable runtime.
- **A long-running local daemon that all clients call.** Rejected for v1: it
  adds lifecycle, authentication and packaging problems, especially on
  mobile, and does not remove the need for a Rust core.
- **Share code with the Chrome extension.** Rejected: the extension depends on
  OWA's logged-in browser session and has different security constraints.
  Its behaviour is a specification, not a library.

## References

- [PLAN-platform.md §5.1 — layers](../../PLAN-platform.md#51-layers)
- [PLAN-platform.md §5.2 — mailbox interface](../../PLAN-platform.md#52-the-mailbox-interface)
- [PLAN-platform.md §5.3 — inside the app](../../PLAN-platform.md#53-inside-the-app)
- [PLAN-platform.md §8 — security model](../../PLAN-platform.md#8-security-model)
- [ADR 0005 — SQLite and SQLCipher](0005-sqlite-sqlcipher.md)
- [ADR 0007 — swappable agent engine](0007-swappable-agent-engine.md)
