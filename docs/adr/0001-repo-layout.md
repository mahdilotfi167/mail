# 0001 — Repository layout: one Cargo workspace and npm workspaces

- **Status:** Accepted
- **Date:** 2026-12-09
- **Deciders:** Project owner
- **Related:** [PLAN-platform.md](../../PLAN-platform.md) §9.1–§9.2, [ADR 0002](0002-shell.md), [ADR 0003](0003-rust-core.md)

## Context

The repository currently contains a single npm package: the Manifest V3
Chrome extension. The platform plan adds a desktop client, a shared Rust core,
a CLI/MCP binary, mock Exchange tooling, and later mobile targets. The
extension is not being rewritten; it remains the lightweight OWA companion and
receives fixes only.

The new work needs three things at once:

1. A single place where core crates are versioned and tested together.
2. A reproducible frontend install for the desktop UI and the legacy
   extension.
3. A hard separation between the Tauri app (which may depend on platform
   libraries) and the core crates (which must stay portable and headless).

Copying extension code into the new app is explicitly not a goal. The
extension is a behavioural and protocol reference, not a library.

## Decision

Use one repository with the target layout from PLAN-platform §9.1:

- The root `Cargo.toml` is a workspace for `crates/*`. It owns shared
  dependency versions, workspace lints and profiles, with a pinned
  `rust-toolchain.toml` and a `deny.toml` for `cargo-deny`.
- Core crates live under `crates/` (`core`, `net`, `ews`, `store`, `sync`,
  `llm`, `agent-api`, `agent`, `agent-engine-native`, `agent-conformance`,
  `mcp`, `docs`, `sanitize`, `secrets`). A core crate must not depend on
  `tauri`.
- The desktop app lives under `apps/desktop`: `src-tauri/` for the Tauri
  host and `ui/` for the React application. The Tauri app crate and the
  standalone tool crates may keep their own workspace roots or be excluded
  from the root workspace so Tauri and tooling build graphs do not leak into
  core CI. They still follow the root version, lint and toolchain policy.
- `apps/cli/` holds the `mail-agent` binary. `tools/mock-exchange/`,
  `tools/capture/` and `tools/evals/` hold test and evaluation tooling.
- The root `package.json` declares npm workspaces for
  `apps/desktop/ui` and `legacy/extension`. There is one root lockfile, and
  workspace scripts are invoked with `npm ... --workspace <path>`.
- The current extension moves to `legacy/extension/` with `git mv` in its own
  commit, unchanged. Its scripts, tests and OWA fixtures move with it so
  relative paths remain valid. `npm run check` must pass from the new
  location before the move is considered complete.
- New EWS fixtures live under root `tests/fixtures/ews/`; the historical OWA
  fixtures stay with the extension under `legacy/extension/tests/fixtures/`.
- Cross-cutting planning and decision records stay at the root (`PLAN.md`,
  `PLAN-platform.md`, `DESIGN.md`, `docs/adr/`); EWS and OWA evidence lives in
  `docs/`.

## Consequences

**Positive**

- Core changes, their consumers and the UI can land in one commit and be
  reviewed together.
- One toolchain, one dependency policy and one CI entry point reduce version
  skew between the CLI, the desktop app and later mobile targets.
- The extension keeps a stable, isolated home with its existing test harness.
- The workspace boundary makes accidental dependencies on Tauri visible in
  review and in CI.

**Negative**

- The repository is larger and compile times are longer than a single crate.
- Moving the extension changes relative paths; scripts that assume the repo
  root must be updated and re-run from `legacy/extension/`.
- A single npm lockfile couples the UI and the extension upgrade cadence.
  This is accepted for Phase S; separate lockfiles would hide version drift.
- Contributors need both a Rust toolchain and Node.js, even for small changes.

**Follow-ups**

- Give every crate a short `README.md` stating what it owns and at least one
  test.
- Keep CI commands rooted at the workspace, not at individual crate folders.
- Add the extension move and the workspace skeleton as separate commits so a
  failing relative path is easy to bisect.
- Recheck the baseline recorded in
  [docs/platform-validation.md](../platform-validation.md) after the move:
  typecheck, 141 tests in 16 files, and both production bundles.

## Alternatives considered

- **Separate repositories for the app and the core.** Rejected for Phase S:
  every core change would need a version bump and a cross-repo change, and
  the protocol, store and UI are being designed together.
- **Keep the extension at the repository root and add a nested workspace.**
  Rejected: it leaves two competing `package.json` roots, ambiguous scripts
  and a confusing CI path.
- **Put every crate, including the Tauri app and tools, in one Cargo
  workspace.** Rejected as the default: platform GUI and SQLCipher/tool
  dependencies would be built for core CI and would slow or break headless
  checks. The app and tools can opt in later if the build graph stays clean.

## References

- [PLAN-platform.md §9.1 target layout](../../PLAN-platform.md#91-target-layout)
- [PLAN-platform.md §9.2 scaffolding steps](../../PLAN-platform.md#92-scaffolding-steps-phase-s)
- [ADR 0002 — desktop shell](0002-shell.md)
- [ADR 0003 — Rust core](0003-rust-core.md)
