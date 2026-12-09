# `mail-agent-store`

Local persistence for the Mail Agent desktop core.

It owns:

- one encrypted SQLCipher database per account, opened with a key from the OS
  keychain and never persisted by this crate;
- versioned migrations for folders, items, bodies, attachments, search, sync,
  outbox and conflicts;
- FTS5 over subject, participants, body text and attachment names, with Persian
  normalization applied at index and query time;
- transactional sync cursors and batches;
- a durable outbox and change-key conflict records for D2–D4 writes.

This crate does not perform EWS calls, retry writes, merge conflicts or render
mail. Those decisions stay in `mail-agent-sync`, `mail-agent-core` and the app.

See [`INTERFACE.md`](INTERFACE.md) for the integration contract and exact usage.

## Relation to Spike R3

The SQLCipher/FTS5 choices follow `tools/spike-storage` (Spike R3): `rusqlite`
0.43.0 with `bundled-sqlcipher-vendored-openssl`, FTS5 with the built-in
`unicode61` tokenizer, and Persian normalization at both ends. R3 measured Linux
x86_64 only; Windows, macOS, Android and iOS remain unverified, as does search
quality (Spike R5).

## Tests

The crate is not yet in the root workspace members (the integration change owns
the root manifest). Once it is a member:

```bash
cargo test --release -p mail-agent-store
cargo clippy --release -p mail-agent-store --all-targets -- -D warnings
```

The first build compiles SQLCipher and OpenSSL from source. Use `--release` to
match R3 timings and avoid a second expensive build.

The tests are real SQLCipher/FTS5 tests, not mocks:

- wrong and missing keys are rejected, the SQLite header is absent and a
  plaintext sentinel is not present in the database or its sidecars;
- migrations are idempotent and data survives reopen;
- folder/item/body/attachment round trips and FTS updates/deletes;
- Persian/Arabic variants, ZWNJ, digits and case at index and query time;
- filters and pagination;
- conversation reads are bounded, oldest first, and use the item-id fallback
  only for items without a real conversation id;
- sync batches commit rows and cursor together and reject stale cursors without
  changing anything;
- outbox dedupe, claims, retries, stale recovery, cancellation and concurrent
  claims;
- conflict parking, resolution and outbox requeueing;
- `snake_case` serde output for all public records and enums.

## Layout

```text
src/
├─ lib.rs          public re-exports and now_millis
├─ store.rs        Store, transactions, repositories, sync/outbox/conflict methods
├─ migrations.rs   versioned schema (v1)
├─ model.rs        folder/item/body/attachment records
├─ search.rs       SearchQuery/Hit/Result
├─ normalize.rs    Persian normalization and FTS expression builder
├─ sync.rs         SyncScope/Cursor/Batch/Change/Outcome
├─ outbox.rs       outbox and conflict records/statuses
├─ key.rs          StoreKey (zeroized, redacted)
└─ error.rs        StoreError/StoreResult
tests/store.rs     end-to-end tests against real SQLCipher + FTS5
```
