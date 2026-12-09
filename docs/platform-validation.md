# Platform validation and delivery gates

See [PLAN-platform.md](../PLAN-platform.md) for phase exit criteria. A blocked or partial spike does not select the fallback architecture; record a failure only when the relevant test can run and fails.

For delivery through D4, the owner waived direct Exchange access as a gate. Use the standard EWS operations documented in the plan against Mock Exchange for verification. This does not establish compatibility with the production mailbox, corporate proxy or certificate chain. The real-message render comparison and live-mailbox soak remain unverified.

## Baseline

Before and after moving the extension, `npm run check` passed: typecheck, 141 tests in 16 files, and both production bundles. The extension scripts, tests and OWA fixtures now live together under `legacy/extension/`. New EWS fixtures can live under root `tests/fixtures/ews/`.

## D4 verification in progress

Run only one build at a time on the shared Linux host. Reuse the root Cargo target rather than compiling dependencies in scratch workspaces. For local Rust verification, use `CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 nice -n 12 cargo test --workspace --locked -- --test-threads=1`. Check available memory and disk before native packaging, including Docker storage, and do not overlap packaging with workspace tests.

The native smoke container is limited to one CPU, one Cargo job, and 3 GiB of RAM without swap. Its script checks free space before starting and stops the container if the build filesystem drops below roughly 3 GB free.

The constrained Linux build produced `apps/desktop/dist-native/mail-agent-desktop` (debug executable). Native WebDriver smoke passed all 10 checks in each of two runs: Tauri launch, native IPC, encrypted Mock Exchange connection, three seeded inbox messages, and the requested decision through the dedicated approval window (deny in one run, approve in the other). The Rust integration test separately checks that approval saves exactly one draft and denial saves none. `REUSE_SMOKE_APP=1 bash apps/desktop/scripts/native-build-smoke.sh --no-build-image` reruns smoke without rebuilding the app. Set `SMOKE_APPROVAL_DECISION=approve` to exercise approval instead.

That executable was bundled as the unsigned Debian preview `apps/desktop/dist-native/Mail Agent_0.1.0_amd64.deb`. The package metadata was inspected, and the packaged executable has the same SHA-256 as the smoke-tested binary. Installation on the host was not exercised. This preview connects to Mock Exchange; production account setup and full D4 acceptance are still open.

The locked Rust workspace suite passed with 62 runtime tests, 19 agent conformance scenarios, and 19 EWS tests. The runtime connects to Mock Exchange, synchronizes and reads the inbox, changes read state, and indexes a saved draft and a synthetic sent message in Drafts and Sent Items, respectively. The security suites passed 32 sanitizer and 22 secrets tests. The agent service suite exercises approval, denial, expiry and restart from a serialized snapshot. The desktop release still needs a native smoke run and an approval exercised through the desktop approval window.

Run the same backend checks with `cargo test --workspace --locked`. To run the standalone synthetic service for a desktop smoke, keep its unauthenticated listener on loopback:

```bash
cargo run --manifest-path tools/mock-exchange/Cargo.toml -- --listen 127.0.0.1:8080 --none
```

Use `http://127.0.0.1:8080/EWS/Exchange.asmx` as the mock endpoint. The service is seeded with synthetic mail and changes made to it are discarded when it stops.

The focused runtime smoke also injects a server failure on send and checks that the runtime makes exactly one write attempt. The production frontend build (`npm run build:ui -w apps/desktop/ui`) passed; this builds the browser assets and does not produce a native desktop executable.

## Architecture gates

- **R1 — Exchange NTLM:** The [read-only diagnostic](../tools/spike-ntlm/README.md) exercises connection reuse and reconnects against a synthetic loopback server. The audit resolved the target hostname, but the HTTPS connection timed out. The live acceptance run needs a reachable network and an authorized test mailbox. Capture results for the direct and usual-proxy routes separately: one `GetFolder`, 20 successful `FindItem` calls, one handshake per connection, and recovery after a server-side reset. Keep credentials and mailbox content out of the evidence.
- **R2 — WebKitGTK:** The [rendering report](../tools/spike-render/evidence/report.md) records 67 synthetic screenshot cases captured in both Chromium and native WebKitGTK in a disposable Linux container. A wide paper-mode table clipped in WebKitGTK and was fixed in the spike stylesheet. The native harness is a GTK host; Tauri and `mail://` are unverified. Full acceptance still needs a local-only comparison for 50 real messages sanitized with the Rust production configuration. The mailbox export is absent from this checkout.
- **R3 — SQLCipher:** The [Linux x86_64 report](../tools/spike-storage/artifacts/r3-linux.md) records 3,200 synthetic rows, rejection of wrong and missing keys, and a worst warm FTS p95 of 2.87 ms against the 50 ms target. Windows, macOS, Android, and iOS are unverified. This benchmark does not validate search recall or production key management.
