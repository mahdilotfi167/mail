# Desktop WebDriver smoke

Native smoke test for the Tauri desktop app. It launches an **already-built**
app through `tauri-driver` and WebKitWebDriver, waits for the real window to
mount, starts the synthetic Exchange server with `--none`, and exercises the
real `mail_command` IPC through `connect_mock` and the seeded inbox.

It deliberately does not build the app, install npm packages, or touch the root
`package.json`. CI calls this harness directly from the Tauri job, where the app
and mock have already been compiled once.

## What is checked

| Check | Required | Notes |
|---|---|---|
| App binary exists | yes with `--require-app` | Discovered under `apps/desktop/src-tauri/target/{debug,release}` or `target/{debug,release}`, or supplied with `--app`/`DESKTOP_SMOKE_APP`. |
| Tauri window and UI root mount | yes | Waits for `document.readyState === "complete"` and non-empty `#root` (or body content if there is no `#root`). |
| Native `mail_command` bootstrap | yes by default | Invokes the real Tauri IPC and requires top-level `accounts` and `folders` arrays. `--allow-missing-bootstrap` is local bring-up only. |
| Mock Exchange | yes with `--require-mock` | Starts the prebuilt `mock-exchange` with `--none` on loopback, or uses `--mock-endpoint`. |
| `connect_mock` | yes once a mock is available | Calls the real `mail_command` `connect_mock` with the mock endpoint, then bootstraps the connected account. |
| Seeded inbox | yes with `--require-inbox` | Calls `list_conversations` for the connected inbox and fails on zero items. The synthetic seed has three messages. |
| Demo approval | optional | If bootstrap or an agent turn exposes a pending approval, opens the trusted approval window, calls `approval_list`, and exercises `approval_decide`. Skipped until the runtime provides a demo pending approval; `--require-approval` turns the skip into a failure. |

The harness never contacts a live Exchange server, never signs in with real
credentials, and never uses a real model. Approval decisions default to
`deny`; pass `--approval-decision approve` only when you intend to exercise the
draft-write path against the mock.

## Prerequisites

- Node.js 22 or newer (the harness uses the built-in `fetch`).
- `tauri-driver` 2.2.x:
  ```sh
  cargo install tauri-driver --locked --version 2.2.0
  ```
- A native WebDriver:
  - Linux: `WebKitWebDriver` (`webkit2gtk-driver` on Debian/Ubuntu).
  - Windows: `msedgedriver.exe` matching the installed WebView2 runtime.
- Docker for the coordinated packaging/smoke image path.
- For the direct host path, a prebuilt `mock-exchange` binary:
  ```sh
  cargo build -p mock-exchange
  ```
  The Docker wrapper builds it inside the smoke image instead.
- Linux only for this wiring: an X display. In CI use `xvfb-run`.

## Run

The coordinated path is the desktop workstream's Docker smoke image. It reuses
`apps/desktop/scripts/package-linux.sh` and `apps/desktop/native/smoke.Dockerfile`
(Xvfb, D-Bus, gnome-keyring, WebKitWebDriver, tauri-driver):

```sh
bash tools/desktop-smoke/run-in-smoke-image.sh --build
```

Without `--build`, the wrapper reuses an existing
`apps/desktop/dist-native/mail-agent-desktop`; it only builds the app when the
binary is missing. Reuse an already-built smoke image with:

```sh
bash tools/desktop-smoke/run-in-smoke-image.sh --no-build
```

For a local desktop session with the host's own WebDriver:

```sh
xvfb-run --auto-servernum node tools/desktop-smoke/run.mjs \
  --require-app --require-mock --require-inbox \
  --mock-server target/debug/mock-exchange
```

Or point at binaries produced elsewhere, for example by the UI agent's Docker
native build and a separately built mock:

```sh
DESKTOP_SMOKE_APP=/path/to/mail-agent \
DESKTOP_SMOKE_MOCK_SERVER=/path/to/mock-exchange \
  node tools/desktop-smoke/run.mjs --require-app --require-mock --require-inbox --verbose
```

Do not run a second Tauri build or a second mock build just for this harness.
Use the binaries from the job or Docker build that already produced them;
`--app` and `--mock-server` exist exactly for that.

Useful options:

```text
--app PATH                 Explicit app binary.
--driver PATH              tauri-driver binary (default: PATH lookup).
--native-driver PATH       WebKitWebDriver/msedgedriver binary.
--mock-server PATH         mock-exchange binary.
--mock-endpoint URL        Use an already-running mock instead of spawning one
                           (it must be unauthenticated, i.e. started with --none).
--timeout SECONDS          Startup and script timeout (default: 60).
--require-app              Fail instead of exit 2 when no app is found.
--require-mock             Fail when no mock server/binary is available.
--require-inbox            Fail when connect_mock lists an empty inbox.
--require-approval         Fail when no demo approval is pending.
--approval-decision MODE   approve or deny (default: deny).
--allow-missing-bootstrap  Local bring-up only; CI must not use this.
--verbose                  Stream tauri-driver and mock output.
```

## Exit codes

| Code | Meaning |
|---|---|
| `0` | All required checks passed; optional checks may have been skipped. |
| `1` | A required check failed, or a prerequisite that was expected is missing. |
| `2` | No app binary found and `--require-app` was not passed. |

## CI wiring

The Linux job in `.github/workflows/ci.yml` calls only:

```sh
bash tools/desktop-smoke/run-in-smoke-image.sh --build
```

The wrapper:

1. runs `apps/desktop/scripts/package-linux.sh` once (Docker packaging image);
2. builds `apps/desktop/native/smoke.Dockerfile` from that image;
3. runs the harness inside the smoke image against the packaged binary,
   building `mock-exchange` inside the same container;
4. passes `--require-app --require-mock --require-inbox`.

There is intentionally no root npm script. The harness is called directly so
the root `package.json` stays owned by the workspace layout and the UI agent.
After the runtime exposes a demo pending approval, pass `--require-approval`
(or set `SMOKE_REQUIRE_APPROVAL=1`) to the wrapper.

## Desktop-agent handoff

The harness expects the shell/runtime to provide:

- `apps/desktop/src-tauri/tauri.conf.json` and a debug binary in
  `target/debug` (CI builds this once; it does not run for local bring-up);
- `mail_command` with `bootstrap`, `connect_mock`, and `list_conversations`;
- `connect_mock` pointing at a loopback mock started with `--none`;
- `open_approval_window`, `approval_list`, and `approval_decide` for the
  optional demo approval path.

`connect_mock` may return the current runtime shape
`{status, inboxId, encrypted, serverVersion}` or the contract shape
`{account, sync}`; the harness accepts either and then bootstraps the account.

If the UI agent's Docker build produces the app binary, hand off its path and
use `--app` / `DESKTOP_SMOKE_APP`; do not add a second build to the harness.

## Failure notes

- **`WebKitWebDriver not found`**: install `webkit2gtk-driver` or pass
  `--native-driver`.
- **Driver exits immediately**: run with `--verbose`; the usual causes are a
  missing display, a WebKit version mismatch, or a missing `DISPLAY` under
  `xvfb-run`. In a bare container, run it inside a session bus, for example
  `dbus-run-session -- xvfb-run --auto-servernum node ...`.
- **UI did not mount**: the window opened but `#root` stayed empty. Check the
  app's console output and the first-run/onboarding path.
- **Bootstrap failed**: the Tauri app is running but `mail_command` is missing
  or returns an error. This is a real gap; do not pass
  `--allow-missing-bootstrap` in CI.
- **Mock Exchange missing**: build it with `cargo build -p mock-exchange` or
  pass `--mock-server` / `--mock-endpoint`.
- **`connect_mock` failed**: the runtime could not open the loopback EWS
  endpoint. Check that the mock was started with `--none` and that
  `connect_mock` is implemented.
- **Seeded inbox empty**: `connect_mock` succeeded but `list_conversations`
  returned no items. D4 verification must not pass in that state.
- **Demo approval skipped**: no pending approval was exposed. This is expected
  until the runtime command lands; use `--require-approval` to make it
  mandatory.

## Windows

`tauri-driver` supports Windows through `msedgedriver.exe`, but this wiring is
Linux-only for now. A Windows job needs a matching Edge Driver and the same
`--app`/capability path; do not reuse Linux assumptions about `xvfb`.
