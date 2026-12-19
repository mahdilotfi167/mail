use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use rusqlite::types::{Type, Value};
use rusqlite::{
    Connection, DEFAULT_NAME, OptionalExtension, Row, Transaction, params, params_from_iter,
};
use serde::de::DeserializeOwned;
use serde_json::Value as JsonValue;
use uuid::Uuid;

use crate::migrations;
use crate::model::{
    AttachmentRecord, FolderRecord, ItemRecord, MeetingIdentity, MessageBody, Participant,
};
use crate::normalize::{fts_expression, normalize_for_search};
use crate::outbox::{
    ConflictDraft, ConflictRecord, ConflictResolution, ConflictStatus, EnqueueOutcome, OutboxDraft,
    OutboxEntry, OutboxStatus,
};
use crate::search::{DEFAULT_SEARCH_LIMIT, SearchHit, SearchQuery, SearchResult};
use crate::sync::{NewMailRef, SyncBatch, SyncChange, SyncCursor, SyncOutcome, SyncScope};
use crate::{StoreError, StoreKey, StoreResult};

const FOLDER_COLUMNS: &str = "id, parent_id, display_name, folder_class, change_key, \
    unread_count, total_count, last_synced_at, is_deleted, sort_order";

const ITEM_COLUMNS: &str = "i.id, i.folder_id, i.conversation_id, i.subject, i.sender_name, \
    i.sender_address, i.to_json, i.cc_json, i.bcc_json, i.received_at, i.sent_at, i.is_read, \
    i.is_draft, i.has_attachments, i.importance, i.categories_json, i.change_key, i.preview, \
    i.size_bytes, i.reply_to_json, i.meeting_kind, i.meeting_key, i.meeting_seq, i.meeting_stamp, \
    i.flagged";

const ITEM_COLUMN_COUNT: usize = 25;

const ATTACHMENT_COLUMNS: &str = "id, item_id, name, content_type, size_bytes, is_inline, \
    content_id, content_hash, cache_path";

const OUTBOX_COLUMNS: &str = "id, kind, payload, status, attempts, max_attempts, \
    next_attempt_at, last_error, dedupe_key, target_item_id, created_at, updated_at, claimed_at, \
    completed_at";

const CONFLICT_COLUMNS: &str = "id, outbox_id, item_id, kind, base_change_key, local_change_key, \
    remote_change_key, local_payload, remote_payload, status, resolution, resolution_payload, \
    created_at, resolved_at";

/// Hard upper bound for [`Store::list_conversation_items`]. A conversation view
/// is a bounded read; callers that need more should page through search instead
/// of loading an unbounded thread.
pub const MAX_CONVERSATION_ITEMS: u32 = 500;

/// An encrypted, migrated store for one account.
///
/// The connection is kept behind a mutex, making `Store` `Send + Sync`. This
/// deliberately serializes access through one SQLite connection; it is the right
/// trade-off for a desktop app with one sync worker and a UI reader, and it keeps
/// SQLCipher keying and transactions straightforward.
pub struct Store {
    connection: Mutex<Connection>,
    path: Option<PathBuf>,
}

impl Store {
    /// Open (or create) an encrypted database and run pending migrations.
    pub fn open(path: impl AsRef<Path>, key: &StoreKey) -> StoreResult<Self> {
        if key.is_empty() {
            return Err(StoreError::EmptyKey);
        }

        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }

        let mut connection = Connection::open(path)?;
        configure_connection(&connection, key)?;
        migrations::migrate(&mut connection)?;

        Ok(Self {
            connection: Mutex::new(connection),
            path: Some(path.to_path_buf()),
        })
    }

    /// Open an in-memory encrypted database. Useful for tests and short-lived
    /// workers; nothing is durable across process exits.
    pub fn open_in_memory(key: &StoreKey) -> StoreResult<Self> {
        if key.is_empty() {
            return Err(StoreError::EmptyKey);
        }

        let mut connection = Connection::open_in_memory()?;
        configure_connection(&connection, key)?;
        migrations::migrate(&mut connection)?;

        Ok(Self {
            connection: Mutex::new(connection),
            path: None,
        })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn schema_version(&self) -> StoreResult<i64> {
        let connection = self.lock()?;
        Ok(connection.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )?)
    }

    pub fn integrity_check(&self) -> StoreResult<String> {
        let connection = self.lock()?;
        Ok(connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?)
    }

    /// SQLCipher version, or `None` when the pinned build does not return it.
    pub fn cipher_version(&self) -> StoreResult<Option<String>> {
        let connection = self.lock()?;
        Ok(connection
            .query_row("PRAGMA cipher_version", [], |row| row.get(0))
            .optional()?)
    }

    /// Checkpoint and truncate the WAL. Safe to call on an in-memory database.
    pub fn checkpoint(&self) -> StoreResult<()> {
        let connection = self.lock()?;
        connection.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }

    pub(crate) fn lock(&self) -> StoreResult<MutexGuard<'_, Connection>> {
        self.connection.lock().map_err(|_| StoreError::LockPoisoned)
    }

    /// Reserve a composer target before sending any Exchange write. A prior
    /// unresolved attempt (including a process exit mid-write) wins atomically.
    pub fn reserve_composer_write(&self, target: &str) -> StoreResult<Option<String>> {
        let receipt = Uuid::new_v4().to_string();
        let inserted = self.lock()?.execute(
            "INSERT INTO composer_write_guards (target, receipt) VALUES (?1, ?2) \
             ON CONFLICT(target) DO NOTHING",
            params![target, receipt],
        )?;
        Ok((inserted == 1).then_some(receipt))
    }

    /// Internal only: release after a known save or when no uncertain write
    /// occurred. Never called in response to a UI acknowledgement of a warning.
    pub fn release_composer_write(&self, receipt: &str) -> StoreResult<()> {
        self.lock()?.execute(
            "DELETE FROM composer_write_guards WHERE receipt = ?1",
            [receipt],
        )?;
        Ok(())
    }

    /// Keep a confirmed send guarded until the UI actually receives the result.
    pub fn confirm_composer_send(&self, receipt: &str) -> StoreResult<()> {
        self.lock()?.execute(
            "UPDATE composer_write_guards SET confirmed = 1 WHERE receipt = ?1",
            [receipt],
        )?;
        Ok(())
    }

    pub fn acknowledge_composer_send(&self, receipt: &str) -> StoreResult<bool> {
        Ok(self.lock()?.execute(
            "DELETE FROM composer_write_guards WHERE receipt = ?1 AND confirmed = 1",
            [receipt],
        )? == 1)
    }

    // ---------------------------------------------------------------------
    // Folders
    // ---------------------------------------------------------------------

    pub fn upsert_folder(&self, folder: &FolderRecord) -> StoreResult<()> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        upsert_folder_tx(&transaction, folder)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn upsert_folders(&self, folders: &[FolderRecord]) -> StoreResult<()> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        for folder in folders {
            upsert_folder_tx(&transaction, folder)?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn get_folder(&self, id: &str) -> StoreResult<Option<FolderRecord>> {
        let connection = self.lock()?;
        let sql = format!("SELECT {FOLDER_COLUMNS} FROM folders WHERE id = ?1");
        Ok(connection
            .query_row(&sql, [id], |row| row_to_folder(row, 0))
            .optional()?)
    }

    /// Store the server's item counts for a cached folder. Returns true only
    /// when the row exists and a count actually changed.
    pub fn update_folder_counts(&self, id: &str, unread: i64, total: i64) -> StoreResult<bool> {
        let connection = self.lock()?;
        let changed = connection.execute(
            "UPDATE folders SET unread_count = ?2, total_count = ?3 \
             WHERE id = ?1 AND (unread_count != ?2 OR total_count != ?3)",
            params![id, unread, total],
        )?;
        Ok(changed > 0)
    }

    pub fn list_folders(&self) -> StoreResult<Vec<FolderRecord>> {
        let connection = self.lock()?;
        let sql = format!(
            "SELECT {FOLDER_COLUMNS} FROM folders WHERE is_deleted = 0 \
             ORDER BY sort_order, display_name, id"
        );
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map([], |row| row_to_folder(row, 0))?;
        let mut folders = Vec::new();
        for row in rows {
            folders.push(row?);
        }
        Ok(folders)
    }

    /// Delete a folder and the items cached in it. Child folders are left for
    /// the sync batch to delete explicitly.
    pub fn delete_folder(&self, id: &str) -> StoreResult<bool> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let (_, folder_deleted) = delete_folder_tx(&transaction, id)?;
        transaction.commit()?;
        Ok(folder_deleted)
    }

    // ---------------------------------------------------------------------
    // Items, bodies and attachments
    // ---------------------------------------------------------------------

    pub fn upsert_item(&self, item: &ItemRecord) -> StoreResult<()> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        upsert_item_tx(&transaction, item)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn upsert_items(&self, items: &[ItemRecord]) -> StoreResult<()> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        for item in items {
            upsert_item_tx(&transaction, item)?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn get_item(&self, id: &str) -> StoreResult<Option<ItemRecord>> {
        let connection = self.lock()?;
        let sql = format!("SELECT {ITEM_COLUMNS} FROM items i WHERE i.id = ?1");
        Ok(connection
            .query_row(&sql, [id], |row| row_to_item(row, 0))
            .optional()?)
    }

    /// Whether a later request or cancellation for the same meeting occurrence
    /// is already stored, so this message no longer describes the current
    /// meeting.
    ///
    /// Only messages with a reliable identity are compared: the same meeting
    /// UID (or calendar item) and the same occurrence. A message the server gave
    /// no identity for, a reply, a draft and a message about another meeting or
    /// another occurrence of the same series never count. Nothing is matched by
    /// subject.
    ///
    /// Returns the kind of the later message (`request` or `cancellation`).
    pub fn meeting_replacement(&self, id: &str) -> StoreResult<Option<String>> {
        let connection = self.lock()?;
        let sql = format!("SELECT {ITEM_COLUMNS} FROM items i WHERE i.id = ?1");
        let Some(target) = connection
            .query_row(&sql, [id], |row| row_to_item(row, 0))
            .optional()?
        else {
            return Ok(None);
        };
        let Some(identity) = target.meeting.as_ref() else {
            return Ok(None);
        };
        let Some(key) = identity.key.as_deref() else {
            return Ok(None);
        };
        if identity.kind != "request" {
            return Ok(None);
        }
        let sql = format!(
            "SELECT {ITEM_COLUMNS} FROM items i WHERE i.meeting_key = ?1 AND i.id <> ?2 \
             AND i.is_deleted = 0 AND i.is_draft = 0 \
             AND i.meeting_kind IN ('request', 'cancellation')"
        );
        let mut statement = connection.prepare(&sql)?;
        let candidates = statement.query_map(params![key, id], |row| row_to_item(row, 0))?;
        for candidate in candidates {
            let candidate = candidate?;
            if let Some(newer) = candidate.meeting.as_ref()
                && newer.is_newer_than(candidate.received_at, identity, target.received_at)
            {
                return Ok(Some(newer.kind.clone()));
            }
        }
        Ok(None)
    }

    pub fn get_item_change_key(&self, id: &str) -> StoreResult<Option<String>> {
        let connection = self.lock()?;
        Ok(connection
            .query_row("SELECT change_key FROM items WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?
            .flatten())
    }

    pub fn list_items_in_folder(
        &self,
        folder_id: &str,
        limit: u32,
        offset: u32,
    ) -> StoreResult<Vec<ItemRecord>> {
        let connection = self.lock()?;
        let limit = normalise_limit(limit);
        let sql = format!(
            "SELECT {ITEM_COLUMNS} FROM items i \
             WHERE i.folder_id = ?1 AND i.is_deleted = 0 \
             ORDER BY COALESCE(i.received_at, i.sent_at) DESC, i.id ASC LIMIT ?2 OFFSET ?3"
        );
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map(params![folder_id, limit as i64, offset as i64], |row| {
            row_to_item(row, 0)
        })?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn list_recent_items(&self, limit: u32) -> StoreResult<Vec<ItemRecord>> {
        let connection = self.lock()?;
        let limit = normalise_limit(limit);
        let sql = format!(
            "SELECT {ITEM_COLUMNS} FROM items i WHERE i.is_deleted = 0 \
             ORDER BY COALESCE(i.received_at, i.sent_at) DESC, i.id ASC LIMIT ?1"
        );
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map(params![limit as i64], |row| row_to_item(row, 0))?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    /// The latest active flag in this folder's conversation, including items
    /// outside the reader's bounded conversation window.
    pub fn latest_flagged_item_id(
        &self,
        folder_id: &str,
        conversation_id: &str,
    ) -> StoreResult<Option<String>> {
        let connection = self.lock()?;
        Ok(connection
            .query_row(
                "SELECT id FROM items WHERE folder_id = ?1 AND conversation_id = ?2 AND is_deleted = 0 AND flagged = 1 \
                 ORDER BY COALESCE(received_at, sent_at) DESC, id ASC LIMIT 1",
                params![folder_id, conversation_id],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// List up to [`MAX_CONVERSATION_ITEMS`] items for a true conversation id,
    /// oldest first.
    ///
    /// If no item has that conversation id, `id` is accepted as an item-id
    /// fallback only when the matching item has no real conversation id
    /// (`NULL`, empty or whitespace). This keeps a draft or local-only item
    /// reachable by id without treating an item id as a conversation alias when
    /// the item already belongs to a real thread.
    pub fn list_conversation_items(&self, id: &str) -> StoreResult<Vec<ItemRecord>> {
        if id.trim().is_empty() {
            return Ok(Vec::new());
        }

        let connection = self.lock()?;
        let sql = format!(
            "SELECT {ITEM_COLUMNS} FROM items i \
             WHERE i.conversation_id = ?1 AND i.is_deleted = 0 \
             ORDER BY i.received_at ASC, i.id ASC LIMIT ?2"
        );
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map(params![id, MAX_CONVERSATION_ITEMS as i64], |row| {
            row_to_item(row, 0)
        })?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }

        if !items.is_empty() {
            return Ok(items);
        }

        // Only a conversation-less item may be addressed by its item id.
        let sql = format!(
            "SELECT {ITEM_COLUMNS} FROM items i \
             WHERE i.id = ?1 AND i.is_deleted = 0 \
             AND (i.conversation_id IS NULL OR TRIM(i.conversation_id) = '') \
             LIMIT 1"
        );
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map([id], |row| row_to_item(row, 0))?;
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    /// Remove every stored item of a folder, keeping the folder row. Returns how
    /// many were removed.
    pub fn delete_folder_items(&self, folder_id: &str) -> StoreResult<u32> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        transaction.execute(
            "DELETE FROM item_fts WHERE rowid IN \
             (SELECT rowid FROM items WHERE folder_id = ?1)",
            [folder_id],
        )?;
        let removed = transaction.execute("DELETE FROM items WHERE folder_id = ?1", [folder_id])?;
        transaction.commit()?;
        Ok(removed as u32)
    }

    pub fn delete_item(&self, id: &str) -> StoreResult<bool> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let removed = delete_item_tx(&transaction, id)?;
        transaction.commit()?;
        Ok(removed)
    }

    /// Insert or replace a body and rebuild the item's FTS row.
    pub fn put_body(&self, body: &MessageBody) -> StoreResult<()> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        put_body_tx(&transaction, body)?;
        transaction.commit()?;
        Ok(())
    }

    /// Atomically persist a fetched message: merged header fields, the body and
    /// its attachment metadata.
    ///
    /// `fetch_details` gets these from one Exchange `GetItem`, so they must
    /// become visible together. Header fields the fetch did not return (or
    /// returned empty) keep the sync-owned value.
    pub fn put_details(
        &self,
        item: &ItemRecord,
        body: &MessageBody,
        attachments: &[AttachmentRecord],
    ) -> StoreResult<()> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let merged = match get_item_tx(&transaction, &item.id)? {
            Some(existing) => merge_fetched_item(existing, item, !attachments.is_empty()),
            None => item.clone(),
        };
        upsert_item_tx(&transaction, &merged)?;
        put_body_tx(&transaction, body)?;
        replace_attachments_tx(&transaction, &item.id, attachments)?;
        transaction.commit()?;
        Ok(())
    }

    /// Persist a detail fetch only when the stored row still matches the
    /// revision that was fetched.
    ///
    /// `expected_change_key` comes from the `GetItem` result. Inside the same
    /// transaction the current row is compared; if a delta sync changed the
    /// revision, read flag, folder or received time while the body was being
    /// sanitized, nothing is written and `false` is returned. The header, body
    /// and attachments still commit together.
    pub fn put_details_if_current(
        &self,
        expected_change_key: Option<&str>,
        item: &ItemRecord,
        body: &MessageBody,
        attachments: &[AttachmentRecord],
    ) -> StoreResult<bool> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let Some(current) = get_item_tx(&transaction, &item.id)? else {
            // A newer sync deleted the item; do not resurrect it with a stale
            // body write.
            return Ok(false);
        };
        let same_key = expected_change_key
            .map(|expected| current.change_key.as_deref() == Some(expected))
            .unwrap_or(true);
        let same_revision = same_key
            && current.is_read == item.is_read
            && current.folder_id == item.folder_id
            && current.received_at == item.received_at
            && current.subject == item.subject
            && current.conversation_id == item.conversation_id
            // A row that never learned its sender accepts the one the detail
            // fetch found. Treating that as a concurrent edit would refuse the
            // write on every retry and the message could never be opened. A
            // sender that differs from a known one is still a real change.
            && (current.sender.is_none() || current.sender == item.sender)
            && current.change_key == item.change_key;
        if !same_revision {
            return Ok(false);
        }
        let merged = merge_fetched_item(current, item, !attachments.is_empty());
        upsert_item_tx(&transaction, &merged)?;
        put_body_tx(&transaction, body)?;
        replace_attachments_tx(&transaction, &item.id, attachments)?;
        transaction.commit()?;
        Ok(true)
    }

    pub fn get_body(&self, item_id: &str) -> StoreResult<Option<MessageBody>> {
        let connection = self.lock()?;
        Ok(connection
            .query_row(
                "SELECT item_id, html, text, unique_html, unique_text, parts_json, version, \
                 fetched_at FROM bodies WHERE item_id = ?1",
                [item_id],
                row_to_body,
            )
            .optional()?)
    }

    /// Replace all attachment metadata for an item and rebuild its FTS row.
    pub fn replace_attachments(
        &self,
        item_id: &str,
        attachments: &[AttachmentRecord],
    ) -> StoreResult<()> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        replace_attachments_tx(&transaction, item_id, attachments)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn list_attachments(&self, item_id: &str) -> StoreResult<Vec<AttachmentRecord>> {
        let connection = self.lock()?;
        let sql = format!(
            "SELECT {ATTACHMENT_COLUMNS} FROM attachments WHERE item_id = ?1 ORDER BY name, id"
        );
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map([item_id], |row| row_to_attachment(row, 0))?;
        let mut attachments = Vec::new();
        for row in rows {
            attachments.push(row?);
        }
        Ok(attachments)
    }

    // ---------------------------------------------------------------------
    // Search
    // ---------------------------------------------------------------------

    /// Search normalized FTS content with optional folder/unread/attachment
    /// filters. Empty text becomes a filtered listing ordered by received time.
    pub fn search(&self, query: &SearchQuery) -> StoreResult<SearchResult> {
        let connection = self.lock()?;
        let limit = normalise_limit(query.limit);
        let offset = query.offset;
        let wants_text = !query.text.trim().is_empty();
        let expression = fts_expression(&query.text);

        if wants_text && expression.is_none() {
            return Ok(SearchResult {
                hits: Vec::new(),
                total: 0,
                limit,
                offset,
            });
        }

        let mut values: Vec<Value> = Vec::new();
        let mut clauses = vec!["i.is_deleted = 0".to_string()];

        if let Some(expression) = &expression {
            values.push(Value::Text(expression.clone()));
            clauses.push("item_fts MATCH ?".to_string());
        }

        if let Some(folder_id) = &query.folder_id {
            values.push(Value::Text(folder_id.clone()));
            clauses.push("i.folder_id = ?".to_string());
        }

        if !query.exclude_folders.is_empty() {
            let placeholders = vec!["?"; query.exclude_folders.len()].join(", ");
            clauses.push(format!("i.folder_id NOT IN ({placeholders})"));
            for folder in &query.exclude_folders {
                values.push(Value::Text(folder.clone()));
            }
        }

        if let Some(category) = &query.category {
            values.push(Value::Text(category.clone()));
            clauses.push(
                "EXISTS (SELECT 1 FROM item_categories ic                  JOIN items ci ON ci.id = ic.item_id                  WHERE ic.name_key = ? AND ci.is_deleted = 0                  AND (ci.id = i.id OR (TRIM(COALESCE(i.conversation_id, '')) <> ''                  AND ci.conversation_id = i.conversation_id)))"
                    .to_string(),
            );
        }

        if let Some(view) = &query.triage_view {
            values.push(Value::Text(view.clone()));
            clauses.push(
                "EXISTS (SELECT 1 FROM triage_results tr                  WHERE tr.conversation_id = COALESCE(NULLIF(TRIM(i.conversation_id), ''), i.id)                  AND tr.status = 'ready' AND tr.done_at IS NULL                  AND COALESCE(tr.user_view, tr.view) = ?)"
                    .to_string(),
            );
        }

        if let Some(focused) = query.focused {
            let conversation = "COALESCE(NULLIF(TRIM(i.conversation_id), ''), i.id)";
            if focused {
                clauses.push(format!(
                    "(NOT EXISTS (SELECT 1 FROM triage_results tr                       WHERE tr.conversation_id = {conversation} AND tr.status = 'ready')                      OR EXISTS (SELECT 1 FROM triage_results tr                       WHERE tr.conversation_id = {conversation} AND tr.status = 'ready'                       AND tr.done_at IS NULL                       AND COALESCE(tr.user_view, tr.view) IN                       ('needs-reply','waiting-reply','needs-action')))"
                ));
            } else {
                clauses.push(format!(
                    "EXISTS (SELECT 1 FROM triage_results tr                      WHERE tr.conversation_id = {conversation} AND tr.status = 'ready'                      AND tr.done_at IS NULL                      AND COALESCE(tr.user_view, tr.view) IN                      ('fyi','newsletter','notification','done'))"
                ));
            }
        }

        if query.unread_only {
            clauses.push("i.is_read = 0".to_string());
        }

        if query.flagged_only {
            let flagged = if query.group_by_conversation && expression.is_none() {
                // Keep the normal representative (the newest message), even
                // if only an older message in this folder carries the flag.
                "(i.flagged = 1 OR (TRIM(COALESCE(i.conversation_id, '')) <> '' AND EXISTS (\
                 SELECT 1 FROM items f WHERE f.conversation_id = i.conversation_id \
                 AND f.folder_id = i.folder_id AND f.is_deleted = 0 AND f.flagged = 1)))"
            } else {
                "i.flagged = 1"
            };
            clauses.push(flagged.to_owned());
        }

        if let Some(has_attachments) = query.has_attachments {
            clauses.push(format!(
                "i.has_attachments = {}",
                if has_attachments { 1 } else { 0 }
            ));
        }

        if let Some(received_after) = query.received_after {
            values.push(Value::Integer(received_after));
            clauses.push("i.received_at >= ?".to_string());
        }

        if let Some(received_before) = query.received_before {
            values.push(Value::Integer(received_before));
            clauses.push("i.received_at <= ?".to_string());
        }

        if query.group_by_conversation && expression.is_none() {
            if query.cross_folder {
                let exclusion = if query.exclude_folders.is_empty() {
                    String::new()
                } else {
                    let placeholders = vec!["?"; query.exclude_folders.len()].join(", ");
                    for folder in &query.exclude_folders {
                        values.push(Value::Text(folder.clone()));
                    }
                    format!(" AND g.folder_id NOT IN ({placeholders})")
                };
                clauses.push(format!(
                    "(TRIM(COALESCE(i.conversation_id, '')) = '' OR i.id = (\
                        SELECT g.id FROM items g \
                        WHERE g.conversation_id = i.conversation_id \
                        AND g.is_deleted = 0{exclusion} \
                        ORDER BY COALESCE(g.received_at, g.sent_at) DESC, g.id ASC LIMIT 1))"
                ));
            } else {
                clauses.push(
                    "(TRIM(COALESCE(i.conversation_id, '')) = '' OR i.id = (\
                        SELECT g.id FROM items g \
                        WHERE g.conversation_id = i.conversation_id \
                        AND g.folder_id = i.folder_id AND g.is_deleted = 0 \
                        ORDER BY COALESCE(g.received_at, g.sent_at) DESC, g.id ASC LIMIT 1))"
                        .to_string(),
                );
            }
        }

        let from_sql = if expression.is_some() {
            "FROM item_fts JOIN items i ON i.rowid = item_fts.rowid"
        } else {
            "FROM items i"
        };
        let where_sql = clauses.join(" AND ");

        let count_sql = format!("SELECT COUNT(*) {from_sql} WHERE {where_sql}");
        let total: i64 =
            connection.query_row(&count_sql, params_from_iter(values.clone()), |row| {
                row.get(0)
            })?;

        let rank_sql = if expression.is_some() {
            "bm25(item_fts)"
        } else {
            "NULL"
        };
        let order_sql = if expression.is_some() {
            "rank ASC, COALESCE(i.received_at, i.sent_at) DESC, i.id ASC"
        } else {
            "COALESCE(i.received_at, i.sent_at) DESC, i.id ASC"
        };
        let select_sql = format!(
            "SELECT {ITEM_COLUMNS}, {rank_sql} AS rank {from_sql} \
             WHERE {where_sql} ORDER BY {order_sql} LIMIT ? OFFSET ?"
        );

        let mut select_values = values;
        select_values.push(Value::Integer(limit as i64));
        select_values.push(Value::Integer(offset as i64));

        let mut statement = connection.prepare(&select_sql)?;
        let rows = statement.query_map(params_from_iter(select_values), |row| {
            Ok(SearchHit {
                item: row_to_item(row, 0)?,
                rank: row.get::<_, Option<f64>>(ITEM_COLUMN_COUNT)?,
            })
        })?;

        let mut hits = Vec::new();
        for row in rows {
            hits.push(row?);
        }

        Ok(SearchResult {
            hits,
            total: total.max(0) as u64,
            limit,
            offset,
        })
    }

    // ---------------------------------------------------------------------
    // Sync cursors and batches
    // ---------------------------------------------------------------------

    pub fn get_sync_cursor(&self, scope: &SyncScope) -> StoreResult<Option<SyncCursor>> {
        let connection = self.lock()?;
        let (kind, scope_id) = (scope.kind(), scope.scope_id());
        Ok(connection
            .query_row(
                "SELECT state, updated_at FROM sync_state WHERE kind = ?1 AND scope_id = ?2",
                params![kind, scope_id],
                |row| {
                    Ok(SyncCursor {
                        scope: scope.clone(),
                        state: row.get(0)?,
                        updated_at: row.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn set_sync_cursor(
        &self,
        scope: &SyncScope,
        state: &str,
        now: i64,
    ) -> StoreResult<SyncCursor> {
        if state.trim().is_empty() {
            return Err(StoreError::InvalidSyncBatch(
                "sync state must not be empty".to_string(),
            ));
        }

        let connection = self.lock()?;
        let (kind, scope_id) = (scope.kind(), scope.scope_id());
        connection.execute(
            "INSERT INTO sync_state (kind, scope_id, state, updated_at) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(kind, scope_id) DO UPDATE SET state = excluded.state, \
             updated_at = excluded.updated_at",
            params![kind, scope_id, state, now],
        )?;

        Ok(SyncCursor {
            scope: scope.clone(),
            state: state.to_string(),
            updated_at: now,
        })
    }

    /// Whether a one-time job has been recorded as done. Markers live beside the
    /// cursors, so they are kept and dropped with the same account database.
    pub fn has_marker(&self, name: &str) -> StoreResult<bool> {
        let connection = self.lock()?;
        Ok(connection
            .query_row(
                "SELECT 1 FROM sync_state WHERE kind = 'marker' AND scope_id = ?1",
                params![name],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn set_marker(&self, name: &str, now: i64) -> StoreResult<()> {
        let connection = self.lock()?;
        connection.execute(
            "INSERT INTO sync_state (kind, scope_id, state, updated_at) \
             VALUES ('marker', ?1, 'done', ?2) \
             ON CONFLICT(kind, scope_id) DO UPDATE SET updated_at = excluded.updated_at",
            params![name, now],
        )?;
        Ok(())
    }

    pub fn clear_marker(&self, name: &str) -> StoreResult<bool> {
        let connection = self.lock()?;
        Ok(connection.execute(
            "DELETE FROM sync_state WHERE kind = 'marker' AND scope_id = ?1",
            params![name],
        )? > 0)
    }

    pub fn clear_sync_cursor(&self, scope: &SyncScope) -> StoreResult<bool> {
        let connection = self.lock()?;
        let (kind, scope_id) = (scope.kind(), scope.scope_id());
        Ok(connection.execute(
            "DELETE FROM sync_state WHERE kind = ?1 AND scope_id = ?2",
            params![kind, scope_id],
        )? > 0)
    }

    /// Drop every cursor. Use after `ErrorInvalidSyncStateData`; the next sync
    /// performs a full enumeration for every scope.
    pub fn clear_all_sync_cursors(&self) -> StoreResult<usize> {
        let connection = self.lock()?;
        Ok(connection.execute("DELETE FROM sync_state WHERE kind != 'marker'", [])?)
    }

    /// Apply all changes and the next cursor in one transaction.
    ///
    /// The cursor is compared with `batch.expected_state` before any change is
    /// written. A mismatch returns [`StoreError::SyncCursorConflict`] and leaves
    /// both the cursor and the rows untouched.
    pub fn apply_sync_batch(&self, batch: &SyncBatch) -> StoreResult<SyncOutcome> {
        if batch.next_state.trim().is_empty() {
            return Err(StoreError::InvalidSyncBatch(
                "next sync state must not be empty".to_string(),
            ));
        }

        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let (kind, scope_id) = (batch.scope.kind(), batch.scope.scope_id());

        let current: Option<String> = transaction
            .query_row(
                "SELECT state FROM sync_state WHERE kind = ?1 AND scope_id = ?2",
                params![kind, scope_id],
                |row| row.get(0),
            )
            .optional()?;

        if current != batch.expected_state {
            return Err(StoreError::SyncCursorConflict {
                scope: batch.scope.label(),
                expected: batch.expected_state.clone(),
                found: current,
            });
        }

        let mut outcome = SyncOutcome {
            scope: batch.scope.clone(),
            next_state: batch.next_state.clone(),
            upserted_items: 0,
            deleted_items: 0,
            upserted_folders: 0,
            deleted_folders: 0,
            new_unread: Vec::new(),
            new_items: Vec::new(),
        };
        // A batch with no prior cursor is the first sync of its scope: even a
        // caller that asked for reporting must not produce a burst of mail.
        let report_new_unread = batch.report_new_unread && batch.expected_state.is_some();
        let report_new_items =
            batch.expected_state.is_some() && !batch.report_new_items_in.is_empty();

        for change in &batch.changes {
            match change {
                SyncChange::ItemUpserted { item } => {
                    // The old row is read in this same transaction: no second
                    // read can race with the decision or observe a half batch.
                    let existing = get_item_tx(&transaction, &item.id)?;
                    if report_new_unread && existing.is_none() && !item.is_read && !item.is_draft {
                        outcome.new_unread.push(NewMailRef::from_item(item));
                    }
                    if report_new_items
                        && existing.is_none()
                        && !item.is_draft
                        && batch
                            .report_new_items_in
                            .iter()
                            .any(|folder| folder == &item.folder_id)
                    {
                        outcome.new_items.push(NewMailRef::from_item(item));
                    }
                    if existing
                        .as_ref()
                        .is_some_and(|row| row.change_key != item.change_key)
                    {
                        mark_meeting_body_stale_tx(&transaction, &item.id)?;
                    }
                    upsert_item_tx(&transaction, item)?;
                    outcome.upserted_items += 1;
                }
                SyncChange::ItemDeleted { item_id } => {
                    if delete_item_tx(&transaction, item_id)? {
                        outcome.deleted_items += 1;
                    }
                }
                SyncChange::FolderUpserted { folder } => {
                    upsert_folder_tx(&transaction, folder)?;
                    outcome.upserted_folders += 1;
                }
                SyncChange::FolderDeleted { folder_id } => {
                    let (_, deleted) = delete_folder_tx(&transaction, folder_id)?;
                    if deleted {
                        outcome.deleted_folders += 1;
                    }
                }
            }
        }

        let now = crate::now_millis();
        transaction.execute(
            "INSERT INTO sync_state (kind, scope_id, state, updated_at) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(kind, scope_id) DO UPDATE SET state = excluded.state, \
             updated_at = excluded.updated_at",
            params![kind, scope_id, batch.next_state, now],
        )?;
        transaction.commit()?;

        Ok(outcome)
    }

    // ---------------------------------------------------------------------
    // Outbox
    // ---------------------------------------------------------------------

    /// Enqueue a durable write. A matching `dedupe_key` returns the existing row
    /// with `created = false`.
    pub fn enqueue_outbox(&self, draft: &OutboxDraft, now: i64) -> StoreResult<EnqueueOutcome> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;

        if let Some(dedupe_key) = &draft.dedupe_key {
            let existing_id: Option<String> = transaction
                .query_row(
                    "SELECT id FROM outbox WHERE dedupe_key = ?1",
                    [dedupe_key],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(existing_id) = existing_id {
                let entry = get_outbox_tx(&transaction, &existing_id)?
                    .ok_or_else(|| StoreError::OutboxNotFound(existing_id))?;
                return Ok(EnqueueOutcome {
                    entry,
                    created: false,
                });
            }
        }

        let id = draft
            .id
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let max_attempts = draft.max_attempts.max(1);
        let payload = serde_json::to_string(&draft.payload)?;
        let next_attempt_at = draft.not_before.unwrap_or(now);

        transaction.execute(
            "INSERT INTO outbox \
             (id, kind, payload, status, attempts, max_attempts, next_attempt_at, last_error, \
              dedupe_key, target_item_id, created_at, updated_at, claimed_at, completed_at) \
             VALUES (?1, ?2, ?3, 'pending', 0, ?4, ?5, NULL, ?6, ?7, ?8, ?8, NULL, NULL)",
            params![
                id,
                draft.kind,
                payload,
                max_attempts as i64,
                next_attempt_at,
                draft.dedupe_key,
                draft.target_item_id,
                now
            ],
        )?;

        let entry = get_outbox_tx(&transaction, &id)?
            .ok_or_else(|| StoreError::OutboxNotFound(id.clone()))?;
        transaction.commit()?;
        Ok(EnqueueOutcome {
            entry,
            created: true,
        })
    }

    pub fn get_outbox(&self, id: &str) -> StoreResult<Option<OutboxEntry>> {
        let connection = self.lock()?;
        get_outbox_conn(&connection, id)
    }

    pub fn list_outbox(
        &self,
        status: Option<OutboxStatus>,
        limit: u32,
    ) -> StoreResult<Vec<OutboxEntry>> {
        let connection = self.lock()?;
        let limit = normalise_limit(limit);
        let (sql, values) = if let Some(status) = status {
            (
                format!(
                    "SELECT {OUTBOX_COLUMNS} FROM outbox WHERE status = ?1 \
                     ORDER BY created_at, id LIMIT ?2"
                ),
                vec![
                    Value::Text(status.as_str().to_string()),
                    Value::Integer(limit as i64),
                ],
            )
        } else {
            (
                format!("SELECT {OUTBOX_COLUMNS} FROM outbox ORDER BY created_at, id LIMIT ?1"),
                vec![Value::Integer(limit as i64)],
            )
        };
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map(params_from_iter(values), row_to_outbox)?;
        let mut entries = Vec::new();
        for row in rows {
            entries.push(row?);
        }
        Ok(entries)
    }

    /// Atomically move due pending rows to `in_flight` and return them. Each
    /// claimed row has `attempts` incremented exactly once.
    pub fn claim_due_outbox(&self, now: i64, limit: u32) -> StoreResult<Vec<OutboxEntry>> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let limit = normalise_limit(limit);

        let ids: Vec<String> = {
            let mut statement = transaction.prepare(
                "SELECT id FROM outbox WHERE status = 'pending' AND next_attempt_at <= ?1 \
                 ORDER BY next_attempt_at, created_at, id LIMIT ?2",
            )?;
            let rows = statement.query_map(params![now, limit as i64], |row| row.get(0))?;
            let mut ids = Vec::new();
            for row in rows {
                ids.push(row?);
            }
            ids
        };

        let mut claimed = Vec::new();
        for id in ids {
            let changed = transaction.execute(
                "UPDATE outbox SET status = 'in_flight', attempts = attempts + 1, \
                 claimed_at = ?1, updated_at = ?1 WHERE id = ?2 AND status = 'pending'",
                params![now, id],
            )?;
            if changed == 1
                && let Some(entry) = get_outbox_tx(&transaction, &id)?
            {
                claimed.push(entry);
            }
        }

        transaction.commit()?;
        Ok(claimed)
    }

    pub fn complete_outbox(&self, id: &str, now: i64) -> StoreResult<OutboxEntry> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let entry = get_outbox_tx(&transaction, id)?
            .ok_or_else(|| StoreError::OutboxNotFound(id.to_string()))?;

        if entry.status == OutboxStatus::Done {
            transaction.commit()?;
            return Ok(entry);
        }
        require_status(
            id,
            entry.status,
            OutboxStatus::Done,
            &[OutboxStatus::InFlight, OutboxStatus::AwaitingConflict],
        )?;

        transaction.execute(
            "UPDATE outbox SET status = 'done', claimed_at = NULL, completed_at = ?1, \
             updated_at = ?1 WHERE id = ?2",
            params![now, id],
        )?;
        let updated = get_outbox_tx(&transaction, id)?
            .ok_or_else(|| StoreError::OutboxNotFound(id.to_string()))?;
        transaction.commit()?;
        Ok(updated)
    }

    /// Record a failure. `retry_at` schedules another attempt while the entry is
    /// under `max_attempts`; otherwise the entry becomes `failed`.
    pub fn fail_outbox(
        &self,
        id: &str,
        error: &str,
        retry_at: Option<i64>,
        now: i64,
    ) -> StoreResult<OutboxEntry> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let entry = get_outbox_tx(&transaction, id)?
            .ok_or_else(|| StoreError::OutboxNotFound(id.to_string()))?;

        if entry.status != OutboxStatus::InFlight {
            return Err(StoreError::InvalidOutboxTransition {
                id: id.to_string(),
                from: entry.status.as_str().to_string(),
                to: "failed_or_pending".to_string(),
            });
        }

        let retry = retry_at.filter(|_| entry.attempts < entry.max_attempts);
        let (status, next_attempt_at) = match retry {
            Some(retry_at) => (OutboxStatus::Pending, retry_at),
            None => (OutboxStatus::Failed, now),
        };

        transaction.execute(
            "UPDATE outbox SET status = ?1, last_error = ?2, next_attempt_at = ?3, \
             claimed_at = NULL, updated_at = ?4 WHERE id = ?5",
            params![status.as_str(), error, next_attempt_at, now, id],
        )?;
        let updated = get_outbox_tx(&transaction, id)?
            .ok_or_else(|| StoreError::OutboxNotFound(id.to_string()))?;
        transaction.commit()?;
        Ok(updated)
    }

    pub fn cancel_outbox(&self, id: &str, now: i64) -> StoreResult<OutboxEntry> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let entry = get_outbox_tx(&transaction, id)?
            .ok_or_else(|| StoreError::OutboxNotFound(id.to_string()))?;

        if entry.status == OutboxStatus::Cancelled {
            transaction.commit()?;
            return Ok(entry);
        }
        require_status(
            id,
            entry.status,
            OutboxStatus::Cancelled,
            &[
                OutboxStatus::Pending,
                OutboxStatus::InFlight,
                OutboxStatus::AwaitingConflict,
                OutboxStatus::Failed,
            ],
        )?;

        transaction.execute(
            "UPDATE outbox SET status = 'cancelled', claimed_at = NULL, updated_at = ?1 \
             WHERE id = ?2",
            params![now, id],
        )?;
        let updated = get_outbox_tx(&transaction, id)?
            .ok_or_else(|| StoreError::OutboxNotFound(id.to_string()))?;
        transaction.commit()?;
        Ok(updated)
    }

    /// Put a failed or conflict-parked operation back in the pending queue.
    pub fn requeue_outbox(&self, id: &str, now: i64) -> StoreResult<OutboxEntry> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let entry = get_outbox_tx(&transaction, id)?
            .ok_or_else(|| StoreError::OutboxNotFound(id.to_string()))?;

        if entry.status == OutboxStatus::Pending {
            transaction.commit()?;
            return Ok(entry);
        }
        require_status(
            id,
            entry.status,
            OutboxStatus::Pending,
            &[OutboxStatus::Failed, OutboxStatus::AwaitingConflict],
        )?;

        transaction.execute(
            "UPDATE outbox SET status = 'pending', attempts = 0, next_attempt_at = ?1, \
             claimed_at = NULL, last_error = NULL, completed_at = NULL, updated_at = ?1 \
             WHERE id = ?2",
            params![now, id],
        )?;
        let updated = get_outbox_tx(&transaction, id)?
            .ok_or_else(|| StoreError::OutboxNotFound(id.to_string()))?;
        transaction.commit()?;
        Ok(updated)
    }

    /// Return operations abandoned in `in_flight` by a crash or shutdown to the
    /// pending queue. `older_than` is the oldest claim time to recover.
    pub fn requeue_stale_outbox(&self, older_than: i64, now: i64) -> StoreResult<usize> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let changed = transaction.execute(
            "UPDATE outbox SET status = 'pending', next_attempt_at = ?1, claimed_at = NULL, \
             updated_at = ?1 WHERE status = 'in_flight' \
             AND (claimed_at IS NULL OR claimed_at < ?2)",
            params![now, older_than],
        )?;
        transaction.commit()?;
        Ok(changed)
    }

    pub fn mark_outbox_conflict(&self, id: &str, now: i64) -> StoreResult<OutboxEntry> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let entry = get_outbox_tx(&transaction, id)?
            .ok_or_else(|| StoreError::OutboxNotFound(id.to_string()))?;

        if entry.status == OutboxStatus::AwaitingConflict {
            transaction.commit()?;
            return Ok(entry);
        }
        if entry.status != OutboxStatus::InFlight {
            return Err(StoreError::InvalidOutboxTransition {
                id: id.to_string(),
                from: entry.status.as_str().to_string(),
                to: "awaiting_conflict".to_string(),
            });
        }

        transaction.execute(
            "UPDATE outbox SET status = 'awaiting_conflict', updated_at = ?1 WHERE id = ?2",
            params![now, id],
        )?;
        let updated = get_outbox_tx(&transaction, id)?
            .ok_or_else(|| StoreError::OutboxNotFound(id.to_string()))?;
        transaction.commit()?;
        Ok(updated)
    }

    // ---------------------------------------------------------------------
    // Conflicts
    // ---------------------------------------------------------------------

    /// Persist a conflict and park its outbox row in `awaiting_conflict`.
    pub fn record_conflict(&self, draft: &ConflictDraft, now: i64) -> StoreResult<ConflictRecord> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;

        if let Some(outbox_id) = &draft.outbox_id {
            let entry = get_outbox_tx(&transaction, outbox_id)?
                .ok_or_else(|| StoreError::OutboxNotFound(outbox_id.clone()))?;
            if entry.status != OutboxStatus::InFlight
                && entry.status != OutboxStatus::AwaitingConflict
            {
                return Err(StoreError::InvalidOutboxTransition {
                    id: outbox_id.clone(),
                    from: entry.status.as_str().to_string(),
                    to: "awaiting_conflict".to_string(),
                });
            }
            transaction.execute(
                "UPDATE outbox SET status = 'awaiting_conflict', updated_at = ?1 WHERE id = ?2",
                params![now, outbox_id],
            )?;
        }

        let id = draft
            .id
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        transaction.execute(
            "INSERT INTO conflicts \
             (id, outbox_id, item_id, kind, base_change_key, local_change_key, \
              remote_change_key, local_payload, remote_payload, status, resolution, \
              resolution_payload, created_at, resolved_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'open', NULL, NULL, ?10, NULL)",
            params![
                id,
                draft.outbox_id,
                draft.item_id,
                draft.kind,
                draft.base_change_key,
                draft.local_change_key,
                draft.remote_change_key,
                serde_json::to_string(&draft.local_payload)?,
                serde_json::to_string(&draft.remote_payload)?,
                now
            ],
        )?;

        let conflict = get_conflict_tx(&transaction, &id)?
            .ok_or_else(|| StoreError::ConflictNotFound(id.clone()))?;
        transaction.commit()?;
        Ok(conflict)
    }

    pub fn get_conflict(&self, id: &str) -> StoreResult<Option<ConflictRecord>> {
        let connection = self.lock()?;
        get_conflict_conn(&connection, id)
    }

    pub fn list_conflicts(
        &self,
        status: Option<ConflictStatus>,
        limit: u32,
    ) -> StoreResult<Vec<ConflictRecord>> {
        let connection = self.lock()?;
        let limit = normalise_limit(limit);
        let (sql, values) = if let Some(status) = status {
            (
                format!(
                    "SELECT {CONFLICT_COLUMNS} FROM conflicts WHERE status = ?1 \
                     ORDER BY created_at, id LIMIT ?2"
                ),
                vec![
                    Value::Text(status.as_str().to_string()),
                    Value::Integer(limit as i64),
                ],
            )
        } else {
            (
                format!(
                    "SELECT {CONFLICT_COLUMNS} FROM conflicts ORDER BY created_at, id LIMIT ?1"
                ),
                vec![Value::Integer(limit as i64)],
            )
        };
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map(params_from_iter(values), row_to_conflict)?;
        let mut conflicts = Vec::new();
        for row in rows {
            conflicts.push(row?);
        }
        Ok(conflicts)
    }

    /// Resolve an open conflict. When `requeue_outbox` is true the linked outbox
    /// row returns to `pending` so the caller can retry with the chosen result.
    pub fn resolve_conflict(
        &self,
        id: &str,
        resolution: ConflictResolution,
        resolution_payload: Option<JsonValue>,
        requeue_outbox: bool,
        now: i64,
    ) -> StoreResult<ConflictRecord> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let conflict = get_conflict_tx(&transaction, id)?
            .ok_or_else(|| StoreError::ConflictNotFound(id.to_string()))?;

        if conflict.status == ConflictStatus::Resolved {
            transaction.commit()?;
            return Ok(conflict);
        }

        let payload = match &resolution_payload {
            Some(value) => Some(serde_json::to_string(value)?),
            None => None,
        };
        transaction.execute(
            "UPDATE conflicts SET status = 'resolved', resolution = ?1, \
             resolution_payload = ?2, resolved_at = ?3 WHERE id = ?4",
            params![resolution.as_str(), payload, now, id],
        )?;

        if requeue_outbox && let Some(outbox_id) = &conflict.outbox_id {
            transaction.execute(
                "UPDATE outbox SET status = 'pending', next_attempt_at = ?1, \
                 claimed_at = NULL, last_error = NULL, updated_at = ?1 \
                 WHERE id = ?2 AND status = 'awaiting_conflict'",
                params![now, outbox_id],
            )?;
        }

        let updated = get_conflict_tx(&transaction, id)?
            .ok_or_else(|| StoreError::ConflictNotFound(id.to_string()))?;
        transaction.commit()?;
        Ok(updated)
    }
}

fn configure_connection(connection: &Connection, key: &StoreKey) -> StoreResult<()> {
    connection.key(DEFAULT_NAME, key.as_bytes(), false)?;
    // Force a read before migrations so a wrong or missing key fails here.
    connection.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    })?;
    connection.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA secure_delete = ON;
         PRAGMA temp_store = MEMORY;",
    )?;
    Ok(())
}

fn normalise_limit(limit: u32) -> u32 {
    if limit == 0 {
        DEFAULT_SEARCH_LIMIT
    } else {
        limit.min(1_000)
    }
}

fn require_status(
    id: &str,
    from: OutboxStatus,
    to: OutboxStatus,
    allowed: &[OutboxStatus],
) -> StoreResult<()> {
    if allowed.contains(&from) {
        Ok(())
    } else {
        Err(StoreError::InvalidOutboxTransition {
            id: id.to_string(),
            from: from.as_str().to_string(),
            to: to.as_str().to_string(),
        })
    }
}

fn upsert_folder_tx(transaction: &Transaction<'_>, folder: &FolderRecord) -> StoreResult<()> {
    transaction.execute(
        "INSERT INTO folders \
         (id, parent_id, display_name, folder_class, change_key, unread_count, total_count, \
          last_synced_at, is_deleted, sort_order) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) \
         ON CONFLICT(id) DO UPDATE SET parent_id = excluded.parent_id, \
          display_name = excluded.display_name, folder_class = excluded.folder_class, \
          change_key = excluded.change_key, unread_count = excluded.unread_count, \
          total_count = excluded.total_count, last_synced_at = excluded.last_synced_at, \
          is_deleted = excluded.is_deleted, sort_order = excluded.sort_order",
        params![
            folder.id,
            folder.parent_id,
            folder.display_name,
            folder.folder_class,
            folder.change_key,
            folder.unread_count,
            folder.total_count,
            folder.last_synced_at,
            folder.is_deleted as i64,
            folder.sort_order
        ],
    )?;
    Ok(())
}

fn get_item_tx(transaction: &Transaction<'_>, id: &str) -> StoreResult<Option<ItemRecord>> {
    let sql = format!("SELECT {ITEM_COLUMNS} FROM items i WHERE i.id = ?1");
    Ok(transaction
        .query_row(&sql, [id], |row| row_to_item(row, 0))
        .optional()?)
}

/// Keeps sync-owned header fields when a detail fetch returns empty values.
fn merge_fetched_item(
    existing: ItemRecord,
    fetched: &ItemRecord,
    has_attachments: bool,
) -> ItemRecord {
    ItemRecord {
        id: fetched.id.clone(),
        folder_id: if fetched.folder_id.trim().is_empty() {
            existing.folder_id
        } else {
            fetched.folder_id.clone()
        },
        conversation_id: fetched.conversation_id.clone().or(existing.conversation_id),
        subject: if fetched.subject.trim().is_empty() {
            existing.subject
        } else {
            fetched.subject.clone()
        },
        sender: fetched.sender.clone().or(existing.sender),
        to: if fetched.to.is_empty() {
            existing.to
        } else {
            fetched.to.clone()
        },
        cc: if fetched.cc.is_empty() {
            existing.cc
        } else {
            fetched.cc.clone()
        },
        bcc: if fetched.bcc.is_empty() {
            existing.bcc
        } else {
            fetched.bcc.clone()
        },
        reply_to: fetched.reply_to.clone(),
        received_at: fetched.received_at.or(existing.received_at),
        sent_at: fetched.sent_at.or(existing.sent_at),
        is_read: fetched.is_read,
        flagged: fetched.flagged.or(existing.flagged),
        is_draft: existing.is_draft || fetched.is_draft,
        has_attachments: has_attachments || existing.has_attachments,
        importance: fetched.importance.clone().or(existing.importance),
        categories: if fetched.categories.is_empty() {
            existing.categories
        } else {
            fetched.categories.clone()
        },
        change_key: fetched.change_key.clone().or(existing.change_key),
        preview: fetched.preview.clone().or(existing.preview),
        size_bytes: fetched.size_bytes.or(existing.size_bytes),
        meeting: merge_meeting(fetched.meeting.as_ref(), existing.meeting),
    }
}

/// A detail fetch may carry the meeting identity the sync feed lacked, or the
/// other way round. Keep whichever side knows a part of it.
fn merge_meeting(
    fetched: Option<&MeetingIdentity>,
    existing: Option<MeetingIdentity>,
) -> Option<MeetingIdentity> {
    match (fetched, existing) {
        (Some(fetched), Some(existing)) => Some(MeetingIdentity {
            kind: fetched.kind.clone(),
            key: fetched.key.clone().or(existing.key),
            sequence: fetched.sequence.or(existing.sequence),
            stamp: fetched.stamp.or(existing.stamp),
        }),
        (Some(fetched), None) => Some(fetched.clone()),
        (None, existing) => existing,
    }
}

fn upsert_item_tx(transaction: &Transaction<'_>, item: &ItemRecord) -> StoreResult<()> {
    let (sender_name, sender_address) = match &item.sender {
        Some(participant) => (participant.name.clone(), Some(participant.address.clone())),
        None => (None, None),
    };
    transaction.execute(
        "INSERT INTO items \
         (id, folder_id, conversation_id, subject, sender_name, sender_address, to_json, \
          cc_json, bcc_json, received_at, sent_at, is_read, is_draft, has_attachments, \
          importance, categories_json, change_key, preview, size_bytes, reply_to_json, \
          meeting_kind, meeting_key, meeting_seq, meeting_stamp, flagged, is_deleted) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, \
          ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, 0) \
         ON CONFLICT(id) DO UPDATE SET folder_id = excluded.folder_id, \
          conversation_id = excluded.conversation_id, subject = excluded.subject, \
          sender_name = excluded.sender_name, sender_address = excluded.sender_address, \
          to_json = excluded.to_json, cc_json = excluded.cc_json, bcc_json = excluded.bcc_json, \
          received_at = excluded.received_at, sent_at = excluded.sent_at, \
          is_read = excluded.is_read, is_draft = excluded.is_draft, \
          has_attachments = excluded.has_attachments, importance = excluded.importance, \
          categories_json = excluded.categories_json, change_key = excluded.change_key, \
          preview = excluded.preview, size_bytes = excluded.size_bytes, \
          reply_to_json = excluded.reply_to_json, \
          meeting_kind = COALESCE(excluded.meeting_kind, items.meeting_kind), \
          meeting_key = COALESCE(excluded.meeting_key, items.meeting_key), \
          meeting_seq = COALESCE(excluded.meeting_seq, items.meeting_seq), \
          meeting_stamp = COALESCE(excluded.meeting_stamp, items.meeting_stamp), \
          flagged = COALESCE(excluded.flagged, items.flagged), \
          is_deleted = 0",
        params![
            item.id,
            item.folder_id,
            item.conversation_id,
            item.subject,
            sender_name,
            sender_address,
            serde_json::to_string(&item.to)?,
            serde_json::to_string(&item.cc)?,
            serde_json::to_string(&item.bcc)?,
            item.received_at,
            item.sent_at,
            item.is_read as i64,
            item.is_draft as i64,
            item.has_attachments as i64,
            item.importance,
            serde_json::to_string(&item.categories)?,
            item.change_key,
            item.preview,
            item.size_bytes,
            serde_json::to_string(&item.reply_to)?,
            item.meeting.as_ref().map(|meeting| meeting.kind.as_str()),
            item.meeting
                .as_ref()
                .and_then(|meeting| meeting.key.as_deref()),
            item.meeting.as_ref().and_then(|meeting| meeting.sequence),
            item.meeting.as_ref().and_then(|meeting| meeting.stamp),
            item.flagged,
        ],
    )?;
    replace_item_categories_tx(transaction, &item.id, &item.categories)?;
    rebuild_fts_tx(transaction, &item.id)?;
    Ok(())
}

fn replace_item_categories_tx(
    transaction: &Transaction<'_>,
    item_id: &str,
    categories: &[String],
) -> StoreResult<()> {
    // The V8 tables exist on every store opened through `Store::open`; tests
    // that build older schemas by hand never call this helper.
    transaction.execute("DELETE FROM item_categories WHERE item_id = ?1", [item_id])?;
    let mut seen = std::collections::HashSet::new();
    for category in categories {
        let key = crate::normalize::normalize_for_search(category);
        if key.is_empty() || !seen.insert(key.clone()) {
            continue;
        }
        transaction.execute(
            "INSERT OR IGNORE INTO item_categories(item_id, name_key) VALUES (?1, ?2)",
            params![item_id, key],
        )?;
    }
    Ok(())
}

/// Rebuild the FTS row from the current item, body and attachment metadata. The
/// caller supplies normalized text only to FTS5; display text stays in `items`
/// and `bodies`.
fn rebuild_fts_tx(transaction: &Transaction<'_>, item_id: &str) -> StoreResult<()> {
    let row = transaction
        .query_row(
            "SELECT rowid, subject, sender_name, sender_address, to_json, cc_json, bcc_json \
             FROM items WHERE id = ?1",
            [item_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                ))
            },
        )
        .optional()?;

    let Some((rowid, subject, sender_name, sender_address, to_json, cc_json, bcc_json)) = row
    else {
        return Ok(());
    };

    let body_text: String = transaction
        .query_row(
            "SELECT text FROM bodies WHERE item_id = ?1",
            [item_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten()
        .unwrap_or_default();

    let attachment_text: String = {
        let mut statement =
            transaction.prepare("SELECT name FROM attachments WHERE item_id = ?1 ORDER BY name")?;
        let rows = statement.query_map([item_id], |row| row.get::<_, String>(0))?;
        let mut text = String::new();
        for row in rows {
            text.push_str(&row?);
            text.push(' ');
        }
        text
    };

    let mut participants = String::new();
    append_participant(
        &mut participants,
        sender_name.as_deref(),
        sender_address.as_deref(),
    );
    for json in [&to_json, &cc_json, &bcc_json] {
        let list: Vec<Participant> = serde_json::from_str(json)?;
        for participant in list {
            append_participant(
                &mut participants,
                participant.name.as_deref(),
                Some(&participant.address),
            );
        }
    }

    transaction.execute("DELETE FROM item_fts WHERE rowid = ?1", [rowid])?;
    transaction.execute(
        "INSERT INTO item_fts (rowid, subject, participants, body_text, attachment_text) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            rowid,
            normalize_for_search(&subject),
            normalize_for_search(&participants),
            normalize_for_search(&body_text),
            normalize_for_search(&attachment_text)
        ],
    )?;
    Ok(())
}

fn append_participant(output: &mut String, name: Option<&str>, address: Option<&str>) {
    if let Some(name) = name
        && !name.is_empty()
    {
        output.push_str(name);
        output.push(' ');
    }
    if let Some(address) = address
        && !address.is_empty()
    {
        output.push_str(address);
        output.push(' ');
    }
}

/// A meeting message's cached body carries facts the server changes after the
/// body was read, such as "a newer invitation exists" (`IsOutOfDate`). When the
/// item's revision moves, make the cached copy count as stale so the next read
/// fetches it again. The text stays in place for search until then. Bodies that
/// say nothing about a meeting are left alone, so an ordinary read-flag change
/// never costs a re-fetch.
fn mark_meeting_body_stale_tx(transaction: &Transaction<'_>, item_id: &str) -> StoreResult<()> {
    transaction.execute(
        "UPDATE bodies SET version = 0 WHERE item_id = ?1 AND version > 0 \
         AND parts_json LIKE '%\"meeting\":%'",
        [item_id],
    )?;
    Ok(())
}

fn put_body_tx(transaction: &Transaction<'_>, body: &MessageBody) -> StoreResult<()> {
    transaction.execute(
        "INSERT INTO bodies (item_id, html, text, unique_html, unique_text, parts_json, \
          version, fetched_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
         ON CONFLICT(item_id) DO UPDATE SET html = excluded.html, text = excluded.text, \
          unique_html = excluded.unique_html, unique_text = excluded.unique_text, \
          parts_json = excluded.parts_json, version = excluded.version, \
          fetched_at = excluded.fetched_at",
        params![
            body.item_id,
            body.html,
            body.text,
            body.unique_html,
            body.unique_text,
            body.parts_json,
            body.version,
            body.fetched_at
        ],
    )?;
    rebuild_fts_tx(transaction, &body.item_id)?;
    Ok(())
}

fn replace_attachments_tx(
    transaction: &Transaction<'_>,
    item_id: &str,
    attachments: &[AttachmentRecord],
) -> StoreResult<()> {
    transaction.execute("DELETE FROM attachments WHERE item_id = ?1", [item_id])?;
    for attachment in attachments {
        transaction.execute(
            "INSERT INTO attachments \
             (id, item_id, name, content_type, size_bytes, is_inline, content_id, \
              content_hash, cache_path) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                attachment.id,
                item_id,
                attachment.name,
                attachment.content_type,
                attachment.size_bytes,
                attachment.is_inline as i64,
                attachment.content_id,
                attachment.content_hash,
                attachment.cache_path
            ],
        )?;
    }
    rebuild_fts_tx(transaction, item_id)?;
    Ok(())
}

fn delete_item_tx(transaction: &Transaction<'_>, item_id: &str) -> StoreResult<bool> {
    let rowid: Option<i64> = transaction
        .query_row("SELECT rowid FROM items WHERE id = ?1", [item_id], |row| {
            row.get(0)
        })
        .optional()?;

    if let Some(rowid) = rowid {
        transaction.execute("DELETE FROM item_fts WHERE rowid = ?1", [rowid])?;
    }

    Ok(transaction.execute("DELETE FROM items WHERE id = ?1", [item_id])? > 0)
}

fn delete_folder_tx(transaction: &Transaction<'_>, folder_id: &str) -> StoreResult<(u32, bool)> {
    transaction.execute(
        "DELETE FROM item_fts WHERE rowid IN \
         (SELECT rowid FROM items WHERE folder_id = ?1)",
        [folder_id],
    )?;
    let deleted_items =
        transaction.execute("DELETE FROM items WHERE folder_id = ?1", [folder_id])?;
    let deleted_folder = transaction.execute("DELETE FROM folders WHERE id = ?1", [folder_id])?;
    transaction.execute(
        "DELETE FROM sync_state WHERE kind = 'folder' AND scope_id = ?1",
        [folder_id],
    )?;
    Ok((deleted_items as u32, deleted_folder > 0))
}

fn row_to_folder(row: &Row<'_>, base: usize) -> rusqlite::Result<FolderRecord> {
    Ok(FolderRecord {
        id: row.get(base)?,
        parent_id: row.get(base + 1)?,
        display_name: row.get(base + 2)?,
        folder_class: row.get(base + 3)?,
        change_key: row.get(base + 4)?,
        unread_count: row.get(base + 5)?,
        total_count: row.get(base + 6)?,
        last_synced_at: row.get(base + 7)?,
        is_deleted: row.get::<_, i64>(base + 8)? != 0,
        sort_order: row.get(base + 9)?,
    })
}

fn row_to_item(row: &Row<'_>, base: usize) -> rusqlite::Result<ItemRecord> {
    let sender_name: Option<String> = row.get(base + 4)?;
    let sender_address: Option<String> = row.get(base + 5)?;
    let sender = sender_address.map(|address| Participant {
        name: sender_name,
        address,
    });

    Ok(ItemRecord {
        id: row.get(base)?,
        folder_id: row.get(base + 1)?,
        conversation_id: row.get(base + 2)?,
        subject: row.get(base + 3)?,
        sender,
        to: json_column(row, base + 6)?,
        cc: json_column(row, base + 7)?,
        bcc: json_column(row, base + 8)?,
        received_at: row.get(base + 9)?,
        sent_at: row.get(base + 10)?,
        is_read: row.get::<_, i64>(base + 11)? != 0,
        is_draft: row.get::<_, i64>(base + 12)? != 0,
        has_attachments: row.get::<_, i64>(base + 13)? != 0,
        importance: row.get(base + 14)?,
        categories: json_column(row, base + 15)?,
        change_key: row.get(base + 16)?,
        preview: row.get(base + 17)?,
        size_bytes: row.get(base + 18)?,
        reply_to: json_column(row, base + 19)?,
        meeting: row_meeting(row, base + 20)?,
        flagged: row.get(base + 24)?,
    })
}

fn row_meeting(row: &Row<'_>, base: usize) -> rusqlite::Result<Option<MeetingIdentity>> {
    let kind: Option<String> = row.get(base)?;
    let Some(kind) = kind else {
        return Ok(None);
    };
    Ok(Some(MeetingIdentity {
        kind,
        key: row.get(base + 1)?,
        sequence: row.get(base + 2)?,
        stamp: row.get(base + 3)?,
    }))
}

fn row_to_body(row: &Row<'_>) -> rusqlite::Result<MessageBody> {
    Ok(MessageBody {
        item_id: row.get(0)?,
        html: row.get(1)?,
        text: row.get(2)?,
        unique_html: row.get(3)?,
        unique_text: row.get(4)?,
        parts_json: row.get(5)?,
        version: row.get(6)?,
        fetched_at: row.get(7)?,
    })
}

fn row_to_attachment(row: &Row<'_>, base: usize) -> rusqlite::Result<AttachmentRecord> {
    Ok(AttachmentRecord {
        id: row.get(base)?,
        item_id: row.get(base + 1)?,
        name: row.get(base + 2)?,
        content_type: row.get(base + 3)?,
        size_bytes: row.get(base + 4)?,
        is_inline: row.get::<_, i64>(base + 5)? != 0,
        content_id: row.get(base + 6)?,
        content_hash: row.get(base + 7)?,
        cache_path: row.get(base + 8)?,
    })
}

fn row_to_outbox(row: &Row<'_>) -> rusqlite::Result<OutboxEntry> {
    let status_text: String = row.get(3)?;
    let status = OutboxStatus::parse(&status_text).map_err(|error| conversion_error(3, error))?;
    Ok(OutboxEntry {
        id: row.get(0)?,
        kind: row.get(1)?,
        payload: json_column(row, 2)?,
        status,
        attempts: row.get::<_, i64>(4)? as u32,
        max_attempts: row.get::<_, i64>(5)? as u32,
        next_attempt_at: row.get(6)?,
        last_error: row.get(7)?,
        dedupe_key: row.get(8)?,
        target_item_id: row.get(9)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
        claimed_at: row.get(12)?,
        completed_at: row.get(13)?,
    })
}

fn row_to_conflict(row: &Row<'_>) -> rusqlite::Result<ConflictRecord> {
    let status_text: String = row.get(9)?;
    let status = ConflictStatus::parse(&status_text).map_err(|error| conversion_error(9, error))?;
    let resolution = match row.get::<_, Option<String>>(10)? {
        Some(value) => {
            Some(ConflictResolution::parse(&value).map_err(|error| conversion_error(10, error))?)
        }
        None => None,
    };
    let resolution_payload = match row.get::<_, Option<String>>(11)? {
        Some(value) => {
            Some(serde_json::from_str(&value).map_err(|error| conversion_error(11, error))?)
        }
        None => None,
    };
    Ok(ConflictRecord {
        id: row.get(0)?,
        outbox_id: row.get(1)?,
        item_id: row.get(2)?,
        kind: row.get(3)?,
        base_change_key: row.get(4)?,
        local_change_key: row.get(5)?,
        remote_change_key: row.get(6)?,
        local_payload: json_column(row, 7)?,
        remote_payload: json_column(row, 8)?,
        status,
        resolution,
        resolution_payload,
        created_at: row.get(12)?,
        resolved_at: row.get(13)?,
    })
}

fn json_column<T: DeserializeOwned>(row: &Row<'_>, index: usize) -> rusqlite::Result<T> {
    let value: String = row.get(index)?;
    serde_json::from_str(&value).map_err(|error| conversion_error(index, error))
}

fn conversion_error<E>(index: usize, error: E) -> rusqlite::Error
where
    E: std::error::Error + Send + Sync + 'static,
{
    rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(error))
}

fn get_outbox_conn(connection: &Connection, id: &str) -> StoreResult<Option<OutboxEntry>> {
    let sql = format!("SELECT {OUTBOX_COLUMNS} FROM outbox WHERE id = ?1");
    Ok(connection.query_row(&sql, [id], row_to_outbox).optional()?)
}

fn get_outbox_tx(transaction: &Transaction<'_>, id: &str) -> StoreResult<Option<OutboxEntry>> {
    let sql = format!("SELECT {OUTBOX_COLUMNS} FROM outbox WHERE id = ?1");
    Ok(transaction
        .query_row(&sql, [id], row_to_outbox)
        .optional()?)
}

fn get_conflict_conn(connection: &Connection, id: &str) -> StoreResult<Option<ConflictRecord>> {
    let sql = format!("SELECT {CONFLICT_COLUMNS} FROM conflicts WHERE id = ?1");
    Ok(connection
        .query_row(&sql, [id], row_to_conflict)
        .optional()?)
}

fn get_conflict_tx(transaction: &Transaction<'_>, id: &str) -> StoreResult<Option<ConflictRecord>> {
    let sql = format!("SELECT {CONFLICT_COLUMNS} FROM conflicts WHERE id = ?1");
    Ok(transaction
        .query_row(&sql, [id], row_to_conflict)
        .optional()?)
}
