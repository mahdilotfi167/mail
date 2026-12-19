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
//! Item details are deliberately **not** part of synchronization. Headers stay
//! small; [`SyncEngine::fetch_details`] and [`SyncEngine::ensure_body`] fetch one
//! message's body, recipients and attachments on demand.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use mail_agent_ews::{
    BodyType, EwsClient, Folder, FolderChange, FolderChangeKind, FolderId, FolderRef, Item, ItemId,
    ItemShape, MailError, Mailbox, SyncItemsResult, Traversal,
};
use mail_agent_store::{
    AttachmentRecord, CURRENT_BODY_VERSION, FolderRecord, ItemRecord, MeetingIdentity, MessageBody,
    NewMailRef, Participant, Store, StoreError, SyncBatch, SyncChange, SyncOutcome, SyncScope,
    now_millis,
};

use crate::presentation;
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
/// let mut sync = SyncEngine::new(&mut client, &mailbox.store);
/// let hierarchy = sync.sync_hierarchy().await?;
/// let inbox = sync.sync_folder(&inbox_id).await?;
/// ```
pub struct SyncEngine<'a> {
    client: &'a mut EwsClient,
    store: &'a Store,
    /// When set, only this folder may produce `new_unread`, and mail from the
    /// account's own address is ignored. The runtime sets the Inbox here.
    new_mail_filter: Option<(String, String)>,
    /// Folders whose genuinely new non-draft items (any read state) are
    /// reported in `new_items`. The runtime sets Inbox and Sent Items.
    new_item_folders: Vec<String>,
}

impl<'a> SyncEngine<'a> {
    pub fn new(client: &'a mut EwsClient, store: &'a Store) -> Self {
        Self {
            client,
            store,
            new_mail_filter: None,
            new_item_folders: Vec::new(),
        }
    }

    /// Restrict new-mail reporting to one folder and drop the account's own
    /// address. The store still decides whether an item is genuinely new.
    pub fn with_new_mail_filter(
        mut self,
        folder_id: impl Into<String>,
        own_address: impl Into<String>,
    ) -> Self {
        self.new_mail_filter = Some((folder_id.into(), own_address.into()));
        self
    }

    /// Report genuinely new non-draft items in these folders, regardless of
    /// read state (Inbox and Sent Items for triage).
    pub fn with_new_item_folders(mut self, folders: impl IntoIterator<Item = String>) -> Self {
        self.new_item_folders = folders.into_iter().collect();
        self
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
        let result = self.sync_hierarchy_pages().await;
        match &result {
            Ok(summary) => crate::synclog::line(format_args!(
                "hierarchy: pages={} folders +{} -{} restarted={}",
                summary.pages,
                summary.upserted_folders,
                summary.deleted_folders,
                summary.restarted_from_invalid_state
            )),
            Err(error) => {
                crate::synclog::line(format_args!("hierarchy: failed: {}", describe(error)))
            }
        }
        result
    }

    async fn sync_hierarchy_pages(&mut self) -> Result<SyncSummary, SyncError> {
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
                report_new_unread: false,
                report_new_items_in: Vec::new(),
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
        let started = std::time::Instant::now();
        let had_cursor = crate::synclog::enabled()
            && self
                .store
                .get_sync_cursor(&SyncScope::folder(folder_id.trim()))
                .ok()
                .flatten()
                .is_some();
        let mut result = self.sync_folder_pages(folder_id).await;
        if let Ok(summary) = &mut result {
            summary.upserted_folders += self.refresh_folder_counts(folder_id).await;
        }
        let tag = crate::synclog::tag(folder_id);
        let is_inbox = self
            .new_mail_filter
            .as_ref()
            .is_some_and(|(inbox, _)| inbox == folder_id.trim());
        match &result {
            Ok(summary) => crate::synclog::line(format_args!(
                "folder {tag} inbox={is_inbox}: cursor={had_cursor} pages={} items +{} -{} new_unread={} restarted={} {}ms",
                summary.pages,
                summary.upserted_items,
                summary.deleted_items,
                summary.new_unread.len(),
                summary.restarted_from_invalid_state,
                started.elapsed().as_millis()
            )),
            Err(error) => crate::synclog::line(format_args!(
                "folder {tag} inbox={is_inbox}: cursor={had_cursor} failed: {}",
                describe(error)
            )),
        }
        result
    }

    /// Re-read the server's own item counts for one cached mail folder.
    ///
    /// `SyncFolderHierarchy` only lists folders whose properties changed, and
    /// new or read mail does not always count as one, so counts stored from the
    /// hierarchy go stale while the items themselves keep syncing. Outlook shows
    /// the server counts, so refresh them after every folder sync. Returns 1
    /// when a stored count changed, so the UI reloads the folder list. A failed
    /// read is logged and leaves the previous counts; it never fails the sync.
    async fn refresh_folder_counts(&mut self, folder_id: &str) -> u32 {
        let folder_id = folder_id.trim();
        match self.store.get_folder(folder_id) {
            Ok(Some(folder)) if is_mail_folder(folder.folder_class.as_deref()) => {}
            _ => return 0,
        }
        let id = FolderId::new(folder_id);
        let counts = match self.client.get_folder(FolderRef::id(&id)).await {
            Ok(folder) => folder.total_count.zip(folder.unread_count),
            Err(error) => {
                crate::synclog::line(format_args!(
                    "folder {}: count refresh failed: {}",
                    crate::synclog::tag(folder_id),
                    describe(&error.into())
                ));
                return 0;
            }
        };
        let Some((total, unread)) = counts else {
            return 0;
        };
        match self
            .store
            .update_folder_counts(folder_id, i64::from(unread), i64::from(total))
        {
            Ok(changed) => u32::from(changed),
            Err(_) => 0,
        }
    }

    async fn sync_folder_pages(&mut self, folder_id: &str) -> Result<SyncSummary, SyncError> {
        let folder_id = folder_id.trim();
        if folder_id.is_empty() {
            return Err(SyncError::InvalidFolderId);
        }

        let scope = SyncScope::folder(folder_id);
        let folder = self.store.get_folder(folder_id)?;
        if let Some(folder) = &folder
            && !is_mail_folder(folder.folder_class.as_deref())
        {
            return Ok(SyncSummary::new(scope));
        }
        let is_drafts = is_drafts_folder(folder.as_ref(), folder_id);
        let mut summary = SyncSummary::new(scope.clone());
        let mut expected = self.expected_state(&scope)?;
        // A restart replays the full journal. Even its later pages must not be
        // mistaken for mail that arrived now.
        let mut suppress_new_unread = false;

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
                    suppress_new_unread = true;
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
                report_new_unread: used.is_some() && !suppress_new_unread,
                report_new_items_in: if suppress_new_unread {
                    Vec::new()
                } else {
                    self.new_item_folders.clone()
                },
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

        // The store reports candidates inside the transaction; folder and
        // sender policy belongs to the runtime and is applied here.
        if let Some((folder, own_address)) = &self.new_mail_filter {
            if folder != folder_id {
                summary.new_unread.clear();
            } else {
                summary
                    .new_unread
                    .retain(|mail| !mail.sender_address.eq_ignore_ascii_case(own_address));
            }
        }
        if summary.restarted_from_invalid_state {
            summary.new_unread.clear();
            summary.new_items.clear();
        }

        Ok(summary)
    }

    /// One pass over a folder. A folder with no marker is re-read from the
    /// start (see [`Self::rescan_once`]); a folder with one syncs from its
    /// cursor. A folder that has never been synced has no cursor, so the
    /// re-read is its ordinary first read and only adds the marker.
    async fn sync_folder_once_rescanned(
        &mut self,
        folder_id: &str,
    ) -> Result<SyncSummary, SyncError> {
        if self
            .store
            .has_marker(&Self::rescan_marker(folder_id.trim()))?
        {
            return self.sync_folder(folder_id).await;
        }
        match self.rescan_once(folder_id).await? {
            Some(summary) => Ok(summary),
            // Marked by another writer between the check and the re-read.
            None => self.sync_folder(folder_id).await,
        }
    }

    /// Marker recording that a folder's items were re-read after the fixes that
    /// stopped meeting messages being dropped from the sync feed (v1) and
    /// stored without their sender (v2: the feed names it as the organizer), and
    /// the fix that reads cancellations and replies with `AllProperties` so they
    /// carry a sender too (v3). Raising the version makes every folder re-read
    /// once more.
    fn rescan_marker(folder_id: &str) -> String {
        format!("rescan-typed-items-v3:{folder_id}")
    }

    /// Re-read one folder from the start, once. Every folder gets this, not
    /// only the Inbox: invitations and replies are filed in Sent Items, in
    /// subfolders and by rules too.
    ///
    /// Before the feed parser kept every item type, a meeting invitation sent
    /// as a `MeetingRequest` was skipped while the cursor moved past it, so it
    /// never came back. Dropping the cursor makes Exchange list the folder
    /// again; rows are upserted by id, so what is already stored is unchanged.
    /// The marker is written only after the re-read succeeds, so an interrupted
    /// run tries again, and a finished one never repeats.
    pub async fn rescan_once(&mut self, folder_id: &str) -> Result<Option<SyncSummary>, SyncError> {
        let folder_id = folder_id.trim();
        let marker = Self::rescan_marker(folder_id);
        if self.store.has_marker(&marker)? {
            return Ok(None);
        }
        let scope = SyncScope::folder(folder_id);
        // A folder that has never been synced is read in full anyway.
        if self.store.get_sync_cursor(&scope)?.is_some() {
            self.store.clear_sync_cursor(&scope)?;
        }
        let had_cursor = self.store.get_sync_cursor(&scope)?.is_some();
        let mut summary = self.sync_folder(folder_id).await?;
        if had_cursor {
            crate::synclog::line(format_args!(
                "rescan folder {}: pages={} items +{}",
                crate::synclog::tag(folder_id),
                summary.pages,
                summary.upserted_items
            ));
        }
        // This is a re-read, not mail arriving now.
        summary.new_unread.clear();
        self.store.set_marker(&marker, now_millis())?;
        Ok(Some(summary))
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
        crate::synclog::line(format_args!("sync-all: first_sync={first_sync}"));
        let hierarchy = self.sync_hierarchy().await?;
        // Folder classes were never stored before, and the hierarchy feed only
        // lists folders that changed, so an account synced by an older build
        // would keep blank classes (and treat its calendar as mail) forever.
        // One full folder listing fills them in.
        let classes_known = self.store.has_marker(FOLDER_CLASSES_MARKER)?;
        if first_sync || !classes_known {
            let found = self.discover_folders().await?;
            crate::synclog::line(format_args!("sync-all: discovered {found} folders"));
            self.store.set_marker(FOLDER_CLASSES_MARKER, now_millis())?;
        }

        let folder_ids: Vec<String> = self
            .store
            .list_folders()?
            .into_iter()
            .map(|folder| folder.id)
            .collect();

        let mut folders = Vec::with_capacity(folder_ids.len());
        for folder_id in folder_ids {
            let class = self
                .store
                .get_folder(&folder_id)?
                .and_then(|folder| folder.folder_class);
            if !is_mail_folder(class.as_deref()) {
                // Earlier builds downloaded these. Forget the rows and the
                // cursor so they stop showing up in searches and threads.
                self.forget_non_mail_folder(&folder_id)?;
                continue;
            }
            let result = self.sync_folder_once_rescanned(&folder_id).await;
            folders.push(FolderSyncReport { folder_id, result });
        }

        Ok(SyncAllSummary { hierarchy, folders })
    }

    fn forget_non_mail_folder(&self, folder_id: &str) -> Result<(), SyncError> {
        let removed = self.store.delete_folder_items(folder_id)?;
        let had_cursor = self
            .store
            .clear_sync_cursor(&SyncScope::folder(folder_id))?;
        if removed > 0 || had_cursor {
            crate::synclog::line(format_args!(
                "non-mail folder {}: dropped {removed} stored items",
                crate::synclog::tag(folder_id)
            ));
        }
        Ok(())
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

    /// Fetch one raw message detail from Exchange.
    ///
    /// This is the only part of body loading that needs the EWS client. The
    /// caller can drop its client lock as soon as this returns and run
    /// [`prepare_details_off_thread`] without holding it.
    pub async fn fetch_item_details(&mut self, item_id: &str) -> Result<Option<Item>, SyncError> {
        Ok(self
            .client
            .get_item(&ItemId::new(item_id), ItemShape::message_detail())
            .await?)
    }

    /// Fetch one message's details and persist them, always going to Exchange.
    ///
    /// One `GetItem` returns the full body, the unique body, recipients,
    /// `Reply-To` and attachment metadata. They are written in one transaction
    /// with the body so the reader never sees half a message.
    ///
    /// Production reads use [`crate::Mailbox::ensure_body`], which releases the
    /// EWS client lock between the fetch and the CPU sanitize step. This method
    /// keeps the same sequence for tests and callers that already own the
    /// engine.
    pub async fn fetch_details(&mut self, item_id: &str) -> Result<Option<MessageBody>, SyncError> {
        for _ in 0..2 {
            let item = self.fetch_item_details(item_id).await?;
            let Some(item) = item else {
                return Ok(None);
            };
            let existing = self.store.get_item(item_id)?;
            let Some(prepared) = prepare_details_off_thread(item_id.to_owned(), item, existing)
                .await
                .map_err(|_| SyncError::Sanitizer)?
            else {
                return Ok(None);
            };
            if commit_details(self.store, &prepared)? {
                return Ok(Some(prepared.body));
            }
        }
        Err(SyncError::StaleDetails)
    }

    /// Return the cached details, or fetch them once when missing or stale.
    pub async fn ensure_body(&mut self, item_id: &str) -> Result<Option<MessageBody>, SyncError> {
        if let Some(body) = self.store.get_body(item_id)?
            && body.version >= CURRENT_BODY_VERSION
        {
            return Ok(Some(body));
        }
        self.fetch_details(item_id).await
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
            changes.push(SyncChange::ItemUpserted {
                item: Box::new(record),
            });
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

/// CPU-only output of one detail fetch, produced before the write transaction.
pub(crate) struct PreparedDetails {
    pub(crate) header: ItemRecord,
    pub(crate) body: MessageBody,
    pub(crate) attachments: Vec<AttachmentRecord>,
    /// Revision returned by Exchange. The write is skipped when the stored row
    /// has moved on, for example because a newer sync changed the read flag.
    expected_change_key: Option<String>,
}

/// Sanitizing is CPU-bound and can recurse deeply on hostile HTML. Run it on a
/// dedicated thread with a 4 MiB stack so it cannot exhaust the async worker
/// stack, and so a stack overflow cannot take down a runtime worker. This is
/// the safety net from the security plan (task 1.7); the limits in the
/// sanitizer remain the primary defense.
///
/// `tokio::task::spawn_blocking` does not expose a stack size, so this uses a
/// standard thread with [`std::thread::Builder::stack_size`] and awaits its
/// result through a oneshot channel.
const SANITIZER_STACK_BYTES: usize = 4 * 1024 * 1024;

/// Sanitize and prepare one fetched item on a dedicated 4 MiB-stack thread.
///
/// The EWS client must already be released by the caller. The item and the old
/// row are moved into the thread; no mailbox or store lock is held there.
pub(crate) async fn prepare_details_off_thread(
    item_id: String,
    item: Item,
    existing: Option<ItemRecord>,
) -> Result<Option<PreparedDetails>, String> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("mail-sanitize".to_owned())
        .stack_size(SANITIZER_STACK_BYTES)
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                prepare_details(&item_id, &item, existing.as_ref())
            }))
            .map_err(|_| "The message body could not be processed".to_owned());
            let _ = sender.send(result);
        })
        .map_err(|_| "Could not start the message processor".to_owned())?;
    match receiver.await {
        Ok(result) => result,
        Err(_) => Err("The message processor stopped".to_owned()),
    }
}

/// Pure conversion from an EWS item to the stored body, header and attachments.
fn prepare_details(
    item_id: &str,
    item: &Item,
    existing: Option<&ItemRecord>,
) -> Option<PreparedDetails> {
    let body = details_body(item_id, item)?;
    let mut header = item_record(
        item,
        existing
            .map(|row| row.folder_id.as_str())
            .unwrap_or_default(),
        existing.is_some_and(|row| row.is_draft),
    );
    // A detail fetch may omit a field the header already knows. Keep the known
    // value both in the stored row and in the revision guard, so a missing
    // field never looks like a conflicting update.
    if item.is_read.is_none() {
        header.is_read = existing.is_some_and(|row| row.is_read);
    }
    if header.received_at.is_none() {
        header.received_at = existing.and_then(|row| row.received_at);
    }
    if header.subject.trim().is_empty()
        && let Some(row) = existing
    {
        header.subject = row.subject.clone();
    }
    if header.conversation_id.is_none()
        && let Some(row) = existing
    {
        header.conversation_id = row.conversation_id.clone();
    }
    if header.sender.is_none()
        && let Some(row) = existing
    {
        header.sender = row.sender.clone();
    }
    if header.change_key.is_none()
        && let Some(row) = existing
    {
        header.change_key = row.change_key.clone();
    }
    // The list preview must come from the unique part, not from a quoted
    // "From: … Sent: …" block or an old server preview.
    if let Some(unique) = body
        .unique_text
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        header.preview = Some(presentation::preview_from_text(unique, 180));
    } else if let Some(subject) = presentation::forwarded_subject(body.parts_json.as_deref()) {
        // A forward with nothing written in it: show what was forwarded.
        header.preview = Some(presentation::preview_from_text(&subject, 180));
    }
    let attachments: Vec<AttachmentRecord> =
        item.attachments.iter().map(attachment_record).collect();
    Some(PreparedDetails {
        header,
        body,
        attachments,
        expected_change_key: item.id.change_key.as_ref().map(|key| key.0.clone()),
    })
}

/// Commit prepared details atomically. Returns `false` when a newer sync won
/// the race, in which case nothing was written.
pub(crate) fn commit_details(store: &Store, prepared: &PreparedDetails) -> Result<bool, SyncError> {
    Ok(store.put_details_if_current(
        prepared.expected_change_key.as_deref(),
        &prepared.header,
        &prepared.body,
        &prepared.attachments,
    )?)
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
    /// Genuinely new unread mail discovered in this scope, when reporting was
    /// enabled. Empty for the first sync of a scope.
    #[serde(default)]
    pub new_unread: Vec<NewMailRef>,
    /// Genuinely new non-draft items in the named folders (any read state).
    #[serde(default)]
    pub new_items: Vec<NewMailRef>,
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
            new_unread: Vec::new(),
            new_items: Vec::new(),
        }
    }

    fn absorb(&mut self, outcome: SyncOutcome) {
        self.upserted_items += outcome.upserted_items;
        self.deleted_items += outcome.deleted_items;
        self.upserted_folders += outcome.upserted_folders;
        self.deleted_folders += outcome.deleted_folders;
        self.new_unread.extend(outcome.new_unread);
        self.new_items.extend(outcome.new_items);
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

/// A one-line class for a sync error, safe to log: no server text.
pub(crate) fn describe(error: &SyncError) -> String {
    match error {
        SyncError::Ews(error) => format!("ews: {}", crate::synclog::mail_error(error)),
        SyncError::Store(StoreError::Sqlite(error)) => format!("store: sqlite: {error}"),
        SyncError::Store(_) => "store".to_owned(),
        SyncError::CursorConflict { .. } => "cursor-conflict".to_owned(),
        SyncError::Stalled { .. } => "stalled".to_owned(),
        SyncError::InvalidFolderId => "invalid-folder-id".to_owned(),
        SyncError::Sanitizer => "sanitizer".to_owned(),
        SyncError::StaleDetails => "stale-details".to_owned(),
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
    /// The sanitizer thread could not process the body.
    Sanitizer,
    /// A newer sync changed the item while its body was being prepared.
    StaleDetails,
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
            Self::Sanitizer => formatter.write_str("the message body could not be processed"),
            Self::StaleDetails => {
                formatter.write_str("the message changed while its body was loading")
            }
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

const FOLDER_CLASSES_MARKER: &str = "folder-classes-v1";

/// Whether a folder holds mail. Calendar entries, contacts, tasks, notes and
/// the hidden recipient cache are not mail: nothing reads them from the local
/// store (the calendar view and name lookup ask the server), and their rows only
/// get in the way. A folder whose class is not known yet counts as mail, so a
/// folder is never skipped on a guess.
pub(crate) fn is_mail_folder(class: Option<&str>) -> bool {
    match class.map(str::trim).filter(|class| !class.is_empty()) {
        None => true,
        Some(class) => {
            class.eq_ignore_ascii_case("IPF.Note")
                || class
                    .get(..9)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("IPF.Note."))
                // The bare class, used by plain containers that can hold mail.
                || class.eq_ignore_ascii_case("IPF")
        }
    }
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

pub(crate) fn folder_record(
    folder: &Folder,
    existing: Option<&FolderRecord>,
    now: i64,
) -> FolderRecord {
    FolderRecord {
        id: folder.id.0.clone(),
        parent_id: folder.parent_id.as_ref().map(|id| id.0.clone()),
        display_name: folder.display_name.clone().unwrap_or_default(),
        folder_class: folder.folder_class.clone(),
        change_key: folder
            .change_key
            .as_ref()
            .map(|key| key.0.clone())
            .or_else(|| existing.and_then(|folder| folder.change_key.clone())),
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
        flagged: item
            .flag_status
            .map(|status| status == mail_agent_ews::FlagStatus::Flagged),
        is_draft: is_drafts,
        has_attachments: item.has_attachments.unwrap_or(false),
        importance: item.importance.clone(),
        categories: item.categories.clone(),
        change_key: item.id.change_key.as_ref().map(|key| key.0.clone()),
        preview: item.body_preview.clone(),
        size_bytes: None,
        reply_to: participants(&item.reply_to),
        meeting: meeting_identity(item),
    }
}

/// Who a meeting message is about, from the properties the server names it by.
///
/// The key is the meeting's `UID` (or, without one, the mailbox's own calendar
/// item) plus the occurrence. A recurring series and each of its occurrences
/// have different keys, so an update to one never replaces another. When the
/// server does not say which occurrence a recurring message is about, there is
/// no key and the message is never compared with another.
fn meeting_identity(item: &Item) -> Option<MeetingIdentity> {
    let info = item.meeting.as_ref()?;
    let kind = if info.request_type.as_deref() == Some("Outdated") {
        "outdated"
    } else {
        presentation::meeting_kind_label(item, info)
    };
    let base = match (&info.uid, &info.associated_calendar_item) {
        (Some(uid), _) => Some(format!("uid:{uid}")),
        (None, Some(calendar_item)) => Some(format!("cal:{calendar_item}")),
        (None, None) => None,
    };
    let occurrence = match info.calendar_item_type.as_deref() {
        Some("Occurrence") | Some("Exception") => info
            .recurrence_id
            .clone()
            .or_else(|| info.original_start.clone())
            .map(Some),
        Some("RecurringMaster") => Some(None),
        Some("Single") | None if !info.is_recurring => Some(None),
        _ => info.recurrence_id.clone().map(Some),
    };
    let key = match (base, occurrence) {
        (Some(base), Some(Some(occurrence))) => Some(format!("{base}|occ:{occurrence}")),
        (Some(base), Some(None)) => Some(base),
        _ => None,
    };
    Some(MeetingIdentity {
        kind: kind.to_owned(),
        key,
        sequence: info.sequence,
        stamp: info
            .date_time_stamp
            .as_deref()
            .and_then(parse_ews_timestamp),
    })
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

/// Build the reader's body from one `GetItem` result.
///
/// HTML bodies are split into the unique part and quoted history. Text bodies
/// get a synthetic unique part and no quotes.
fn details_body(item_id: &str, item: &Item) -> Option<MessageBody> {
    let body = item.body.as_ref()?;
    let fetched_at = now_millis();

    match body.kind {
        BodyType::Html => {
            let server_unique = item
                .unique_body
                .as_ref()
                .filter(|unique| unique.kind == BodyType::Html)
                .map(|unique| unique.value.as_str());
            let parts = mail_agent_sanitize::sanitize_mail(&body.value, server_unique);
            Some(MessageBody {
                item_id: item_id.to_owned(),
                html: non_empty_owned(parts.full_html.clone()),
                text: non_empty_owned(parts.full_text.clone()),
                unique_html: non_empty_owned(parts.unique_html.clone()),
                unique_text: non_empty_owned(parts.unique_text.clone()),
                parts_json: Some(with_meeting(
                    presentation::stored_parts_json(&parts),
                    presentation::stored_meeting(item),
                )),
                version: CURRENT_BODY_VERSION,
                fetched_at,
            })
        }
        BodyType::Text => {
            let text = mail_agent_sanitize::sanitize_text(&body.value);
            let (unique_text, quoted_text) = split_plain_quote(&text);
            let parts = if quoted_text.is_empty() {
                presentation::StoredMailParts {
                    split: "none".to_owned(),
                    quoted: Vec::new(),
                    forwarded: None,
                    simplified: false,
                    meeting: presentation::stored_meeting(item),
                }
            } else {
                presentation::StoredMailParts {
                    split: "heuristic".to_owned(),
                    quoted: vec![presentation::StoredQuotedPart {
                        html: String::new(),
                        text: quoted_text,
                        headers: presentation::StoredQuotedHeaders::default(),
                    }],
                    forwarded: None,
                    simplified: false,
                    meeting: presentation::stored_meeting(item),
                }
            };
            Some(MessageBody {
                item_id: item_id.to_owned(),
                html: None,
                text: non_empty_owned(text),
                unique_html: None,
                unique_text: non_empty_owned(unique_text),
                parts_json: Some(serde_json::to_string(&parts).ok()?),
                version: CURRENT_BODY_VERSION,
                fetched_at,
            })
        }
    }
}

/// Add the meeting facts to already serialized parts. The sanitizer's output
/// has no notion of meetings, so they are merged in as one more field.
fn with_meeting(parts_json: String, meeting: Option<presentation::StoredMeeting>) -> String {
    let Some(meeting) = meeting else {
        return parts_json;
    };
    let mut parts: presentation::StoredMailParts =
        serde_json::from_str(&parts_json).unwrap_or_default();
    parts.meeting = Some(meeting);
    serde_json::to_string(&parts).unwrap_or(parts_json)
}

/// Splits plain text at the first line that starts with `>`.
///
/// The unique part keeps everything before the quote. A message whose only
/// quoted line is at the start is left whole so a forward is never hidden.
fn split_plain_quote(text: &str) -> (String, String) {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let Some(index) = lines
        .iter()
        .position(|line| line.trim_start().starts_with('>'))
    else {
        return (normalized, String::new());
    };
    // Interleaved answers (a `>` block followed by more original text) are
    // not a bottom quote. Keep the whole body so no answer is hidden.
    if lines[index..].iter().any(|line| {
        let trimmed = line.trim();
        !trimmed.is_empty() && !trimmed.starts_with('>')
    }) {
        return (normalized, String::new());
    }
    let unique = lines[..index].join("\n").trim().to_owned();
    let quoted = lines[index..]
        .iter()
        .map(|line| line.trim_start().trim_start_matches('>').trim_start())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if unique.is_empty() || !quoted.chars().any(char::is_alphabetic) {
        return (normalized, String::new());
    }
    (unique, quoted)
}

fn non_empty_owned(value: String) -> Option<String> {
    (!value.trim().is_empty()).then_some(value)
}

fn attachment_record(attachment: &mail_agent_ews::Attachment) -> AttachmentRecord {
    AttachmentRecord {
        id: attachment.id.as_str().to_owned(),
        item_id: String::new(),
        name: attachment.name.clone().unwrap_or_default(),
        content_type: attachment.content_type.clone(),
        size_bytes: attachment.size.and_then(|size| i64::try_from(size).ok()),
        is_inline: attachment.is_inline,
        content_id: attachment.content_id.clone(),
        content_hash: None,
        cache_path: None,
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

    #[test]
    fn response_card_keeps_the_organizer_separate_from_the_attendee() {
        // An organizer's mailbox receives a response with From and To, but
        // EWS MeetingResponse need not supply an Organizer element.
        let xml = br#"
          <m:GetItemResponseMessage xmlns:m="http://schemas.microsoft.com/exchange/services/2006/messages"
            xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types" ResponseClass="Success">
            <m:ResponseCode>NoError</m:ResponseCode>
            <m:Items><t:MeetingResponse>
              <t:ItemId Id="reply-1" ChangeKey="rev-1"/>
              <t:ItemClass>IPM.Schedule.Meeting.Resp.Pos</t:ItemClass>
              <t:Subject>Accepted: Review</t:Subject>
              <t:Body BodyType="Text">Accepted.</t:Body>
              <t:ToRecipients><t:Mailbox><t:Name>Meeting Owner</t:Name><t:EmailAddress>owner@example.test</t:EmailAddress></t:Mailbox></t:ToRecipients>
              <t:From><t:Mailbox><t:Name>Invited Attendee</t:Name><t:EmailAddress>guest@example.test</t:EmailAddress></t:Mailbox></t:From>
              <t:ResponseType>Accept</t:ResponseType>
              <t:Start>2026-12-17T09:00:00Z</t:Start><t:End>2026-12-17T10:00:00Z</t:End>
              <t:UID>review-123</t:UID><t:AppointmentSequenceNumber>3</t:AppointmentSequenceNumber>
            </t:MeetingResponse></m:Items>
          </m:GetItemResponseMessage>"#;
        let parsed =
            mail_agent_ews::xml::parse_response(xml, mail_agent_ews::MAX_RESPONSE_BYTES).unwrap();
        let items = mail_agent_ews::response::parse_get_item(&parsed.root).unwrap();
        let item = &items[0];
        let details = prepare_details("reply-1", item, None).unwrap();
        let message = presentation::message_from_store(
            &details.header,
            Some(&details.body),
            &details.attachments,
            "owner-account",
            Some("owner@example.test"),
        );
        let message = serde_json::to_value(message).unwrap();
        assert_eq!(message["from"]["email"], "guest@example.test");
        let card = &message["meeting"];
        assert_eq!(card["kind"], "response");
        assert_eq!(card["organizer"]["email"], "owner@example.test");
        assert_eq!(card["organizer"]["name"], "Meeting Owner");
        assert_eq!(card["replier"]["contact"]["email"], "guest@example.test");
        assert_eq!(card["replier"]["response"], "accepted");
        assert_eq!(card["myResponse"], "needs-action");
        assert_eq!(card["identityKey"], "uid:review-123");
        assert_eq!(card["sequence"], 3);
    }

    fn store() -> Store {
        Store::open_in_memory(&StoreKey::from_passphrase("app-runtime-sync-test-key"))
            .expect("open in-memory store")
    }

    #[test]
    fn outlook_follow_up_flag_updates_flow_through_sync_without_changing_read_state() {
        let mut client = EwsClient::new(EwsClientConfig::default()).unwrap();
        let store = store();
        let engine = SyncEngine::new(&mut client, &store);
        let scope = SyncScope::folder("inbox");
        let mut cursor = None;
        for (index, (status, flagged)) in [
            ("Flagged", true),
            ("NotFlagged", false),
            ("Flagged", true),
            ("Complete", false),
        ]
        .into_iter()
        .enumerate()
        {
            let next = format!("page-{index}");
            let xml = format!(
                r#"<m:SyncFolderItemsResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:SyncState>{next}</m:SyncState><m:Changes><t:Update><t:Message><t:ItemId Id="m1" ChangeKey="{next}"/><t:Subject>Keep subject</t:Subject><t:IsRead>true</t:IsRead><t:Categories><t:String>Blue</t:String></t:Categories><t:Flag><t:FlagStatus>{status}</t:FlagStatus></t:Flag></t:Message></t:Update></m:Changes></m:SyncFolderItemsResponseMessage>"#
            );
            let root = mail_agent_ews::xml::parse_response(
                xml.as_bytes(),
                mail_agent_ews::MAX_RESPONSE_BYTES,
            )
            .unwrap()
            .root;
            let delta = mail_agent_ews::response::parse_sync_items(&root).unwrap();
            let changes = engine.item_changes("inbox", false, &delta).unwrap();
            let mut batch = SyncBatch::new(scope.clone(), cursor, next.clone());
            batch.changes = changes;
            store.apply_sync_batch(&batch).unwrap();
            let item = store.get_item("m1").unwrap().unwrap();
            let message = presentation::message_from_store(&item, None, &[], "acct", None);
            assert_eq!(message.flagged, flagged);
            assert!(!message.unread);
            assert_eq!(message.subject, "Keep subject");
            assert_eq!(item.categories, ["Blue"]);
            cursor = Some(next);
        }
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
            sync.fetch_details(&item.id).await.expect("fetch details")
        }
        .expect("body");
        assert!(body.html.as_deref().expect("html").contains("جلسه"));
        assert!(body.text.as_deref().expect("text").contains("جلسه"));
        assert!(
            body.unique_text
                .as_deref()
                .is_some_and(|text| text.contains("جلسه"))
        );
        assert!(
            body.parts_json
                .as_deref()
                .is_some_and(|json| json.contains("quoted"))
        );
        assert!(
            body.html
                .as_deref()
                .is_some_and(|html| html.contains("data-cid"))
        );

        let details = store.get_item(&item.id).expect("item").expect("row");
        assert_eq!(
            details.to.first().map(|person| person.address.as_str()),
            Some("me@example.test")
        );
        assert_eq!(
            details
                .reply_to
                .first()
                .map(|person| person.address.as_str()),
            Some("team@example.test")
        );
        let attachments = store.list_attachments(&item.id).expect("attachments");
        assert_eq!(attachments.len(), 1);
        assert!(attachments[0].is_inline);
        assert_eq!(attachments[0].content_id.as_deref(), Some("logo@1x"));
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

        // A cached body from an older reader contract is fetched again.
        let mut stale = cached.clone();
        stale.version = CURRENT_BODY_VERSION - 1;
        store.put_body(&stale).expect("store stale body");
        let refetched = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.ensure_body(&item.id).await.expect("refetched body")
        }
        .expect("refetched body");
        assert_eq!(refetched.version, CURRENT_BODY_VERSION);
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
    async fn folder_counts_follow_the_server_between_hierarchy_changes() {
        let (server, mut client, store) = engine().await;
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_all().await.expect("first sync_all");
        }
        let first = store.get_folder("inbox").unwrap().expect("inbox row");
        assert_eq!((first.total_count, first.unread_count), (3, 2));

        // New mail does not change the folder hierarchy, so only the item
        // delta sees it. The stored counts must still match the server.
        server
            .exchange()
            .deliver_message("inbox", "Counted one", "2026-12-09T11:00:00Z");
        server
            .exchange()
            .deliver_message("inbox", "Counted two", "2026-12-09T11:05:00Z");
        let summary = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_folder("inbox").await.expect("inbox delta")
        };
        assert_eq!(
            summary.upserted_folders, 1,
            "a changed count reloads the folder list"
        );
        let after = store.get_folder("inbox").unwrap().expect("inbox row");
        assert_eq!((after.total_count, after.unread_count), (5, 4));
        let stored = store.list_items_in_folder("inbox", 50, 0).unwrap();
        assert_eq!(after.total_count as usize, stored.len());

        // Reading a message lowers only the unread count.
        let unread = stored
            .iter()
            .find(|item| !item.is_read)
            .expect("unread item")
            .clone();
        let mut change = ItemChange::new(
            ItemKind::Message,
            ItemId::with_change_key(&unread.id, unread.change_key.clone().expect("change key")),
        );
        change.is_read = Some(true);
        client.update_item(change).await.expect("mark read");
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_folder("inbox").await.expect("read delta");
        }
        let read = store.get_folder("inbox").unwrap().expect("inbox row");
        assert_eq!((read.total_count, read.unread_count), (5, 3));

        // Nothing changed: no folder churn and no UI reload.
        let idle = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_folder("inbox").await.expect("idle")
        };
        assert_eq!(idle.total_changes(), 0);
    }

    #[tokio::test]
    async fn counts_for_mail_deleted_on_the_server_drop_too() {
        let (server, mut client, store) = engine().await;
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_all().await.expect("first sync_all");
        }
        let victim = store
            .list_items_in_folder("inbox", 50, 0)
            .unwrap()
            .into_iter()
            .next()
            .expect("inbox item");
        client
            .delete_item(
                &ItemId::with_change_key(&victim.id, victim.change_key.clone().expect("key")),
                DeleteMode::HardDelete,
            )
            .await
            .expect("delete");
        server
            .exchange()
            .deliver_message("inbox", "Replacement", "2026-12-09T11:00:00Z");
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_folder("inbox").await.expect("delta");
        }
        let row = store.get_folder("inbox").unwrap().expect("inbox row");
        assert_eq!(
            row.total_count as usize,
            store.list_items_in_folder("inbox", 50, 0).unwrap().len()
        );
    }

    #[tokio::test]
    async fn new_unread_reports_late_inbox_mail_only() {
        let (server, mut client, store) = engine().await;
        let inbox = client
            .get_folder(FolderRef::distinguished("inbox"))
            .await
            .expect("inbox folder");
        let inbox_id = inbox.id.as_str().to_owned();

        let first = {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.sync_distinguished_folder("inbox")
                .await
                .expect("first sync")
        };
        assert!(
            first.new_unread.is_empty(),
            "first sync must not produce a new-mail burst"
        );

        server.exchange().deliver_message(
            "inbox",
            "Arrived after the first sync",
            "2026-12-09T11:00:00Z",
        );

        // Mail from the account's own address never alerts.
        let own = {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "LATE@example.test");
            sync.sync_folder(&inbox_id).await.expect("own mail sync")
        };
        assert!(own.new_unread.is_empty());

        server
            .exchange()
            .deliver_message("inbox", "Second alert", "2026-12-09T11:05:00Z");
        let second = {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.sync_folder(&inbox_id).await.expect("delta sync")
        };
        assert_eq!(second.new_unread.len(), 1);
        assert_eq!(second.new_unread[0].subject, "Second alert");
        assert_eq!(second.new_unread[0].folder_id, inbox_id);
        assert_eq!(second.new_unread[0].sender_address, "late@example.test");

        // Already stored mail is not new on the next pass.
        let third = {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.sync_folder(&inbox_id).await.expect("idle sync")
        };
        assert!(third.new_unread.is_empty());
    }

    #[tokio::test]
    async fn rescan_recovers_mail_an_older_build_skipped_and_runs_only_once() {
        let (server, mut client, store) = engine().await;
        let inbox = client
            .get_folder(FolderRef::distinguished("inbox"))
            .await
            .expect("inbox folder");
        let inbox_id = inbox.id.as_str().to_owned();

        // An account synced by an older build: a cursor exists, and the invite
        // that arrived since was never stored.
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_distinguished_folder("inbox")
                .await
                .expect("first sync");
        }
        let before = store.list_items_in_folder(&inbox_id, 100, 0).unwrap().len();
        let invite = server.exchange().deliver_meeting_request(
            "inbox",
            "Invitation: planning",
            "2026-12-09T10:00:00Z",
        );
        // Simulate the old parser: the cursor moved past the invite without
        // storing it.
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_folder(&inbox_id).await.expect("delta sync");
        }
        store.delete_item(&invite).expect("forget the invite");
        assert!(store.get_item(&invite).unwrap().is_none());
        let stored = store.list_items_in_folder(&inbox_id, 100, 0).unwrap().len();
        assert_eq!(stored, before, "the invite is missing locally");

        let first = {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.rescan_once(&inbox_id).await.expect("rescan")
        }
        .expect("the re-read runs the first time");
        assert!(first.pages >= 1);
        assert!(first.new_unread.is_empty(), "a re-read is not new mail");
        let restored = store.get_item(&invite).unwrap().expect("invite restored");
        assert_eq!(restored.subject, "Invitation: planning");
        assert_eq!(
            store.list_items_in_folder(&inbox_id, 100, 0).unwrap().len(),
            before + 1
        );

        // Done once: no request, no change.
        let again = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.rescan_once(&inbox_id).await.expect("second rescan")
        };
        assert!(again.is_none());
        // The cursor is back, so ordinary deltas continue.
        server
            .exchange()
            .deliver_message("inbox", "After the rescan", "2026-12-09T12:00:00Z");
        let delta = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_folder(&inbox_id)
                .await
                .expect("delta after rescan")
        };
        assert_eq!(delta.upserted_items, 1);
    }

    #[tokio::test]
    async fn opening_a_message_stored_without_a_sender_loads_its_body_and_heals_the_sender() {
        let (server, mut client, store) = engine().await;
        let inbox = client
            .get_folder(FolderRef::distinguished("inbox"))
            .await
            .expect("inbox folder");
        let inbox_id = inbox.id.as_str().to_owned();
        let id = server.exchange().deliver_meeting_request(
            "inbox",
            "Invitation: planning",
            "2026-12-09T10:00:00Z",
        );
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_distinguished_folder("inbox").await.expect("sync");
        }
        // How an earlier build stored it: the feed's sender was not read.
        let mut row = store.get_item(&id).unwrap().expect("stored");
        assert_eq!(row.folder_id, inbox_id);
        row.sender = None;
        store.upsert_item(&row).unwrap();

        let body = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.ensure_body(&id).await
        }
        .expect("the body must load, not be rejected as changed")
        .expect("a body");
        assert!(
            body.html
                .as_deref()
                .is_some_and(|html| html.contains("invited"))
        );
        let healed = store.get_item(&id).unwrap().unwrap();
        assert_eq!(
            healed.sender.as_ref().map(|sender| sender.address.as_str()),
            Some("organizer@example.test"),
            "opening the message fills in the sender"
        );
    }

    #[test]
    fn only_mail_folders_are_mail() {
        for class in [
            None,
            Some(""),
            Some("IPF.Note"),
            Some("ipf.note"),
            Some("IPF.Note.Custom"),
            Some("IPF"),
        ] {
            assert!(is_mail_folder(class), "{class:?} must count as mail");
        }
        for class in [
            "IPF.Appointment",
            "IPF.Appointment.Birthday",
            "IPF.Contact",
            "IPF.Contact.RecipientCache",
            "IPF.Task",
            "IPF.StickyNote",
            "IPF.Journal",
            "IPF.Configuration",
            "IPF.Files",
        ] {
            assert!(!is_mail_folder(Some(class)), "{class} is not mail");
        }
    }

    #[tokio::test]
    async fn the_inbox_feed_returns_a_sender_for_every_meeting_message() {
        let (server, mut client, store) = engine().await;
        let inbox = client
            .get_folder(FolderRef::distinguished("inbox"))
            .await
            .expect("inbox folder");
        let inbox_id = inbox.id.as_str().to_owned();
        let ids = [
            server
                .exchange()
                .deliver_meeting_request("inbox", "Invite", "2026-12-09T10:00:00Z"),
            server.exchange().deliver_meeting_message(
                "inbox",
                "IPM.Schedule.Meeting.Canceled",
                "Canceled: Invite",
                "2026-12-09T11:00:00Z",
            ),
            server.exchange().deliver_meeting_message(
                "inbox",
                "IPM.Schedule.Meeting.Resp.Pos",
                "Accepted: Invite",
                "2026-12-09T12:00:00Z",
            ),
        ];
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_distinguished_folder("inbox").await.expect("sync");
        }
        for id in ids {
            let row = store.get_item(&id).unwrap().expect("stored");
            assert_eq!(row.folder_id, inbox_id);
            assert_eq!(
                row.sender.as_ref().map(|sender| sender.address.as_str()),
                Some("organizer@example.test"),
                "{} was stored without a sender",
                row.subject
            );
        }
    }

    #[tokio::test]
    async fn calendar_and_contact_folders_are_not_downloaded_and_old_rows_are_dropped() {
        let (server, mut client, store) = engine().await;
        let inbox = client
            .get_folder(FolderRef::distinguished("inbox"))
            .await
            .expect("inbox folder");
        let inbox_id = inbox.id.as_str().to_owned();
        let invite =
            server
                .exchange()
                .deliver_meeting_request("inbox", "Invite", "2026-12-09T10:00:00Z");
        server
            .exchange()
            .deliver_calendar_entry_for(&invite, "Invite");

        let report = {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.sync_all().await.expect("sync_all")
        };
        let class_of = |id: &str| store.get_folder(id).unwrap().and_then(|f| f.folder_class);
        for folder in store.list_folders().unwrap() {
            let count = store
                .list_items_in_folder(&folder.id, 100, 0)
                .unwrap()
                .len();
            if !is_mail_folder(class_of(&folder.id).as_deref()) {
                assert_eq!(
                    count, 0,
                    "{} is not mail but holds {count} rows",
                    folder.display_name
                );
                assert!(
                    report.folders.iter().all(|r| r.folder_id != folder.id),
                    "{} must not be synced",
                    folder.display_name
                );
            }
        }
        assert!(
            store
                .list_items_in_folder(&inbox_id, 100, 0)
                .unwrap()
                .iter()
                .any(|i| i.id == invite)
        );
        let thread = store
            .list_conversation_items(
                store
                    .get_item(&invite)
                    .unwrap()
                    .unwrap()
                    .conversation_id
                    .as_deref()
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(
            thread.len(),
            1,
            "only the invitation, not its calendar entry"
        );

        // A build that stored calendar rows leaves them behind; the next sync
        // clears them without touching mail.
        let calendar = store
            .list_folders()
            .unwrap()
            .into_iter()
            .find(|f| !is_mail_folder(f.folder_class.as_deref()) && f.display_name == "Calendar")
            .expect("calendar folder");
        let mut stray = store.get_item(&invite).unwrap().unwrap();
        stray.id = "stray-calendar-row".to_owned();
        stray.folder_id = calendar.id.clone();
        stray.sender = None;
        store.upsert_item(&stray).unwrap();
        assert_eq!(
            store
                .list_items_in_folder(&calendar.id, 10, 0)
                .unwrap()
                .len(),
            1
        );
        {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.sync_all().await.expect("second sync_all");
        }
        assert!(
            store
                .list_items_in_folder(&calendar.id, 10, 0)
                .unwrap()
                .is_empty()
        );
        assert!(
            store.get_item(&invite).unwrap().is_some(),
            "mail is untouched"
        );
    }

    #[tokio::test]
    async fn an_account_synced_before_classes_were_stored_learns_them_once() {
        let (_server, mut client, store) = engine().await;
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_all().await.expect("first sync_all");
        }
        // How an older build left the folder rows: no class, and no marker.
        for folder in store.list_folders().unwrap() {
            let mut blank = folder.clone();
            blank.folder_class = None;
            store.upsert_folder(&blank).unwrap();
        }
        store.clear_marker(FOLDER_CLASSES_MARKER).unwrap();
        let calendar_class = |store: &Store| {
            store
                .list_folders()
                .unwrap()
                .into_iter()
                .find(|folder| folder.display_name == "Calendar")
                .and_then(|folder| folder.folder_class)
        };
        assert_eq!(calendar_class(&store), None);

        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_all().await.expect("sync_all after the update");
        }
        assert_eq!(calendar_class(&store).as_deref(), Some("IPF.Appointment"));
        assert!(store.has_marker(FOLDER_CLASSES_MARKER).unwrap());
    }

    #[tokio::test]
    async fn an_interrupted_rescan_is_not_marked_done() {
        let (server, mut client, store) = engine().await;
        let inbox = client
            .get_folder(FolderRef::distinguished("inbox"))
            .await
            .expect("inbox folder");
        let inbox_id = inbox.id.as_str().to_owned();
        {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.sync_distinguished_folder("inbox")
                .await
                .expect("first sync");
        }
        drop(server);
        let failed = {
            let mut sync = SyncEngine::new(&mut client, &store);
            sync.rescan_once(&inbox_id).await
        };
        assert!(failed.is_err(), "the server is gone, so the re-read fails");
        assert!(
            !store
                .has_marker(&SyncEngine::rescan_marker(&inbox_id))
                .unwrap(),
            "a failed re-read must be tried again"
        );
    }

    #[tokio::test]
    async fn a_new_account_marks_every_folder_after_one_read() {
        let (server, mut client, store) = engine().await;
        let inbox = client
            .get_folder(FolderRef::distinguished("inbox"))
            .await
            .expect("inbox folder");
        let inbox_id = inbox.id.as_str().to_owned();
        let all = {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.sync_all().await.expect("first sync_all")
        };
        let mail_folders: Vec<_> = store
            .list_folders()
            .unwrap()
            .into_iter()
            .filter(|folder| is_mail_folder(folder.folder_class.as_deref()))
            .collect();
        assert!(
            mail_folders.len() < store.list_folders().unwrap().len(),
            "the mock has non-mail folders"
        );
        assert_eq!(
            all.folders.len(),
            mail_folders.len(),
            "every mail folder is reported once, with no second pass"
        );
        for folder in &mail_folders {
            assert!(
                store
                    .has_marker(&SyncEngine::rescan_marker(&folder.id))
                    .unwrap(),
                "{} was not marked",
                folder.display_name
            );
        }
        for folder in store.list_folders().unwrap() {
            if !is_mail_folder(folder.folder_class.as_deref()) {
                assert!(
                    !store
                        .has_marker(&SyncEngine::rescan_marker(&folder.id))
                        .unwrap(),
                    "{} is not mail and is never read",
                    folder.display_name
                );
            }
        }
        // A second full sync is an ordinary delta everywhere.
        server
            .exchange()
            .deliver_message("inbox", "Plain delta", "2026-12-09T12:00:00Z");
        let again = {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.sync_all().await.expect("second sync_all")
        };
        let changed: u32 = again
            .folders
            .iter()
            .filter_map(|folder| folder.result.as_ref().ok())
            .map(|summary| summary.upserted_items)
            .sum();
        assert_eq!(changed, 1);
    }

    #[tokio::test]
    async fn sync_all_recovers_skipped_mail_in_every_folder_not_only_the_inbox() {
        let (server, mut client, store) = engine().await;
        let inbox = client
            .get_folder(FolderRef::distinguished("inbox"))
            .await
            .expect("inbox folder");
        let inbox_id = inbox.id.as_str().to_owned();
        {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.sync_all().await.expect("first sync_all");
        }
        let sent = store
            .list_folders()
            .unwrap()
            .into_iter()
            .find(|folder| folder.display_name == "Sent Items")
            .expect("sent folder")
            .id;

        // An account last synced by an older build: no markers, and invitations
        // that the cursor moved past are missing from several folders.
        let mut lost = Vec::new();
        for (folder, subject) in [
            ("inbox", "Invite in inbox"),
            ("sentitems", "Invite in sent"),
        ] {
            lost.push((
                server
                    .exchange()
                    .deliver_meeting_request(folder, subject, "2026-12-09T10:00:00Z"),
                subject,
            ));
        }
        {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.sync_all().await.expect("delta sync_all");
        }
        for (id, _) in &lost {
            store.delete_item(id).expect("forget the invite");
        }
        for folder in store.list_folders().unwrap() {
            // Drop the markers the way an older build never wrote them.
            store
                .clear_marker(&SyncEngine::rescan_marker(&folder.id))
                .unwrap();
        }
        assert!(
            lost.iter()
                .all(|(id, _)| store.get_item(id).unwrap().is_none())
        );

        let recovered = {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.sync_all().await.expect("recovering sync_all")
        };
        assert_eq!(recovered.failures().count(), 0);
        for (id, subject) in &lost {
            let item = store.get_item(id).unwrap().expect("recovered");
            assert_eq!(&item.subject, subject);
        }
        assert_eq!(store.get_item(&lost[1].0).unwrap().unwrap().folder_id, sent);
        let new_mail: usize = recovered
            .folders
            .iter()
            .filter_map(|folder| folder.result.as_ref().ok())
            .map(|summary| summary.new_unread.len())
            .sum();
        assert_eq!(new_mail, 0, "a re-read must not alert");

        // Every folder is marked, so the next sync is a plain delta.
        let after = {
            let mut sync = SyncEngine::new(&mut client, &store)
                .with_new_mail_filter(inbox_id.as_str(), "me@example.test");
            sync.sync_all().await.expect("steady sync_all")
        };
        let changed: u32 = after
            .folders
            .iter()
            .filter_map(|folder| folder.result.as_ref().ok())
            .map(|summary| summary.upserted_items)
            .sum();
        assert_eq!(changed, 0);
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
    fn splits_plain_text_quotes_without_hiding_answers() {
        let (unique, quoted) = split_plain_quote("My answer\n\n> Old question\n> More old text");
        assert_eq!(unique, "My answer");
        assert!(quoted.contains("Old question"));
        assert!(quoted.contains("More old text"));

        let (unique, quoted) = split_plain_quote("> Only a quote");
        assert_eq!(unique, "> Only a quote");
        assert!(quoted.is_empty());

        let (unique, quoted) = split_plain_quote("Answer one\n> Question\nAnswer two");
        assert!(unique.contains("Answer two"));
        assert!(quoted.is_empty());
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
