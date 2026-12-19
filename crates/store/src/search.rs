use serde::{Deserialize, Serialize};

use crate::model::ItemRecord;

pub const DEFAULT_SEARCH_LIMIT: u32 = 50;

/// A local search request.
///
/// `text` is matched against the FTS5 index; the other fields are SQL filters
/// over the same item rows. Empty `text` becomes a filtered list ordered by
/// received time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SearchQuery {
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub unread_only: bool,
    #[serde(default)]
    pub flagged_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_attachments: Option<bool>,
    /// Inclusive lower bound on `received_at`, UNIX milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub received_after: Option<i64>,
    /// Inclusive upper bound on `received_at`, UNIX milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub received_before: Option<i64>,
    /// Return one row per conversation within each folder: the newest item of
    /// the thread. Items without a conversation id are their own thread. Only
    /// applies to listings without `text`; `total` then counts conversations.
    #[serde(default)]
    pub group_by_conversation: bool,
    /// Group by conversation across all folders instead of within one folder.
    /// Used by smart views and category filters (D2).
    #[serde(default)]
    pub cross_folder: bool,
    /// Folder ids never returned (Deleted Items, Junk, Drafts for cross-folder).
    #[serde(default)]
    pub exclude_folders: Vec<String>,
    /// Normalized category key; matches a conversation when any item carries it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Effective triage view label (user override wins) from `triage_results`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triage_view: Option<String>,
    /// Focused (`true`) or Other (`false`). Unclassified mail is Focused (D3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused: Option<bool>,
    #[serde(default = "default_limit")]
    pub limit: u32,
    #[serde(default)]
    pub offset: u32,
}

fn default_limit() -> u32 {
    DEFAULT_SEARCH_LIMIT
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            text: String::new(),
            folder_id: None,
            unread_only: false,
            flagged_only: false,
            has_attachments: None,
            received_after: None,
            received_before: None,
            group_by_conversation: false,
            cross_folder: false,
            exclude_folders: Vec::new(),
            category: None,
            triage_view: None,
            focused: None,
            limit: DEFAULT_SEARCH_LIMIT,
            offset: 0,
        }
    }
}

impl SearchQuery {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

/// One search result. `rank` is SQLite FTS5 `bm25` (lower is better); it is
/// `None` when the query had no text and the result is a filtered listing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SearchHit {
    pub item: ItemRecord,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<f64>,
}

/// A page of local search results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    pub total: u64,
    pub limit: u32,
    pub offset: u32,
}
