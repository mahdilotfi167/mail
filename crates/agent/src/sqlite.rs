//! Durable, encrypted conversation and approval storage.
//!
//! One SQLCipher database holds the agent's chat messages, run counters,
//! pending approvals and issued permits. It implements both
//! [`ConversationStore`] and [`ApprovalStore`], so the engine and the gate see
//! the same durable state. The key comes from `mail-agent-secrets` and is
//! wrapped in [`StoreKey`] from `mail-agent-store`; it is never written to the
//! database or included in a snapshot.
//!
//! The schema uses `agent_*` table names so it can share one account database
//! with the mailbox store without colliding with its tables.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use agent_api::{
    ApprovalId, ApprovalState, ApprovalStore, Conversation, ConversationStore, Effect,
    PendingApproval, PermitId, PermitRecord, RunId, RunState, StoreError, ThreadId, TimestampMs,
};
use async_trait::async_trait;
use rusqlite::{
    Connection, DEFAULT_NAME, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde::{Serialize, de::DeserializeOwned};

pub use mail_agent_store::StoreKey;

const SCHEMA_VERSION: i64 = 1;

const SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS agent_threads (
    thread        TEXT PRIMARY KEY,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS agent_messages (
    seq         INTEGER PRIMARY KEY AUTOINCREMENT,
    id          TEXT NOT NULL UNIQUE,
    thread      TEXT NOT NULL REFERENCES agent_threads(thread) ON DELETE CASCADE,
    body_json   TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS agent_messages_thread ON agent_messages(thread, seq);

CREATE TABLE IF NOT EXISTS agent_runs (
    run        TEXT PRIMARY KEY,
    thread     TEXT NOT NULL REFERENCES agent_threads(thread) ON DELETE CASCADE,
    body_json  TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS agent_runs_thread ON agent_runs(thread);

CREATE TABLE IF NOT EXISTS agent_approvals (
    id             TEXT PRIMARY KEY,
    thread         TEXT NOT NULL REFERENCES agent_threads(thread) ON DELETE CASCADE,
    run            TEXT NOT NULL,
    call_id        TEXT NOT NULL,
    input_hash     TEXT NOT NULL,
    state          TEXT NOT NULL,
    requested_at_ms INTEGER NOT NULL,
    expires_at_ms  INTEGER NOT NULL,
    body_json      TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS agent_approvals_thread
    ON agent_approvals(thread, state, requested_at_ms);
CREATE INDEX IF NOT EXISTS agent_approvals_call
    ON agent_approvals(call_id, input_hash, state);

CREATE TABLE IF NOT EXISTS agent_permits (
    id             TEXT PRIMARY KEY,
    approval_id    TEXT NOT NULL,
    thread         TEXT NOT NULL,
    input_hash     TEXT NOT NULL,
    expires_at_ms  INTEGER NOT NULL,
    consumed_at_ms INTEGER,
    revoked_at_ms  INTEGER,
    body_json      TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS agent_permits_approval ON agent_permits(approval_id);
CREATE INDEX IF NOT EXISTS agent_permits_thread ON agent_permits(thread);
"#;

/// The encrypted SQLCipher store for agent conversations and approvals.
pub struct SqliteConversationStore {
    connection: Mutex<Connection>,
    path: Option<PathBuf>,
}

impl SqliteConversationStore {
    /// Open (or create) an encrypted database and run the agent migrations.
    ///
    /// A wrong or missing key fails while reading the schema, before the
    /// engine can see any message or approval.
    pub fn open(path: impl AsRef<Path>, key: &StoreKey) -> Result<Self, StoreError> {
        if key.is_empty() {
            return Err(StoreError::Io("the SQLCipher key is empty".into()));
        }
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| StoreError::Io(error.to_string()))?;
        }
        let mut connection = Connection::open(path).map_err(map_db)?;
        configure(&connection, key)?;
        migrate(&mut connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
            path: Some(path.to_path_buf()),
        })
    }

    /// Open an encrypted in-memory database. Durable tests must use
    /// [`Self::open`]; this is for short-lived work.
    pub fn open_in_memory(key: &StoreKey) -> Result<Self, StoreError> {
        if key.is_empty() {
            return Err(StoreError::Io("the SQLCipher key is empty".into()));
        }
        let mut connection = Connection::open_in_memory().map_err(map_db)?;
        configure(&connection, key)?;
        migrate(&mut connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
            path: None,
        })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The SQLCipher library version, proving the connection is encrypted.
    pub fn cipher_version(&self) -> Result<String, StoreError> {
        let connection = self.lock()?;
        connection
            .query_row("PRAGMA cipher_version", [], |row| row.get(0))
            .map_err(map_db)
    }

    pub fn schema_version(&self) -> Result<i64, StoreError> {
        let connection = self.lock()?;
        connection
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM agent_schema",
                [],
                |row| row.get(0),
            )
            .map_err(map_db)
    }

    /// List chat thread ids with their creation time (durable history index).
    pub fn list_thread_records(&self) -> Result<Vec<(String, i64)>, StoreError> {
        let connection = self.lock()?;
        let mut statement = connection
            .prepare("SELECT thread, created_at_ms FROM agent_threads ORDER BY created_at_ms DESC")
            .map_err(map_db)?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(map_db)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(map_db)?);
        }
        Ok(out)
    }

    pub fn get_thread_record(&self, thread: &str) -> Result<Option<i64>, StoreError> {
        let connection = self.lock()?;
        connection
            .query_row(
                "SELECT created_at_ms FROM agent_threads WHERE thread = ?1",
                [thread],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_db)
    }

    pub fn register_thread_record(
        &self,
        thread: &str,
        created_at_ms: i64,
    ) -> Result<(), StoreError> {
        let connection = self.lock()?;
        connection
            .execute(
                "INSERT OR IGNORE INTO agent_threads(thread, created_at_ms) VALUES (?1, ?2)",
                params![thread, created_at_ms],
            )
            .map_err(map_db)?;
        Ok(())
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>, StoreError> {
        self.connection
            .lock()
            .map_err(|_| StoreError::Other("the SQLite connection lock was poisoned".into()))
    }

    fn with_write<R>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> Result<R, StoreError>,
    ) -> Result<R, StoreError> {
        let mut connection = self.lock()?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_db)?;
        let result = f(&transaction)?;
        transaction.commit().map_err(map_db)?;
        Ok(result)
    }
}

#[async_trait]
impl ConversationStore for SqliteConversationStore {
    async fn load(&self, thread: &ThreadId) -> Result<Conversation, StoreError> {
        let connection = self.lock()?;
        let exists: Option<i64> = connection
            .query_row(
                "SELECT 1 FROM agent_threads WHERE thread = ?1",
                [thread.as_str()],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_db)?;
        if exists.is_none() {
            return Err(StoreError::NotFound);
        }

        let mut messages = Vec::new();
        {
            let mut statement = connection
                .prepare("SELECT body_json FROM agent_messages WHERE thread = ?1 ORDER BY seq ASC")
                .map_err(map_db)?;
            let rows = statement
                .query_map([thread.as_str()], |row| row.get::<_, String>(0))
                .map_err(map_db)?;
            for row in rows {
                messages.push(decode(&row.map_err(map_db)?)?);
            }
        }

        let mut runs = BTreeMap::new();
        {
            let mut statement = connection
                .prepare("SELECT body_json FROM agent_runs WHERE thread = ?1")
                .map_err(map_db)?;
            let rows = statement
                .query_map([thread.as_str()], |row| row.get::<_, String>(0))
                .map_err(map_db)?;
            for row in rows {
                let run: RunState = decode(&row.map_err(map_db)?)?;
                runs.insert(run.run.clone(), run);
            }
        }

        let mut approvals = Vec::new();
        {
            let mut statement = connection
                .prepare(
                    "SELECT body_json FROM agent_approvals \
                     WHERE thread = ?1 ORDER BY requested_at_ms ASC",
                )
                .map_err(map_db)?;
            let rows = statement
                .query_map([thread.as_str()], |row| row.get::<_, String>(0))
                .map_err(map_db)?;
            for row in rows {
                approvals.push(decode(&row.map_err(map_db)?)?);
            }
        }

        Ok(Conversation {
            thread: thread.clone(),
            messages,
            runs,
            approvals,
        })
    }

    async fn apply(&self, thread: &ThreadId, effects: Vec<Effect>) -> Result<(), StoreError> {
        self.with_write(|transaction| {
            ensure_thread(transaction, thread, now_ms())?;
            for effect in effects {
                match effect {
                    Effect::StartRun { state } => {
                        let state = *state;
                        if state.thread != *thread {
                            return Err(StoreError::Conflict(
                                "run belongs to another thread".into(),
                            ));
                        }
                        transaction
                        .execute(
                            "INSERT INTO agent_runs(run, thread, body_json) VALUES (?1, ?2, ?3)",
                            params![state.run.as_str(), thread.as_str(), encode(&state)?],
                        )
                        .map_err(map_db)?;
                    }
                    Effect::AppendMessage { message } => {
                        let message = *message;
                        transaction
                        .execute(
                            "INSERT INTO agent_messages(id, thread, body_json) VALUES (?1, ?2, ?3)",
                            params![message.id.as_str(), thread.as_str(), encode(&message)?],
                        )
                        .map_err(map_db)?;
                    }
                    Effect::SetRunStatus { run, status, error } => {
                        let mut state = load_run(transaction, &run)?;
                        state.status = status;
                        state.error = error;
                        update_run(transaction, &state)?;
                    }
                    Effect::SetRunUsage {
                        run,
                        steps,
                        tool_calls,
                        input_tokens,
                        output_tokens,
                        cost_micros,
                        corrections,
                    } => {
                        let mut state = load_run(transaction, &run)?;
                        state.steps = steps;
                        state.tool_calls = tool_calls;
                        state.input_tokens = input_tokens;
                        state.output_tokens = output_tokens;
                        state.cost_micros = cost_micros;
                        state.corrections = corrections;
                        update_run(transaction, &state)?;
                    }
                    Effect::PutApproval { approval } => {
                        let approval = *approval;
                        match load_approval_optional(transaction, &approval.id)? {
                            None => {
                                ensure_thread(transaction, thread, approval.requested_at_ms)?;
                                insert_approval(transaction, &approval)?;
                            }
                            Some(existing) if existing.state.is_pending() => {
                                // The gate already saved the authoritative copy.
                                // Never overwrite it with an engine projection.
                                if !same_pending(&existing, &approval) {
                                    return Err(StoreError::Conflict(
                                        "approval projection differs from the saved review".into(),
                                    ));
                                }
                            }
                            Some(existing) if same_pending(&existing, &approval) => {}
                            Some(_) => {
                                return Err(StoreError::Conflict(
                                    "the approval is already resolved".into(),
                                ));
                            }
                        }
                    }
                    Effect::ResolveApproval {
                        approval,
                        state,
                        at_ms,
                    } => {
                        resolve_approval(transaction, &approval, state, at_ms)?;
                    }
                }
            }
            Ok(())
        })
    }

    async fn pending_approvals(
        &self,
        thread: &ThreadId,
    ) -> Result<Vec<PendingApproval>, StoreError> {
        let connection = self.lock()?;
        list_pending_approvals(&connection, thread)
    }

    async fn run(&self, run: &RunId) -> Result<Option<RunState>, StoreError> {
        let connection = self.lock()?;
        connection
            .query_row(
                "SELECT body_json FROM agent_runs WHERE run = ?1",
                [run.as_str()],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(map_db)?
            .map(|json| decode(&json))
            .transpose()
    }
}

#[async_trait]
impl ApprovalStore for SqliteConversationStore {
    async fn put_pending(&self, pending: PendingApproval) -> Result<(), StoreError> {
        self.with_write(|transaction| {
            ensure_thread(transaction, &pending.thread, pending.requested_at_ms)?;
            match load_approval_optional(transaction, &pending.id)? {
                None => insert_approval(transaction, &pending)?,
                Some(existing) if existing.state.is_pending() => {
                    if !same_pending(&existing, &pending) {
                        return Err(StoreError::Conflict(
                            "a different review already uses this approval id".into(),
                        ));
                    }
                }
                Some(existing) if same_pending(&existing, &pending) => {}
                Some(_) => return Err(StoreError::AlreadyResolved),
            }
            Ok(())
        })
    }

    async fn get_pending(&self, id: &ApprovalId) -> Result<Option<PendingApproval>, StoreError> {
        let connection = self.lock()?;
        load_approval_optional(&connection, id)
    }

    async fn list_pending(&self, thread: &ThreadId) -> Result<Vec<PendingApproval>, StoreError> {
        let connection = self.lock()?;
        list_pending_approvals(&connection, thread)
    }

    async fn find_pending_for_call(
        &self,
        thread: &ThreadId,
        call: &agent_api::ToolCallId,
        input_hash: &str,
    ) -> Result<Option<PendingApproval>, StoreError> {
        let connection = self.lock()?;
        connection
            .query_row(
                "SELECT body_json FROM agent_approvals \
                 WHERE thread = ?1 AND call_id = ?2 AND input_hash = ?3 AND state = 'pending' \
                 ORDER BY requested_at_ms ASC LIMIT 1",
                params![thread.as_str(), call.as_str(), input_hash],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(map_db)?
            .map(|json| decode(&json))
            .transpose()
    }

    async fn resolve_pending(
        &self,
        id: &ApprovalId,
        state: ApprovalState,
        at_ms: TimestampMs,
    ) -> Result<(), StoreError> {
        self.with_write(|transaction| resolve_approval(transaction, id, state, at_ms))
    }

    async fn issue_permit(
        &self,
        approval: &ApprovalId,
        record: PermitRecord,
        _at_ms: TimestampMs,
    ) -> Result<(), StoreError> {
        self.with_write(|transaction| {
            let mut pending = load_approval(transaction, approval)?;
            let state = pending.state.clone();
            match state {
                ApprovalState::Pending => {
                    if load_permit_optional(transaction, &record.id)?.is_some() {
                        return Err(StoreError::Conflict("the permit id already exists".into()));
                    }
                    insert_permit(transaction, &record)?;
                    pending.state = ApprovalState::Approved {
                        permit: record.id.clone(),
                    };
                    update_approval(transaction, &pending)?;
                    Ok(())
                }
                ApprovalState::Approved { permit } if permit == record.id => Ok(()),
                _ => Err(StoreError::AlreadyResolved),
            }
        })
    }

    async fn get_permit(&self, id: &PermitId) -> Result<Option<PermitRecord>, StoreError> {
        let connection = self.lock()?;
        load_permit_optional(&connection, id)
    }

    async fn consume_permit(
        &self,
        id: &PermitId,
        at_ms: TimestampMs,
    ) -> Result<PermitRecord, StoreError> {
        self.with_write(|transaction| {
            let mut record = load_permit(transaction, id)?;
            if record.revoked_at_ms.is_some() {
                return Err(StoreError::Conflict("the permit was revoked".into()));
            }
            if record.consumed_at_ms.is_some() {
                return Err(StoreError::AlreadyConsumed);
            }
            if at_ms >= record.expires_at_ms {
                return Err(StoreError::Expired);
            }
            record.consumed_at_ms = Some(at_ms);
            update_permit(transaction, &record)?;
            Ok(record)
        })
    }
}

fn configure(connection: &Connection, key: &StoreKey) -> Result<(), StoreError> {
    connection
        .key(DEFAULT_NAME, key.as_bytes(), false)
        .map_err(map_db)?;
    let cipher_version: String = connection
        .query_row("PRAGMA cipher_version", [], |row| row.get(0))
        .map_err(map_db)?;
    if cipher_version.trim().is_empty() {
        return Err(StoreError::Other(
            "this build does not provide SQLCipher".into(),
        ));
    }
    // Force a read before migrations so a wrong or missing key fails here.
    connection
        .query_row("SELECT count(*) FROM sqlite_master", [], |row| {
            row.get::<_, i64>(0)
        })
        .map_err(map_db)?;
    connection
        .execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA secure_delete = ON;
             PRAGMA temp_store = MEMORY;",
        )
        .map_err(map_db)?;
    Ok(())
}

fn migrate(connection: &mut Connection) -> Result<(), StoreError> {
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS agent_schema (
                 version      INTEGER PRIMARY KEY,
                 applied_at_ms INTEGER NOT NULL
             );",
        )
        .map_err(map_db)?;
    let version: i64 = connection
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM agent_schema",
            [],
            |row| row.get(0),
        )
        .map_err(map_db)?;
    if version > SCHEMA_VERSION {
        return Err(StoreError::Other(format!(
            "the agent database schema is newer ({version}) than this build"
        )));
    }
    if version < SCHEMA_VERSION {
        let transaction = connection.transaction().map_err(map_db)?;
        transaction.execute_batch(SCHEMA_V1).map_err(map_db)?;
        transaction
            .execute(
                "INSERT INTO agent_schema(version, applied_at_ms) VALUES (?1, ?2)",
                params![SCHEMA_VERSION, now_ms()],
            )
            .map_err(map_db)?;
        transaction.commit().map_err(map_db)?;
    }
    Ok(())
}

fn ensure_thread(
    transaction: &Transaction<'_>,
    thread: &ThreadId,
    at_ms: TimestampMs,
) -> Result<(), StoreError> {
    transaction
        .execute(
            "INSERT OR IGNORE INTO agent_threads(thread, created_at_ms) VALUES (?1, ?2)",
            params![thread.as_str(), at_ms],
        )
        .map_err(map_db)?;
    Ok(())
}

fn load_run(transaction: &Transaction<'_>, run: &RunId) -> Result<RunState, StoreError> {
    transaction
        .query_row(
            "SELECT body_json FROM agent_runs WHERE run = ?1",
            [run.as_str()],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(map_db)?
        .ok_or(StoreError::RunNotFound)
        .and_then(|json| decode(&json))
}

fn update_run(transaction: &Transaction<'_>, state: &RunState) -> Result<(), StoreError> {
    transaction
        .execute(
            "UPDATE agent_runs SET body_json = ?1 WHERE run = ?2",
            params![encode(state)?, state.run.as_str()],
        )
        .map_err(map_db)?;
    Ok(())
}

fn load_approval(
    transaction: &Transaction<'_>,
    id: &ApprovalId,
) -> Result<PendingApproval, StoreError> {
    load_approval_optional(transaction, id)?.ok_or(StoreError::ApprovalNotFound)
}

fn load_approval_optional(
    connection: &Connection,
    id: &ApprovalId,
) -> Result<Option<PendingApproval>, StoreError> {
    connection
        .query_row(
            "SELECT body_json FROM agent_approvals WHERE id = ?1",
            [id.as_str()],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(map_db)?
        .map(|json| decode(&json))
        .transpose()
}

fn insert_approval(
    transaction: &Transaction<'_>,
    pending: &PendingApproval,
) -> Result<(), StoreError> {
    transaction
        .execute(
            "INSERT INTO agent_approvals(
                 id, thread, run, call_id, input_hash, state,
                 requested_at_ms, expires_at_ms, body_json
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                pending.id.as_str(),
                pending.thread.as_str(),
                pending.run.as_str(),
                pending.call.id.as_str(),
                pending.input_hash,
                state_label(&pending.state),
                pending.requested_at_ms,
                pending.expires_at_ms,
                encode(pending)?,
            ],
        )
        .map_err(map_db)?;
    Ok(())
}

fn update_approval(
    transaction: &Transaction<'_>,
    pending: &PendingApproval,
) -> Result<(), StoreError> {
    transaction
        .execute(
            "UPDATE agent_approvals SET state = ?1, body_json = ?2 WHERE id = ?3",
            params![
                state_label(&pending.state),
                encode(pending)?,
                pending.id.as_str()
            ],
        )
        .map_err(map_db)?;
    Ok(())
}

fn resolve_approval(
    transaction: &Transaction<'_>,
    id: &ApprovalId,
    state: ApprovalState,
    _at_ms: TimestampMs,
) -> Result<(), StoreError> {
    let mut pending = load_approval(transaction, id)?;
    if pending.state == state {
        return Ok(());
    }
    if !pending.state.is_pending() {
        return Err(StoreError::AlreadyResolved);
    }
    pending.state = state;
    update_approval(transaction, &pending)
}

fn list_pending_approvals(
    connection: &Connection,
    thread: &ThreadId,
) -> Result<Vec<PendingApproval>, StoreError> {
    let mut statement = connection
        .prepare(
            "SELECT body_json FROM agent_approvals \
             WHERE thread = ?1 AND state = 'pending' ORDER BY requested_at_ms ASC",
        )
        .map_err(map_db)?;
    let rows = statement
        .query_map([thread.as_str()], |row| row.get::<_, String>(0))
        .map_err(map_db)?;
    let mut pending = Vec::new();
    for row in rows {
        pending.push(decode(&row.map_err(map_db)?)?);
    }
    Ok(pending)
}

fn load_permit(transaction: &Transaction<'_>, id: &PermitId) -> Result<PermitRecord, StoreError> {
    load_permit_optional(transaction, id)?.ok_or(StoreError::PermitNotFound)
}

fn load_permit_optional(
    connection: &Connection,
    id: &PermitId,
) -> Result<Option<PermitRecord>, StoreError> {
    connection
        .query_row(
            "SELECT body_json FROM agent_permits WHERE id = ?1",
            [id.as_str()],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(map_db)?
        .map(|json| decode(&json))
        .transpose()
}

fn insert_permit(transaction: &Transaction<'_>, record: &PermitRecord) -> Result<(), StoreError> {
    transaction
        .execute(
            "INSERT INTO agent_permits(
                 id, approval_id, thread, input_hash, expires_at_ms,
                 consumed_at_ms, revoked_at_ms, body_json
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                record.id.as_str(),
                record.approval_id.as_str(),
                record.thread.as_str(),
                record.input_hash,
                record.expires_at_ms,
                record.consumed_at_ms,
                record.revoked_at_ms,
                encode(record)?,
            ],
        )
        .map_err(map_db)?;
    Ok(())
}

fn update_permit(transaction: &Transaction<'_>, record: &PermitRecord) -> Result<(), StoreError> {
    transaction
        .execute(
            "UPDATE agent_permits SET consumed_at_ms = ?1, revoked_at_ms = ?2, body_json = ?3 \
             WHERE id = ?4",
            params![
                record.consumed_at_ms,
                record.revoked_at_ms,
                encode(record)?,
                record.id.as_str()
            ],
        )
        .map_err(map_db)?;
    Ok(())
}

fn same_pending(left: &PendingApproval, right: &PendingApproval) -> bool {
    left.id == right.id
        && left.thread == right.thread
        && left.run == right.run
        && left.call == right.call
        && left.input_hash == right.input_hash
        && left.review == right.review
        && left.state == right.state
        && left.expires_at_ms == right.expires_at_ms
}

fn state_label(state: &ApprovalState) -> &'static str {
    match state {
        ApprovalState::Pending => "pending",
        ApprovalState::Approved { .. } => "approved",
        ApprovalState::Denied { .. } => "denied",
        ApprovalState::Expired => "expired",
        ApprovalState::Cancelled => "cancelled",
    }
}

fn encode<T: Serialize>(value: &T) -> Result<String, StoreError> {
    serde_json::to_string(value).map_err(|error| StoreError::Other(error.to_string()))
}

fn decode<T: DeserializeOwned>(json: &str) -> Result<T, StoreError> {
    serde_json::from_str(json).map_err(|error| StoreError::Other(error.to_string()))
}

fn now_ms() -> TimestampMs {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as TimestampMs)
        .unwrap_or(0)
}

fn map_db(error: rusqlite::Error) -> StoreError {
    match &error {
        rusqlite::Error::SqliteFailure(code, _)
            if code.code == rusqlite::ErrorCode::NotADatabase =>
        {
            StoreError::Io(
                "the SQLCipher key is wrong or the file is not an encrypted database".into(),
            )
        }
        rusqlite::Error::SqliteFailure(code, _)
            if code.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            StoreError::Conflict(error.to_string())
        }
        _ => StoreError::Io(error.to_string()),
    }
}
