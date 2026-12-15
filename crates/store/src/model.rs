use serde::{Deserialize, Serialize};

/// A person in a mail header.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Participant {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub address: String,
}

/// A folder row.
///
/// `id` is the Exchange folder id (not a local surrogate). `change_key` is kept
/// so a later write can detect stale state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct FolderRecord {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_key: Option<String>,
    #[serde(default)]
    pub unread_count: i64,
    #[serde(default)]
    pub total_count: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<i64>,
    #[serde(default)]
    pub is_deleted: bool,
    #[serde(default)]
    pub sort_order: i64,
}

/// What a meeting message says about which meeting it belongs to.
///
/// `key` is an opaque identity built by the sync layer from the meeting's UID
/// (or its calendar item) and the occurrence the message is about. Two
/// messages with the same key are about the same meeting occurrence. A message
/// the server gave no reliable identity for has `key: None` and is never
/// compared with another.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct MeetingIdentity {
    /// `request`, `cancellation`, `response` or `outdated`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The organizer's revision counter (`AppointmentSequenceNumber`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i64>,
    /// When the organizer produced this version (`DateTimeStamp`), UNIX ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stamp: Option<i64>,
}

impl MeetingIdentity {
    /// Whether `self`, received at `received`, is a later version of the same
    /// meeting than `other`, received at `other_received`.
    ///
    /// The organizer's own counters decide when both sides carry them and
    /// differ. A pair they cannot separate (the same version sent twice, or no
    /// counters) falls back to arrival order, so exactly one of two copies of a
    /// version stays current. Messages of different meetings or occurrences are
    /// never newer than each other.
    pub fn is_newer_than(
        &self,
        received: Option<i64>,
        other: &MeetingIdentity,
        other_received: Option<i64>,
    ) -> bool {
        if self.key.is_none() || self.key != other.key {
            return false;
        }
        if let (Some(mine), Some(theirs)) = (self.sequence, other.sequence)
            && mine != theirs
        {
            return mine > theirs;
        }
        if let (Some(mine), Some(theirs)) = (self.stamp, other.stamp)
            && mine != theirs
        {
            return mine > theirs;
        }
        match (received, other_received) {
            (Some(mine), Some(theirs)) => mine > theirs,
            _ => false,
        }
    }
}

/// An item header row.
///
/// Bodies and attachment bytes are deliberately not part of this record. The
/// body lives in [`MessageBody`] and attachment metadata in
/// [`AttachmentRecord`], so list and sync paths can stay header-sized.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ItemRecord {
    pub id: String,
    pub folder_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub subject: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender: Option<Participant>,
    #[serde(default)]
    pub to: Vec<Participant>,
    #[serde(default)]
    pub cc: Vec<Participant>,
    #[serde(default)]
    pub bcc: Vec<Participant>,
    /// `Reply-To` recipients, filled when a message body is fetched.
    #[serde(default)]
    pub reply_to: Vec<Participant>,
    /// UNIX milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub received_at: Option<i64>,
    /// UNIX milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_at: Option<i64>,
    #[serde(default)]
    pub is_read: bool,
    /// Active follow-up flag; `None` means the server did not supply a status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flagged: Option<bool>,
    #[serde(default)]
    pub is_draft: bool,
    #[serde(default)]
    pub has_attachments: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub importance: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    /// EWS `ChangeKey`; absent for local drafts that have not been saved yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<i64>,
    /// Set for meeting requests, replies and cancellations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting: Option<MeetingIdentity>,
}

/// Sanitized message content, fetched on demand.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct MessageBody {
    pub item_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Sanitized HTML of the unique part only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unique_html: Option<String>,
    /// Plain text of the unique part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unique_text: Option<String>,
    /// Serialized quoted parts, newest first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts_json: Option<String>,
    /// Body schema version. Bodies older than the current reader contract are
    /// fetched again on demand.
    #[serde(default)]
    pub version: i64,
    /// UNIX milliseconds.
    pub fetched_at: i64,
}

/// Attachment metadata. Bytes live in the content-addressed cache, addressed by
/// `content_hash`/`cache_path`; this crate never stores attachment bytes in the
/// database.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct AttachmentRecord {
    pub id: String,
    pub item_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<i64>,
    #[serde(default)]
    pub is_inline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_path: Option<String>,
}
