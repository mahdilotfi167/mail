# Live E2E: Phase 0 operator guide

These are JSON shell tools for the [live test plan](../../docs/e2e-live-test-plan.md), not a round or cleanup runner. Use Node 22.12+, the repo's npm dependencies, a real Linux display, and an embedded-UI debug build with the `app-runtime` feature. No dev server or IPC bridge is needed. The smoke and spike do not send or modify mail.

## Set up the run

1. Check available memory and disk. Under the build cap (pick an allowed CPU instead of `0` if needed), install the driver and build the inspector:

   ```sh
   free -h
   df -h . /tmp/opencode
   systemd-run --user --scope -p MemoryMax=3G -p MemorySwapMax=0 -p AllowedCPUs=0 env CARGO_BUILD_JOBS=1 cargo install tauri-driver --locked --version 2.2.0
   systemd-run --user --scope -p MemoryMax=3G -p MemorySwapMax=0 -p AllowedCPUs=0 env CARGO_BUILD_JOBS=1 cargo build --locked -p mail-agent-store --example e2e-inspect-store
   cargo install --list | grep -A1 '^tauri-driver'
   dpkg-query -W webkit2gtk-driver libwebkit2gtk-4.1-0
   ```

2. Create a fresh private run directory. Exit the regular app before copying, or pass its PID as the final argument after verifying `/proc/<pid>/exe`. Use a matching executable path. The script refuses other running desktop instances and never overwrites a previous backup.

   ```sh
   export RUN=/tmp/opencode/e2e/your-run-id
   install -d -m 700 /tmp/opencode/e2e "$RUN"
   node tools/e2e/prepare-a.mjs "$RUN" /absolute/debug/mail-agent-desktop /absolute/debug/examples/e2e-inspect-store
   node tools/e2e/a.mjs serve "$RUN" /absolute/debug/mail-agent-desktop
   ```

   Keep `serve` running; it owns the **one** A session. `prepare-a` backs up the app data directory and copies only the active Exchange store, committed WAL if present, and saved session into the working directory. It checks the copy for queued writes before launch. The app runs with private `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, and `XDG_CACHE_HOME`, with automatic mark-read, notifications and provider profiles disabled in the copy. The OS keychain remains unchanged. On teardown stop `serve` with SIGINT or SIGTERM, then restart the regular app with its usual command, outside the test XDG environment. The original directory was not replaced or opened by A, so do **not** copy the working directory over it. Keep the backup private.

3. Use a separate Chrome profile for each mailbox. Leave remote debugging on loopback; a debugging port grants access to the profile. The operator signs in manually, once per profile, and opens Inbox. Do not copy or inspect profile contents or pass credentials to any CLI.

   ```sh
   install -d -m 700 /tmp/opencode/e2e/profile-b /tmp/opencode/e2e/profile-c
   google-chrome --remote-debugging-address=127.0.0.1 --remote-debugging-port=9232 --user-data-dir=/tmp/opencode/e2e/profile-b --new-window https://email.bluteam.ir/owa/
   google-chrome --remote-debugging-address=127.0.0.1 --remote-debugging-port=9233 --user-data-dir=/tmp/opencode/e2e/profile-c --new-window https://email.bluteam.ir/owa/
   ```

   **B / 9232 = `me.lotfi`**. **C / 9233 = `a.sedighi`**. Check `web.mjs B status` and `web.mjs C status` for `expectedAccount: true`. Each tester runs `web.mjs B open` or `web.mjs C open` and reuses the returned `tab` for that session. `close TAB` closes only that tester's tab, not Chrome or the sign-in tab.

## Smoke gates

```sh
node tools/e2e/smoke.mjs --self-test
flock -n "$RUN/lock-A" node tools/e2e/smoke.mjs --spike "$RUN"
node tools/e2e/smoke.mjs --status "$RUN"
flock -n "$RUN/lock-A" node tools/e2e/smoke.mjs --live "$RUN" "$B_TAB" "$C_TAB"
```

- `--self-test` is offline and capped at 25 seconds. It checks CLI transport, JSON/safety guards and the count parser.
- `--spike` takes a snapshot, clicks an already-read, single-message row with automatic read-marking off, reads rendered text, and checks that read state stayed unchanged. It outputs only metrics, not mail text.
- `--live` requires A to be at its native live Inbox and both Outlook tabs to be signed in to the expected accounts. It uses Outlook's own startup response on a tester-tab reload to get the distinguished Inbox's total and unread counts and validate the account. It does not emit the full response, authentication data, or mailbox content. A count mismatch or unavailable oracle is a failed gate; don't start round 1.

## Tester commands

Both CLIs print a JSON object and exit nonzero on errors. Run `node tools/e2e/a.mjs help` and `node tools/e2e/web.mjs help` for syntax. `snapshot` returns a DOM-based accessibility-style tree and text (not the OS accessibility tree); on A, `shadow-text` and `frame-text` read rendered message content. `invoke` is restricted to read-only mail operations. Use a private evidence directory and keep login pages, irrelevant mail and secrets out of evidence.

The orchestrator owns `lock-A` and `lock-mailbox-write`; hold the appropriate lock for the **whole scenario**, not each command. For cases needing both, acquire `lock-mailbox-write` before `lock-A` consistently. A `click`, `type`, or `key` can change mailbox state. The CLI does not implement the write ledger, recipient checks or send cap; enforce those per the plan before any write. Read-only B/C work can run concurrently in separate tabs. Only open already-read unmarked messages unless you've verified that opening them won't mark them read on that surface. Unexpected logout is a hard stop, not an instruction to retry login.

For R8, run `e2e-inspect-store /path/to/ACCOUNT_ID.sqlite` against the working copy. It opens the source read-only, inspects a consistent in-memory copy including committed WAL data, and reports folder counts, missing senders, queued writes and cursor presence/timestamps. It does not expose cursor values, message content, the mailbox key, or `EWS_PASSWORD`.
