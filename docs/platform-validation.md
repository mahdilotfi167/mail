# Platform validation and delivery gates

See [PLAN-platform.md](../PLAN-platform.md) for phase exit criteria. A blocked or partial spike does not select the fallback architecture; record a failure only when the relevant test can run and fails.

The owner initially waived live Exchange as a delivery gate and subsequently made the test mailbox available. Live checks below are read-only; write and approval verification still uses synthetic Mock Exchange data. The real-message render comparison and live-mailbox soak remain unverified.

## Baseline

Before and after moving the extension, `npm run check` passed: typecheck, 141 tests in 16 files, and both production bundles. The extension scripts, tests and OWA fixtures now live together under `legacy/extension/`. New EWS fixtures can live under root `tests/fixtures/ews/`.

## D4 verification in progress

Run only one build at a time on the shared Linux host. Reuse the root Cargo target rather than compiling dependencies in scratch workspaces. For local Rust verification, use `CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 nice -n 12 cargo test --workspace --locked -- --test-threads=1`. Check available memory and disk before native packaging, including Docker storage, and do not overlap packaging with workspace tests.

The native smoke container is limited to one CPU, one Cargo job, and 3 GiB of RAM without swap. Its script checks free space before starting and stops the container if the build filesystem drops below roughly 3 GB free.

The December 9 Linux amd64 preview was rebuilt in the primary checkout using the existing Cargo cache, with one job, a one-CPU quota, a 3 GiB memory cap, no build swap, and a disk and available-memory check before each build. Both native WebDriver runs passed all 10 checks: Tauri launch, native IPC, encrypted Mock Exchange connection, three seeded inbox messages, and the requested decision through the dedicated approval window (deny in one run, approve in the other). The Rust integration test separately checks that approval saves exactly one draft and denial saves none. The [native smoke script](../apps/desktop/scripts/native-build-smoke.sh) can reproduce these two paths with `SMOKE_APPROVAL_DECISION=deny` and `SMOKE_APPROVAL_DECISION=approve`.

The unsigned debug preview is `apps/desktop/dist-native/mail-agent_0.1.0_amd64.deb` (SHA-256 `888425d46ccbeea66479c1a9febe400f84e05b4943dbc4f3c9936b278bcf3355`). The extracted executable matches the smoke-tested binary byte-for-byte; installing the package was not exercised. Production Exchange has [manual NTLM/keychain setup](d4-exchange-signin-contract.md); the production EWS client passed live `GetFolder`, but the complete native keychain onboarding and live sync were not exercised. The [loopback model launcher configuration](../apps/desktop/README.md#local-assistant-optional) is opt-in. The model protocol is covered by loopback fixtures, not a live model run.

The locked Rust workspace suite passed 222 tests (3 ignored by default). The runtime connects to Mock Exchange, synchronizes and reads the inbox, changes read state, and indexes a saved draft and a synthetic sent message in Drafts and Sent Items, respectively. The agent service suite exercises approval, denial, expiry and restart from a serialized snapshot. Full D4 acceptance is still open: threaded replies and forwards, composer attachments, the outbox/conflict workflow, the plan's one-week live mailbox soak, and live write checks are not complete.

Run the same backend checks with `cargo test --workspace --locked`. To run the standalone synthetic service for a desktop smoke, keep its unauthenticated listener on loopback:

```bash
cargo run --manifest-path tools/mock-exchange/Cargo.toml -- --listen 127.0.0.1:8080 --none
```

Use `http://127.0.0.1:8080/EWS/Exchange.asmx` as the mock endpoint. The service is seeded with synthetic mail and changes made to it are discarded when it stops.

The focused runtime smoke also injects a server failure on send and checks that the runtime makes exactly one write attempt. Desktop UI type checking, the design-token check, all 14 UI tests, and the production frontend build passed. The UI tests include the metadata-only Exchange form and its initial-sync error state.

## Four-spec desktop rollout (December 11)

Validation on `platform/spec-rollout` used one heavy job at a time, one CPU, and a 3 GiB memory cap. The final Linux debug executable passed all 10 native WebDriver checks in separate approve and deny runs against Mock Exchange. The Rust integration test separately verified that approval saves exactly one draft without sending and denial writes nothing.

- Desktop UI: 115 tests passed, including keyboard range selection and reader fallback. Type checking, token lint, capability checks, and the production UI bundle passed.
- Runtime: 112 unit tests and 10 integration tests passed, including streaming delivery and polling fallback against Mock Exchange. The same run passed 25 store tests, including rejection of stale message details after a newer sync. Strict Clippy passed for the store, runtime, and provider crates, including their test targets.
- Providers: 28 tests passed, including redaction before transmission and synthetic OpenRouter callback validation. Live OpenRouter sign-in was not exercised; Codex sign-in is not implemented.
- Sanitizer: 86 unit tests, four performance-budget checks, one doctest, and strict Clippy passed. The optional release scaling probe was not run.

After the Rust cleanup, the full locked workspace suite passed (350 tests, including two doctests; four ignored). The live Exchange test was not run in this rollout.

Native OS notification delivery and click-through, Windows accelerators, macOS menus, and the cross-platform attachment/link checks are still unverified. No package from this rollout has been published.

## Architecture gates

- **R1 — Exchange NTLM (live, 2026-12-09):** The [read-only diagnostic](../tools/spike-ntlm/README.md) ran successfully against `https://email.bluteam.ir/EWS/Exchange.asmx` both with proxies disabled and with the host's default proxy configuration. Each run completed one Inbox `GetFolder` and 20 `FindItem` requests with one connection, one NTLM handshake, and zero reauths (21 HTTP 200 responses and one HTTP 401 challenge). The production EWS client initially received HTTP 411; explicitly framing the empty NTLM negotiation request with `Content-Length: 0` fixed it, and its own read-only `GetFolder` integration test passed on both routes. No writes were performed or mailbox data printed. The default-configuration run does not establish that traffic took a particular proxy route, and reconnect after a real server reset is still only simulated in loopback tests. These checks do not exercise native Tauri sign-in.
- **R2 — WebKitGTK:** The [rendering report](../tools/spike-render/evidence/report.md) records 67 synthetic screenshot cases captured in both Chromium and native WebKitGTK in a disposable Linux container. A wide paper-mode table clipped in WebKitGTK and was fixed in the spike stylesheet. The native harness is a GTK host; Tauri and `mail://` are unverified. Full acceptance still needs a local-only comparison for 50 real messages sanitized with the Rust production configuration. The mailbox export is absent from this checkout.
- **R3 — SQLCipher:** The [Linux x86_64 report](../tools/spike-storage/artifacts/r3-linux.md) records 3,200 synthetic rows, rejection of wrong and missing keys, and a worst warm FTS p95 of 2.87 ms against the 50 ms target. Windows, macOS, Android, and iOS are unverified. This benchmark does not validate search recall or production key management.
