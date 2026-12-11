# `mail-agent-store` integration contract

This crate owns the local account database. It does not call Exchange, decide
retry policy, sanitize HTML, or write UI models. It exposes typed records, local
search, transactional sync batches and durable write records for the sync and
agent layers.

## Workspace integration

The store crate is new and is not yet listed in the root workspace members. Add
it once, in the integration/scaffolding change:

```toml
# root Cargo.toml
members = ["crates/core", "crates/app-runtime", "crates/store"]
```

Then depend on it by path:

```toml
mail-agent-store = { path = "../store" }
```

The crate deliberately has no `[workspace]` table, so it must be a member of the
root workspace before `cargo test` and CI can see it.

## Key handling

The store never reads the OS keychain and never persists the key.

```rust
use mail_agent_store::{Store, StoreKey};

let key_bytes: Vec<u8> = secrets.load(account_id)?; // from mail-agent-secrets
let key = StoreKey::from_bytes(key_bytes);
let store = Store::open(account_dir.join("mail.db"), &key)?;
```

- `StoreKey` zeroizes its buffer and prints `[redacted]` from `Debug`.
- Empty keys are rejected.
- A wrong or missing key fails at `Store::open`; the database is never opened
  unencrypted.
- One `Store` per account database. A desktop process should not open the same
  file from two processes.
- Tests may use `StoreKey::from_passphrase`, but production code should pass
  keychain bytes.

## Public surface

Records and enums are `serde` types with `snake_case` field names:

```text
FolderRecord, ItemRecord, MessageBody, AttachmentRecord, Participant
SearchQuery, SearchHit, SearchResult
SyncScope, SyncCursor, SyncBatch, SyncChange, SyncOutcome, NewMailRef
OutboxDraft, OutboxEntry, OutboxStatus, EnqueueOutcome
ConflictDraft, ConflictRecord, ConflictStatus, ConflictResolution
```

All timestamps are UNIX milliseconds (`i64`). `now_millis()` is exported for
callers that do not already have a clock.

### Folders, items, bodies, attachments

```rust
store.upsert_folder(&folder)?;
store.upsert_folders(&folders)?;
store.get_folder(folder_id)?;
store.list_folders()?;
store.delete_folder(folder_id)?;       // also deletes cached items in it

store.upsert_item(&item)?;
store.upsert_items(&items)?;
store.get_item(item_id)?;
store.get_item_change_key(item_id)?;
store.list_items_in_folder(folder_id, limit, offset)?;
store.list_recent_items(limit)?;
store.list_conversation_items(conversation_id)?; // bounded, oldest first
store.delete_item(item_id)?;

store.put_body(&body)?;                // replaces body + rebuilds FTS
store.get_body(item_id)?;
store.put_details(&item, &body, &attachments)?; // header + body + metadata, one transaction
// Commit a detail fetch only if the row still has the fetched revision.
store.put_details_if_current(Some(change_key), &item, &body, &attachments)?;
store.replace_attachments(item_id, &attachments)?;
store.list_attachments(item_id)?;
```

The item record is header-sized: body and attachment bytes are separate. Writes
to a body or attachment set rebuild the item's FTS row in the same transaction.

`list_conversation_items` reads the true `conversation_id` first, oldest first,
and returns at most `MAX_CONVERSATION_ITEMS` (500) rows. If no conversation
matches, it falls back to an item-id lookup only when that item has no real
conversation id (`NULL`, empty or whitespace). An item that already belongs to a
thread is never treated as a conversation alias.

### Search

```rust
let result = store.search(&SearchQuery {
    text: "همکاري".into(),
    folder_id: Some(inbox_id.into()),
    unread_only: true,
    has_attachments: None,
    received_after: Some(since_ms),
    received_before: None,
    limit: 50,
    offset: 0,
})?;
```

- `text` is normalized with `normalize_for_search` and quoted into an FTS5
  `MATCH` expression (`fts_expression` is exported too).
- Persian/Arabic yeh and kaf, Arabic diacritics, ZWNJ/bidi controls, Persian and
  Arabic-Indic digits, NFKC compatibility forms and case are folded the same way
  at index and query time.
- Subject, participants (sender/to/cc/bcc), body text and attachment names are
  indexed.
- `rank` is FTS5 `bm25` (lower is better); it is `None` for an empty-text
  filtered listing.
- `folder_id`, `unread_only`, `has_attachments` and the inclusive
  `received_after`/`received_before` bounds filter the item rows.
- Empty `text` lists rows ordered by `received_at DESC`.
- `total` is the filtered count; `limit` is clamped to 1..=1000 (0 means the
  default 50).

### Sync cursors and batches

`SyncScope` is `Hierarchy` or `Folder { folder_id }`. The cursor state is the
opaque EWS sync-state string.

```rust
let cursor = store.get_sync_cursor(&SyncScope::folder(folder_id))?;
let batch = SyncBatch {
    scope: SyncScope::folder(folder_id),
    expected_state: cursor.map(|c| c.state), // None means "no cursor yet"
    next_state: server.next_sync_state,
    changes: vec![
        SyncChange::ItemUpserted { item: Box::new(item) },
        SyncChange::ItemDeleted { item_id },
        // FolderUpserted / FolderDeleted for the hierarchy scope
    ],
    // Ask for new-unread refs. Off for a first sync or a cursor restart.
    report_new_unread: true,
};
let outcome = store.apply_sync_batch(&batch)?;
// outcome.new_unread holds items absent before this transaction, unread and
// not drafts. The runtime filters folder and sender policy.
```

`NewMailRef` is a small plain-text descriptor (`item_id`, `folder_id`,
`conversation_id`, sender, subject, a preview capped at 200 characters, and
`received_at_ms`). It never carries HTML or attachment data.

`apply_sync_batch` is one transaction:

1. It reads the stored cursor and compares it with `expected_state`.
2. A mismatch returns `StoreError::SyncCursorConflict` and writes nothing.
3. All upserts/deletes are applied.
4. New unread items are collected in the same transaction when
   `report_new_unread` is set and the scope already had a cursor.
5. `next_state` is written with the same commit.

Use `clear_sync_cursor` for one scope or `clear_all_sync_cursors()` after
`ErrorInvalidSyncStateData`; the next sync then performs a full enumeration.
An empty `next_state` is rejected as `InvalidSyncBatch`.

### Durable outbox

```rust
let mut draft = OutboxDraft::new("UpdateItem", serde_json::to_value(&write)?);
draft.dedupe_key = Some(idempotency_key);
draft.target_item_id = Some(item_id.into());
let enqueued = store.enqueue_outbox(&draft, now_millis())?;

for entry in store.claim_due_outbox(now_millis(), 10)? {
    match send(entry) {
        Ok(()) => { store.complete_outbox(&entry.id, now_millis())?; }
        Err(ServerBusy { retry_at }) => {
            store.fail_outbox(&entry.id, "ErrorServerBusy", Some(retry_at), now_millis())?;
        }
        Err(Conflict { .. }) => { /* record_conflict, see below */ }
        Err(error) => {
            store.fail_outbox(&entry.id, &error.to_string(), None, now_millis())?;
        }
    }
}
```

- `enqueue_outbox` is durable; a matching `dedupe_key` returns the existing row
  with `created = false`.
- `claim_due_outbox` atomically moves due `pending` rows to `in_flight` and
  increments `attempts` once per claim.
- `fail_outbox` schedules `pending` again only when `retry_at` is supplied and
  `attempts < max_attempts`; otherwise it records `failed`.
- The plan says writes are never retried automatically. The caller decides the
  retry time and passes it explicitly.
- `requeue_stale_outbox(older_than, now)` recovers rows left `in_flight` by a
  crash. `requeue_outbox` is a manual retry and resets the attempt budget.
- `cancel_outbox`, `mark_outbox_conflict`, `get_outbox` and `list_outbox` cover
  the remaining state transitions. Invalid transitions return
  `StoreError::InvalidOutboxTransition`.

### Conflicts

```rust
let mut conflict = ConflictDraft::new("change_key", local_json, remote_json);
conflict.outbox_id = Some(outbox_id);
conflict.item_id = Some(item_id);
conflict.base_change_key = Some(base_ck);
let record = store.record_conflict(&conflict, now_millis())?;

// UI shows local/remote; the user chooses.
let resolved = store.resolve_conflict(
    &record.id,
    ConflictResolution::KeepLocal,
    Some(chosen_json),
    true,               // put the linked outbox row back to pending
    now_millis(),
)?;
```

- Recording a conflict parks its linked `in_flight` outbox row in
  `awaiting_conflict`.
- `list_conflicts(Some(ConflictStatus::Open), limit)` feeds the conflict UI.
- Resolving records the choice and can requeue the write; the sync layer then
  retries with the chosen payload.
- Payloads are opaque `serde_json::Value` snapshots; the store does not merge
  them.

## Concurrency and transactions

`Store` is `Send + Sync`. Access is serialized through one `rusqlite`
connection behind a mutex, so a sync batch and a UI search cannot interleave
inside one connection. Do not hold a store method across a network await; call
the store, then await, then call it again. Open one store per account and share
it with `Arc<Store>`.

## Schema and migrations

`Store::open` creates `schema_migrations` and applies ordered migrations in a
transaction. `schema_version()` reports the current version. Never edit a
released migration; add a new entry to `MIGRATIONS`.

The v1 schema owns `folders`, `items`, `bodies`, `attachments`, `item_fts`,
`sync_state`, `outbox` and `conflicts`. FTS stores normalized text only; display
text remains in `items`/`bodies`.

## Error mapping

- `Sqlite`, `Json`, `Io` are infrastructure errors.
- `EmptyKey` and `LockPoisoned` are programmer/lifecycle errors.
- `SyncCursorConflict` means another worker advanced the cursor; re-read and
  re-enumerate.
- `InvalidSyncBatch` means the caller built an unusable batch (for example an
  empty next state).
- `OutboxNotFound`, `ConflictNotFound`, `InvalidOutboxTransition` map to an
  internal inconsistency or a stale UI action.
