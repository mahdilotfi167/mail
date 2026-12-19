//! Typed presentation models and EWS/store-to-UI mapping.
//!
//! The shapes here mirror `apps/desktop/CONTRACT.md` and the TypeScript types in
//! `apps/desktop/ui/src/api/types.ts`. They are deliberately separate from the
//! native `mail-agent-store` and `mail-agent-ews` records: the store is
//! header-sized and account-agnostic, while the UI contract is camelCase and
//! includes display-only fields.
//!
//! This module is the only place that should decide how a native record becomes
//! a UI value. Wiring code should call these functions and serialize the result;
//! it should not build the contract structs by hand.
//!
//! # Current gaps
//!
//! These are honest gaps in the native APIs available at the time of writing,
//! not permission to invent values:
//!
//! - Neither `ItemRecord` nor the EWS `Item` carries a flag/star state, a
//!   meeting marker, or calendar start/end fields. Those mappings therefore
//!   default to `false`/`None`. Add the fields to the DTOs when the source
//!   records grow them; no UI shape change is needed.
//! - EWS `ItemBody` is raw HTML. Sanitize it with `mail-agent-sanitize` before
//!   handing it to [`message_from_ews`] when the caller wants `mode: paper`.
//   `mode: paper` itself only says the UI may render rich HTML in its sandboxed
//!   frame.
//! - Account ids are supplied by the caller because neither store rows nor EWS
//!   values know which account connection produced them.
//! - Calendar event responses are not available from the current EWS value
//!   types. [`CalendarEvent`] is defined now so the EWS author can fill it in
//!   without changing the IPC shape; only calendar folders and contacts have
//!   mappings below. An EWS `Contact` item likewise exposes no structured
//!   title/company/email fields in `Item`, so contact DTOs are built from
//!   `Mailbox`/`Participant` values.
//!
//! # Names
//!
//! Exported mapping names follow the source: `from_store` for
//! `mail-agent-store` records and `from_ews` for `mail-agent-ews` values. The
//! response envelopes match the TypeScript names in the UI API.

use std::collections::HashSet;

use mail_agent_ews as ews;
use mail_agent_store as store;
use serde::{Deserialize, Serialize};

/// Opaque native identifier, serialized as a string.
pub type Id = String;
/// ISO 8601 timestamp, serialized as a string.
pub type Iso = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FolderKind {
    Inbox,
    Drafts,
    Sent,
    Archive,
    Deleted,
    Junk,
    Outbox,
    Custom,
}

impl FolderKind {
    /// Resolve an EWS distinguished folder id such as `inbox` or `sentitems`.
    ///
    /// A folder's own `FolderId` does not retain its distinguished name, so the
    /// sync/wiring layer must remember which well-known folders it requested.
    pub fn from_distinguished_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "inbox" => Some(Self::Inbox),
            "drafts" => Some(Self::Drafts),
            "sentitems" | "sent" => Some(Self::Sent),
            "archive" => Some(Self::Archive),
            "deleteditems" | "deleted" => Some(Self::Deleted),
            "junkemail" | "junk" => Some(Self::Junk),
            "outbox" => Some(Self::Outbox),
            _ => None,
        }
    }
}

/// A category name with the color resolved from the master list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryTag {
    pub name: String,
    pub color: CategoryColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CategoryColor {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    Gray,
    Brown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AttachmentKind {
    File,
    Image,
    Calendar,
    Document,
    Archive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MailBodyMode {
    Text,
    Adaptive,
    Paper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Importance {
    High,
    #[default]
    Normal,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TriageLabel {
    NeedsReply,
    WaitingReply,
    NeedsAction,
    Fyi,
    Newsletter,
    Notification,
    Done,
    Vip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MeetingResponse {
    NeedsAction,
    Accepted,
    Tentative,
    Declined,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: Id,
    pub account_id: Id,
    pub parent_id: Option<Id>,
    pub name: String,
    pub kind: FolderKind,
    pub unread: u32,
    pub total: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    pub name: String,
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: Id,
    pub name: String,
    pub size: u64,
    pub mime: String,
    pub kind: AttachmentKind,
    /// `is_inline` and referenced by a matching `cid:` image in the body.
    #[serde(default)]
    pub inline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dangerous: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    pub id: Id,
    pub account_id: Id,
    pub folder_id: Id,
    pub subject: String,
    pub participants: Vec<Contact>,
    pub preview: String,
    pub received_at: Iso,
    pub unread_count: u32,
    pub message_count: u32,
    pub has_attachments: bool,
    pub flagged: bool,
    /// Exact message for the list flag action: newest flagged in scope, or
    /// newest in scope when none is flagged. Never a conversation ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flag_target_id: Option<Id>,
    pub categories: Vec<CategoryColor>,
    pub importance: Importance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_tags: Option<Vec<CategoryTag>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_triage: Option<TriageLabel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailBody {
    pub mode: MailBodyMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
}

/// The reader's view of a message body: the unique part plus quoted history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailContent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub split: ContentSplit,
    #[serde(default)]
    pub quoted: Vec<QuotedMessage>,
    /// The original message's headers when this message is a forward whose
    /// body opened with them. Shown as UI, not as content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forwarded: Option<QuotedHeaders>,
    /// True when the native sanitizer flattened an over-limit body to plain
    /// paragraphs. The UI shows a quiet notice with its text.
    #[serde(default)]
    pub simplified: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContentSplit {
    Server,
    Heuristic,
    #[default]
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotedHeaders {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Contact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<String>,
    #[serde(default)]
    pub to: Vec<Contact>,
    #[serde(default)]
    pub cc: Vec<Contact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotedMessage {
    pub headers: QuotedHeaders,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Set when this quote duplicates a message already shown in the thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_thread_message_id: Option<Id>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meeting {
    pub id: Id,
    pub title: String,
    pub start: Iso,
    pub end: Iso,
    pub time_zone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// Omitted when a meeting response does not identify its organizer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organizer: Option<Contact>,
    pub attendees: Vec<Contact>,
    pub my_response: MeetingResponse,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflicts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online_url: Option<String>,
    /// How many of the reader's own meetings overlap this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict_count: Option<u32>,
    /// What this message is: the invitation itself, someone's answer to it, or
    /// its cancellation. Only an invitation can be answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<MeetingKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_day: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurring: Option<bool>,
    /// A newer version of the invitation exists, so this one cannot be answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_of_date: Option<bool>,
    /// Names the meeting occurrence this message is about. Two messages with
    /// the same key are about the same meeting. Absent when the server gave no
    /// reliable identity, in which case nothing is ever matched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_key: Option<String>,
    /// The organizer's revision counter for this version of the meeting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i64>,
    /// When the organizer produced this version, UNIX milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stamp: Option<i64>,
    /// For a reply: the person who answered and what they said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replier: Option<MeetingReplier>,
    /// Invitees and the answer Exchange has recorded for each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invitees: Option<Vec<MeetingInvitee>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MeetingKind {
    Request,
    Response,
    Cancellation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingReplier {
    pub contact: Contact,
    pub response: MeetingResponse,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingInvitee {
    pub contact: Contact,
    pub optional: bool,
    pub response: MeetingResponse,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailMessage {
    pub id: Id,
    pub conversation_id: Id,
    pub account_id: Id,
    pub folder_id: Id,
    pub from: Contact,
    pub to: Vec<Contact>,
    pub cc: Vec<Contact>,
    pub bcc: Vec<Contact>,
    pub subject: String,
    pub preview: String,
    pub received_at: Iso,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_at: Option<Iso>,
    pub unread: bool,
    pub flagged: bool,
    pub categories: Vec<CategoryColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_tags: Option<Vec<CategoryTag>>,
    pub importance: Importance,
    pub body: MailBody,
    /// The reader's unique content plus quoted history.
    pub content: MailContent,
    #[serde(default)]
    pub reply_to: Vec<Contact>,
    /// True when the sender address is the connected account.
    #[serde(default)]
    pub is_me: bool,
    pub attachments: Vec<Attachment>,
    pub external_sender: bool,
    pub remote_content: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting: Option<Meeting>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Calendar {
    pub id: Id,
    pub name: String,
    pub color: CategoryColor,
    pub visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    pub id: Id,
    pub calendar_id: Id,
    pub title: String,
    pub start: Iso,
    pub end: Iso,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_day: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attendees: Option<Vec<Contact>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// The event body prepared like a mail body: sanitized HTML plus text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<MailContent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<MeetingResponse>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tentative: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declined: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListConversationsResponse {
    pub items: Vec<ConversationSummary>,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetConversationResponse {
    pub summary: ConversationSummary,
    pub messages: Vec<MailMessage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetMessageResponse {
    pub message: MailMessage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub items: Vec<ConversationSummary>,
    pub total: u64,
    pub server_searched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeopleResponse {
    pub people: Vec<Contact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEventsResponse {
    pub events: Vec<CalendarEvent>,
}

// ---------------------------------------------------------------------------
// Folder and calendar mappings
// ---------------------------------------------------------------------------

/// Map a store folder row.
///
/// `kind` is supplied by the hierarchy/sync layer: the store keeps the Exchange
/// folder id, not the distinguished name used to request it.
pub fn folder_from_store(
    record: &store::FolderRecord,
    account_id: &str,
    kind: FolderKind,
) -> Folder {
    let id = record.id.clone();
    Folder {
        name: non_empty(&record.display_name)
            .map(str::to_owned)
            .unwrap_or_else(|| id.clone()),
        id,
        account_id: account_id.to_owned(),
        parent_id: record.parent_id.clone(),
        kind,
        unread: clamp_count(record.unread_count),
        total: clamp_count(record.total_count),
        pinned: None,
    }
}

/// Map an EWS folder value.
pub fn folder_from_ews(folder: &ews::Folder, account_id: &str, kind: FolderKind) -> Folder {
    let id = folder.id.as_str().to_owned();
    Folder {
        name: folder
            .display_name
            .as_deref()
            .and_then(non_empty)
            .map(str::to_owned)
            .unwrap_or_else(|| id.clone()),
        id,
        account_id: account_id.to_owned(),
        parent_id: folder
            .parent_id
            .as_ref()
            .map(|parent| parent.as_str().to_owned()),
        kind,
        unread: folder.unread_count.unwrap_or(0),
        total: folder.total_count.unwrap_or(0),
        pinned: None,
    }
}

/// Map a store folder that represents a calendar collection.
pub fn calendar_from_store_folder(record: &store::FolderRecord, color: CategoryColor) -> Calendar {
    let id = record.id.clone();
    Calendar {
        name: non_empty(&record.display_name)
            .map(str::to_owned)
            .unwrap_or_else(|| id.clone()),
        id,
        color,
        visible: !record.is_deleted,
        primary: None,
    }
}

/// Map an EWS calendar folder value.
pub fn calendar_from_ews_folder(folder: &ews::Folder, color: CategoryColor) -> Calendar {
    let id = folder.id.as_str().to_owned();
    Calendar {
        name: folder
            .display_name
            .as_deref()
            .and_then(non_empty)
            .map(str::to_owned)
            .unwrap_or_else(|| id.clone()),
        id,
        color,
        visible: true,
        primary: None,
    }
}

// ---------------------------------------------------------------------------
// Contact mappings
// ---------------------------------------------------------------------------

pub fn contact_from_store(participant: &store::Participant) -> Contact {
    contact(participant.name.as_deref(), &participant.address)
}

pub fn contact_from_ews(mailbox: &ews::Mailbox) -> Contact {
    contact(
        mailbox.name.as_deref(),
        mailbox.address.as_deref().unwrap_or(""),
    )
}

fn contact(name: Option<&str>, email: &str) -> Contact {
    let email = email.trim().to_owned();
    let name = name
        .and_then(non_empty)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if email.is_empty() {
                "Unknown".to_owned()
            } else {
                email.clone()
            }
        });
    Contact {
        id: None,
        name,
        email,
        title: None,
        company: None,
        external: None,
        directory: None,
    }
}

/// Whether a sender is outside the account's own mail domain.
///
/// This is only a domain comparison. Corporate alias domains and shared
/// addresses need configuration the native APIs do not expose yet.
pub fn is_external_sender(sender_email: &str, account_email: &str) -> bool {
    match (mail_domain(sender_email), mail_domain(account_email)) {
        (Some(sender), Some(account)) => !sender.eq_ignore_ascii_case(account),
        _ => false,
    }
}

/// Case-insensitive address comparison used for the "me" flag.
pub fn same_address(left: &str, right: &str) -> bool {
    left.trim().eq_ignore_ascii_case(right.trim())
}

fn mail_domain(email: &str) -> Option<&str> {
    let (_, domain) = email.rsplit_once('@')?;
    let domain = domain.trim();
    (!domain.is_empty()).then_some(domain)
}

// ---------------------------------------------------------------------------
// Conversation summaries
// ---------------------------------------------------------------------------

pub fn conversation_summary_from_store_item(
    item: &store::ItemRecord,
    account_id: &str,
) -> ConversationSummary {
    ConversationSummary {
        id: conversation_id(&item.conversation_id, &item.id),
        account_id: account_id.to_owned(),
        folder_id: item.folder_id.clone(),
        subject: item.subject.clone(),
        participants: participants_from_store_item(item),
        preview: item.preview.clone().unwrap_or_default(),
        received_at: received_at_from_store(item),
        unread_count: if item.is_read { 0 } else { 1 },
        message_count: 1,
        has_attachments: item.has_attachments,
        flagged: item.flagged == Some(true),
        flag_target_id: Some(item.id.clone()),
        categories: category_colors(&item.categories),
        category_tags: Some(category_tags_from_strings(&item.categories)),
        importance: importance_from_label(item.importance.as_deref()),
        draft: Some(item.is_draft),
        meeting: None,
        ai_triage: None,
        ai_summary: None,
    }
}

/// Aggregate a conversation's store rows into one summary.
///
/// The newest row supplies the subject, preview, folder and received time;
/// participants, unread count, attachments, categories and importance are
/// combined across all rows. A summary is flagged if any supplied message has
/// an active flag. The caller chooses the folder (list) or mailbox (reader) scope.
pub fn conversation_summary_from_store_items(
    items: &[store::ItemRecord],
    account_id: &str,
) -> Option<ConversationSummary> {
    let latest = items
        .iter()
        .max_by_key(|item| item.received_at.or(item.sent_at).unwrap_or(i64::MIN))?;
    let latest_flagged = items
        .iter()
        .filter(|item| item.flagged == Some(true))
        .max_by_key(|item| item.received_at.or(item.sent_at).unwrap_or(i64::MIN));
    let subject = non_empty(&latest.subject)
        .map(str::to_owned)
        .or_else(|| first_non_empty(items.iter().rev().map(|item| item.subject.as_str())))
        .unwrap_or_default();
    let preview = latest
        .preview
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            first_non_empty(
                items
                    .iter()
                    .rev()
                    .filter_map(|item| item.preview.as_deref()),
            )
            .unwrap_or_default()
        });
    Some(ConversationSummary {
        id: conversation_id(&latest.conversation_id, &latest.id),
        account_id: account_id.to_owned(),
        folder_id: latest.folder_id.clone(),
        subject,
        participants: participants_from_store_items(items),
        preview,
        received_at: received_at_from_store(latest),
        unread_count: count_u32(items.iter().filter(|item| !item.is_read).count()),
        message_count: count_u32(items.len()),
        has_attachments: items.iter().any(|item| item.has_attachments),
        flagged: latest_flagged.is_some(),
        flag_target_id: Some(latest_flagged.unwrap_or(latest).id.clone()),
        categories: category_colors_from_store_items(items),
        category_tags: Some(category_tags_from_store_items(items)),
        importance: max_importance(items.iter().map(|item| item.importance.as_deref())),
        draft: Some(items.iter().any(|item| item.is_draft)),
        meeting: None,
        ai_triage: None,
        ai_summary: None,
    })
}

pub fn conversation_summary_from_ews_item(
    item: &ews::Item,
    account_id: &str,
    folder_id: &str,
) -> ConversationSummary {
    ConversationSummary {
        id: conversation_id(&item.conversation_id, item.id.as_str()),
        account_id: account_id.to_owned(),
        folder_id: folder_id.to_owned(),
        subject: item.subject.clone().unwrap_or_default(),
        participants: participants_from_ews_item(item),
        preview: ews_preview(item),
        received_at: item
            .received_at
            .clone()
            .or_else(|| item.sent_at.clone())
            .unwrap_or_default(),
        unread_count: if item.is_read == Some(false) { 1 } else { 0 },
        message_count: 1,
        has_attachments: item.has_attachments.unwrap_or(false),
        flagged: item.flag_status == Some(ews::FlagStatus::Flagged),
        flag_target_id: Some(item.id.id.clone()),
        categories: category_colors(&item.categories),
        category_tags: Some(category_tags_from_strings(&item.categories)),
        importance: importance_from_label(item.importance.as_deref()),
        draft: None,
        meeting: None,
        ai_triage: None,
        ai_summary: None,
    }
}

/// Aggregate EWS item headers into one summary.
///
/// Rows are assumed to be real messages for one conversation. `received_at`
/// values are compared as strings, which is correct for the normalized ISO
/// timestamps the EWS client returns.
pub fn conversation_summary_from_ews_items(
    items: &[ews::Item],
    account_id: &str,
    folder_id: &str,
) -> Option<ConversationSummary> {
    let latest = items.iter().max_by_key(|item| {
        item.received_at
            .clone()
            .or_else(|| item.sent_at.clone())
            .unwrap_or_default()
    })?;
    let subject = latest
        .subject
        .as_deref()
        .and_then(non_empty)
        .map(str::to_owned)
        .or_else(|| {
            first_non_empty(
                items
                    .iter()
                    .rev()
                    .filter_map(|item| item.subject.as_deref()),
            )
        })
        .unwrap_or_default();
    let preview = latest
        .body_preview
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            first_non_empty(
                items
                    .iter()
                    .rev()
                    .filter_map(|item| item.body_preview.as_deref()),
            )
            .unwrap_or_default()
        });
    Some(ConversationSummary {
        id: conversation_id(&latest.conversation_id, latest.id.as_str()),
        account_id: account_id.to_owned(),
        folder_id: folder_id.to_owned(),
        subject,
        participants: participants_from_ews_items(items),
        preview,
        received_at: latest
            .received_at
            .clone()
            .or_else(|| latest.sent_at.clone())
            .unwrap_or_default(),
        unread_count: count_u32(
            items
                .iter()
                .filter(|item| item.is_read == Some(false))
                .count(),
        ),
        message_count: count_u32(items.len()),
        has_attachments: items
            .iter()
            .any(|item| item.has_attachments.unwrap_or(false)),
        flagged: items
            .iter()
            .any(|item| item.flag_status == Some(ews::FlagStatus::Flagged)),
        flag_target_id: items
            .iter()
            .filter(|item| item.flag_status == Some(ews::FlagStatus::Flagged))
            .max_by_key(|item| {
                item.received_at
                    .as_deref()
                    .or(item.sent_at.as_deref())
                    .unwrap_or_default()
            })
            .or(Some(latest))
            .map(|item| item.id.id.clone()),
        categories: category_colors_from_ews_items(items),
        category_tags: Some(category_tags_from_ews_items(items)),
        importance: max_importance(items.iter().map(|item| item.importance.as_deref())),
        draft: None,
        meeting: None,
        ai_triage: None,
        ai_summary: None,
    })
}

// ---------------------------------------------------------------------------
// Stored content parts
// ---------------------------------------------------------------------------

/// Serializable mirror of the sanitizer's quoted parts, written by the sync
/// engine into `bodies.parts_json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct StoredMailParts {
    #[serde(default)]
    pub split: String,
    #[serde(default)]
    pub quoted: Vec<StoredQuotedPart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forwarded: Option<StoredQuotedHeaders>,
    #[serde(default)]
    pub simplified: bool,
    /// What the message says about a meeting, when it is a request, a reply or
    /// a cancellation. Stored beside the body so the reader needs no request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting: Option<StoredMeeting>,
}

/// A meeting as the message describes it. Times are the server's UTC strings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredMeeting {
    /// `request`, `response` or `cancellation`.
    pub kind: String,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default)]
    pub all_day: bool,
    #[serde(default)]
    pub time_zone: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub organizer: Option<StoredPerson>,
    #[serde(default)]
    pub required: Vec<StoredAttendee>,
    #[serde(default)]
    pub optional: Vec<StoredAttendee>,
    /// `NoResponseReceived`, `Accept`, `Tentative`, `Decline` or `Organizer`.
    #[serde(default)]
    pub response: Option<String>,
    #[serde(default)]
    pub out_of_date: bool,
    #[serde(default)]
    pub recurring: bool,
    #[serde(default)]
    pub online: bool,
    #[serde(default)]
    pub conflicts: u32,
    #[serde(default)]
    pub adjacent: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredPerson {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub email: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredAttendee {
    pub person: StoredPerson,
    #[serde(default)]
    pub response: Option<String>,
}

fn stored_person(mailbox: &ews::Mailbox) -> StoredPerson {
    StoredPerson {
        name: mailbox.name.clone(),
        email: mailbox.address.clone().unwrap_or_default(),
    }
}

/// `request`, `response` or `cancellation`.
pub(crate) fn meeting_kind_label(item: &ews::Item, info: &ews::MeetingInfo) -> &'static str {
    if info.is_cancelled {
        "cancellation"
    } else if item
        .item_class
        .as_deref()
        .is_some_and(|class| class.starts_with("IPM.Schedule.Meeting.Resp"))
    {
        "response"
    } else {
        "request"
    }
}

/// The meeting facts of an EWS item, or `None` for anything that is not a
/// meeting message.
pub(crate) fn stored_meeting(item: &ews::Item) -> Option<StoredMeeting> {
    let info = item.meeting.as_ref()?;
    let kind = meeting_kind_label(item, info);
    let attendees = |list: &[ews::Attendee]| -> Vec<StoredAttendee> {
        list.iter()
            .map(|attendee| StoredAttendee {
                person: stored_person(&attendee.mailbox),
                response: attendee.response.clone(),
            })
            .collect()
    };
    Some(StoredMeeting {
        kind: kind.to_owned(),
        start: item.start.clone(),
        end: item.end.clone(),
        all_day: item.is_all_day.unwrap_or(false),
        time_zone: info.time_zone.clone(),
        location: item
            .location
            .clone()
            .filter(|value| !value.trim().is_empty()),
        organizer: info.organizer.as_ref().map(stored_person),
        required: attendees(&info.required),
        optional: attendees(&info.optional),
        response: info.response_type.clone(),
        // `Outdated` is the server's own word for a request a newer one replaced.
        out_of_date: info.is_out_of_date || info.request_type.as_deref() == Some("Outdated"),
        recurring: info.is_recurring,
        online: info.is_online_meeting,
        conflicts: info.conflicting_meetings,
        adjacent: info.adjacent_meetings,
    })
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct StoredQuotedPart {
    #[serde(default)]
    pub html: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub headers: StoredQuotedHeaders,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct StoredQuotedHeaders {
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub sent: Option<String>,
    #[serde(default)]
    pub to: Vec<String>,
    #[serde(default)]
    pub cc: Vec<String>,
    #[serde(default)]
    pub subject: Option<String>,
}

/// Serializes the sanitizer's split into the store's opaque `parts_json`.
pub(crate) fn stored_parts_json(parts: &mail_agent_sanitize::MailContentParts) -> String {
    let stored = StoredMailParts {
        split: parts.split.as_str().to_owned(),
        quoted: parts
            .quoted
            .iter()
            .map(|part| StoredQuotedPart {
                html: part.html.clone(),
                text: part.text.clone(),
                headers: StoredQuotedHeaders {
                    from: part.headers.from.clone(),
                    sent: part.headers.sent.clone(),
                    to: part.headers.to.clone(),
                    cc: part.headers.cc.clone(),
                    subject: part.headers.subject.clone(),
                },
            })
            .collect(),
        forwarded: parts.forwarded.as_ref().map(|headers| StoredQuotedHeaders {
            from: headers.from.clone(),
            sent: headers.sent.clone(),
            to: headers.to.clone(),
            cc: headers.cc.clone(),
            subject: headers.subject.clone(),
        }),
        simplified: parts.simplified,
        meeting: None,
    };
    serde_json::to_string(&stored)
        .unwrap_or_else(|_| "{\"split\":\"none\",\"quoted\":[]}".to_owned())
}

/// The subject of the forwarded message, when a body is a forward with no text
/// of its own.
pub(crate) fn forwarded_subject(parts_json: Option<&str>) -> Option<String> {
    let stored = serde_json::from_str::<StoredMailParts>(parts_json?).ok()?;
    stored
        .forwarded?
        .subject
        .filter(|subject| !subject.trim().is_empty())
}

fn content_from_store(body: Option<&store::MessageBody>) -> MailContent {
    let Some(body) = body else {
        return MailContent {
            html: None,
            text: None,
            split: ContentSplit::None,
            quoted: Vec::new(),
            forwarded: None,
            simplified: false,
        };
    };
    let has_unique = body
        .unique_html
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
        || body
            .unique_text
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty());
    let mut content = MailContent {
        html: body
            .unique_html
            .clone()
            .filter(|value| !value.trim().is_empty()),
        text: body
            .unique_text
            .clone()
            .filter(|value| !value.trim().is_empty()),
        split: ContentSplit::None,
        quoted: Vec::new(),
        forwarded: None,
        simplified: false,
    };
    let stored_parts = body
        .parts_json
        .as_deref()
        .and_then(|json| serde_json::from_str::<StoredMailParts>(json).ok());
    // A simplified body still says so even when its text is empty (for example
    // a message that was only an oversized image).
    content.simplified = stored_parts
        .as_ref()
        .is_some_and(|stored| stored.simplified);
    // A forward with nothing written in it has an empty unique part on
    // purpose. Falling back to the full body would print its headers again.
    let empty_forward = !has_unique
        && stored_parts
            .as_ref()
            .is_some_and(|stored| stored.forwarded.is_some());
    if (has_unique || empty_forward)
        && let Some(stored) = stored_parts
    {
        content.split = match stored.split.as_str() {
            "server" => ContentSplit::Server,
            "heuristic" => ContentSplit::Heuristic,
            _ => ContentSplit::None,
        };
        content.quoted = stored
            .quoted
            .into_iter()
            .map(quoted_message_from_stored)
            .collect();
        content.forwarded = stored.forwarded.map(quoted_headers_from_stored);
    }
    if !empty_forward && (content.html.is_none() || content.text.is_none()) {
        content.html = content.html.or_else(|| body.html.clone());
        content.text = content.text.or_else(|| body.text.clone());
    }
    content
}

fn quoted_headers_from_stored(headers: StoredQuotedHeaders) -> QuotedHeaders {
    QuotedHeaders {
        from: headers.from.as_deref().map(contact_from_header),
        sent: headers.sent,
        to: headers
            .to
            .iter()
            .map(|value| contact_from_header(value))
            .collect(),
        cc: headers
            .cc
            .iter()
            .map(|value| contact_from_header(value))
            .collect(),
        subject: headers.subject,
    }
}

fn quoted_message_from_stored(part: StoredQuotedPart) -> QuotedMessage {
    QuotedMessage {
        headers: quoted_headers_from_stored(part.headers),
        html: non_empty(&part.html).map(str::to_owned),
        text: non_empty(&part.text).map(str::to_owned),
        in_thread_message_id: None,
    }
}

fn contact_from_header(value: &str) -> Contact {
    let value = value.trim();
    if let Some((name, address)) = value.rsplit_once('<')
        && let Some(address) = address.trim().strip_suffix('>')
    {
        let name = name.trim().trim_matches('"');
        return contact(Some(name), address);
    }
    contact(None, value)
}

/// Hides quoted history that is already represented by another card.
///
/// Matching uses the same sender address and a high token overlap on the
/// quoted text. The display `Sent:` value is localized text, so it is not
/// parsed as a timestamp.
pub fn dedupe_quoted(messages: &mut [MailMessage]) {
    let snapshot: Vec<(Id, String, String)> = messages
        .iter()
        .map(|message| {
            (
                message.id.clone(),
                message.from.email.to_ascii_lowercase(),
                normalized_for_compare(message.content.text.as_deref().unwrap_or("")),
            )
        })
        .collect();

    for message in messages.iter_mut() {
        for quote in &mut message.content.quoted {
            let Some(from) = quote.headers.from.as_ref() else {
                continue;
            };
            let quote_text = normalized_for_compare(quote.text.as_deref().unwrap_or(""));
            if quote_text.is_empty() {
                continue;
            }
            let from_email = from.email.to_ascii_lowercase();
            let matched = snapshot.iter().find(|(id, email, text)| {
                id != &message.id
                    && email == &from_email
                    && text_similarity(&quote_text, text) > 0.8
            });
            if let Some((id, _, _)) = matched {
                quote.in_thread_message_id = Some(id.clone());
            }
        }
    }
}

fn normalized_for_compare(value: &str) -> String {
    value
        .split_whitespace()
        .take(120)
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn text_similarity(left: &str, right: &str) -> f64 {
    let left: HashSet<&str> = left.split_whitespace().collect();
    let right: HashSet<&str> = right.split_whitespace().collect();
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    let intersection = left.intersection(&right).count();
    intersection as f64 / left.union(&right).count() as f64
}

// ---------------------------------------------------------------------------
// Message detail
// ---------------------------------------------------------------------------

fn meeting_response_from_label(label: Option<&str>) -> MeetingResponse {
    match label.map(str::trim) {
        Some(value)
            if value.eq_ignore_ascii_case("Accept") || value.eq_ignore_ascii_case("Organizer") =>
        {
            MeetingResponse::Accepted
        }
        Some(value) if value.eq_ignore_ascii_case("Tentative") => MeetingResponse::Tentative,
        Some(value) if value.eq_ignore_ascii_case("Decline") => MeetingResponse::Declined,
        _ => MeetingResponse::NeedsAction,
    }
}

fn contact_from_stored_person(person: &StoredPerson) -> Contact {
    contact(person.name.as_deref(), &person.email)
}

/// The first http(s) link in a meeting's body that points at a known
/// conferencing service. Nothing is guessed: no link, no Join button.
fn online_meeting_url(body: Option<&store::MessageBody>) -> Option<String> {
    const HOSTS: [&str; 7] = [
        "teams.microsoft.com",
        "teams.live.com",
        "meet.google.com",
        "zoom.us",
        "webex.com",
        "meet.jit.si",
        "skype.com",
    ];
    let body = body?;
    let text = body
        .unique_text
        .as_deref()
        .or(body.text.as_deref())
        .unwrap_or_default();
    text.split(|c: char| {
        c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '(' | ')' | '[' | ']')
    })
    .filter(|word| word.starts_with("https://"))
    .map(|word| word.trim_end_matches(['.', ',', ';', ':', '!', '?']))
    .find(|url| {
        let host = url[8..].split(['/', '?', '#']).next().unwrap_or_default();
        let host = host.rsplit('@').next().unwrap_or(host);
        let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
        HOSTS
            .iter()
            .any(|known| host == *known || host.ends_with(&format!(".{known}")))
    })
    .map(str::to_owned)
}

/// Build the meeting card of a message from what was stored with its body.
/// A message that is not about a meeting has none.
pub(crate) fn meeting_from_store(
    item: &store::ItemRecord,
    body: Option<&store::MessageBody>,
    from: &Contact,
) -> Option<Meeting> {
    let stored = serde_json::from_str::<StoredMailParts>(body?.parts_json.as_deref()?)
        .ok()?
        .meeting?;
    let start = stored.start.clone()?;
    let end = stored.end.clone().unwrap_or_else(|| start.clone());
    let kind = match stored.kind.as_str() {
        "cancellation" => MeetingKind::Cancellation,
        "response" => MeetingKind::Response,
        _ => MeetingKind::Request,
    };
    let organizer = stored
        .organizer
        .as_ref()
        .filter(|person| {
            non_empty(&person.email).is_some()
                || person.name.as_deref().and_then(non_empty).is_some()
        })
        .map(contact_from_stored_person)
        .or_else(|| match kind {
            // A direct meeting response is addressed to the organizer, not
            // sent by them. Don't guess from the account, subject or CC list.
            MeetingKind::Response => {
                let [recipient] = item.to.as_slice() else {
                    return None;
                };
                let address = non_empty(&recipient.address)?;
                let sender = non_empty(&from.email)?;
                (!same_address(address, sender)).then(|| contact_from_store(recipient))
            }
            _ => Some(from.clone()),
        });
    let answer = meeting_response_from_label(stored.response.as_deref());
    let invitees: Vec<MeetingInvitee> = stored
        .required
        .iter()
        .map(|attendee| (attendee, false))
        .chain(stored.optional.iter().map(|attendee| (attendee, true)))
        .map(|(attendee, optional)| MeetingInvitee {
            contact: contact_from_stored_person(&attendee.person),
            optional,
            response: meeting_response_from_label(attendee.response.as_deref()),
        })
        .collect();
    let (my_response, replier) = match kind {
        MeetingKind::Request => (answer, None),
        // On a reply the answer belongs to whoever sent it, not to the reader.
        MeetingKind::Response => (
            MeetingResponse::NeedsAction,
            Some(MeetingReplier {
                contact: from.clone(),
                response: answer,
            }),
        ),
        MeetingKind::Cancellation => (MeetingResponse::NeedsAction, None),
    };
    Some(Meeting {
        id: item.id.clone(),
        title: item.subject.clone(),
        start,
        end,
        time_zone: stored.time_zone.clone().unwrap_or_default(),
        location: stored.location.clone(),
        organizer,
        attendees: invitees
            .iter()
            .map(|invitee| invitee.contact.clone())
            .collect(),
        my_response,
        // The server only says how many meetings overlap, not which ones.
        conflicts: None,
        conflict_count: (stored.conflicts > 0).then_some(stored.conflicts),
        online_url: online_meeting_url(body),
        kind: Some(kind),
        all_day: stored.all_day.then_some(true),
        recurring: stored.recurring.then_some(true),
        out_of_date: stored.out_of_date.then_some(true),
        identity_key: item
            .meeting
            .as_ref()
            .and_then(|identity| identity.key.clone()),
        sequence: item.meeting.as_ref().and_then(|identity| identity.sequence),
        stamp: item.meeting.as_ref().and_then(|identity| identity.stamp),
        replier,
        invitees: (!invitees.is_empty()).then_some(invitees),
    })
}

pub fn message_from_store(
    item: &store::ItemRecord,
    body: Option<&store::MessageBody>,
    attachments: &[store::AttachmentRecord],
    account_id: &str,
    account_email: Option<&str>,
) -> MailMessage {
    let full_body = body_from_store(body);
    let content = content_from_store(body);
    // A draft has no sender until it is sent: Exchange fills `From` in then.
    // Outlook shows the mailbox owner, so do the same instead of "Unknown".
    let from = match (&item.sender, account_email) {
        (Some(sender), _) => contact_from_store(sender),
        (None, Some(account)) if item.is_draft && !account.trim().is_empty() => {
            contact(None, account)
        }
        _ => unknown_sender(),
    };
    let preview = item
        .preview
        .clone()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            content
                .text
                .clone()
                .filter(|value| !value.trim().is_empty())
        })
        .unwrap_or_else(|| body_preview(&full_body));
    let external_sender = account_email
        .map(|account| is_external_sender(&from.email, account))
        .unwrap_or(false);
    let is_me = account_email.is_some_and(|account| same_address(&from.email, account));
    let meeting = meeting_from_store(item, body, &from);
    MailMessage {
        id: item.id.clone(),
        conversation_id: conversation_id(&item.conversation_id, &item.id),
        account_id: account_id.to_owned(),
        folder_id: item.folder_id.clone(),
        from,
        to: item.to.iter().map(contact_from_store).collect(),
        cc: item.cc.iter().map(contact_from_store).collect(),
        bcc: item.bcc.iter().map(contact_from_store).collect(),
        reply_to: item.reply_to.iter().map(contact_from_store).collect(),
        subject: item.subject.clone(),
        preview,
        received_at: received_at_from_store(item),
        sent_at: item.sent_at.map(iso8601_from_unix_millis),
        unread: !item.is_read,
        flagged: item.flagged == Some(true),
        categories: category_colors(&item.categories),
        category_tags: Some(category_tags_from_strings(&item.categories)),
        importance: importance_from_label(item.importance.as_deref()),
        body: full_body.clone(),
        content,
        is_me,
        attachments: attachments_from_store(attachments, full_body.html.as_deref()),
        external_sender,
        remote_content: full_body
            .html
            .as_deref()
            .is_some_and(html_has_remote_content),
        draft: Some(item.is_draft),
        meeting,
    }
}

/// Map an EWS item detail.
///
/// Sanitize `item.body` before calling this when it is HTML; this module does
/// not parse or clean mail HTML.
pub fn message_from_ews(
    item: &ews::Item,
    account_id: &str,
    folder_id: &str,
    account_email: Option<&str>,
) -> MailMessage {
    let body = body_from_ews(item.body.as_ref());
    let content = MailContent {
        html: body.html.clone(),
        text: body.text.clone(),
        split: ContentSplit::None,
        quoted: Vec::new(),
        forwarded: None,
        simplified: false,
    };
    let from = item
        .from
        .as_ref()
        .map(contact_from_ews)
        .unwrap_or_else(unknown_sender);
    let preview = item
        .body_preview
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| body_preview(&body));
    let external_sender = account_email
        .map(|account| is_external_sender(&from.email, account))
        .unwrap_or(false);
    let is_me = account_email.is_some_and(|account| same_address(&from.email, account));
    MailMessage {
        id: item.id.as_str().to_owned(),
        conversation_id: conversation_id(&item.conversation_id, item.id.as_str()),
        account_id: account_id.to_owned(),
        folder_id: folder_id.to_owned(),
        from,
        to: item.to.iter().map(contact_from_ews).collect(),
        cc: item.cc.iter().map(contact_from_ews).collect(),
        bcc: item.bcc.iter().map(contact_from_ews).collect(),
        reply_to: item.reply_to.iter().map(contact_from_ews).collect(),
        subject: item.subject.clone().unwrap_or_default(),
        preview,
        received_at: item
            .received_at
            .clone()
            .or_else(|| item.sent_at.clone())
            .unwrap_or_default(),
        sent_at: item.sent_at.clone(),
        unread: item.is_read == Some(false),
        flagged: item.flag_status == Some(ews::FlagStatus::Flagged),
        categories: category_colors(&item.categories),
        category_tags: Some(category_tags_from_strings(&item.categories)),
        importance: importance_from_label(item.importance.as_deref()),
        body: body.clone(),
        content,
        is_me,
        attachments: item
            .attachments
            .iter()
            .map(|attachment| {
                let mut mapped = attachment_from_ews(attachment);
                mapped.inline = attachment.is_inline
                    && attachment.content_id.as_deref().is_some_and(|cid| {
                        body.html
                            .as_deref()
                            .is_some_and(|html| html_has_content_id(html, cid))
                    });
                mapped
            })
            .collect(),
        external_sender,
        remote_content: body.html.as_deref().is_some_and(html_has_remote_content),
        draft: None,
        meeting: None,
    }
}

// ---------------------------------------------------------------------------
// Attachments
// ---------------------------------------------------------------------------

pub fn attachments_from_store(
    records: &[store::AttachmentRecord],
    body_html: Option<&str>,
) -> Vec<Attachment> {
    records
        .iter()
        .map(|record| attachment_from_store(record, body_html))
        .collect()
}

pub fn attachment_from_store(
    record: &store::AttachmentRecord,
    body_html: Option<&str>,
) -> Attachment {
    let name = non_empty(&record.name)
        .map(str::to_owned)
        .unwrap_or_else(|| "Attachment".to_owned());
    let mime = record
        .content_type
        .as_deref()
        .and_then(non_empty)
        .unwrap_or("application/octet-stream")
        .to_owned();
    Attachment {
        id: record.id.clone(),
        name: name.clone(),
        size: non_negative_size(record.size_bytes),
        kind: attachment_kind(&mime, &name),
        mime,
        inline: record.is_inline
            && record
                .content_id
                .as_deref()
                .is_some_and(|cid| body_html.is_some_and(|html| html_has_content_id(html, cid))),
        content_id: record.content_id.clone(),
        dangerous: dangerous_attachment(&name).then_some(true),
    }
}

pub fn attachment_from_ews(attachment: &ews::Attachment) -> Attachment {
    let name = attachment
        .name
        .as_deref()
        .and_then(non_empty)
        .map(str::to_owned)
        .unwrap_or_else(|| "Attachment".to_owned());
    let mime = attachment
        .content_type
        .as_deref()
        .and_then(non_empty)
        .unwrap_or("application/octet-stream")
        .to_owned();
    Attachment {
        id: attachment.id.as_str().to_owned(),
        name: name.clone(),
        size: attachment.size.unwrap_or(0),
        kind: attachment_kind(&mime, &name),
        mime,
        inline: attachment.is_inline,
        content_id: attachment.content_id.clone(),
        dangerous: dangerous_attachment(&name).then_some(true),
    }
}

/// Classify an attachment from its MIME type, falling back to its filename.
pub fn attachment_kind(mime: &str, name: &str) -> AttachmentKind {
    let mime = mime.to_ascii_lowercase();
    let extension = file_extension(name);
    if mime.starts_with("image/")
        || matches!(
            extension.as_deref(),
            Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "heic" | "tif" | "tiff")
        )
    {
        AttachmentKind::Image
    } else if mime.contains("calendar") || extension.as_deref() == Some("ics") {
        AttachmentKind::Calendar
    } else if mime.contains("zip")
        || mime.contains("rar")
        || mime.contains("7z")
        || mime.contains("tar")
        || mime.contains("gzip")
        || matches!(
            extension.as_deref(),
            Some("zip" | "rar" | "7z" | "tar" | "gz")
        )
    {
        AttachmentKind::Archive
    } else if mime.starts_with("text/")
        || mime.contains("pdf")
        || mime.contains("word")
        || mime.contains("document")
        || mime.contains("sheet")
        || mime.contains("presentation")
        || matches!(
            extension.as_deref(),
            Some(
                "pdf"
                    | "doc"
                    | "docx"
                    | "odt"
                    | "rtf"
                    | "xls"
                    | "xlsx"
                    | "ods"
                    | "ppt"
                    | "pptx"
                    | "odp"
                    | "txt"
                    | "csv"
            )
        )
    {
        AttachmentKind::Document
    } else {
        AttachmentKind::File
    }
}

/// Conservative executable/script extension check for the UI warning badge.
pub fn dangerous_attachment(name: &str) -> bool {
    matches!(
        file_extension(name).as_deref(),
        Some(
            "ade"
                | "adp"
                | "app"
                | "bat"
                | "cmd"
                | "com"
                | "cpl"
                | "exe"
                | "gadget"
                | "hta"
                | "inf"
                | "ins"
                | "isp"
                | "iso"
                | "jar"
                | "js"
                | "jse"
                | "lnk"
                | "mde"
                | "msc"
                | "msi"
                | "msp"
                | "mst"
                | "pif"
                | "ps1"
                | "reg"
                | "scr"
                | "sct"
                | "shb"
                | "sys"
                | "vb"
                | "vbe"
                | "vbs"
                | "wsf"
                | "wsh"
        )
    )
}

fn file_extension(name: &str) -> Option<String> {
    let (_, extension) = name.rsplit_once('.')?;
    let extension = extension.trim();
    (!extension.is_empty()).then(|| extension.to_ascii_lowercase())
}

fn non_negative_size(size: Option<i64>) -> u64 {
    size.filter(|value| *value > 0)
        .and_then(|value| u64::try_from(value).ok())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Shared mapping helpers
// ---------------------------------------------------------------------------

/// Map EWS/store labels such as `High`, `Normal` and `Low`.
pub fn importance_from_label(label: Option<&str>) -> Importance {
    match label
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "high" => Importance::High,
        "low" => Importance::Low,
        _ => Importance::Normal,
    }
}

/// Map native category labels to the UI palette.
///
/// Known palette names match directly. Other labels get a stable palette color
/// so the same category keeps its color across sessions until the category
/// settings screen owns the mapping.
pub fn category_color(category: &str) -> CategoryColor {
    match category.trim().to_ascii_lowercase().as_str() {
        "red" => CategoryColor::Red,
        "orange" => CategoryColor::Orange,
        "yellow" => CategoryColor::Yellow,
        "green" => CategoryColor::Green,
        "teal" => CategoryColor::Teal,
        "blue" => CategoryColor::Blue,
        "purple" => CategoryColor::Purple,
        "pink" => CategoryColor::Pink,
        "gray" | "grey" => CategoryColor::Gray,
        "brown" => CategoryColor::Brown,
        _ => {
            const PALETTE: [CategoryColor; 10] = [
                CategoryColor::Red,
                CategoryColor::Orange,
                CategoryColor::Yellow,
                CategoryColor::Green,
                CategoryColor::Teal,
                CategoryColor::Blue,
                CategoryColor::Purple,
                CategoryColor::Pink,
                CategoryColor::Gray,
                CategoryColor::Brown,
            ];
            PALETTE[stable_hash(category) as usize % PALETTE.len()]
        }
    }
}

pub fn category_colors(categories: &[String]) -> Vec<CategoryColor> {
    let mut colors = Vec::new();
    let mut seen = HashSet::new();
    for category in categories {
        let color = category_color(category);
        if seen.insert(color) {
            colors.push(color);
        }
    }
    colors
}

/// Resolve preset index 0..24 (Microsoft's Outlook category table) onto the
/// 10-color design palette.
pub fn color_from_preset(preset: u8) -> CategoryColor {
    match preset {
        0 | 15 => CategoryColor::Red,
        1 | 16 => CategoryColor::Orange,
        2 | 17 => CategoryColor::Brown,
        3 | 18 => CategoryColor::Yellow,
        4 | 19 => CategoryColor::Green,
        5 | 20 => CategoryColor::Teal,
        6 | 21 => CategoryColor::Green,
        7 | 22 => CategoryColor::Blue,
        8 | 23 => CategoryColor::Purple,
        9 | 24 => CategoryColor::Pink,
        10..=14 => CategoryColor::Gray,
        _ => CategoryColor::Gray,
    }
}

pub fn category_tags_from_strings(names: &[String]) -> Vec<CategoryTag> {
    let mut tags = Vec::new();
    let mut seen = HashSet::new();
    for name in names {
        let key = mail_agent_store::normalize_for_search(name);
        if key.is_empty() || !seen.insert(key) {
            continue;
        }
        tags.push(CategoryTag {
            name: name.trim().to_owned(),
            color: category_color(name),
        });
    }
    tags
}

fn category_tags_from_store_items(items: &[store::ItemRecord]) -> Vec<CategoryTag> {
    let mut tags = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        for tag in category_tags_from_strings(&item.categories) {
            let key = mail_agent_store::normalize_for_search(&tag.name);
            if seen.insert(key) {
                tags.push(tag);
            }
        }
    }
    tags
}

fn category_tags_from_ews_items(items: &[ews::Item]) -> Vec<CategoryTag> {
    let mut tags = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        for tag in category_tags_from_strings(&item.categories) {
            let key = mail_agent_store::normalize_for_search(&tag.name);
            if seen.insert(key) {
                tags.push(tag);
            }
        }
    }
    tags
}

fn category_colors_from_store_items(items: &[store::ItemRecord]) -> Vec<CategoryColor> {
    let mut colors = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        for color in category_colors(&item.categories) {
            if seen.insert(color) {
                colors.push(color);
            }
        }
    }
    colors
}

fn category_colors_from_ews_items(items: &[ews::Item]) -> Vec<CategoryColor> {
    let mut colors = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        for color in category_colors(&item.categories) {
            if seen.insert(color) {
                colors.push(color);
            }
        }
    }
    colors
}

fn stable_hash(value: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Convert UNIX milliseconds to the contract's UTC ISO 8601 form.
pub fn iso8601_from_unix_millis(millis: i64) -> String {
    let seconds = millis.div_euclid(1_000);
    let milliseconds = millis.rem_euclid(1_000);
    let days = seconds.div_euclid(86_400);
    let seconds_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milliseconds:03}Z")
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let days = days_since_epoch + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    (
        year + i64::from(month <= 2),
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

fn conversation_id(conversation_id: &Option<String>, item_id: &str) -> String {
    conversation_id
        .as_deref()
        .and_then(non_empty)
        .unwrap_or(item_id)
        .to_owned()
}

fn received_at_from_store(item: &store::ItemRecord) -> Iso {
    iso8601_from_unix_millis(item.received_at.or(item.sent_at).unwrap_or(0))
}

fn participants_from_store_item(item: &store::ItemRecord) -> Vec<Contact> {
    let mut contacts = Vec::new();
    let mut seen = HashSet::new();
    if let Some(sender) = &item.sender {
        push_contact(&mut contacts, &mut seen, contact_from_store(sender));
    }
    for participant in item.to.iter().chain(item.cc.iter()) {
        push_contact(&mut contacts, &mut seen, contact_from_store(participant));
    }
    contacts
}

fn participants_from_store_items(items: &[store::ItemRecord]) -> Vec<Contact> {
    let mut contacts = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        if let Some(sender) = &item.sender {
            push_contact(&mut contacts, &mut seen, contact_from_store(sender));
        }
        for participant in item.to.iter().chain(item.cc.iter()) {
            push_contact(&mut contacts, &mut seen, contact_from_store(participant));
        }
    }
    contacts
}

fn participants_from_ews_item(item: &ews::Item) -> Vec<Contact> {
    let mut contacts = Vec::new();
    let mut seen = HashSet::new();
    if let Some(sender) = &item.from {
        push_contact(&mut contacts, &mut seen, contact_from_ews(sender));
    }
    for mailbox in item.to.iter().chain(item.cc.iter()) {
        push_contact(&mut contacts, &mut seen, contact_from_ews(mailbox));
    }
    contacts
}

fn participants_from_ews_items(items: &[ews::Item]) -> Vec<Contact> {
    let mut contacts = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        if let Some(sender) = &item.from {
            push_contact(&mut contacts, &mut seen, contact_from_ews(sender));
        }
        for mailbox in item.to.iter().chain(item.cc.iter()) {
            push_contact(&mut contacts, &mut seen, contact_from_ews(mailbox));
        }
    }
    contacts
}

fn push_contact(contacts: &mut Vec<Contact>, seen: &mut HashSet<String>, contact: Contact) {
    let key = if contact.email.trim().is_empty() {
        contact.name.to_ascii_lowercase()
    } else {
        contact.email.to_ascii_lowercase()
    };
    if seen.insert(key) {
        contacts.push(contact);
    }
}

pub(crate) fn unknown_contact() -> Contact {
    unknown_sender()
}

fn unknown_sender() -> Contact {
    Contact {
        id: None,
        name: "Unknown sender".to_owned(),
        email: String::new(),
        title: None,
        company: None,
        external: None,
        directory: None,
    }
}

fn body_from_store(body: Option<&store::MessageBody>) -> MailBody {
    let Some(body) = body else {
        return MailBody {
            mode: MailBodyMode::Text,
            text: None,
            html: None,
        };
    };
    let has_html = body
        .html
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty());
    MailBody {
        mode: if has_html {
            MailBodyMode::Paper
        } else {
            MailBodyMode::Text
        },
        text: body.text.clone(),
        html: body.html.clone(),
    }
}

fn body_from_ews(body: Option<&ews::ItemBody>) -> MailBody {
    let Some(body) = body else {
        return MailBody {
            mode: MailBodyMode::Text,
            text: None,
            html: None,
        };
    };
    match body.kind {
        ews::BodyType::Html if !body.value.trim().is_empty() => MailBody {
            mode: MailBodyMode::Paper,
            text: None,
            html: Some(body.value.clone()),
        },
        ews::BodyType::Html => MailBody {
            mode: MailBodyMode::Paper,
            text: None,
            html: None,
        },
        ews::BodyType::Text => MailBody {
            mode: MailBodyMode::Text,
            text: Some(body.value.clone()),
            html: None,
        },
    }
}

fn body_preview(body: &MailBody) -> String {
    body.text
        .as_deref()
        .map(|text| preview_from_text(text, 180))
        .unwrap_or_default()
}

pub(crate) fn preview_from_text(text: &str, limit: usize) -> String {
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = compact.chars();
    let mut preview = chars.by_ref().take(limit).collect::<String>();
    if chars.next().is_some() {
        preview.push('…');
    }
    preview
}

fn ews_preview(item: &ews::Item) -> String {
    item.body_preview
        .clone()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            item.body
                .as_ref()
                .filter(|body| body.kind == ews::BodyType::Text)
                .map(|body| preview_from_text(&body.value, 180))
        })
        .unwrap_or_default()
}

fn html_has_remote_content(html: &str) -> bool {
    let html = html.to_ascii_lowercase();
    [
        "src=\"http",
        "src='http",
        "src=http",
        "data-remote-src=\"http",
        "data-remote-src='http",
        "url(http",
        "url(\"http",
        "url('http",
        "background=\"http",
        "background='http",
    ]
    .iter()
    .any(|needle| html.contains(needle))
}

/// Whether a sanitized body references an inline `cid:` attachment.
fn html_has_content_id(html: &str, content_id: &str) -> bool {
    let html = html.to_ascii_lowercase();
    let content_id = content_id.to_ascii_lowercase();
    let content_id = content_id.trim().trim_matches(['<', '>']);
    html.contains(&format!("data-cid=\"{content_id}\""))
        || html.contains(&format!("data-cid='{content_id}'"))
}

fn max_importance<'a>(labels: impl Iterator<Item = Option<&'a str>>) -> Importance {
    labels
        .map(importance_from_label)
        .max_by_key(|importance| importance_rank(*importance))
        .unwrap_or_default()
}

fn importance_rank(importance: Importance) -> u8 {
    match importance {
        Importance::Low => 0,
        Importance::Normal => 1,
        Importance::High => 2,
    }
}

fn first_non_empty<'a>(values: impl Iterator<Item = &'a str>) -> Option<String> {
    values
        .map(str::trim)
        .find(|value| !value.is_empty())
        .map(str::to_owned)
}

fn non_empty(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty()).then_some(value)
}

fn clamp_count(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

fn count_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn participant(name: &str, address: &str) -> store::Participant {
        store::Participant {
            name: Some(name.to_owned()),
            address: address.to_owned(),
        }
    }

    fn item(conversation: &str, id: &str) -> store::ItemRecord {
        store::ItemRecord {
            id: id.to_owned(),
            folder_id: "folder-1".to_owned(),
            conversation_id: Some(conversation.to_owned()),
            subject: "Subject".to_owned(),
            sender: Some(participant("Mina", "mina@example.com")),
            to: vec![participant("Omid", "omid@example.com")],
            received_at: Some(1_704_067_200_000),
            is_read: false,
            is_draft: false,
            has_attachments: false,
            importance: Some("Normal".to_owned()),
            categories: vec!["Project".to_owned()],
            preview: Some("Hello".to_owned()),
            ..store::ItemRecord::default()
        }
    }

    #[test]
    fn flag_summary_uses_one_exact_item_and_keeps_message_state_separate() {
        let mut old = item("thread", "older");
        old.flagged = Some(true);
        let mut new = item("thread", "newest");
        new.received_at = old.received_at.map(|time| time + 1);
        new.flagged = Some(false);
        let summary =
            conversation_summary_from_store_items(&[old.clone(), new.clone()], "acct").unwrap();
        assert_eq!(summary.id, "thread");
        assert!(summary.flagged);
        assert_eq!(summary.flag_target_id.as_deref(), Some("older"));
        assert!(message_from_store(&old, None, &[], "acct", None).flagged);
        assert!(!message_from_store(&new, None, &[], "acct", None).flagged);
        old.flagged = Some(false);
        let summary = conversation_summary_from_store_items(&[old, new], "acct").unwrap();
        assert!(!summary.flagged);
        assert_eq!(summary.flag_target_id.as_deref(), Some("newest"));
    }

    #[test]
    fn contract_field_names_are_camel_case() {
        let folder = Folder {
            id: "f1".to_owned(),
            account_id: "a1".to_owned(),
            parent_id: None,
            name: "Inbox".to_owned(),
            kind: FolderKind::Inbox,
            unread: 1,
            total: 2,
            pinned: None,
        };
        let value = serde_json::to_value(folder).unwrap();
        assert_eq!(value["accountId"], "a1");
        assert!(value.get("account_id").is_none());
        assert!(value.get("parentId").unwrap().is_null());
        assert_eq!(value["kind"], "inbox");
    }

    #[test]
    fn maps_store_message_detail() {
        let item = item("conv-1", "msg-1");
        let body = store::MessageBody {
            item_id: "msg-1".to_owned(),
            html: Some("<img data-remote-src=\"https://tracker.example/pixel\">".to_owned()),
            text: Some("Hello there".to_owned()),
            ..store::MessageBody::default()
        };
        let attachments = [store::AttachmentRecord {
            id: "att-1".to_owned(),
            item_id: "msg-1".to_owned(),
            name: "photo.png".to_owned(),
            content_type: Some("image/png".to_owned()),
            size_bytes: Some(42),
            ..store::AttachmentRecord::default()
        }];
        let message = message_from_store(
            &item,
            Some(&body),
            &attachments,
            "acct-1",
            Some("mina@example.com"),
        );
        assert_eq!(message.conversation_id, "conv-1");
        assert_eq!(message.from.email, "mina@example.com");
        assert!(!message.external_sender);
        assert_eq!(message.body.mode, MailBodyMode::Paper);
        assert!(message.remote_content);
        assert_eq!(message.attachments[0].kind, AttachmentKind::Image);
    }

    #[test]
    fn a_saved_draft_shows_the_mailbox_owner_as_its_sender() {
        // Exchange stores a draft with no `From`; Outlook shows the owner.
        let mut draft = item("conv-1", "draft-1");
        draft.sender = None;
        draft.is_draft = true;
        let message = message_from_store(&draft, None, &[], "acct-1", Some("me@example.test"));
        assert_eq!(message.from.email, "me@example.test");
        assert_ne!(message.from.name, "Unknown sender");
        assert!(message.is_me);

        // Only a draft gets this: received mail without a sender stays unknown,
        // and so does a draft when the owner's address is not known.
        let mut received = item("conv-2", "msg-2");
        received.sender = None;
        let message = message_from_store(&received, None, &[], "acct-1", Some("me@example.test"));
        assert_eq!(message.from.name, "Unknown sender");
        let message = message_from_store(&draft, None, &[], "acct-1", None);
        assert_eq!(message.from.name, "Unknown sender");

        // A stored sender always wins.
        draft.sender = Some(participant("Mina", "mina@example.com"));
        let message = message_from_store(&draft, None, &[], "acct-1", Some("me@example.test"));
        assert_eq!(message.from.email, "mina@example.com");
    }

    #[test]
    fn response_card_omits_unknown_organizers_and_keeps_explicit_ones() {
        let mut reply = item("conv-1", "reply-1");
        reply.cc = vec![participant("Omid", "omid@example.com")];
        let card = |reply: &store::ItemRecord, organizer| {
            let parts = StoredMailParts {
                meeting: Some(StoredMeeting {
                    kind: "response".into(),
                    start: Some("2026-12-17T09:00:00Z".into()),
                    response: Some("Accept".into()),
                    organizer,
                    ..StoredMeeting::default()
                }),
                ..StoredMailParts::default()
            };
            let body = store::MessageBody {
                parts_json: Some(serde_json::to_string(&parts).unwrap()),
                ..store::MessageBody::default()
            };
            let message =
                message_from_store(reply, Some(&body), &[], "acct-1", Some("omid@example.com"));
            assert_eq!(message.from.email, "mina@example.com");
            let meeting = message.meeting.unwrap();
            let replier = meeting.replier.as_ref().unwrap();
            assert_eq!(replier.contact, message.from);
            assert_eq!(replier.response, MeetingResponse::Accepted);
            serde_json::to_value(meeting).unwrap()
        };

        // A copy recipient is not evidence that the mailbox owner organized it.
        reply.to.clear();
        assert!(card(&reply, None).get("organizer").is_none());
        reply.to = vec![participant("Mina", " MINA@example.com ")];
        assert!(card(&reply, None).get("organizer").is_none());
        reply.to = vec![participant("Unknown", " ")];
        assert!(card(&reply, None).get("organizer").is_none());
        reply.to = vec![
            participant("Omid", "omid@example.com"),
            participant("Sara", "sara@example.com"),
        ];
        assert!(
            card(&reply, Some(StoredPerson::default()))
                .get("organizer")
                .is_none()
        );

        reply.to = vec![participant("Omid", "omid@example.com")];
        let known = card(
            &reply,
            Some(StoredPerson {
                name: Some("Sara".into()),
                email: "sara@example.com".into(),
            }),
        );
        assert_eq!(known["organizer"]["email"], "sara@example.com");
    }

    #[test]
    fn maps_ews_message_detail() {
        let mailbox = ews::Mailbox::named("Sara Nowak", "s.nowak@contoso.com");
        let item = ews::Item {
            id: ews::ItemId::new("ews-1"),
            kind: ews::ItemKind::Message,
            subject: Some("Quarterly report".to_owned()),
            body: Some(ews::ItemBody::html("<p>See attached</p>")),
            unique_body: None,
            body_preview: Some("See attached".to_owned()),
            from: Some(mailbox.clone()),
            reply_to: Vec::new(),
            to: vec![ews::Mailbox::new("mina@example.com")],
            cc: Vec::new(),
            bcc: Vec::new(),
            received_at: Some("2026-12-09T00:00:00.000Z".to_owned()),
            sent_at: None,
            is_read: Some(false),
            flag_status: Some(ews::FlagStatus::Flagged),
            has_attachments: Some(true),
            importance: Some("High".to_owned()),
            item_class: None,
            conversation_id: Some("conv-2".to_owned()),
            categories: vec!["Travel".to_owned()],
            start: None,
            end: None,
            is_all_day: None,
            location: None,
            reminder_minutes: None,
            required_attendees: vec![],
            optional_attendees: vec![],
            meeting: None,
            attachments: vec![ews::Attachment {
                id: ews::AttachmentId::new("att-2"),
                name: Some("report.pdf".to_owned()),
                content_type: Some("application/pdf".to_owned()),
                size: Some(1024),
                is_inline: false,
                content_id: None,
                content: None,
            }],
        };
        let message = message_from_ews(&item, "acct-1", "folder-2", Some("mina@example.com"));
        assert_eq!(message.body.mode, MailBodyMode::Paper);
        assert_eq!(message.importance, Importance::High);
        assert!(message.external_sender);
        assert!(message.unread);
        assert_eq!(message.attachments[0].kind, AttachmentKind::Document);
    }

    #[test]
    fn maps_unique_content_and_quoted_headers() {
        let item = item("conv-1", "msg-1");
        let stored = StoredMailParts {
            split: "heuristic".to_owned(),
            quoted: vec![StoredQuotedPart {
                html: "<p>Earlier text</p>".to_owned(),
                text: "Earlier text".to_owned(),
                headers: StoredQuotedHeaders {
                    from: Some("Sara Ahmadi <sara@example.test>".to_owned()),
                    sent: Some("Tuesday".to_owned()),
                    to: vec!["Mina <mina@example.test>".to_owned()],
                    cc: Vec::new(),
                    subject: Some("Budget".to_owned()),
                },
            }],
            forwarded: None,
            simplified: false,
            meeting: None,
        };
        let body = store::MessageBody {
            item_id: "msg-1".to_owned(),
            html: Some("<p>Full body</p>".to_owned()),
            text: Some("Full body".to_owned()),
            unique_html: Some("<p>My reply</p>".to_owned()),
            unique_text: Some("My reply".to_owned()),
            parts_json: Some(serde_json::to_string(&stored).unwrap()),
            version: 1,
            ..store::MessageBody::default()
        };
        let message =
            message_from_store(&item, Some(&body), &[], "acct-1", Some("mina@example.com"));
        assert_eq!(message.content.split, ContentSplit::Heuristic);
        assert_eq!(message.content.text.as_deref(), Some("My reply"));
        assert_eq!(message.content.quoted.len(), 1);
        let headers = &message.content.quoted[0].headers;
        assert_eq!(
            headers.from.as_ref().map(|from| from.email.as_str()),
            Some("sara@example.test")
        );
        assert_eq!(headers.subject.as_deref(), Some("Budget"));
        assert!(message.is_me);
    }

    #[test]
    fn carries_simplified_from_stored_parts_to_the_reader() {
        let raw = format!("{}deep text{}", "<div>".repeat(200), "</div>".repeat(200));
        let parts = mail_agent_sanitize::sanitize_mail(&raw, None);
        assert!(parts.simplified);
        let body = store::MessageBody {
            item_id: "msg-1".to_owned(),
            html: Some(parts.full_html.clone()),
            text: Some(parts.full_text.clone()),
            unique_html: Some(parts.unique_html.clone()),
            unique_text: Some(parts.unique_text.clone()),
            parts_json: Some(stored_parts_json(&parts)),
            version: 5,
            ..store::MessageBody::default()
        };
        let item = item("conv-1", "msg-1");
        let message = message_from_store(&item, Some(&body), &[], "acct-1", None);
        assert!(message.content.simplified);
        assert!(
            message
                .content
                .text
                .as_deref()
                .is_some_and(|text| text.contains("deep text"))
        );
    }

    #[test]
    fn maps_forwarded_headers_from_the_sanitizer_to_the_message() {
        let raw = r#"<html><body><div id="divRplyFwdMsg"><p><b>From:</b> Sara Ahmadi &lt;sara@example.test&gt;<br><b>Sent:</b> Tuesday<br><b>To:</b> Mina &lt;mina@example.test&gt;; Devops<br><b>Cc:</b> Hossein<br><b>Subject:</b> Budget</p></div><p>The forwarded text.</p></body></html>"#;
        let parts = mail_agent_sanitize::sanitize_mail(raw, None);
        let body = store::MessageBody {
            item_id: "msg-1".to_owned(),
            html: Some(parts.full_html.clone()),
            text: Some(parts.full_text.clone()),
            unique_html: Some(parts.unique_html.clone()),
            unique_text: Some(parts.unique_text.clone()),
            parts_json: Some(stored_parts_json(&parts)),
            version: 2,
            ..store::MessageBody::default()
        };
        let item = item("conv-1", "msg-1");
        let message = message_from_store(&item, Some(&body), &[], "acct-1", None);
        let forwarded = message
            .content
            .forwarded
            .clone()
            .expect("forwarded headers");
        assert_eq!(
            forwarded.from.as_ref().map(|from| from.email.as_str()),
            Some("sara@example.test")
        );
        assert_eq!(forwarded.to.len(), 2);
        assert_eq!(forwarded.cc.len(), 1);
        assert_eq!(forwarded.subject.as_deref(), Some("Budget"));
        assert!(
            message
                .content
                .text
                .as_deref()
                .is_some_and(|text| text.contains("The forwarded text") && !text.contains("From:"))
        );
        let json = serde_json::to_value(&message.content).unwrap();
        assert!(json.get("forwarded").is_some());
    }

    #[test]
    fn an_empty_forward_keeps_its_headers_out_of_the_content_and_previews_its_subject() {
        let raw = r#"<html><body><hr><div id="divRplyFwdMsg"><p><b>From:</b> Amin M<br><b>Sent:</b> Tuesday<br><b>To:</b> Mahmood S<br><b>Subject:</b> card-account-stage</p></div></body></html>"#;
        let parts = mail_agent_sanitize::sanitize_mail(raw, Some("<html><body></body></html>"));
        let body = store::MessageBody {
            item_id: "msg-1".to_owned(),
            html: Some(parts.full_html.clone()),
            text: Some(parts.full_text.clone()),
            unique_html: (!parts.unique_html.trim().is_empty()).then(|| parts.unique_html.clone()),
            unique_text: (!parts.unique_text.trim().is_empty()).then(|| parts.unique_text.clone()),
            parts_json: Some(stored_parts_json(&parts)),
            version: 3,
            ..store::MessageBody::default()
        };
        let item = item("conv-1", "msg-1");
        let message = message_from_store(&item, Some(&body), &[], "acct-1", None);

        assert!(message.content.forwarded.is_some());
        assert!(message.content.html.is_none(), "{:?}", message.content.html);
        assert!(message.content.text.is_none(), "{:?}", message.content.text);
        assert_eq!(
            forwarded_subject(body.parts_json.as_deref()).as_deref(),
            Some("card-account-stage")
        );
    }

    #[test]
    fn a_message_without_a_forward_has_no_forwarded_subject() {
        assert_eq!(
            forwarded_subject(Some("{\"split\":\"none\",\"quoted\":[]}")),
            None
        );
        assert_eq!(forwarded_subject(None), None);
        assert_eq!(forwarded_subject(Some("not json")), None);
    }

    #[test]
    fn dedupes_quotes_that_match_an_existing_card() {
        let body = store::MessageBody {
            item_id: "msg-2".to_owned(),
            html: Some("<p>Hello team</p>".to_owned()),
            text: Some("Hello team".to_owned()),
            unique_html: Some("<p>Hello team</p>".to_owned()),
            unique_text: Some("Hello team".to_owned()),
            parts_json: Some("{\"split\":\"none\",\"quoted\":[]}".to_owned()),
            version: 1,
            ..store::MessageBody::default()
        };
        let mut sender = item("conv-1", "msg-1");
        sender.sender = Some(participant("Sara", "sara@example.test"));
        sender.received_at = Some(1_704_067_200_000);
        let mut reply = item("conv-1", "msg-2");
        reply.sender = Some(participant("Mina", "mina@example.test"));
        reply.received_at = Some(1_704_070_800_000);
        let mut first = message_from_store(&sender, Some(&body), &[], "acct-1", None);
        first.content.text = Some("Hello team".to_owned());
        first.content.html = None;
        let mut second = message_from_store(&reply, Some(&body), &[], "acct-1", None);
        second.content.text = Some("My answer".to_owned());
        second.content.html = None;
        second.content.quoted = vec![QuotedMessage {
            headers: QuotedHeaders {
                from: Some(contact_from_store(&participant(
                    "Sara",
                    "sara@example.test",
                ))),
                sent: None,
                to: Vec::new(),
                cc: Vec::new(),
                subject: None,
            },
            html: None,
            text: Some("Hello team".to_owned()),
            in_thread_message_id: None,
        }];
        let mut messages = vec![first, second];
        dedupe_quoted(&mut messages);
        assert_eq!(
            messages[1].content.quoted[0]
                .in_thread_message_id
                .as_deref(),
            Some("msg-1")
        );
    }

    #[test]
    fn aggregates_store_conversation() {
        let mut first = item("conv-1", "msg-1");
        first.is_read = true;
        first.subject = "Earlier".to_owned();
        first.received_at = Some(1_700_000_000_000);
        let mut second = item("conv-1", "msg-2");
        second.subject = "Latest".to_owned();
        second.received_at = Some(1_704_067_200_000);
        second.has_attachments = true;
        second.importance = Some("High".to_owned());
        second.categories.push("Travel".to_owned());
        second.to.push(participant("Mina", "MINA@example.com"));
        let summary = conversation_summary_from_store_items(&[first, second], "acct-1").unwrap();
        assert_eq!(summary.subject, "Latest");
        assert_eq!(summary.message_count, 2);
        assert_eq!(summary.unread_count, 1);
        assert!(summary.has_attachments);
        assert_eq!(summary.importance, Importance::High);
        assert_eq!(summary.participants.len(), 2);
        assert_eq!(summary.categories.len(), 2);
    }

    #[test]
    fn maps_folder_kinds_and_calendar_folders() {
        assert_eq!(
            FolderKind::from_distinguished_id("sentitems"),
            Some(FolderKind::Sent)
        );
        assert_eq!(
            FolderKind::from_distinguished_id("junkemail"),
            Some(FolderKind::Junk)
        );
        assert_eq!(FolderKind::from_distinguished_id("msgfolderroot"), None);
        let folder = ews::Folder {
            id: ews::FolderId::new("cal-1"),
            display_name: Some("Work".to_owned()),
            folder_class: Some("IPF.Appointment".to_owned()),
            ..ews::Folder::default()
        };
        let calendar = calendar_from_ews_folder(&folder, CategoryColor::Blue);
        assert_eq!(calendar.name, "Work");
        assert!(calendar.visible);
    }

    #[test]
    fn formats_unix_milliseconds_as_utc_iso() {
        assert_eq!(iso8601_from_unix_millis(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            iso8601_from_unix_millis(1_704_067_200_000),
            "2024-01-01T00:00:00.000Z"
        );
        assert_eq!(
            iso8601_from_unix_millis(1_704_067_199_999),
            "2023-12-31T23:59:59.999Z"
        );
    }

    #[test]
    fn classifies_attachments_and_executables() {
        assert_eq!(
            attachment_kind("application/pdf", "report.pdf"),
            AttachmentKind::Document
        );
        assert_eq!(
            attachment_kind("application/zip", "archive.bin"),
            AttachmentKind::Archive
        );
        assert_eq!(
            attachment_kind("application/octet-stream", "invite.ics"),
            AttachmentKind::Calendar
        );
        assert!(dangerous_attachment("setup.EXE"));
        assert!(!dangerous_attachment("report.pdf"));
    }
}
