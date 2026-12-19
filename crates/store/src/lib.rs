//! Local persistence for Mail Agent.
//!
//! One [`Store`] owns one encrypted SQLCipher database for one account. It
//! provides four things:
//!
//! - versioned schema migrations and typed folder/item/body/attachment records;
//! - an FTS5 index over subject, participants, body text and attachment names,
//!   with the same Persian normalization applied at index and query time;
//! - transactional sync cursors and sync batches, so a batch of changes and its
//!   next EWS sync state commit or roll back together;
//! - a durable outbox and conflict table for writes that must survive restarts.
//!
//! SQLCipher is opened through `rusqlite` with the pinned
//! `bundled-sqlcipher-vendored-openssl` feature. The caller obtains the key from
//! the OS keychain and wraps it in [`StoreKey`]; this crate never stores the key
//! in the database and redacts it from `Debug` output.
//!
//! The public domain records use `serde` with `snake_case` field names so they
//! can cross the store/sync/agent boundaries without a second hand-written
//! conversion layer. See `INTERFACE.md` for the integration contract.
//!
//! [`Store`] is `Send + Sync`: one `rusqlite` connection is serialized behind a
//! mutex. Long-running callers should keep one store per account rather than
//! opening the same file from several processes.

#![forbid(unsafe_code)]

mod error;
mod intel;
mod key;
mod migrations;
mod model;
mod normalize;
mod outbox;
mod search;
mod store;
mod sync;

pub use error::{StoreError, StoreResult};
pub use intel::{
    CategoryMeta, NewTriageFeedback, TriageActionEntry, TriageCategoryEntry, TriageFeedbackRecord,
    TriageQueueEntry, TriageResultRecord, TriageUsageRecord,
};
pub use key::StoreKey;
pub use model::{
    AttachmentRecord, FolderRecord, ItemRecord, MeetingIdentity, MessageBody, Participant,
};
pub use normalize::{fts_expression, normalize_for_search};
pub use outbox::{
    ConflictDraft, ConflictRecord, ConflictResolution, ConflictStatus, EnqueueOutcome, OutboxDraft,
    OutboxEntry, OutboxStatus,
};
pub use search::{SearchHit, SearchQuery, SearchResult};
pub use store::{MAX_CONVERSATION_ITEMS, Store};

/// Current on-disk body schema. A cached body with a lower version is fetched
/// again instead of being shown with missing reader fields.
///
/// Version 5 marks bodies rebuilt with the sanitizer's nesting and size limits,
/// including the `simplified` flag.
pub const CURRENT_BODY_VERSION: i64 = 5;
pub use sync::{NewMailRef, SyncBatch, SyncChange, SyncCursor, SyncOutcome, SyncScope};

use std::time::{SystemTime, UNIX_EPOCH};

/// Current UNIX time in milliseconds.
///
/// All timestamps in this crate are milliseconds since the UNIX epoch. Callers
/// pass the time into mutating outbox/conflict methods so retry timing is
/// explicit and tests are deterministic.
pub fn now_millis() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_millis().min(i64::MAX as u128) as i64,
        Err(_) => 0,
    }
}
