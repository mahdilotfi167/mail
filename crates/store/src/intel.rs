//! Category metadata and triage persistence (V8 and V9).

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::{Store, StoreResult};

/// Local metadata for one category. `name` and the master list color come from
/// Exchange; description and `ai_enabled` are local.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryMeta {
    pub name_key: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub ai_enabled: bool,
    /// Local fallback color (or the last known Exchange color).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageCategoryEntry {
    pub name: String,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageActionEntry {
    pub id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageResultRecord {
    pub conversation_id: String,
    pub fingerprint: String,
    pub prompt_version: i64,
    pub covered_through: i64,
    pub view: String,
    #[serde(default)]
    pub user_view: Option<String>,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default = "default_summary_state")]
    pub summary_state: String,
    #[serde(default)]
    pub action_needed: Option<String>,
    #[serde(default)]
    pub categories: Vec<TriageCategoryEntry>,
    #[serde(default)]
    pub actions: Vec<TriageActionEntry>,
    #[serde(default)]
    pub last_from_me: bool,
    #[serde(default)]
    pub my_last_sent_at: Option<i64>,
    #[serde(default)]
    pub done_at: Option<i64>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub error_kind: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub input_tokens: Option<i64>,
    #[serde(default)]
    pub output_tokens: Option<i64>,
    #[serde(default)]
    pub cost_micros: Option<i64>,
    #[serde(default)]
    pub updated_at: i64,
}

fn default_summary_state() -> String {
    "present".to_owned()
}

impl TriageResultRecord {
    pub fn effective_view(&self) -> &str {
        self.user_view.as_deref().unwrap_or(&self.view)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageQueueEntry {
    pub conversation_id: String,
    pub reason: String,
    pub enqueued_at: i64,
    pub not_before: i64,
    #[serde(default)]
    pub attempts: i64,
    #[serde(default)]
    pub force_summary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageFeedbackRecord {
    pub id: i64,
    pub conversation_id: String,
    pub kind: String,
    pub from_value: Option<String>,
    pub to_value: Option<String>,
    pub sender_domain: Option<String>,
    pub subject_hint: Option<String>,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTriageFeedback {
    pub conversation_id: String,
    pub kind: String,
    pub from_value: Option<String>,
    pub to_value: Option<String>,
    pub sender_domain: Option<String>,
    pub subject_hint: Option<String>,
    pub at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageUsageRecord {
    pub day: String,
    pub calls: i64,
    pub failures: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cost_micros: i64,
}

fn queue_priority(reason: &str) -> i64 {
    match reason {
        "user" => 2,
        "arrival" => 1,
        _ => 0,
    }
}

impl Store {
    // -----------------------------------------------------------------
    // Categories
    // -----------------------------------------------------------------

    pub fn list_category_meta(&self) -> StoreResult<Vec<CategoryMeta>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT name_key, name, description, ai_enabled, created_at, updated_at, color \
             FROM category_meta ORDER BY name COLLATE NOCASE",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(CategoryMeta {
                name_key: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                ai_enabled: row.get::<_, i64>(3)? != 0,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
                color: row.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_category_meta(&self, name: &str) -> StoreResult<Option<CategoryMeta>> {
        let key = crate::normalize::normalize_for_search(name);
        let connection = self.lock()?;
        Ok(connection
            .query_row(
                "SELECT name_key, name, description, ai_enabled, created_at, updated_at, color \
                 FROM category_meta WHERE name_key = ?1",
                [key],
                |row| {
                    Ok(CategoryMeta {
                        name_key: row.get(0)?,
                        name: row.get(1)?,
                        description: row.get(2)?,
                        ai_enabled: row.get::<_, i64>(3)? != 0,
                        created_at: row.get(4)?,
                        updated_at: row.get(5)?,
                        color: row.get(6)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn upsert_category_meta(&self, meta: &CategoryMeta) -> StoreResult<()> {
        let key = if meta.name_key.trim().is_empty() {
            crate::normalize::normalize_for_search(&meta.name)
        } else {
            meta.name_key.clone()
        };
        let connection = self.lock()?;
        connection.execute(
            "INSERT INTO category_meta \
             (name_key, name, description, ai_enabled, created_at, updated_at, color) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
             ON CONFLICT(name_key) DO UPDATE SET \
              name = excluded.name, description = excluded.description, \
              ai_enabled = excluded.ai_enabled, updated_at = excluded.updated_at, \
              color = excluded.color",
            params![
                key,
                meta.name,
                meta.description,
                meta.ai_enabled as i64,
                meta.created_at,
                meta.updated_at,
                meta.color
            ],
        )?;
        Ok(())
    }

    pub fn delete_category_meta(&self, name: &str) -> StoreResult<bool> {
        let key = crate::normalize::normalize_for_search(name);
        let connection = self.lock()?;
        Ok(connection.execute("DELETE FROM category_meta WHERE name_key = ?1", [key])? > 0)
    }

    /// Counts of distinct items per normalized category key.
    pub fn category_item_counts(&self) -> StoreResult<Vec<(String, i64)>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT name_key, COUNT(DISTINCT item_id) FROM item_categories GROUP BY name_key",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Distinct raw category names on items, with the number of items using each.
    pub fn raw_category_counts(&self) -> StoreResult<Vec<(String, i64)>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT TRIM(j.value) AS name, COUNT(DISTINCT i.id) \
             FROM items i, json_each(i.categories_json) j \
             WHERE i.is_deleted = 0 AND json_valid(i.categories_json) \
               AND j.type = 'text' AND TRIM(j.value) <> '' \
             GROUP BY TRIM(j.value) ORDER BY name COLLATE NOCASE",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    // -----------------------------------------------------------------
    // Triage results
    // -----------------------------------------------------------------

    pub fn get_triage_result(
        &self,
        conversation_id: &str,
    ) -> StoreResult<Option<TriageResultRecord>> {
        let connection = self.lock()?;
        load_triage_result(&connection, conversation_id)
    }

    pub fn list_triage_results(&self) -> StoreResult<Vec<TriageResultRecord>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT conversation_id, fingerprint, prompt_version, covered_through, view, \
             user_view, reason, summary, summary_state, action_needed, categories_json, \
             actions_json, last_from_me, my_last_sent_at, done_at, status, error_kind, \
             provider, model, input_tokens, output_tokens, cost_micros, updated_at \
             FROM triage_results ORDER BY updated_at DESC",
        )?;
        let rows = statement.query_map([], row_to_triage_result)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn put_triage_result(&self, record: &TriageResultRecord) -> StoreResult<()> {
        let categories_json = serde_json::to_string(&record.categories)
            .map_err(|_| crate::StoreError::InvalidSyncBatch("categories json".into()))?;
        let actions_json = serde_json::to_string(&record.actions)
            .map_err(|_| crate::StoreError::InvalidSyncBatch("actions json".into()))?;
        let connection = self.lock()?;
        connection.execute(
            "INSERT INTO triage_results \
             (conversation_id, fingerprint, prompt_version, covered_through, view, user_view, \
              reason, summary, summary_state, action_needed, categories_json, actions_json, \
              last_from_me, my_last_sent_at, done_at, status, error_kind, provider, model, \
              input_tokens, output_tokens, cost_micros, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, \
              ?17, ?18, ?19, ?20, ?21, ?22, ?23) \
             ON CONFLICT(conversation_id) DO UPDATE SET \
              fingerprint = excluded.fingerprint, prompt_version = excluded.prompt_version, \
              covered_through = excluded.covered_through, view = excluded.view, \
              user_view = excluded.user_view, reason = excluded.reason, summary = excluded.summary, \
              summary_state = excluded.summary_state, action_needed = excluded.action_needed, \
              categories_json = excluded.categories_json, actions_json = excluded.actions_json, \
              last_from_me = excluded.last_from_me, my_last_sent_at = excluded.my_last_sent_at, \
              done_at = excluded.done_at, status = excluded.status, error_kind = excluded.error_kind, \
              provider = excluded.provider, model = excluded.model, \
              input_tokens = excluded.input_tokens, output_tokens = excluded.output_tokens, \
              cost_micros = excluded.cost_micros, updated_at = excluded.updated_at",
            params![
                record.conversation_id,
                record.fingerprint,
                record.prompt_version,
                record.covered_through,
                record.view,
                record.user_view,
                record.reason,
                record.summary,
                record.summary_state,
                record.action_needed,
                categories_json,
                actions_json,
                record.last_from_me as i64,
                record.my_last_sent_at,
                record.done_at,
                record.status,
                record.error_kind,
                record.provider,
                record.model,
                record.input_tokens,
                record.output_tokens,
                record.cost_micros,
                record.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn set_triage_user_view(
        &self,
        conversation_id: &str,
        view: Option<&str>,
        now: i64,
    ) -> StoreResult<Option<TriageResultRecord>> {
        let connection = self.lock()?;
        let updated = connection.execute(
            "UPDATE triage_results SET user_view = ?1, updated_at = ?2 WHERE conversation_id = ?3",
            params![view, now, conversation_id],
        )?;
        if updated == 0 {
            return Ok(None);
        }
        load_triage_result(&connection, conversation_id)
    }

    pub fn set_triage_done(
        &self,
        conversation_id: &str,
        done: bool,
        now: i64,
    ) -> StoreResult<Option<TriageResultRecord>> {
        let connection = self.lock()?;
        let updated = connection.execute(
            "UPDATE triage_results SET done_at = ?1, updated_at = ?2 WHERE conversation_id = ?3",
            params![done.then_some(now), now, conversation_id],
        )?;
        if updated == 0 {
            return Ok(None);
        }
        load_triage_result(&connection, conversation_id)
    }

    pub fn delete_triage_result(&self, conversation_id: &str) -> StoreResult<bool> {
        let connection = self.lock()?;
        Ok(connection.execute(
            "DELETE FROM triage_results WHERE conversation_id = ?1",
            [conversation_id],
        )? > 0)
    }

    /// One grouped query for the sidebar counts (§7.8). Conversations marked
    /// done are excluded until a new message clears `done_at`.
    pub fn triage_view_counts(&self) -> StoreResult<Vec<(String, i64)>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT COALESCE(user_view, view) AS effective, COUNT(*) \
             FROM triage_results WHERE status = 'ready' AND done_at IS NULL \
             GROUP BY effective",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Remove stored triage results and pending queue entries. Returns how many
    /// results were removed. Usage counters stay for the daily cap.
    pub fn clear_triage_results(&self) -> StoreResult<usize> {
        let connection = self.lock()?;
        let removed = connection.execute("DELETE FROM triage_results", [])?;
        connection.execute("DELETE FROM triage_queue", [])?;
        connection.execute("DELETE FROM triage_feedback", [])?;
        Ok(removed)
    }

    /// Remove every triage table's rows (used by "Remove local data").
    pub fn clear_triage_data(&self) -> StoreResult<()> {
        let connection = self.lock()?;
        connection.execute("DELETE FROM triage_results", [])?;
        connection.execute("DELETE FROM triage_queue", [])?;
        connection.execute("DELETE FROM triage_feedback", [])?;
        connection.execute("DELETE FROM triage_usage", [])?;
        Ok(())
    }

    // -----------------------------------------------------------------
    // Triage queue
    // -----------------------------------------------------------------

    /// Insert or coalesce a queue entry and keep the queue bounded to 200.
    pub fn enqueue_triage(&self, entry: &TriageQueueEntry) -> StoreResult<()> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        let existing: Option<(String, i64)> = transaction
            .query_row(
                "SELECT reason, force_summary FROM triage_queue WHERE conversation_id = ?1",
                [&entry.conversation_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((existing_reason, existing_force)) = existing {
            let reason = if queue_priority(&entry.reason) > queue_priority(&existing_reason) {
                entry.reason.clone()
            } else {
                existing_reason
            };
            let force = existing_force != 0 || entry.force_summary;
            transaction.execute(
                "UPDATE triage_queue SET reason = ?1, enqueued_at = ?2, not_before = ?3, \
                 attempts = CASE WHEN ?1 = 'arrival' THEN 0 ELSE attempts END, force_summary = ?4 \
                 WHERE conversation_id = ?5",
                params![
                    reason,
                    entry.enqueued_at,
                    entry.not_before,
                    force as i64,
                    entry.conversation_id
                ],
            )?;
        } else {
            transaction.execute(
                "INSERT INTO triage_queue \
                 (conversation_id, reason, enqueued_at, not_before, attempts, force_summary) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    entry.conversation_id,
                    entry.reason,
                    entry.enqueued_at,
                    entry.not_before,
                    entry.attempts,
                    entry.force_summary as i64
                ],
            )?;
        }
        // Bound the queue to 200, dropping the oldest backfill then arrival.
        let count: i64 =
            transaction.query_row("SELECT COUNT(*) FROM triage_queue", [], |row| row.get(0))?;
        let mut excess = count - 200;
        while excess > 0 {
            let dropped = transaction.execute(
                "DELETE FROM triage_queue WHERE conversation_id = (\
                    SELECT conversation_id FROM triage_queue WHERE reason = 'backfill' \
                    ORDER BY enqueued_at ASC, conversation_id ASC LIMIT 1)",
                [],
            )?;
            if dropped == 0 {
                let dropped = transaction.execute(
                    "DELETE FROM triage_queue WHERE conversation_id = (\
                        SELECT conversation_id FROM triage_queue WHERE reason = 'arrival' \
                        ORDER BY enqueued_at ASC, conversation_id ASC LIMIT 1)",
                    [],
                )?;
                if dropped == 0 {
                    break;
                }
            }
            excess -= 1;
        }
        transaction.commit()?;
        Ok(())
    }

    /// The next queue entry due at `now`, by user > arrival (newest first) >
    /// backfill (newest first).
    pub fn next_due_triage(&self, now: i64) -> StoreResult<Option<TriageQueueEntry>> {
        let connection = self.lock()?;
        Ok(connection
            .query_row(
                "SELECT conversation_id, reason, enqueued_at, not_before, attempts, force_summary \
                 FROM triage_queue WHERE not_before <= ?1 \
                 ORDER BY CASE reason WHEN 'user' THEN 0 WHEN 'arrival' THEN 1 ELSE 2 END, \
                  CASE WHEN reason = 'user' THEN enqueued_at END ASC, \
                  CASE WHEN reason <> 'user' THEN enqueued_at END DESC \
                 LIMIT 1",
                [now],
                row_to_queue,
            )
            .optional()?)
    }

    pub fn peek_triage_queue(&self) -> StoreResult<Vec<TriageQueueEntry>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT conversation_id, reason, enqueued_at, not_before, attempts, force_summary \
             FROM triage_queue",
        )?;
        let rows = statement.query_map([], row_to_queue)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn triage_queue_len(&self) -> StoreResult<i64> {
        let connection = self.lock()?;
        Ok(connection.query_row("SELECT COUNT(*) FROM triage_queue", [], |row| row.get(0))?)
    }

    pub fn delete_triage_queue(&self, conversation_id: &str) -> StoreResult<bool> {
        let connection = self.lock()?;
        Ok(connection.execute(
            "DELETE FROM triage_queue WHERE conversation_id = ?1",
            [conversation_id],
        )? > 0)
    }

    pub fn defer_triage(
        &self,
        conversation_id: &str,
        not_before: i64,
        attempts: i64,
    ) -> StoreResult<bool> {
        let connection = self.lock()?;
        Ok(connection.execute(
            "UPDATE triage_queue SET not_before = ?1, attempts = ?2 WHERE conversation_id = ?3",
            params![not_before, attempts, conversation_id],
        )? > 0)
    }

    pub fn clear_triage_queue(&self) -> StoreResult<()> {
        let connection = self.lock()?;
        connection.execute("DELETE FROM triage_queue", [])?;
        Ok(())
    }

    // -----------------------------------------------------------------
    // Triage feedback
    // -----------------------------------------------------------------

    pub fn insert_triage_feedback(&self, feedback: &NewTriageFeedback) -> StoreResult<i64> {
        let subject_hint = feedback
            .subject_hint
            .as_deref()
            .map(|value| value.chars().take(60).collect::<String>());
        let connection = self.lock()?;
        connection.execute(
            "INSERT INTO triage_feedback \
             (conversation_id, kind, from_value, to_value, sender_domain, subject_hint, at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                feedback.conversation_id,
                feedback.kind,
                feedback.from_value,
                feedback.to_value,
                feedback.sender_domain,
                subject_hint,
                feedback.at
            ],
        )?;
        Ok(connection.last_insert_rowid())
    }

    pub fn recent_triage_feedback(&self, limit: u32) -> StoreResult<Vec<TriageFeedbackRecord>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, conversation_id, kind, from_value, to_value, sender_domain, subject_hint, at \
             FROM triage_feedback ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = statement.query_map([limit.clamp(1, 50) as i64], row_to_feedback)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn triage_feedback_for_conversation(
        &self,
        conversation_id: &str,
    ) -> StoreResult<Vec<TriageFeedbackRecord>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, conversation_id, kind, from_value, to_value, sender_domain, subject_hint, at \
             FROM triage_feedback WHERE conversation_id = ?1 ORDER BY id ASC",
        )?;
        let rows = statement.query_map([conversation_id], row_to_feedback)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    // -----------------------------------------------------------------
    // Triage usage
    // -----------------------------------------------------------------

    pub fn record_triage_usage(
        &self,
        day: &str,
        failed: bool,
        input_tokens: i64,
        output_tokens: i64,
        cost_micros: i64,
    ) -> StoreResult<()> {
        let connection = self.lock()?;
        connection.execute(
            "INSERT INTO triage_usage \
             (day, calls, failures, input_tokens, output_tokens, cost_micros) \
             VALUES (?1, 1, ?2, ?3, ?4, ?5) \
             ON CONFLICT(day) DO UPDATE SET \
              calls = calls + 1, failures = failures + excluded.failures, \
              input_tokens = input_tokens + excluded.input_tokens, \
              output_tokens = output_tokens + excluded.output_tokens, \
              cost_micros = cost_micros + excluded.cost_micros",
            params![
                day,
                i64::from(failed),
                input_tokens.max(0),
                output_tokens.max(0),
                cost_micros.max(0)
            ],
        )?;
        Ok(())
    }

    pub fn triage_usage_for_day(&self, day: &str) -> StoreResult<TriageUsageRecord> {
        let connection = self.lock()?;
        Ok(connection
            .query_row(
                "SELECT day, calls, failures, input_tokens, output_tokens, cost_micros \
                 FROM triage_usage WHERE day = ?1",
                [day],
                |row| {
                    Ok(TriageUsageRecord {
                        day: row.get(0)?,
                        calls: row.get(1)?,
                        failures: row.get(2)?,
                        input_tokens: row.get(3)?,
                        output_tokens: row.get(4)?,
                        cost_micros: row.get(5)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_else(|| TriageUsageRecord {
                day: day.to_owned(),
                ..TriageUsageRecord::default()
            }))
    }

    // -----------------------------------------------------------------
    // Backfill estimates
    // -----------------------------------------------------------------

    /// Conversations with non-draft mail received since `since_ms`, newest
    /// first, with their newest received time.
    pub fn conversations_since(
        &self,
        since_ms: i64,
        exclude_folders: &[String],
    ) -> StoreResult<Vec<(String, i64)>> {
        let connection = self.lock()?;
        let mut clauses = vec![
            "is_deleted = 0".to_owned(),
            "is_draft = 0".to_owned(),
            "COALESCE(received_at, sent_at) >= ?1".to_owned(),
        ];
        let mut values: Vec<rusqlite::types::Value> =
            vec![rusqlite::types::Value::Integer(since_ms)];
        if !exclude_folders.is_empty() {
            let placeholders = vec!["?"; exclude_folders.len()].join(", ");
            clauses.push(format!("folder_id NOT IN ({placeholders})"));
            for folder in exclude_folders {
                values.push(rusqlite::types::Value::Text(folder.clone()));
            }
        }
        let sql = format!(
            "SELECT COALESCE(NULLIF(TRIM(conversation_id), ''), id) AS conversation, \
             MAX(COALESCE(received_at, sent_at)) AS newest \
             FROM items WHERE {} GROUP BY conversation ORDER BY newest DESC, conversation ASC",
            clauses.join(" AND ")
        );
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map(rusqlite::params_from_iter(values), |row| {
            Ok((
                row.get(0)?,
                row.get::<_, Option<i64>>(1)?.unwrap_or_default(),
            ))
        })?;
        let mut out: Vec<(String, i64)> = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Distinct conversation ids with non-draft mail received since `since_ms`,
    /// ignoring the excluded folders.
    pub fn conversation_ids_since(
        &self,
        since_ms: i64,
        exclude_folders: &[String],
    ) -> StoreResult<Vec<String>> {
        Ok(self
            .conversations_since(since_ms, exclude_folders)?
            .into_iter()
            .map(|(id, _)| id)
            .collect())
    }

    // -----------------------------------------------------------------
    // Small lookups used by agent context and rules
    // -----------------------------------------------------------------

    pub fn get_attachment(&self, id: &str) -> StoreResult<Option<crate::AttachmentRecord>> {
        let connection = self.lock()?;
        Ok(connection
            .query_row(
                "SELECT id, item_id, name, content_type, size_bytes, is_inline, content_id, \
                 content_hash, cache_path FROM attachments WHERE id = ?1",
                [id],
                |row| {
                    Ok(crate::AttachmentRecord {
                        id: row.get(0)?,
                        item_id: row.get(1)?,
                        name: row.get(2)?,
                        content_type: row.get(3)?,
                        size_bytes: row.get(4)?,
                        is_inline: row.get::<_, i64>(5)? != 0,
                        content_id: row.get(6)?,
                        content_hash: row.get(7)?,
                        cache_path: row.get(8)?,
                    })
                },
            )
            .optional()?)
    }

    /// Count local non-draft messages from one exact sender address (for the
    /// rule review's "N earlier messages" note).
    pub fn count_items_from_address(&self, address: &str) -> StoreResult<i64> {
        let connection = self.lock()?;
        Ok(connection.query_row(
            "SELECT COUNT(*) FROM items WHERE lower(sender_address) = lower(?1) \
             AND is_deleted = 0 AND is_draft = 0",
            [address.trim()],
            |row| row.get(0),
        )?)
    }

    // -----------------------------------------------------------------
    // Remove local data
    // -----------------------------------------------------------------

    /// Delete every local row for this account, including all triage summaries
    /// and category metadata. Used by "Remove local data".
    pub fn remove_local_data(&self) -> StoreResult<()> {
        let mut guard = self.lock()?;
        let transaction = guard.transaction()?;
        for table in [
            "triage_queue",
            "triage_results",
            "triage_feedback",
            "triage_usage",
            "item_categories",
            "category_meta",
            "attachments",
            "bodies",
            "outbox",
            "conflicts",
            "composer_write_guards",
            "sync_state",
            "items",
            "folders",
        ] {
            transaction.execute(&format!("DELETE FROM {table}"), [])?;
        }
        transaction.execute("DELETE FROM item_fts", [])?;
        transaction.commit()?;
        Ok(())
    }
}

fn row_to_triage_result(row: &rusqlite::Row<'_>) -> rusqlite::Result<TriageResultRecord> {
    let categories_json: String = row.get(10)?;
    let actions_json: String = row.get(11)?;
    let categories: Vec<TriageCategoryEntry> =
        serde_json::from_str(&categories_json).unwrap_or_default();
    let actions: Vec<TriageActionEntry> = serde_json::from_str(&actions_json).unwrap_or_default();
    Ok(TriageResultRecord {
        conversation_id: row.get(0)?,
        fingerprint: row.get(1)?,
        prompt_version: row.get(2)?,
        covered_through: row.get(3)?,
        view: row.get(4)?,
        user_view: row.get(5)?,
        reason: row.get(6)?,
        summary: row.get(7)?,
        summary_state: row.get(8)?,
        action_needed: row.get(9)?,
        categories,
        actions,
        last_from_me: row.get::<_, i64>(12)? != 0,
        my_last_sent_at: row.get(13)?,
        done_at: row.get(14)?,
        status: row.get(15)?,
        error_kind: row.get(16)?,
        provider: row.get(17)?,
        model: row.get(18)?,
        input_tokens: row.get(19)?,
        output_tokens: row.get(20)?,
        cost_micros: row.get(21)?,
        updated_at: row.get(22)?,
    })
}

fn load_triage_result(
    connection: &rusqlite::Connection,
    conversation_id: &str,
) -> StoreResult<Option<TriageResultRecord>> {
    Ok(connection
        .query_row(
            "SELECT conversation_id, fingerprint, prompt_version, covered_through, view, \
             user_view, reason, summary, summary_state, action_needed, categories_json, \
             actions_json, last_from_me, my_last_sent_at, done_at, status, error_kind, \
             provider, model, input_tokens, output_tokens, cost_micros, updated_at \
             FROM triage_results WHERE conversation_id = ?1",
            [conversation_id],
            row_to_triage_result,
        )
        .optional()?)
}

fn row_to_queue(row: &rusqlite::Row<'_>) -> rusqlite::Result<TriageQueueEntry> {
    Ok(TriageQueueEntry {
        conversation_id: row.get(0)?,
        reason: row.get(1)?,
        enqueued_at: row.get(2)?,
        not_before: row.get(3)?,
        attempts: row.get(4)?,
        force_summary: row.get::<_, i64>(5)? != 0,
    })
}

fn row_to_feedback(row: &rusqlite::Row<'_>) -> rusqlite::Result<TriageFeedbackRecord> {
    Ok(TriageFeedbackRecord {
        id: row.get(0)?,
        conversation_id: row.get(1)?,
        kind: row.get(2)?,
        from_value: row.get(3)?,
        to_value: row.get(4)?,
        sender_domain: row.get(5)?,
        subject_hint: row.get(6)?,
        at: row.get(7)?,
    })
}
