# mock-exchange

Synthetic, stateful Exchange EWS SOAP server for Mail Agent tests and local
development. It is **not** a real Exchange server and never contacts one.

## Features

- `POST /EWS/Exchange.asmx` with standard SOAP envelopes.
- Basic auth and NTLM test mode (`sspi-rs` server side), plus `--none` for
  isolated tests.
- Synthetic mailbox: Inbox, Drafts, Sent Items, Deleted Items, Calendar,
  Contacts, Tasks, Outbox, and a child folder. Includes Persian and English
  messages, an attachment, a calendar event, a contact, a task and an inbox
  rule.
- Reads: `GetFolder`, `FindFolder`, `FindItem` (paging, subject/from/is-read
  restrictions, sort), `GetItem`, `GetAttachment`, `ResolveNames`.
- Sync: `SyncFolderHierarchy`, `SyncFolderItems`, with change journals, invalid
  state errors and delete entries.
- Writes: `CreateItem` (message/calendar/contact/task/reply/forward),
  `UpdateItem` with change-key conflict detection, `SendItem`, `MoveItem`,
  `CopyItem`, `DeleteItem`, `CreateAttachment`, meeting responses, folder
  create/update/move.
- Settings: OOF, inbox rules, categories user configuration, rooms, room lists.
- Test controls: inject write failures, expire a session after N requests, and
  inspect request/write/auth counters.

## Run

```sh
cargo run --manifest-path tools/mock-exchange/Cargo.toml -- \
  --listen 127.0.0.1:8080 --user mock --password mock
```

Options:

| Flag | Meaning |
|---|---|
| `--listen ADDR` | bind address (default `127.0.0.1:8080`) |
| `--user`, `--password` | Basic/NTLM test values (or `MOCK_EXCHANGE_USER`, `MOCK_EXCHANGE_PASSWORD`) |
| `--ntlm` | require NTLM instead of Basic |
| `--none` | disable authentication (isolated tests only) |
| `--empty` | start without seed data |

Endpoint: `http://127.0.0.1:8080/EWS/Exchange.asmx`.

## Test

```sh
cargo test --manifest-path tools/mock-exchange/Cargo.toml
```

The EWS client's end-to-end tests start this server in-process via the
`mock-exchange` library.
