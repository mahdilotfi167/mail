# spike-ntlm — PLAN-platform R1 opt-in diagnostic

Standalone Rust crate for **Spike R1** in [`PLAN-platform.md`](../../PLAN-platform.md):

> Can `reqwest` + `sspi-rs` authenticate to `email.bluteam.ir` EWS with **NTLM**,
> keep the connection authenticated, and survive server-side resets?

The diagnostic is **read-only**. It implements only two EWS operations:

1. `GetFolder(inbox)`
2. then N `FindItem(inbox)` calls (20 by default)

It reports NTLM handshakes, TCP connections, HTTP statuses, and EWS response
classes. It never creates, updates, sends, moves, or deletes anything.

## Safety

- **No traffic without `--execute`.** Without it the binary prints a plan and
  exits; it does not read the password environment variable.
- **The password is never an argument.** `--execute` requires
  `SPIKE_NTLM_PASSWORD` in the environment. It is held in a zeroizing buffer
  and never printed.
- `https` is required by default. `--allow-insecure-http` exists only for local
  tests.
- Redirects are not followed. Response bodies are capped at 4 MiB. Only
  allowlisted EWS fields are parsed.
- No mail body, recipient, attachment, folder name, or Authorization header is
  written to the report or logs.
- The only supported operations are `GetFolder` and `FindItem`. There is no
  code path for an EWS write.

## Build and test

```sh
cargo test --manifest-path tools/spike-ntlm/Cargo.toml
cargo build --release --manifest-path tools/spike-ntlm/Cargo.toml
```

The tests are deterministic and loopback-only. They do not contact
`email.bluteam.ir` or any other external host.

## Plan mode

```sh
cargo run --manifest-path tools/spike-ntlm/Cargo.toml -- \
  --user 'DOMAIN\user'
```

This prints a JSON plan and exits. Add `--execute` only when you are ready for
network traffic.

## Live run through an OpenChamber secret card

Build first so the secret-card command only has to run the binary:

```sh
cargo build --release --manifest-path tools/spike-ntlm/Cargo.toml
```

Ask the lead to use a `secret.run` card with:

| Field | Value |
|---|---|
| program | `cargo` |
| args | `["run", "--release", "--manifest-path", "tools/spike-ntlm/Cargo.toml", "--", "--execute", "--user", "DOMAIN\\user"]` |
| secret env | `SPIKE_NTLM_PASSWORD` |

The command runs in the repository root. The card keeps the password out of
argv, shell history, and the chat. The tool's output has the secret value
replaced by `[secret:SPIKE_NTLM_PASSWORD]`.

`secret.run` passes `args` as a list, not through a shell. In JSON, a
`DOMAIN\user` name needs the backslash escaped (`"DOMAIN\\user"`); a UPN such
as `user@example.com` avoids that. Do not add a `--password` argument: there
isn't one.

Useful variants:

```sh
# Direct, ignoring system proxy settings
... --execute --user 'DOMAIN\user' --no-proxy

# Explicit proxy, overriding system proxy detection
... --execute --user 'DOMAIN\user' --proxy 'http://proxy.corp.example:8080'

# Corporate/on-prem CA in addition to the OS trust store
... --execute --user 'DOMAIN\user' --ca-file /path/to/corporate-ca.pem

# A server that needs an older RequestServerVersion
... --execute --user 'DOMAIN\user' --exchange-version Exchange2013

# More FindItem calls (max 100)
... --execute --user 'DOMAIN\user' --requests 40
```

`--user` accepts `DOMAIN\user` or `user@domain`. `SPIKE_NTLM_USER` is also
read as a fallback.

### Exit codes

| Code | Meaning |
|---|---|
| `0` | All read operations succeeded and each connection performed one handshake |
| `1` | The diagnostic ran but a check failed |
| `2` | Configuration/safety error (including missing password) |

## Reading the report

The ideal live result for the R1 target is:

```json
{
  "executed": true,
  "passed": true,
  "operations": {
    "requested_find_items": 20,
    "get_folder_ok": true,
    "find_item_ok": 20,
    "find_item_failed": 0
  },
  "auth": {
    "connections_opened": 1,
    "ntlm_handshakes": 1,
    "probes": 1,
    "reauths": 0,
    "one_handshake_per_connection": true,
    "connection_reused": true
  },
  "http_statuses": { "200": 21, "401": 1 },
  "checks": {
    "pass": true,
    "strict_reuse_pass": true
  },
  "pool_settle_ms": 2
}
```

Important fields:

- `connections_opened` — new TCP/TLS connections counted by a reqwest
  connector layer.
- `ntlm_handshakes` — successful NTLM Type 1 → Type 2 → Type 3 exchanges.
- `probes` — empty-body POSTs used only to obtain the NTLM challenge.
- `reauths` — an authenticated request got a 401, so NTLM was run again on the
  replacement connection.
- `one_handshake_per_connection` — `ntlm_handshakes == connections_opened`.
  This is the plan's stated pass condition.
- `connection_reused` / `strict_reuse_pass` — the stricter, preferred case:
  one connection served the whole run.
- `server_version` — the `ServerVersionInfo` reported by the server.
- `pool_settle_ms` — a 2 ms pause after each completed response so reqwest's
  pool can register the now-idle connection. On a loopback peer, starting the
  next request immediately can otherwise race the pool bookkeeping and make a
  second connection (and therefore a second handshake) appear. This is
  reported rather than hidden.

Interpretation:

- **All operations succeed, 1 handshake, 1 connection** — R1 passes cleanly
  for this run.
- **All operations succeed, `handshakes == connections`, `connections > 1`** —
  NTLM works, but connection reuse did not hold. Treat this as an R1 blocker
  and try the plan's lower-level `hyper` fallback.
- **`reauths > 0`, all operations still succeed** — the server closed the
  connection and the client re-authenticated correctly. This is useful
  evidence for the reset part of R1, but `connection_reused` is false.
- **HTTP 401 after Type 3** — credentials, domain format, or the server's auth
  mode is wrong. The diagnostic never retries a rejected Type 3.
- **HTTP 403 / 440 / 5xx** — authorization, session expiry, or server-side
  failure. The report records the status and EWS message text only.

## Verification performed in this workspace

The following were run locally, without contacting the live server and without
reading a real password:

| Check | Result |
|---|---|
| `cargo fmt --manifest-path tools/spike-ntlm/Cargo.toml -- --check` | pass |
| `cargo clippy --manifest-path tools/spike-ntlm/Cargo.toml --all-targets -- -D warnings` | pass |
| `cargo test --manifest-path tools/spike-ntlm/Cargo.toml` | 19 unit + 4 integration tests pass |
| local NTLM/EWS integration binary, 300 consecutive runs | pass |
| `cargo build --release --manifest-path tools/spike-ntlm/Cargo.toml` | pass (5.4 MB binary) |
| plan mode (`--user ...` without `--execute`) | prints JSON, no network |
| live Exchange run | **not performed** (no live server contact, no secrets) |

## What the local tests verify

`tests/local_ntlm.rs` starts a loopback HTTP server with a real `sspi-rs` NTLM
server side and synthetic EWS SOAP:

- Type 1 / Type 2 / Type 3 handshake completes and validates the test password.
- `GetFolder` + 20 `FindItem` calls succeed with **one** handshake and **one**
  connection.
- A server `Connection: close` causes exactly one re-authentication; all
  operations still succeed.
- A wrong password produces no mailbox operation and a clear failure.
- An explicit proxy receives the authenticated session (HTTP absolute-form;
  see the limitation below).
- EWS envelope/parser unit tests cover success, Exchange error responses, SOAP
  faults, non-XML input, size limits, and read-only operation construction.

## Blockers / not verified here

This crate deliberately did **not** contact the live server and did **not** use
real secrets. The lead must run it with the secret card. Remaining gaps:

1. **HTTPS CONNECT proxy path and proxy auth.** The local proxy test exercises
   reqwest's explicit-proxy path with an HTTP target (absolute-form). A
   corporate HTTPS proxy uses `CONNECT`; that and any `407` proxy
   authentication must be checked on the live run with the user's usual proxy.
   The diagnostic handles NTLM for the Exchange origin only, not for a proxy.
2. **TLS trust.** The crate uses reqwest's `rustls-tls-native-roots` (OS store),
   not a custom `rustls-platform-verifier` connector. `--ca-file` covers an
   on-prem CA. Confirm the target certificate chain on the real machine.
3. **NTLM only.** Negotiate/Kerberos, native Windows SSPI, and Autodiscover are
   out of scope for R1. If the target advertises only `Negotiate`, this
   diagnostic will fail rather than silently downgrade.
4. **Server-side resets are simulated.** The local test closes the connection
   explicitly. A real Exchange reset during the 20-call run is what the live
   run must confirm.
5. **reqwest pooling.** The 2 ms settle makes loopback tests stable, but if the
   live run still shows extra connections, that is a real R1 finding and the
   trigger for the plan's lower-level `hyper` fallback.
6. **RequestServerVersion.** Default is `Exchange2016`. The target build
   (`15.2.2562.57`) should accept it; use `--exchange-version Exchange2013`
   if the server rejects the envelope.
