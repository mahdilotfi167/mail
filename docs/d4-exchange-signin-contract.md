# D4 production Exchange sign-in contract

Status: implemented in `mail-agent-app-runtime`; awaiting the parent's serial
native verification. This is the contract for the native Rust path. It deliberately contains **no password field**: PLAN-platform
§5.1/§8 and the D1 gate require that credentials never reach the webview or
JavaScript. `connect_exchange` rejects unknown fields (including `password`).

## IPC surface

Both operations go through the existing single command:

```ts
invoke('mail_command', { request: { op: 'discover_exchange', ... } })
```

### `discover_exchange`

Input (metadata only):

```json
{ "op": "discover_exchange", "email": "user@example.test" }
```

This is an **endpoint suggestion**, not Autodiscover. The backend does **no
network request** in this step. It validates the address and suggests the
standard EWS URL. The user must confirm or edit the server URL, so the UI label
should say "Suggested server", never "Found automatically" or "Autodiscovered".

Response:

```json
{
  "ok": true,
  "server": "https://example.test/EWS/Exchange.asmx",
  "endpoint": "https://example.test/EWS/Exchange.asmx",
  "signInMethod": "ntlm",
  "username": "user@example.test",
  "mailbox": "user@example.test",
  "domain": null,
  "suggested": true,
  "autodiscover": false,
  "note": "Suggested standard EWS URL; confirm or edit it before signing in."
}
```

On invalid input: `{ "ok": false, "error": "Enter a complete email address." }`.
`discover_account` is accepted as an alias for the existing UI call.

### `connect_exchange`

Input (metadata only):

```json
{
  "op": "connect_exchange",
  "endpoint": "https://email.example.test/EWS/Exchange.asmx",
  "username": "CORP\\alice",
  "domain": "CORP",
  "mailbox": "alice@example.test"
}
```

* `endpoint` — required. **HTTPS only.** Plain HTTP is always rejected here,
  including loopback; the synthetic Mock Exchange has its own `connect_mock`
  path. Userinfo, query strings, fragments and paths other than
  `/EWS/Exchange.asmx` are rejected.
* `username` — required. `DOMAIN\\user`, `user@domain` or a bare account name.
  When `domain` is supplied and the username is a bare account name, the backend
  builds `DOMAIN\\user`. Do not pair a UPN with `domain`; the UPN is complete.
* `domain` — optional. Must match a `DOMAIN\\user` prefix if both are present.
* `mailbox` — optional if `username` is a UPN containing `@`; otherwise required.
  This is the SMTP address used for OOF/rules and for the account identity.

**No password, token, or secret field is accepted.** Unknown fields are rejected
by the command parser.

This first native path is **NTLM only**. The operation has no `method` field;
until Negotiate/Kerberos is implemented, the UI must not present "Windows
sign-in" as working for this build. The returned account reports
`signInMethod: "ntlm"`.

Success response:

```json
{
  "status": "ok",
  "accountId": "exchange-mail-example-tes-0123456789abcdef0123456789abcdef",
  "inboxId": "AAMk...",
  "encrypted": true,
  "serverVersion": "Exchange2016",
  "account": {
    "id": "exchange-mail-example-tes-0123456789abcdef0123456789abcdef",
    "displayName": "alice",
    "email": "alice@example.test",
    "color": "blue",
    "server": "https://email.example.test/EWS/Exchange.asmx",
    "signInMethod": "ntlm",
    "status": "ok",
    "unread": 0
  },
  "sync": { "status": "idle", "message": "Mailbox synchronized" }
}
```

The account is activated only after `GetFolder(Inbox)` succeeds with NTLM. If
the first synchronization fails after authentication, the account stays active
and `sync.status` is `"error"` with a safe message; the UI can retry sync.

Failure strings are deliberately generic (`Exchange rejected the username or
password.`, `Could not reach Exchange...`). They never contain the password,
raw SOAP, or mailbox content.

## Credential source

The backend loads the password from the OS keychain through the existing
`mail_agent_secrets::SecretStore`. It never stores or returns the password.

Keyring entry (created by the user/native tooling, not by the webview). This is
the exact format written by `KeyringStore`: the keyring service is
`mail-agent/<service>` and the keyring account is the secret name.

* keyring service: `mail-agent/ews`
* keyring account: `<accountId>/password`

The account ID is **not** the bare mailbox. It is derived from the endpoint,
the normalized login (`DOMAIN\\user` / UPN) and the mailbox, so changing the
server or username cannot reuse an old credential or send its NTLM response to
a new origin. The account ID appears in the success response and in the
missing-credential error.

Example for Linux Secret Service (reads the secret from stdin, keeps it out of
argv and shell history):

```bash
# Use the accountId returned by connect_exchange / its missing-credential error.
ACCOUNT_ID='exchange-mail-example-tes-0123456789abcdef0123456789abcdef'
read -rsp 'Exchange password: ' EWS_PASSWORD; echo
printf '%s' "$EWS_PASSWORD" | secret-tool store \
  --label='Mail Agent Exchange' \
  service 'mail-agent/ews' \
  username "$ACCOUNT_ID/password"
unset EWS_PASSWORD
```

macOS Keychain (`security add-generic-password -s 'mail-agent/ews' -a
'<accountId>/password' -w` prompts for the secret) and Windows Credential
Manager use the same service/account pair. A missing entry produces a friendly
error containing `<accountId>/password` before any mailbox is activated.

The SQLCipher key remains the existing per-account entry:
`mail-agent/mailbox` / `<accountId>/sqlcipher`.

Do not put the password in `.env` for shipped code. A local read-only diagnostic
may read one independently; the production runtime does not.

## Account identity and isolation

* `accountId` is deterministic from the endpoint, the normalized login
  (`DOMAIN\\user` / UPN) and the mailbox
  (`exchange-<sanitized-host>-<truncated-sha256>`), so reconnecting the same
  identity reuses the same encrypted store.
* The SQLCipher key and the EWS password are scoped to that identity.
* Every mailbox dispatch keeps filtering by `account_id`; a second account
  cannot read the first account's store.
* Connecting a new account replaces the previous in-memory connection. The old
  encrypted database is left on disk and is not touched by the new account.

## Agent hook

Production accounts do not start an assistant by default. `Runtime::connect_exchange`
opens the per-account conversation store, then calls exactly once:

```rust
self.local_agent_for(account_id, email, store.clone(), agent_store)
```

and installs the returned `Option<AgentRuntime>`. The parent-owned
`local_agent_for` implementation decides whether the optional loopback-only
model environment is enabled. When it returns `None`, the account is active with
no assistant and `Agent*` commands keep their existing "not available" behavior.

Install order is `agent` lock, then `mailbox` lock, matching `AgentSend` and the
draft sink, so a production connection cannot leave a stale agent bound to a new
mailbox.

## Mock Exchange

`connect_mock` is unchanged. It remains the unauthenticated, loopback-only smoke
path and keeps its safe fixture assistant.
