# mock-exchange

Stateful Exchange EWS SOAP server for Mail Agent tests and local development.
It uses synthetic fixtures by default or replays an exported mailbox dump. It
is **not** a real Exchange server and never contacts one.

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
| `--none`, `--no-auth` | disable authentication (numeric loopback only) |
| `--empty` | start without seed data |
| `--dump DIR` | read a mailbox dump instead of synthetic fixtures (numeric loopback only) |

Endpoint: `http://127.0.0.1:8080/EWS/Exchange.asmx`.

## Use a mailbox dump with the desktop app

From the repository root:

```sh
cargo run --locked -p mock-exchange -- --dump dump --no-auth --listen 127.0.0.1:8080
```

In Mail Agent, open **Run onboarding** from the command palette (or use **Add
account**). Choose **Local mock → Connect demo**, leave the default URL
`http://127.0.0.1:8080/EWS/Exchange.asmx`, and connect. Do not enter real Exchange
credentials. This uses a separate mock account and local cache; the desktop
does not restore the mock connection automatically on restart.

The importer reads `manifest.json` and the folder `messages.jsonl` and
`events.jsonl` indexes, including nested folders. Original HTML, unique bodies,
thread IDs, and recipients are preserved. Exported file attachments are read on
demand; skipped attachments are not available. Large files can exceed the
desktop EWS client's response limit. Calendar replay serves the exported event
records and does not expand recurring series.

Mock writes (including sends and moves) only change server memory. Restarting
reloads the snapshot from disk; for a fresh desktop cache too, pick a different
loopback port and connect to that URL. The dump stays untouched and out of Git.
Only run dump mode on a trusted machine: `--no-auth` permits other local
processes to use the endpoint. Stop it when not in use.

## Test

```sh
cargo test --manifest-path tools/mock-exchange/Cargo.toml
```

The EWS client's end-to-end tests start this server in-process via the
`mock-exchange` library.
