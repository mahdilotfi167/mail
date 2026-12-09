use std::path::PathBuf;

use thiserror::Error;

/// Errors returned by the store.
///
/// Database errors remain visible through [`StoreError::Sqlite`]; the sync,
/// outbox and conflict variants are intentionally small and stable so callers
/// can map them to user-visible retry, re-sync or conflict workflows.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("store mutex was poisoned")]
    LockPoisoned,

    #[error("the store key is empty")]
    EmptyKey,

    #[error("database path is not a file path: {0}")]
    InvalidPath(PathBuf),

    #[error("sync cursor conflict for {scope}: expected {expected:?}, found {found:?}")]
    SyncCursorConflict {
        scope: String,
        expected: Option<String>,
        found: Option<String>,
    },

    #[error("invalid sync batch: {0}")]
    InvalidSyncBatch(String),

    #[error("outbox entry {0} was not found")]
    OutboxNotFound(String),

    #[error("conflict {0} was not found")]
    ConflictNotFound(String),

    #[error("outbox entry {id} cannot move from {from} to {to}")]
    InvalidOutboxTransition {
        id: String,
        from: String,
        to: String,
    },

    #[error("invalid {kind} state in the database: {value}")]
    InvalidState { kind: &'static str, value: String },
}

pub type StoreResult<T> = Result<T, StoreError>;
