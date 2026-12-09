# mail-agent-ews

Typed EWS SOAP client for the Mail Agent platform. Standalone but listed in the
root workspace as `mail-agent-ews`.

## What is implemented

- Standard reads: `GetFolder`, `FindFolder`, `FindItem` (paging, restrictions,
  sorting), `GetItem` (batch up to 50), `GetAttachment`, `ResolveNames`.
- Sync: `SyncFolderHierarchy`, `SyncFolderItems` with opaque state and deleted
  IDs.
- Writes through D4: `CreateItem` (message, calendar, contact, task),
  `UpdateItem` with change-key conflict handling, `SendItem`, `MoveItem`,
  `CopyItem`, `DeleteItem`, reply/reply-all/forward, `CreateAttachment`,
  accept/tentative/decline, `CreateFolder` / `UpdateFolder` / `MoveFolder`.
- Settings: OOF, inbox rules, user configuration (categories), rooms and room
  lists.
- Basic and NTLM (`sspi-rs`) authentication, rustls native roots, explicit or
  system proxy, redirects disabled, bounded responses, `ServerVersionInfo`.
- One `MailError` with EWS `ResponseCode`, `BackOffMilliseconds`, HTTP
  classification, `retryable()` and `may_have_succeeded()` hints.

**No operation is retried automatically.** NTLM may redo its connection
handshake after a 401, which is authentication rather than replaying a mailbox
write. Writes that fail with a 5xx, timeout or ambiguous transport error must be
reconciled by the caller through sync before being sent again.

## Build and test

The crate is a member of the root workspace:

```sh
cargo test -p mail-agent-ews
cargo clippy -p mail-agent-ews --all-targets -- -D warnings
```

It can also be checked standalone:

```sh
cargo test --manifest-path crates/ews/Cargo.toml
```

End-to-end tests start `tools/mock-exchange` in-process and speak standard SOAP
over loopback HTTP. No live server, dump or real credential is used.

## Dependency note

`sspi 0.23.1` calls `time` internals that stopped being public in `time 0.3.45`.
The crate pins `time = "=0.3.55"` explicitly. A workspace that locks `time` to
0.3.45 (or to a version where `sspi` does not compile) must update its root
`Cargo.lock`; that is the only root-level change this crate requires. We did not
edit the root manifest or lock by hand.

## Wiring

See [`INTERFACE.md`](INTERFACE.md).
