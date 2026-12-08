# Platform validation and delivery gates

See [PLAN-platform.md](../PLAN-platform.md) for phase exit criteria. A blocked or partial spike does not select the fallback architecture; record a failure only when the relevant test can run and fails.

## Baseline

Before moving the extension, `npm ci && npm run check` passed: typecheck, 141 tests in 16 files, and both production bundles. Repeat the same check from the extension workspace after the move. Keep the extension scripts, tests and OWA fixtures together so their relative paths remain valid; new EWS fixtures can live under root `tests/fixtures/ews/`.

## Architecture gates

- **R1 — Exchange NTLM:** The [read-only diagnostic](../tools/spike-ntlm/README.md) exercises connection reuse and reconnects against a synthetic loopback server. The audit resolved the target hostname, but the HTTPS connection timed out. The live acceptance run needs a reachable network and an authorized test mailbox. Capture results for the direct and usual-proxy routes separately: one `GetFolder`, 20 successful `FindItem` calls, one handshake per connection, and recovery after a server-side reset. Keep credentials and mailbox content out of the evidence.
- **R2 — WebKitGTK:** The [rendering report](../tools/spike-render/evidence/report.md) records 67 synthetic screenshot cases captured in both Chromium and native WebKitGTK in a disposable Linux container. A wide paper-mode table clipped in WebKitGTK and was fixed in the spike stylesheet. The native harness is a GTK host; Tauri and `mail://` are unverified. Full acceptance still needs a local-only comparison for 50 real messages sanitized with the Rust production configuration. The mailbox export is absent from this checkout.
- **R3 — SQLCipher:** The [Linux x86_64 report](../tools/spike-storage/artifacts/r3-linux.md) records 3,200 synthetic rows, rejection of wrong and missing keys, and a worst warm FTS p95 of 2.87 ms against the 50 ms target. Windows, macOS, Android, and iOS are unverified. This benchmark does not validate search recall or production key management.
