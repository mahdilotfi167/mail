# 0005 — SQLite with FTS5 and SQLCipher at rest

- **Status:** Accepted, conditional on spike R3 (cross-platform SQLCipher)
- **Date:** 2026-12-09
- **Deciders:** Project owner
- **Related:** [PLAN-platform.md](../../PLAN-platform.md) §4, §6.5, §10, [ADR 0003](0003-rust-core.md)

## Context

The app needs a local mailbox store that supports:

- offline reading and a local-first read path;
- incremental sync state and an outbox with conflict handling;
- full-text search over Persian and English mail, including normalization at
  both index and query time;
- chat history, approvals, an audit log, memory and policies;
- encryption at rest without putting the database key in the webview or logs;
- one database per account, with versioned migrations.

The store must work on Linux, Windows and macOS first, then Android and iOS.
A server-only design is not acceptable: the product must read mail when the
network is down.

## Decision

Use **SQLite** through `rusqlite` with the bundled SQLite build and FTS5
enabled.

- One database per account. The schema includes `folders`, `items`, `bodies`,
  `attachments`, `events`, `people`, `sync_state`, `outbox`, `chats`,
  chat messages and tool calls, `pending_approvals`, `runs`, `engine_state`,
  `audit_log`, `memory`, `policies` and `embeddings`.
- Migrations are versioned and run through `refinery`. They are tested
  against snapshot databases, not only against a fresh schema.
- FTS5 indexes subject, participants, body text and attachment text. Persian
  normalization (ی/ي, ک/ك, digits, ZWNJ, diacritics) is applied at index and
  query time, ported from the extension's mock search. Spike R5 measures
  recall against a labelled query set.
- Read operations are local-first: answer from the store when data is fresh
  enough, otherwise call EWS and write the result back. All headers are
  synced; bodies cover a configurable recent window (default 90 days) and
  older bodies are fetched on demand.
- Attachments keep metadata in SQLite and bytes in a content-addressed cache
  with a size cap.
- **Encryption at rest:** open each database with SQLCipher through the
  `rusqlite` `bundled-sqlcipher` feature and `Connection::key`. The key is
  generated per account, stored in the OS keychain through `crates/secrets`,
  zeroized after use and never logged or sent over IPC. A missing or wrong
  key must fail closed with a clear error; it must not silently create a new
  plaintext database.
- The database key is not derived from the Exchange password, so a password
  change does not lock the local store.

### Fallback trigger

Spike R3 must show that `bundled-sqlcipher` builds and runs on Linux, Windows,
macOS, Android and iOS, and that a worst-case FTS query over roughly 3,000
items stays under the 50 ms desktop target. The Linux x86_64 evidence in
[docs/platform-validation.md](../platform-validation.md) is partial: it
covers 3,200 synthetic rows, rejection of wrong and missing keys, and a warm
FTS p95 of 2.87 ms, but not the other platforms or production key management.

If a target cannot build or run SQLCipher, or performance is unacceptable and
cannot be fixed, fall back to **plain SQLite with column-level encryption**
using AES-GCM and a key held in the OS keychain. That fallback is a new ADR;
it must preserve the same store interface and migration behaviour. A blocked
build on one platform is not by itself a failed spike until the target can be
built and tested.

## Consequences

**Positive**

- SQLite is embedded, transactional, well understood and available on every
  target, including mobile.
- FTS5 gives offline search with a small dependency and no external service.
- SQLCipher encrypts the whole database, including indexes and freelist pages,
  rather than only selected columns.
- Versioned migrations and snapshot tests make schema changes reviewable.

**Negative**

- `bundled-sqlcipher` adds a native build step and, on some targets, a
  vendored OpenSSL build. CI and release images must provide the right
  toolchain.
- Losing the keychain entry means losing the local database; that trade-off
  must be explained in support documentation.
- SQLCipher build and performance must be validated on five platforms, not
  just Linux.
- FTS5 tokenization for Persian is imperfect; normalization and a custom
  tokenizer or trigram index may be needed if R5 fails.
- Column-level fallback encryption would protect fewer artefacts and needs
  careful key rotation; it is a fallback, not the default.

**Follow-ups**

- Finish R3 on Windows, macOS, Android and iOS before D2 relies on the store
  in production.
- Add a migration snapshot test and a wrong-key test to CI.
- Apply normalization through one shared function used by both indexing and
  query construction.
- Cap attachment cache growth and document the eviction policy.

## Alternatives considered

- **Plain SQLite without encryption.** Rejected as the default: mail bodies,
  chat history and audit data are sensitive, and an unencrypted database in a
  user profile is not an acceptable default.
- **Encrypt individual columns only.** Simpler builds, but it leaks structure
  through indexes and requires custom search over encrypted values. Kept as
  the R3 fallback rather than the primary design.
- **A server-side mailbox cache.** Rejected: it breaks offline reading and
  Local-only mode, and adds an availability dependency.
- **IndexedDB or another browser store.** Rejected: the store must be owned by
  the Rust core, used by the CLI and shared across shells.
- **An embedded document database.** Rejected: weaker SQL migration and FTS
  tooling, more memory, and no clear benefit for relational mailbox data.

## References

- [PLAN-platform.md §4 — technology choices](../../PLAN-platform.md#4-technology-choices)
- [PLAN-platform.md §6.5 — local store](../../PLAN-platform.md#65-local-store)
- [PLAN-platform.md §10 — spikes](../../PLAN-platform.md#10-spikes-before-or-alongside-phase-s)
- [docs/platform-validation.md](../platform-validation.md)
- [ADR 0003 — Rust core](0003-rust-core.md)
