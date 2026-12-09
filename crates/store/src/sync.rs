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
    ItemUpserted { item: ItemRecord },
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SyncBatch {
    pub scope: SyncScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_state: Option<String>,
    pub next_state: String,
    #[serde(default)]
    pub changes: Vec<SyncChange>,
}

impl SyncBatch {
    pub fn new(
        scope: SyncScope,
        expected_state: Option<String>,
        next_state: impl Into<String>,
    ) -> Self {
        Self {
            scope,
            expected_state,
            next_state: next_state.into(),
            changes: Vec::new(),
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
}
