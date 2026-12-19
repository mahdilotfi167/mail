use rusqlite::{Connection, params};

use crate::{StoreResult, now_millis};

/// Ordered migrations. Never edit a released migration; add a new entry.
const MIGRATIONS: &[(i64, &str)] = &[
    (1, V1),
    (2, V2),
    (3, V3),
    (4, V4),
    (5, V5),
    (6, V6),
    (7, V7),
    (8, V8),
    (9, V9),
];

/// Local category metadata and one row per (item, category). The color lives in
/// the Exchange master list (or locally when the list is not writable).
const V8: &str = r#"
CREATE TABLE category_meta (
    name_key    TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    ai_enabled  INTEGER NOT NULL DEFAULT 1 CHECK (ai_enabled IN (0, 1)),
    color       TEXT,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE item_categories (
    item_id  TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    name_key TEXT NOT NULL,
    PRIMARY KEY (item_id, name_key)
);
CREATE INDEX item_categories_name ON item_categories(name_key);
INSERT OR IGNORE INTO item_categories(item_id, name_key)
SELECT i.id, lower(trim(j.value))
FROM items i, json_each(i.categories_json) j
WHERE json_valid(i.categories_json) AND j.type = 'text' AND trim(j.value) <> '';
"#;

/// Triage results, the persisted queue, user feedback and daily usage.
const V9: &str = r#"
CREATE TABLE triage_results (
    conversation_id TEXT PRIMARY KEY,
    fingerprint     TEXT NOT NULL,
    prompt_version  INTEGER NOT NULL,
    covered_through INTEGER NOT NULL,
    view            TEXT NOT NULL CHECK (view IN
        ('needs-reply','waiting-reply','needs-action','fyi','newsletter','notification','done')),
    user_view       TEXT,
    reason          TEXT NOT NULL DEFAULT '',
    summary         TEXT NOT NULL DEFAULT '',
    summary_state   TEXT NOT NULL DEFAULT 'present'
        CHECK (summary_state IN ('present','skipped','missing')),
    action_needed   TEXT,
    categories_json TEXT NOT NULL DEFAULT '[]',
    actions_json    TEXT NOT NULL DEFAULT '[]',
    last_from_me    INTEGER NOT NULL DEFAULT 0,
    my_last_sent_at INTEGER,
    done_at         INTEGER,
    status          TEXT NOT NULL CHECK (status IN ('ready','failed')),
    error_kind      TEXT,
    provider        TEXT,
    model           TEXT,
    input_tokens    INTEGER,
    output_tokens   INTEGER,
    cost_micros     INTEGER,
    updated_at      INTEGER NOT NULL
);
CREATE INDEX triage_results_view ON triage_results(view, updated_at DESC);

CREATE TABLE triage_queue (
    conversation_id TEXT PRIMARY KEY,
    reason          TEXT NOT NULL CHECK (reason IN ('arrival','user','backfill')),
    enqueued_at     INTEGER NOT NULL,
    not_before      INTEGER NOT NULL,
    attempts        INTEGER NOT NULL DEFAULT 0,
    force_summary   INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE triage_feedback (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    conversation_id TEXT NOT NULL,
    kind            TEXT NOT NULL CHECK (kind IN
        ('view','category_accept','category_dismiss','category_remove')),
    from_value      TEXT,
    to_value        TEXT,
    sender_domain   TEXT,
    subject_hint    TEXT,
    at              INTEGER NOT NULL
);

CREATE TABLE triage_usage (
    day TEXT PRIMARY KEY,
    calls INTEGER NOT NULL DEFAULT 0,
    failures INTEGER NOT NULL DEFAULT 0,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    cost_micros INTEGER NOT NULL DEFAULT 0
);
"#;

/// Local composer write interlock, not an outbox. Sync never consumes it.
const V7: &str = r#"
CREATE TABLE composer_write_guards (
    target    TEXT PRIMARY KEY,
    receipt   TEXT NOT NULL UNIQUE,
    confirmed INTEGER NOT NULL DEFAULT 0 CHECK (confirmed IN (0, 1))
);
"#;

/// Backfill existing flags on the next item sync. Keep the hierarchy cursor,
/// markers, headers and bodies. NULL is an unobserved follow-up flag.
const V6: &str = r#"
ALTER TABLE items ADD COLUMN flagged INTEGER CHECK (flagged IN (0, 1));
DELETE FROM sync_state WHERE kind = 'folder';
"#;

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

/// Meeting messages now carry the identity of their meeting (UID, occurrence,
/// sequence) so a request replaced by a later one can be recognised. Existing
/// rows have none: re-read every folder once to fill it in, and refetch cached
/// meeting bodies so their details are read with the identity properties.
const V5: &str = r#"
ALTER TABLE items ADD COLUMN meeting_kind TEXT;
ALTER TABLE items ADD COLUMN meeting_key TEXT;
ALTER TABLE items ADD COLUMN meeting_seq INTEGER;
ALTER TABLE items ADD COLUMN meeting_stamp INTEGER;
CREATE INDEX items_meeting_key ON items(meeting_key) WHERE meeting_key IS NOT NULL;
DELETE FROM sync_state;
UPDATE bodies SET version = 0 WHERE parts_json LIKE '%"meeting":%';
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
        if *version == 8 {
            backfill_item_categories_normalized(&transaction)?;
        }
        transaction.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            params![version, now_millis()],
        )?;
        transaction.commit()?;
    }

    Ok(())
}

/// The SQL backfill folds ASCII case only; rewrite the keys with the app's
/// Persian-aware search normalization so filters agree with writes.
fn backfill_item_categories_normalized(transaction: &rusqlite::Transaction<'_>) -> StoreResult<()> {
    transaction.execute("DELETE FROM item_categories", [])?;
    let rows: Vec<(String, String)> = {
        let mut statement = transaction.prepare("SELECT id, categories_json FROM items")?;
        let mapped = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for row in mapped {
            out.push(row?);
        }
        out
    };
    for (id, json) in rows {
        let Ok(values) = serde_json::from_str::<Vec<String>>(&json) else {
            continue;
        };
        let mut seen = std::collections::HashSet::new();
        for value in values {
            let key = crate::normalize::normalize_for_search(&value);
            if key.is_empty() || !seen.insert(key.clone()) {
                continue;
            }
            transaction.execute(
                "INSERT OR IGNORE INTO item_categories(item_id, name_key) VALUES (?1, ?2)",
                params![id, key],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composer_guard_migration_preserves_existing_cursors_and_items() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);").unwrap();
        for (version, sql) in &MIGRATIONS[..6] {
            connection.execute_batch(sql).unwrap();
            connection
                .execute("INSERT INTO schema_migrations VALUES (?1, 0)", [version])
                .unwrap();
        }
        connection.execute_batch(
            "INSERT INTO sync_state VALUES ('folder', 'drafts', 'prev', 0);
             INSERT INTO items (id, folder_id, subject, is_draft) VALUES ('d1', 'drafts', 'Keep', 1);",
        ).unwrap();
        migrate(&mut connection).unwrap();
        let count = |sql: &str| {
            connection
                .query_row(sql, [], |row| row.get::<_, i64>(0))
                .unwrap()
        };
        assert_eq!(
            count("SELECT COUNT(*) FROM sync_state WHERE state = 'prev'"),
            1
        );
        assert_eq!(
            count(
                "SELECT COUNT(*) FROM items WHERE id = 'd1' AND subject = 'Keep' AND is_draft = 1"
            ),
            1
        );
        assert_eq!(count("SELECT COUNT(*) FROM composer_write_guards"), 0);
    }

    #[test]
    fn flag_backfill_only_resets_item_cursors_once() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);").unwrap();
        for (version, sql) in &MIGRATIONS[..5] {
            connection.execute_batch(sql).unwrap();
            connection
                .execute("INSERT INTO schema_migrations VALUES (?1, 0)", [version])
                .unwrap();
        }
        connection.execute_batch(
            "INSERT INTO sync_state VALUES ('folder', 'inbox', 'old', 0), ('hierarchy', '', 'hierarchy', 0), ('marker', 'rescan', 'done', 0);
             INSERT INTO items (id, folder_id, subject, is_read) VALUES ('m1', 'inbox', 'Keep', 1);
             INSERT INTO bodies (item_id, text, fetched_at, version) VALUES ('m1', 'body', 0, 5);",
        ).unwrap();
        migrate(&mut connection).unwrap();
        let count = |sql: &str| {
            connection
                .query_row(sql, [], |row| row.get::<_, i64>(0))
                .unwrap()
        };
        assert_eq!(
            count("SELECT COUNT(*) FROM sync_state WHERE kind = 'folder'"),
            0
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM sync_state WHERE kind IN ('hierarchy', 'marker')"),
            2
        );
        assert_eq!(
            count(
                "SELECT COUNT(*) FROM items WHERE flagged IS NULL AND subject = 'Keep' AND is_read = 1"
            ),
            1
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM bodies WHERE version = 5 AND text = 'body'"),
            1
        );
        connection
            .execute(
                "INSERT INTO sync_state VALUES ('folder', 'inbox', 'new', 0)",
                [],
            )
            .unwrap();
        migrate(&mut connection).unwrap();
        assert_eq!(
            connection
                .query_row(
                    "SELECT COUNT(*) FROM sync_state WHERE state = 'new'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
    }

    #[test]
    fn v8_and_v9_migrations_keep_data_and_cursors_and_backfill_categories() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);").unwrap();
        for (version, sql) in &MIGRATIONS[..7] {
            connection.execute_batch(sql).unwrap();
            connection
                .execute("INSERT INTO schema_migrations VALUES (?1, 0)", [version])
                .unwrap();
        }
        connection.execute_batch(
            "INSERT INTO sync_state VALUES ('folder', 'inbox', 'prev', 0);
             INSERT INTO items (id, folder_id, subject, categories_json) VALUES ('i1', 'inbox', 'Keep', '[\"Finance\",\"پروژه\"]');",
        ).unwrap();
        migrate(&mut connection).unwrap();
        fn count(connection: &Connection, sql: &str) -> i64 {
            connection
                .query_row(sql, [], |row| row.get::<_, i64>(0))
                .unwrap()
        }
        assert_eq!(
            count(&connection, "SELECT MAX(version) FROM schema_migrations"),
            9
        );
        assert_eq!(
            count(
                &connection,
                "SELECT COUNT(*) FROM sync_state WHERE state = 'prev'"
            ),
            1,
            "new migrations must not clear cursors"
        );
        assert_eq!(
            count(
                &connection,
                "SELECT COUNT(*) FROM items WHERE id = 'i1' AND subject = 'Keep'"
            ),
            1
        );
        assert_eq!(
            count(
                &connection,
                "SELECT COUNT(*) FROM item_categories WHERE item_id = 'i1'"
            ),
            2
        );
        assert_eq!(
            count(
                &connection,
                "SELECT COUNT(*) FROM item_categories WHERE item_id = 'i1' AND name_key = 'finance'"
            ),
            1
        );
        assert_eq!(
            count(
                &connection,
                "SELECT COUNT(*) FROM item_categories WHERE item_id = 'i1' AND name_key = 'پروژه'"
            ),
            1
        );
        assert_eq!(count(&connection, "SELECT COUNT(*) FROM triage_results"), 0);
        migrate(&mut connection).unwrap();
        assert_eq!(
            count(
                &connection,
                "SELECT COUNT(*) FROM item_categories WHERE item_id = 'i1'"
            ),
            2
        );
    }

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
        assert_eq!(version, 9);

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

    #[test]
    fn the_meeting_identity_migration_keeps_headers_and_forces_a_re_read() {
        let mut connection = Connection::open_in_memory().unwrap();
        for (version, sql) in &MIGRATIONS[..4] {
            connection.execute_batch(sql).unwrap();
            connection
                .execute(
                    "CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL)",
                    [],
                )
                .unwrap();
            connection
                .execute("INSERT INTO schema_migrations VALUES (?1, 0)", [version])
                .unwrap();
        }
        connection
            .execute_batch(
                "INSERT INTO sync_state VALUES ('folder', 'inbox', 'state-1', 0);
                 INSERT INTO items (id, folder_id, subject) VALUES ('m', 'inbox', 'Keep me'), ('p', 'inbox', 'Plain');
                 INSERT INTO bodies (item_id, text, fetched_at, parts_json, version) VALUES
                   ('m', 'x', 0, '{\"meeting\":{\"kind\":\"request\"}}', 5),
                   ('p', 'y', 0, '{\"split\":\"none\"}', 5);",
            )
            .unwrap();

        migrate(&mut connection).expect("migrate");

        let count = |sql: &str| -> i64 { connection.query_row(sql, [], |row| row.get(0)).unwrap() };
        assert_eq!(count("SELECT MAX(version) FROM schema_migrations"), 9);
        assert_eq!(
            count("SELECT COUNT(*) FROM sync_state"),
            0,
            "one full re-read"
        );
        assert_eq!(count("SELECT COUNT(*) FROM items"), 2, "headers are kept");
        assert_eq!(
            count("SELECT version FROM bodies WHERE item_id = 'm'"),
            0,
            "a cached meeting body is refetched"
        );
        assert_eq!(
            count("SELECT version FROM bodies WHERE item_id = 'p'"),
            5,
            "plain mail keeps its cache"
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM pragma_table_info('items') WHERE name LIKE 'meeting_%'"),
            4
        );
    }
}
