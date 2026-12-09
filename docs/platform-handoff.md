# Mail Agent platform handoff — 2026-12-09

Start with [PLAN-platform.md](../PLAN-platform.md), [DESIGN.md](../DESIGN.md), and the [validation log](platform-validation.md). The current milestone is a Linux amd64 preview against synthetic Mock Exchange. Full D4 acceptance is open. The previous host could not reach production Exchange; live access was waived for this preview. The next machine can validate the existing standard EWS implementation against an authorized test mailbox.

## Code and evidence

- **Workspace:** Rust toolchain pinned in `rust-toolchain.toml`; Cargo and npm lockfiles are checked in. The Chrome extension moved to `legacy/extension/` with its scripts, tests and OWA fixtures. `npm run check` passed after relocation (141 tests and both bundles).
- **Desktop:** `apps/desktop/ui` is the bilingual React frontend; `apps/desktop/src-tauri` is the native shell. See [IPC contract](../apps/desktop/CONTRACT.md). Browser fixtures simulate more features than native IPC implements. The separate approval window calls dedicated commands; the main window cannot dispatch approval decisions.
- **Mailbox:** `crates/ews` owns the SOAP transport, request and response types, Basic and NTLM, and typed errors. `tools/mock-exchange` is the synthetic server. `crates/app-runtime` connects the shell to EWS, SQLCipher, transactional sync, local search and body sanitization. Mock integration covers inbox sync/read, read-state changes, draft save/edit/send, and exactly one attempt after an ambiguous failure. Calendar list/create/update/delete and automatic reply/inbox-rule helpers have mock tests; audit the UI wiring for full coverage.
- **Agent:** `agent-api`, `agent`, `agent-engine-native`, `agent-conformance`, and `llm` hold the engine boundary, authorization, encrypted state and provider adapters. Mock desktop chat uses an explicit fixture, with a separate `agent_fixture_draft` scenario. The Rust integration test verifies approval saves exactly one draft (never sends) and denial saves none. Encrypted-store conformance tests cover reopen/resume and permit replay rejection. The desktop does not yet configure a real model; the direct OpenAI-compatible adapter has local SSE tests, while the Rig feature is unverified.
- **Observed native result:** Linux debug build and two real WebDriver runs passed 10/10 checks each: app launch, IPC, encrypted Mock Exchange connection, seeded inbox, and approve/deny via the dedicated approval window. The unsigned Debian preview was assembled from the same executable and its contents were inspected; it was not installed on the host. The generated package and binary are ignored, so rebuild them on the next machine if needed. No Windows native result or hosted CI run was verified here.

## Reproduce with bounded resources

```bash
npm ci
npm run check
npm run check -w apps/desktop/ui
CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test --workspace --locked -- --test-threads=1
bash apps/desktop/scripts/native-build-smoke.sh
```

Run these **sequentially**. Parallel Rust scratch builds previously exhausted CPU, memory, and disk. Reuse one Cargo target, check available RAM and free disk (including Docker storage), and keep the smoke script's one-CPU/one-job/3 GiB cap and disk cutoff. After building, reuse the native binary with `REUSE_SMOKE_APP=1 bash apps/desktop/scripts/native-build-smoke.sh --no-build-image`; add `SMOKE_APPROVAL_DECISION=approve` for the approve path. The native harness uses a disposable Mock Exchange server. For manual demo use, start `cargo run --locked -p mock-exchange -- --none` and connect to `http://127.0.0.1:8080/EWS/Exchange.asmx`.

## Finish on the Exchange-connected machine

1. **Validate the live protocol before enabling writes.** Follow the [R1 runbook](../tools/spike-ntlm/README.md) with an authorized account: `GetFolder` plus 20 `FindItem` calls, connection reuse/reset, and the normal corporate proxy route. Keep credentials, authorization headers and mailbox content out of logs and Git. Verify manual EWS URL, TLS/CA handling, and Autodiscover separately. Record the server/version and observed results rather than assuming mock parity.
2. **Finish native account setup.** The current runtime connects only to loopback Mock Exchange. Add production account configuration and native-only credential entry/keychain wiring; do not send passwords through the general webview command. Validate wrong credentials, session expiry, restart/account restoration, offline cache, attachment open/save, and production `mail://` isolation. Run the real-mail WebKitGTK comparison locally with the sanitized corpus; keep the corpus out of Git.
3. **Close D2/D3 gaps.** Verify streaming notification or fallback sync, offline behavior and latency; exercise Windows/native SSPI where required. Wire real provider configuration and streaming to desktop IPC, verify provider policy/Local-only behavior, durable activity/audit, and the approval flow across app restart. Keep approval authority below the engine and preserve change-key binding, expiry and single use.
4. **Close D4 gaps.** Use the phase checklist in the plan: verify reply/forward and attachments, flags/categories/moves/soft-delete, folder/calendar/contact flows, automatic replies, inbox rules, and outbox reconciliation. Some functions exist in EWS or browser fixtures without a native UI path. Test each real write only on an authorized test mailbox and complete the plan's daily-use soak. Do not retry an uncertain write; reconcile first. Rerun native package smoke and platform checks before declaring D4 complete.
