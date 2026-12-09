//! Incremental Exchange → local-store synchronization.
//!
//! The engine drives the two standard EWS synchronization operations and keeps
//! the corresponding cursors in [`mail_agent_store`]:
//!
//! * [`SyncEngine::sync_hierarchy`] uses `SyncFolderHierarchy` and the
//!   [`SyncScope::Hierarchy`] cursor.
//! * [`SyncEngine::sync_folder`] uses `SyncFolderItems` and one
//!   [`SyncScope::Folder`] cursor per Exchange folder id.
//!
//! Every EWS page is applied with [`Store::apply_sync_batch`], so the rows and
//! the next cursor become visible together or not at all. The cursor read before
//! the request is passed back as `expected_state`; if another worker advanced it
//! meanwhile the store returns a conflict instead of silently overwriting newer
//! state.
//!
//! First sync is simply the `None` cursor case: `SyncState` is omitted, Exchange
//! enumerates the current scope and the first returned state is stored with that
//! page.
//!
//! `ErrorInvalidSyncStateData` means the server no longer accepts the persisted
//! state (for example after a mailbox move or a server-side expiry). This engine
//! clears *only* that cursor, restarts once from no state, and marks the summary
//! with [`SyncSummary::restarted_from_invalid_state`]. The restart is a full
//! enumeration and is idempotent because item/folder rows are upserted by id.
//!
//! Item bodies are deliberately **not** part of synchronization. Headers stay
//! small; [`SyncEngine::fetch_body`] and [`SyncEngine::ensure_body`] fetch one
//! body on demand, sanitize it, and store it separately.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use mail_agent_ews::{
    BodyType, EwsClient, Folder, FolderChange, FolderChangeKind, FolderId, FolderRef, Item,
    ItemBody, ItemId, ItemShape, MailError, Mailbox, SyncItemsResult, Traversal,
};
use mail_agent_store::{
    FolderRecord, ItemRecord, MessageBody, Participant, Store, StoreError, SyncBatch, SyncChange,
    SyncOutcome, SyncScope, now_millis,
};
use serde::{Deserialize, Serialize};

/// The EWS response code that invalidates a persisted sync cursor.
const INVALID_SYNC_STATE: &str = "ErrorInvalidSyncStateData";

/// Defensive bound against a server that keeps returning pages forever.
const MAX_PAGES: u32 = 10_000;

/// A borrowed synchronization session over one EWS account and its store.
///
/// The client and store stay owned by the caller (the app runtime keeps them in
/// its mailbox state). Create an engine for the duration of a sync request:
///
/// ```ignore
/// let mut sync = SyncEngine::new(&mut mailbox.client, &mailbox.store);
/// let hierarchy = sync.sync_hierarchy().await?;
/// let inbox = sync.sync_folder(&inbox_id).await?;
/// ```
pub struct SyncEngine<'a> {
    client: &'a mut EwsClient,
    store: &'a Store,
}

impl<'a> SyncEngine<'a> {
    pub fn new(client: &'a mut EwsClient, store: &'a Store) -> Self {
        Self { client, store }
    }

    pub fn client(&self) -> &EwsClient {
        self.client
    }

    pub fn client_mut(&mut self) -> &mut EwsClient {
        self.client
    }

    pub fn store(&self) -> &Store {
        self.store
    }

    // -----------------------------------------------------------------
    // Folder hierarchy
    // -----------------------------------------------------------------

    /// Synchronize every pending folder-hierarchy page.
    ///
    /// Each page is committed with its next state before the next request is
    /// made. A failure leaves the previous page's cursor intact; the caller can
    /// retry and EWS continues from that page.
    pub async fn sync_hierarchy(&mut self) -> Result<SyncSummary, SyncError> {
        let scope = SyncScope::Hierarchy;
        let mut summary = SyncSummary::new(scope.clone());
        let mut expected = self.expected_state(&scope)?;

        loop {
            let used = expected.clone();
            let delta = match self.client.sync_folder_hierarchy(used.as_deref()).await {
                Ok(delta) => delta,
                Err(error) if is_invalid_sync_state(&error) && used.is_some() => {
                    self.reset_cursor(&scope, used.as_deref())?;
                    summary.restarted_from_invalid_state = true;
                    expected = None;
                    continue;
                }
                Err(error) => return Err(error.into()),
            };

            summary.pages += 1;
            if summary.pages > MAX_PAGES {
                return Err(SyncError::Stalled {
                    scope: scope.label(),
                    state: used.unwrap_or_default(),
                });
            }

            let now = now_millis();
            let mut changes = Vec::with_capacity(delta.changes.len());
            for change in delta.changes {
                changes.push(self.folder_change(change, now)?);
            }

            let next_state = delta.sync_state;
            let batch = SyncBatch {
                scope: scope.clone(),
                expected_state: used.clone(),
                next_state: next_state.clone(),
                changes,
            };
            summary.absorb(self.store.apply_sync_batch(&batch)?);

            if !delta.includes_last_item_in_range && used.as_deref() == Some(next_state.as_str()) {
                return Err(SyncError::Stalled {
                    scope: scope.label(),
                    state: next_state,
                });
            }

            summary.next_state = next_state.clone();
            expected = Some(next_state);
            if delta.includes_last_item_in_range {
                break;
            }
        }

        Ok(summary)
    }

    // -----------------------------------------------------------------
    // Per-folder item deltas
    // -----------------------------------------------------------------

    /// Synchronize every pending item delta for one Exchange folder id.
    ///
    /// The cursor scope uses the canonical Exchange folder id, so callers that
    /// resolve a distinguished folder first (for example `inbox`) and callers
    /// that already hold the id share the same cursor.
    pub async fn sync_folder(&mut self, folder_id: &str) -> Result<SyncSummary, SyncError> {
        let folder_id = folder_id.trim();
        if folder_id.is_empty() {
            return Err(SyncError::InvalidFolderId);
        }

        let scope = SyncScope::folder(folder_id);
        let folder = self.store.get_folder(folder_id)?;
        let is_drafts = is_drafts_folder(folder.as_ref(), folder_id);
        let mut summary = SyncSummary::new(scope.clone());
        let mut expected = self.expected_state(&scope)?;

        loop {
            let used = expected.clone();
            let id = FolderId::new(folder_id);
            let delta = match self
                .client
                .sync_folder_items(FolderRef::id(&id), used.as_deref())
                .await
            {
                Ok(delta) => delta,
                Err(error) if is_invalid_sync_state(&error) && used.is_some() => {
                    self.reset_cursor(&scope, used.as_deref())?;
                    summary.restarted_from_invalid_state = true;
                    expected = None;
                    continue;
                }
                Err(error) => return Err(error.into()),
            };

            summary.pages += 1;
            if summary.pages > MAX_PAGES {
                return Err(SyncError::Stalled {
                    scope: scope.label(),
                    state: used.unwrap_or_default(),
                });
            }

            let changes = self.item_changes(folder_id, is_drafts, &delta)?;
            let next_state = delta.sync_state;
            let batch = SyncBatch {
                scope: scope.clone(),
                expected_state: used.clone(),
                next_state: next_state.clone(),
                changes,
            };
            summary.absorb(self.store.apply_sync_batch(&batch)?);

            if !delta.includes_last_item_in_range && used.as_deref() == Some(next_state.as_str()) {
                return Err(SyncError::Stalled {
                    scope: scope.label(),
                    state: next_state,
                });
            }

            summary.next_state = next_state.clone();
            expected = Some(next_state);
            if delta.includes_last_item_in_range {
                break;
            }
        }

        Ok(summary)
    }

    /// Resolve a distinguished folder through EWS, cache its row, then sync its
    /// items. Useful for first sync before a hierarchy has been discovered.
    pub async fn sync_distinguished_folder(
        &mut self,
        distinguished: &str,
    ) -> Result<SyncSummary, SyncError> {
        let folder = self
            .client
            .get_folder(FolderRef::distinguished(distinguished))
            .await?;
        let record = folder_record(&folder, None, now_millis());
        self.store.upsert_folder(&record)?;
        self.sync_folder(folder.id.as_str()).await
    }

    /// Synchronize the hierarchy, then every live folder currently in the
    /// store. Item failures are reported per folder so one bad folder does not
    /// hide progress in the others. A hierarchy failure stops the operation.
    ///
    /// On the first sync the folder tree is also enumerated with `FindFolder`.
    /// Real Exchange includes every existing folder in the initial hierarchy
    /// response, but the synthetic mock seeds most folders without journal
    /// entries; discovery keeps first sync complete on both without changing
    /// the incremental path.
    pub async fn sync_all(&mut self) -> Result<SyncAllSummary, SyncError> {
        let first_sync = self.store.get_sync_cursor(&SyncScope::Hierarchy)?.is_none();
        let hierarchy = self.sync_hierarchy().await?;
        if first_sync {
            self.discover_folders().await?;
        }

        let folder_ids: Vec<String> = self
            .store
            .list_folders()?
            .into_iter()
            .map(|folder| folder.id)
            .collect();

        let mut folders = Vec::with_capacity(folder_ids.len());
        for folder_id in folder_ids {
            let result = self.sync_folder(&folder_id).await;
            folders.push(FolderSyncReport { folder_id, result });
        }

        Ok(SyncAllSummary { hierarchy, folders })
    }

    /// Enumerate the folder tree below the message root and cache the rows.
    ///
    /// This is only used for first sync. It also covers servers whose initial
    /// `SyncFolderHierarchy` response does not include folders created before
    /// the sync journal began.
    async fn discover_folders(&mut self) -> Result<u32, SyncError> {
        let folders = self
            .client
            .find_folders(FolderRef::distinguished("msgfolderroot"), Traversal::Deep)
            .await?;
        let now = now_millis();
        let mut records = Vec::with_capacity(folders.len());
        for folder in folders {
            let existing = self.store.get_folder(folder.id.as_str())?;
            records.push(folder_record(&folder, existing.as_ref(), now));
        }
        let count = records.len() as u32;
        self.store.upsert_folders(&records)?;
        Ok(count)
    }

    // -----------------------------------------------------------------
    // Bodies on demand
    // -----------------------------------------------------------------

    /// Fetch and sanitize one body, always going to Exchange.
    ///
    /// Returns `Ok(None)` when the item no longer exists or has no body. The
    /// body is stored in `bodies`, separate from the synced header row.
    pub async fn fetch_body(&mut self, item_id: &str) -> Result<Option<MessageBody>, SyncError> {
        let item = self
            .client
            .get_item(
                &ItemId::new(item_id),
                ItemShape::all_properties().html_body(),
            )
            .await?;
        let Some(item) = item else {
            return Ok(None);
        };
        let Some(body) = item.body else {
            return Ok(None);
        };

        let body = sanitized_body(item_id, body);
        self.store.put_body(&body)?;
        Ok(Some(body))
    }

    /// Return the cached body, or fetch it once when missing.
    pub async fn ensure_body(&mut self, item_id: &str) -> Result<Option<MessageBody>, SyncError> {
        if let Some(body) = self.store.get_body(item_id)? {
            return Ok(Some(body));
        }
        self.fetch_body(item_id).await
    }

    // -----------------------------------------------------------------
    // Conversion
    // -----------------------------------------------------------------

    fn expected_state(&self, scope: &SyncScope) -> Result<Option<String>, StoreError> {
        Ok(self
            .store
            .get_sync_cursor(scope)?
            .map(|cursor| cursor.state))
    }

    /// Drop a cursor only if it still holds the state used for the failed
    /// request. A different state means another worker won the race and we must
    /// not delete its progress.
    fn reset_cursor(&self, scope: &SyncScope, used: Option<&str>) -> Result<(), SyncError> {
        let current = self.store.get_sync_cursor(scope)?;
        let current_state = current.as_ref().map(|cursor| cursor.state.as_str());
        if current_state != used {
            return Err(SyncError::CursorConflict {
                scope: scope.label(),
                expected: used.map(str::to_owned),
                found: current.map(|cursor| cursor.state),
            });
        }
        self.store.clear_sync_cursor(scope)?;
        Ok(())
    }

    fn folder_change(&self, change: FolderChange, now: i64) -> Result<SyncChange, StoreError> {
        match change.kind {
            FolderChangeKind::Delete => Ok(SyncChange::FolderDeleted {
                folder_id: change.folder.id.0,
            }),
            FolderChangeKind::Create | FolderChangeKind::Update => {
                let existing = self.store.get_folder(change.folder.id.as_str())?;
                Ok(SyncChange::FolderUpserted {
                    folder: folder_record(&change.folder, existing.as_ref(), now),
                })
            }
        }
    }

    /// Turn one `SyncFolderItems` page into atomic store changes.
    ///
    /// Read-flag changes are merged into the upserted header instead of writing
    /// a blank row. A delete for an item that already moved to another folder is
    /// skipped; the destination folder's own delta creates it there.
    fn item_changes(
        &self,
        folder_id: &str,
        is_drafts: bool,
        delta: &SyncItemsResult,
    ) -> Result<Vec<SyncChange>, SyncError> {
        let mut records: Vec<ItemRecord> = Vec::with_capacity(delta.items.len());
        let mut positions: HashMap<String, usize> = HashMap::new();

        for item in &delta.items {
            let record = item_record(item, folder_id, is_drafts);
            match positions.get(&record.id) {
                Some(&index) => records[index] = record,
                None => {
                    positions.insert(record.id.clone(), records.len());
                    records.push(record);
                }
            }
        }

        for change in &delta.read_flag_changes {
            if let Some(&index) = positions.get(&change.id.id) {
                records[index].is_read = change.is_read;
                continue;
            }
            let Some(mut existing) = self.store.get_item(&change.id.id)? else {
                // The header has not been synced yet; a later page will carry it.
                continue;
            };
            existing.is_read = change.is_read;
            positions.insert(existing.id.clone(), records.len());
            records.push(existing);
        }

        let mut changes = Vec::with_capacity(records.len() + delta.deleted_ids.len());
        for record in records {
            changes.push(SyncChange::ItemUpserted { item: record });
        }

        for id in &delta.deleted_ids {
            if positions.contains_key(&id.id) {
                // An upsert in the same page is newer than the delete.
                continue;
            }
            if let Some(existing) = self.store.get_item(&id.id)?
                && existing.folder_id != folder_id
            {
                // The item moved out of this folder; do not delete the copy in
                // its new folder.
                continue;
            }
            changes.push(SyncChange::ItemDeleted {
                item_id: id.id.clone(),
            });
        }

        Ok(changes)
    }
}

/// Counts from one complete scope sync (all EWS pages).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncSummary {
    pub scope: SyncScope,
    pub pages: u32,
    pub upserted_items: u32,
    pub deleted_items: u32,
    pub upserted_folders: u32,
    pub deleted_folders: u32,
    /// Last cursor value committed for the scope.
    pub next_state: String,
    /// True when `ErrorInvalidSyncStateData` forced a clean restart.
    pub restarted_from_invalid_state: bool,
}

impl SyncSummary {
    fn new(scope: SyncScope) -> Self {
        Self {
            scope,
            pages: 0,
            upserted_items: 0,
            deleted_items: 0,
            upserted_folders: 0,
            deleted_folders: 0,
            next_state: String::new(),
            restarted_from_invalid_state: false,
        }
    }

    fn absorb(&mut self, outcome: SyncOutcome) {
        self.upserted_items += outcome.upserted_items;
        self.deleted_items += outcome.deleted_items;
        self.upserted_folders += outcome.upserted_folders;
        self.deleted_folders += outcome.deleted_folders;
    }

    pub fn total_changes(&self) -> u32 {
        self.upserted_items + self.deleted_items + self.upserted_folders + self.deleted_folders
    }
}

/// One folder's result inside [`SyncAllSummary`].
#[derive(Debug)]
pub struct FolderSyncReport {
    pub folder_id: String,
    pub result: Result<SyncSummary, SyncError>,
}

/// Hierarchy summary plus one item summary per cached folder.
#[derive(Debug)]
pub struct SyncAllSummary {
    pub hierarchy: SyncSummary,
    pub folders: Vec<FolderSyncReport>,
}

impl SyncAllSummary {
    /// Folders whose item sync failed, for retry UI or logging.
    pub fn failures(&self) -> impl Iterator<Item = (&str, &SyncError)> {
        self.folders.iter().filter_map(|report| {
            report
                .result
                .as_ref()
                .err()
                .map(|error| (report.folder_id.as_str(), error))
        })
    }
}

/// Errors surfaced by [`SyncEngine`].
#[derive(Debug)]
pub enum SyncError {
    Ews(MailError),
    Store(StoreError),
    /// Another writer advanced the cursor between our read and our write.
    CursorConflict {
        scope: String,
        expected: Option<String>,
        found: Option<String>,
    },
    /// The server asked for another page but did not advance its sync state.
    Stalled {
        scope: String,
        state: String,
    },
    InvalidFolderId,
}

impl SyncError {
    fn from_store(error: StoreError) -> Self {
        match error {
            StoreError::SyncCursorConflict {
                scope,
                expected,
                found,
            } => Self::CursorConflict {
                scope,
                expected,
                found,
            },
            other => Self::Store(other),
        }
    }
}

impl From<MailError> for SyncError {
    fn from(error: MailError) -> Self {
        Self::Ews(error)
    }
}

impl From<StoreError> for SyncError {
    fn from(error: StoreError) -> Self {
        Self::from_store(error)
    }
}

impl fmt::Display for SyncError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ews(error) => write!(formatter, "EWS sync failed: {error}"),
            Self::Store(error) => write!(formatter, "local store failed: {error}"),
            Self::CursorConflict {
                scope,
                expected,
                found,
            } => write!(
                formatter,
                "sync cursor conflict for {scope}: expected {expected:?}, found {found:?}"
            ),
            Self::Stalled { scope, state } => write!(
                formatter,
                "sync for {scope} did not advance past state {state:?}"
            ),
            Self::InvalidFolderId => formatter.write_str("the folder id is empty"),
        }
    }
}

impl Error for SyncError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Ews(error) => Some(error),
            Self::Store(error) => Some(error),
            _ => None,
        }
    }
}

fn is_invalid_sync_state(error: &MailError) -> bool {
    error.ews_code() == Some(INVALID_SYNC_STATE)
}

fn is_drafts_folder(folder: Option<&FolderRecord>, folder_id: &str) -> bool {
    folder
        .map(|folder| {
            folder.display_name.eq_ignore_ascii_case("drafts")
                || folder.display_name.eq_ignore_ascii_case("draft")
        })
        .unwrap_or(false)
        || folder_id.eq_ignore_ascii_case("drafts")
}

fn folder_record(folder: &Folder, existing: Option<&FolderRecord>, now: i64) -> FolderRecord {
    FolderRecord {
        id: folder.id.0.clone(),
        parent_id: folder.parent_id.as_ref().map(|id| id.0.clone()),
        display_name: folder.display_name.clone().unwrap_or_default(),
        folder_class: folder.folder_class.clone(),
        change_key: existing.and_then(|folder| folder.change_key.clone()),
        unread_count: folder.unread_count.map(i64::from).unwrap_or(0),
        total_count: folder.total_count.map(i64::from).unwrap_or(0),
        last_synced_at: Some(now),
        is_deleted: false,
        sort_order: existing.map(|folder| folder.sort_order).unwrap_or(0),
    }
}

fn item_record(item: &Item, folder_id: &str, is_drafts: bool) -> ItemRecord {
    ItemRecord {
        id: item.id.id.clone(),
        folder_id: folder_id.to_owned(),
        conversation_id: item.conversation_id.clone(),
        subject: item.subject.clone().unwrap_or_default(),
        sender: item.from.as_ref().map(participant),
        to: participants(&item.to),
        cc: participants(&item.cc),
        bcc: participants(&item.bcc),
        received_at: item.received_at.as_deref().and_then(parse_ews_timestamp),
        sent_at: item.sent_at.as_deref().and_then(parse_ews_timestamp),
        is_read: item.is_read.unwrap_or(false),
        is_draft: is_drafts,
        has_attachments: item.has_attachments.unwrap_or(false),
        importance: item.importance.clone(),
        categories: item.categories.clone(),
        change_key: item.id.change_key.as_ref().map(|key| key.0.clone()),
        preview: item.body_preview.clone(),
        size_bytes: None,
    }
}

fn participants(mailboxes: &[Mailbox]) -> Vec<Participant> {
    mailboxes.iter().map(participant).collect()
}

fn participant(mailbox: &Mailbox) -> Participant {
    Participant {
        name: mailbox.name.clone(),
        address: mailbox.address.clone().unwrap_or_default(),
    }
}

/// Fetch one body, sanitize it, and keep HTML and plain text separate.
fn sanitized_body(item_id: &str, body: ItemBody) -> MessageBody {
    let (html, text) = match body.kind {
        BodyType::Html => {
            let sanitized = mail_agent_sanitize::sanitize(&body.value);
            (
                (!sanitized.html.is_empty()).then_some(sanitized.html),
                (!sanitized.text.is_empty()).then_some(sanitized.text),
            )
        }
        BodyType::Text => {
            let text = mail_agent_sanitize::sanitize_text(&body.value);
            (None, (!text.is_empty()).then_some(text))
        }
    };
    MessageBody {
        item_id: item_id.to_owned(),
        html,
        text,
        fetched_at: now_millis(),
    }
}

/// Parse the ISO-8601 timestamps Exchange returns (`2026-12-08T09:30:00Z`,
/// optional fractional seconds and numeric offsets) into UNIX milliseconds.
fn parse_ews_timestamp(value: &str) -> Option<i64> {
    let value = value.trim();
    let (date, time) = value.split_once('T')?;

    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: u32 = date_parts.next()?.parse().ok()?;
    let day: u32 = date_parts.next()?.parse().ok()?;
    if date_parts.next().is_some()
        || !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year, month)
    {
        return None;
    }

    let (clock, offset_seconds) = split_offset(time)?;
    let mut clock_parts = clock.split(':');
    let hour: i64 = clock_parts.next()?.parse().ok()?;
    let minute: i64 = clock_parts.next()?.parse().ok()?;
    let seconds_field = clock_parts.next()?;
    if clock_parts.next().is_some() {
        return None;
    }
    let seconds: i64 = seconds_field
        .split_once('.')
        .map_or(seconds_field, |(whole, _)| whole)
        .parse()
        .ok()?;
    if hour > 23 || minute > 59 || seconds > 59 {
        return None;
    }

    let days = days_from_civil(year, month, day);
    days.checked_mul(86_400)?
        .checked_add(hour * 3_600 + minute * 60 + seconds)?
        .checked_sub(offset_seconds)?
        .checked_mul(1_000)
}

fn split_offset(time: &str) -> Option<(&str, i64)> {
    if let Some(clock) = time.strip_suffix('Z').or_else(|| time.strip_suffix('z')) {
        return Some((clock, 0));
    }
    let index = time.rfind(['+', '-'])?;
    let (clock, offset) = time.split_at(index);
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    let (hours, minutes) = offset[1..].split_once(':')?;
    let hours: i64 = hours.parse().ok()?;
    let minutes: i64 = minutes.parse().ok()?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some((clock, sign * (hours * 3_600 + minutes * 60)))
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Days since 1970-01-01 for a proleptic Gregorian date.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let shifted_month = (month as i64 + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use mail_agent_ews::{
        Auth, DeleteMode, EwsClientConfig, FolderRef, ItemChange, ItemId, ItemKind, ProxyMode,
    };
    use mail_agent_store::{Store, StoreKey};
    use mock_exchange::{MockConfig, MockServer};

    fn store() -> Store {
        Store::open_in_memory(&StoreKey::from_passphrase("app-runtime-sync-test-key"))
            .expect("open in-memory store")
    }

    async fn engine() -> (MockServer, EwsClient, Store) {
        let server = MockServer::start(MockConfig::basic("mock", "mock"))
            .await
            .expect("start mock exchange");
        let mut config =
            EwsClientConfig::new(server.endpoint().clone(), Auth::basic("mock", "mock"));
        config.proxy = ProxyMode::None;
        let client = EwsClient::new(config).expect("ews client");
        (server, client, store())
    }

    #[tokio::test]
    async fn first_sync_persists_cursor_and_leaves_bodies_for_later() {
        let (_server, mut client, store) = engine().await;
        let scope = SyncScope::folder("inbox");
        assert!(store.get_sync_cursor(&scope).expect("cursor").is_none());

        let summary = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_distinguished_folder("inbox")
                .await
                .expect("first sync")
        };

        assert_eq!(summary.pages, 1);
        assert_eq!(summary.upserted_items, 3);
        assert_eq!(summary.upserted_folders, 0);
        assert!(!summary.restarted_from_invalid_state);
        assert!(!summary.next_state.is_empty());
        assert_eq!(
            store
                .get_sync_cursor(&scope)
                .expect("cursor")
                .expect("persisted")
                .state,
            summary.next_state
        );

        let folder = store.get_folder("inbox").expect("folder").expect("row");
        assert_eq!(folder.display_name, "Inbox");
        assert!(folder.last_synced_at.is_some());

        let items = store
            .list_items_in_folder("inbox", 50, 0)
            .expect("inbox items");
        assert_eq!(items.len(), 3);
        let item = items
            .iter()
            .find(|item| item.subject == "جلسه تیمی فردا")
            .expect("persian item");
        assert_eq!(
            item.sender.as_ref().expect("sender").address,
            "sara@example.test"
        );
        assert!(item.received_at.expect("received at") > 0);
        assert!(!item.is_draft);

        // A second sync with the persisted cursor is stable and does not
        // re-download headers.
        let second = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_folder("inbox").await.expect("second sync")
        };
        assert_eq!(second.pages, 1);
        assert_eq!(second.upserted_items, 0);
        assert_eq!(second.next_state, summary.next_state);

        // Sync never fetched bodies.
        for item in &items {
            assert!(store.get_body(&item.id).expect("body lookup").is_none());
        }

        let body = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.fetch_body(&item.id).await.expect("fetch body")
        }
        .expect("body");
        assert!(body.html.as_deref().expect("html").contains("جلسه"));
        assert!(body.text.as_deref().expect("text").contains("جلسه"));
        assert_eq!(
            store
                .get_sync_cursor(&scope)
                .expect("cursor")
                .expect("persisted")
                .state,
            second.next_state,
            "body fetch must not move the item cursor"
        );

        let cached = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.ensure_body(&item.id).await.expect("cached body")
        }
        .expect("cached body");
        assert_eq!(cached, body);
    }

    #[tokio::test]
    async fn first_sync_all_discovers_folders_and_populates_inbox() {
        let (_server, mut client, store) = engine().await;
        let report = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_all().await.expect("account sync")
        };

        assert!(store.get_folder("inbox").expect("folder").is_some());
        assert!(
            report.folders.iter().all(|folder| folder.result.is_ok()),
            "every discovered folder should sync: {:?}",
            report.failures().collect::<Vec<_>>()
        );
        let inbox = report
            .folders
            .iter()
            .find(|folder| folder.folder_id == "inbox")
            .expect("inbox report")
            .result
            .as_ref()
            .expect("inbox sync");
        assert_eq!(inbox.upserted_items, 3);
        assert_eq!(
            store
                .list_items_in_folder("inbox", 50, 0)
                .expect("inbox items")
                .len(),
            3
        );

        // The next account sync is incremental: no second discovery call is
        // needed and the folder cursor stays in place.
        let cursor = store
            .get_sync_cursor(&SyncScope::Hierarchy)
            .expect("cursor")
            .expect("hierarchy cursor");
        let second = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_all().await.expect("second account sync")
        };
        assert_eq!(second.hierarchy.upserted_folders, 0);
        assert_eq!(
            store
                .get_sync_cursor(&SyncScope::Hierarchy)
                .expect("cursor")
                .expect("hierarchy cursor")
                .state,
            cursor.state
        );
    }

    #[tokio::test]
    async fn item_deltas_update_read_state_and_delete_rows() {
        let (_server, mut client, store) = engine().await;
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_distinguished_folder("inbox")
                .await
                .expect("initial sync");
        }
        let original = store
            .list_items_in_folder("inbox", 50, 0)
            .expect("items")
            .into_iter()
            .find(|item| item.subject == "Password expiry notice")
            .expect("item");
        let change_key = original.change_key.clone().expect("change key");

        let changed = {
            let mut change = ItemChange::new(
                ItemKind::Message,
                ItemId::with_change_key(&original.id, change_key),
            );
            change.subject = Some("Password notice (edited)".to_owned());
            change.is_read = Some(true);
            client.update_item(change).await.expect("update item")
        };

        let summary = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_folder("inbox").await.expect("delta sync")
        };
        assert_eq!(summary.upserted_items, 1);
        let updated = store.get_item(&original.id).expect("item").expect("row");
        assert_eq!(updated.subject, "Password notice (edited)");
        assert!(updated.is_read);
        assert_eq!(
            updated.change_key.as_deref(),
            changed.change_key.as_ref().map(|key| key.as_str())
        );

        client
            .delete_item(
                &ItemId::with_change_key(
                    &original.id,
                    updated.change_key.clone().expect("updated key"),
                ),
                DeleteMode::HardDelete,
            )
            .await
            .expect("delete item");
        let summary = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_folder("inbox").await.expect("delete delta")
        };
        assert_eq!(summary.deleted_items, 1);
        assert!(store.get_item(&original.id).expect("item").is_none());
        assert_eq!(
            store
                .list_items_in_folder("inbox", 50, 0)
                .expect("remaining")
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn invalid_item_cursor_restarts_from_scratch_once() {
        let (_server, mut client, store) = engine().await;
        let scope = SyncScope::folder("inbox");
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_distinguished_folder("inbox")
                .await
                .expect("initial sync");
        }
        store
            .set_sync_cursor(&scope, "not-a-real-exchange-state", 1)
            .expect("poison cursor");

        let summary = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_folder("inbox").await.expect("restarted sync")
        };
        assert!(summary.restarted_from_invalid_state);
        assert_eq!(
            summary.upserted_items, 3,
            "restart replays the full journal"
        );
        assert_ne!(summary.next_state, "not-a-real-exchange-state");
        assert_eq!(
            store
                .get_sync_cursor(&scope)
                .expect("cursor")
                .expect("persisted")
                .state,
            summary.next_state
        );
        assert_eq!(
            store
                .list_items_in_folder("inbox", 50, 0)
                .expect("items")
                .len(),
            3,
            "full replay is idempotent"
        );
    }

    #[tokio::test]
    async fn hierarchy_sync_tracks_folders_and_restarts_invalid_state() {
        let (_server, mut client, store) = engine().await;
        let scope = SyncScope::Hierarchy;

        let first = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_hierarchy().await.expect("first hierarchy")
        };
        assert!(!first.restarted_from_invalid_state);
        assert!(first.upserted_folders >= 1);
        assert_eq!(
            store
                .get_sync_cursor(&scope)
                .expect("cursor")
                .expect("persisted")
                .state,
            first.next_state
        );

        let created = client
            .create_folder(FolderRef::distinguished("msgfolderroot"), "Sync Test")
            .await
            .expect("create folder");
        let second = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_hierarchy().await.expect("delta hierarchy")
        };
        assert_eq!(second.pages, 1);
        assert!(second.upserted_folders >= 1);
        assert!(
            store
                .get_folder(created.id.as_str())
                .expect("folder")
                .is_some()
        );

        store
            .set_sync_cursor(&scope, "hier:bogus", 1)
            .expect("poison hierarchy cursor");
        let restarted = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_hierarchy().await.expect("restarted hierarchy")
        };
        assert!(restarted.restarted_from_invalid_state);
        assert!(restarted.upserted_folders >= 2);
        assert_ne!(
            store
                .get_sync_cursor(&scope)
                .expect("cursor")
                .expect("persisted")
                .state,
            "hier:bogus"
        );
    }

    #[tokio::test]
    async fn read_flag_changes_merge_into_existing_headers() {
        let (_server, mut client, store) = engine().await;
        store
            .upsert_item(&ItemRecord {
                id: "i1".to_owned(),
                folder_id: "inbox".to_owned(),
                subject: "existing".to_owned(),
                ..ItemRecord::default()
            })
            .expect("seed item");

        let mut delta = SyncItemsResult::default();
        delta
            .read_flag_changes
            .push(mail_agent_ews::ReadFlagChange {
                id: ItemId::new("i1"),
                is_read: true,
            });
        let sync = SyncEngine::new(&mut client, &store);
        let changes = sync.item_changes("inbox", false, &delta).expect("changes");
        match &changes[..] {
            [SyncChange::ItemUpserted { item }] => {
                assert_eq!(item.id, "i1");
                assert_eq!(item.subject, "existing");
                assert!(item.is_read);
            }
            other => panic!("unexpected changes: {other:?}"),
        }
    }

    #[tokio::test]
    async fn delete_for_an_item_that_moved_is_left_to_the_destination() {
        let (_server, mut client, store) = engine().await;
        store
            .upsert_item(&ItemRecord {
                id: "i1".to_owned(),
                folder_id: "archive".to_owned(),
                ..ItemRecord::default()
            })
            .expect("seed moved item");

        let mut delta = SyncItemsResult::default();
        delta.deleted_ids.push(ItemId::new("i1"));
        let sync = SyncEngine::new(&mut client, &store);
        let changes = sync.item_changes("inbox", false, &delta).expect("changes");
        assert!(
            changes.is_empty(),
            "source-folder delete must not delete the moved copy"
        );
    }

    #[test]
    fn parses_exchange_timestamps() {
        assert_eq!(parse_ews_timestamp("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_ews_timestamp("2026-12-08T09:30:00Z"),
            Some(1_796_722_200_000)
        );
        assert_eq!(
            parse_ews_timestamp("2026-12-08T09:30:00.123Z"),
            Some(1_796_722_200_000)
        );
        assert_eq!(
            parse_ews_timestamp("2026-12-08T12:30:00+03:00"),
            Some(1_796_722_200_000)
        );
        assert_eq!(
            parse_ews_timestamp("2026-12-08T04:30:00-05:00"),
            Some(1_796_722_200_000)
        );
        assert_eq!(parse_ews_timestamp("not a date"), None);
        assert_eq!(parse_ews_timestamp("2026-02-30T00:00:00Z"), None);
    }
}
