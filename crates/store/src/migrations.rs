use rusqlite::{Connection, params};

use crate::{StoreResult, now_millis};

/// Ordered migrations. Never edit a released migration; add a new entry.
const MIGRATIONS: &[(i64, &str)] = &[(1, V1), (2, V2), (3, V3), (4, V4)];

/// Items synced before conversation ids were requested have no
/// `conversation_id`. Clearing the sync cursors makes the next sync re-read
/// every folder, which upserts each item with its conversation id.
const V2: &str = "DELETE FROM sync_state;";

/// Items synced before `DateTimeReceived` was requested have no received time,
/// so the inbox could not be sorted by date. Re-read every folder once.
const V3: &str = "DELETE FROM sync_state;";

/// The reader now stores Exchange recipients, the unique body, quoted parts and
/// attachment metadata next to the full body. Bodies are fetched on demand, so
/// clearing them only forces a re-fetch that repopulates the new columns.
const V4: &str = r#"
ALTER TABLE items ADD COLUMN reply_to_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE bodies ADD COLUMN unique_html TEXT;
ALTER TABLE bodies ADD COLUMN unique_text TEXT;
ALTER TABLE bodies ADD COLUMN parts_json TEXT;
ALTER TABLE bodies ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
DELETE FROM bodies;
-- Stale body text must not keep matching in search until the re-fetch.
UPDATE item_fts SET body_text = '';
"#;

const V1: &str = r#"
CREATE TABLE folders (
    id             TEXT PRIMARY KEY,
    parent_id      TEXT,
    display_name   TEXT NOT NULL DEFAULT '',
    folder_class   TEXT,
    change_key     TEXT,
    unread_count   INTEGER NOT NULL DEFAULT 0,
    total_count    INTEGER NOT NULL DEFAULT 0,
    last_synced_at INTEGER,
    is_deleted     INTEGER NOT NULL DEFAULT 0 CHECK (is_deleted IN (0, 1)),
    sort_order     INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX folders_parent ON folders(parent_id);

CREATE TABLE items (
    id              TEXT PRIMARY KEY,
    folder_id       TEXT NOT NULL,
    conversation_id TEXT,
    subject         TEXT NOT NULL DEFAULT '',
    sender_name     TEXT,
    sender_address  TEXT,
    to_json         TEXT NOT NULL DEFAULT '[]',
    cc_json         TEXT NOT NULL DEFAULT '[]',
    bcc_json        TEXT NOT NULL DEFAULT '[]',
    received_at     INTEGER,
    sent_at         INTEGER,
    is_read         INTEGER NOT NULL DEFAULT 0 CHECK (is_read IN (0, 1)),
    is_draft        INTEGER NOT NULL DEFAULT 0 CHECK (is_draft IN (0, 1)),
    has_attachments INTEGER NOT NULL DEFAULT 0 CHECK (has_attachments IN (0, 1)),
    importance      TEXT,
    categories_json TEXT NOT NULL DEFAULT '[]',
    change_key      TEXT,
    preview         TEXT,
    size_bytes      INTEGER,
    is_deleted      INTEGER NOT NULL DEFAULT 0 CHECK (is_deleted IN (0, 1))
);
CREATE INDEX items_folder_received ON items(folder_id, received_at DESC);
CREATE INDEX items_conversation ON items(conversation_id);

CREATE TABLE bodies (
    item_id    TEXT PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
    html       TEXT,
    text       TEXT,
    fetched_at INTEGER NOT NULL
);

CREATE TABLE attachments (
    id           TEXT PRIMARY KEY,
    item_id      TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    name         TEXT NOT NULL DEFAULT '',
    content_type TEXT,
    size_bytes   INTEGER,
    is_inline    INTEGER NOT NULL DEFAULT 0 CHECK (is_inline IN (0, 1)),
    content_id   TEXT,
    content_hash TEXT,
    cache_path   TEXT
);
CREATE INDEX attachments_item ON attachments(item_id);

-- The index stores normalized text, never the display text. A normal FTS5
-- table (not contentless) is used so updates and deletes stay simple and
-- transactional.
CREATE VIRTUAL TABLE item_fts USING fts5(
    subject,
    participants,
    body_text,
    attachment_text,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TABLE sync_state (
    kind       TEXT NOT NULL,
    scope_id   TEXT NOT NULL,
    state      TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (kind, scope_id)
);

CREATE TABLE outbox (
    id              TEXT PRIMARY KEY,
    kind            TEXT NOT NULL,
    payload         TEXT NOT NULL,
    status          TEXT NOT NULL CHECK (status IN (
        'pending', 'in_flight', 'awaiting_conflict', 'failed', 'done', 'cancelled'
    )),
    attempts        INTEGER NOT NULL DEFAULT 0,
    max_attempts    INTEGER NOT NULL DEFAULT 5 CHECK (max_attempts > 0),
    next_attempt_at INTEGER NOT NULL,
    last_error      TEXT,
    dedupe_key      TEXT,
    target_item_id  TEXT,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL,
    claimed_at      INTEGER,
    completed_at    INTEGER
);
CREATE UNIQUE INDEX outbox_dedupe ON outbox(dedupe_key) WHERE dedupe_key IS NOT NULL;
CREATE INDEX outbox_ready ON outbox(status, next_attempt_at, created_at);

CREATE TABLE conflicts (
    id                 TEXT PRIMARY KEY,
    outbox_id          TEXT,
    item_id            TEXT,
    kind               TEXT NOT NULL,
    base_change_key    TEXT,
    local_change_key   TEXT,
    remote_change_key  TEXT,
    local_payload      TEXT NOT NULL,
    remote_payload     TEXT NOT NULL,
    status             TEXT NOT NULL CHECK (status IN ('open', 'resolved')),
    resolution         TEXT CHECK (resolution IN (
        'keep_local', 'keep_remote', 'merged', 'discarded'
    )),
    resolution_payload TEXT,
    created_at         INTEGER NOT NULL,
    resolved_at        INTEGER
);
CREATE INDEX conflicts_status ON conflicts(status, created_at);
CREATE INDEX conflicts_outbox ON conflicts(outbox_id);
"#;

pub(crate) fn migrate(connection: &mut Connection) -> StoreResult<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version    INTEGER PRIMARY KEY,
            applied_at INTEGER NOT NULL
        );",
    )?;

    let current: i64 = connection.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;

    for (version, sql) in MIGRATIONS {
        if *version <= current {
            continue;
        }

        let transaction = connection.transaction()?;
        transaction.execute_batch(sql)?;
        transaction.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            params![version, now_millis()],
        )?;
        transaction.commit()?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v4_clears_bodies_and_keeps_items() {
        let mut connection = Connection::open_in_memory().expect("memory db");
        connection.execute_batch(V1).expect("v1 schema");
        connection
            .execute_batch(
                "CREATE TABLE schema_migrations (
                    version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);
                 INSERT INTO schema_migrations VALUES (1, 0), (2, 0);
                 INSERT INTO sync_state VALUES ('folder', 'inbox', 'state-1', 0);
                 INSERT INTO items (id, folder_id, subject) VALUES ('i1', 'inbox', 'Keep me');",
            )
            .expect("v2 store");

        migrate(&mut connection).expect("migrate");

        let cursors: i64 = connection
            .query_row("SELECT COUNT(*) FROM sync_state", [], |row| row.get(0))
            .unwrap();
        let version: i64 = connection
            .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(cursors, 0, "one full resync must be forced");
        assert_eq!(version, 4);

        // Bodies are cleared so the next read repopulates the new columns.
        let bodies: i64 = connection
            .query_row("SELECT COUNT(*) FROM bodies", [], |row| row.get(0))
            .unwrap();
        assert_eq!(bodies, 0);
        let columns: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('bodies') WHERE name IN \
                 ('unique_html', 'unique_text', 'parts_json', 'version')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(columns, 4);
        let reply_column: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('items') WHERE name = 'reply_to_json'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(reply_column, 1);
        let items: i64 = connection
            .query_row("SELECT COUNT(*) FROM items", [], |row| row.get(0))
            .unwrap();
        assert_eq!(items, 1, "the migration must not touch synced headers");

        connection
            .execute(
                "INSERT INTO sync_state VALUES ('folder', 'inbox', 'state-2', 0)",
                [],
            )
            .unwrap();
        migrate(&mut connection).expect("second run");
        let cursors: i64 = connection
            .query_row("SELECT COUNT(*) FROM sync_state", [], |row| row.get(0))
            .unwrap();
        assert_eq!(cursors, 1, "a migrated store must keep its cursors");
    }
}
