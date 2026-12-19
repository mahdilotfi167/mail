use serde::{Deserialize, Serialize};

use crate::model::{FolderRecord, ItemRecord};

/// What a sync cursor tracks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum SyncScope {
    /// `SyncFolderHierarchy` state.
    Hierarchy,
    /// `SyncFolderItems` state for one folder id.
    Folder { folder_id: String },
}

impl SyncScope {
    pub fn folder(folder_id: impl Into<String>) -> Self {
        Self::Folder {
            folder_id: folder_id.into(),
        }
    }

    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Hierarchy => "hierarchy",
            Self::Folder { .. } => "folder",
        }
    }

    pub(crate) fn scope_id(&self) -> &str {
        match self {
            Self::Hierarchy => "",
            Self::Folder { folder_id } => folder_id,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Hierarchy => "hierarchy".to_string(),
            Self::Folder { folder_id } => format!("folder:{folder_id}"),
        }
    }
}

/// A persisted sync cursor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SyncCursor {
    pub scope: SyncScope,
    pub state: String,
    /// UNIX milliseconds.
    pub updated_at: i64,
}

/// One change inside a sync batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SyncChange {
    ItemUpserted { item: Box<ItemRecord> },
    ItemDeleted { item_id: String },
    FolderUpserted { folder: FolderRecord },
    FolderDeleted { folder_id: String },
}

/// An atomic unit of sync work.
///
/// `expected_state` is compared with the stored cursor *inside the same
/// transaction*. `None` means "there must be no cursor yet". When the whole
/// batch applies, `next_state` is written with the changes; any error leaves
/// both the cursor and the rows untouched.
///
/// `report_new_unread` asks the transaction to record items that did not exist
/// before this batch and arrived unread. It is deliberately off for the first
/// sync of a scope: a new account must not look like a burst of new mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SyncBatch {
    pub scope: SyncScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_state: Option<String>,
    pub next_state: String,
    #[serde(default)]
    pub changes: Vec<SyncChange>,
    #[serde(default)]
    pub report_new_unread: bool,
    /// Folders whose genuinely new, non-draft items (any read state) should be
    /// reported in `new_items`. Empty means off; the first sync of a scope never
    /// reports new items.
    #[serde(default)]
    pub report_new_items_in: Vec<String>,
}

impl SyncBatch {
    pub fn new(
        scope: SyncScope,
        expected_state: Option<String>,
        next_state: impl Into<String>,
    ) -> Self {
        let report_new_unread = expected_state.is_some();
        Self {
            scope,
            expected_state,
            next_state: next_state.into(),
            changes: Vec::new(),
            report_new_unread,
            report_new_items_in: Vec::new(),
        }
    }
}

/// One genuinely new unread message discovered inside a sync transaction.
///
/// The runtime turns these into sync events; the store never sends anything.
/// `preview` is plain text from the message header, already capped so a hostile
/// server cannot grow an event payload.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewMailRef {
    pub item_id: String,
    pub folder_id: String,
    pub conversation_id: String,
    pub sender_name: String,
    pub sender_address: String,
    pub subject: String,
    pub preview: String,
    pub received_at_ms: i64,
}

/// Longest preview copied into [`NewMailRef`].
const NEW_MAIL_PREVIEW_CHARS: usize = 200;

impl NewMailRef {
    pub(crate) fn from_item(item: &ItemRecord) -> Self {
        let preview: String = item
            .preview
            .as_deref()
            .unwrap_or_default()
            .chars()
            .take(NEW_MAIL_PREVIEW_CHARS)
            .collect();
        Self {
            item_id: item.id.clone(),
            folder_id: item.folder_id.clone(),
            conversation_id: item.conversation_id.clone().unwrap_or_default(),
            sender_name: item
                .sender
                .as_ref()
                .and_then(|sender| sender.name.clone())
                .unwrap_or_default(),
            sender_address: item
                .sender
                .as_ref()
                .map(|sender| sender.address.clone())
                .unwrap_or_default(),
            subject: item.subject.clone(),
            preview,
            received_at_ms: item.received_at.unwrap_or_default(),
        }
    }
}

/// Counts from a committed sync batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SyncOutcome {
    pub scope: SyncScope,
    pub next_state: String,
    pub upserted_items: u32,
    pub deleted_items: u32,
    pub upserted_folders: u32,
    pub deleted_folders: u32,
    /// Items that were absent from the store before this batch, are unread and
    /// are not drafts. Empty unless the batch asked for reporting.
    #[serde(default)]
    pub new_unread: Vec<NewMailRef>,
    /// Genuinely new non-draft items in the folders the caller named.
    #[serde(default)]
    pub new_items: Vec<NewMailRef>,
}
