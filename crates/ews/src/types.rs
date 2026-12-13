//! Public value types for the typed EWS client.
//!
//! The crate intentionally exposes normalized values rather than raw SOAP. IDs
//! are strings because Exchange treats them as opaque; callers must preserve
//! both `Id` and `ChangeKey` when they intend to update an item.

use std::fmt;

/// The EWS schema version sent in `t:RequestServerVersion`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ExchangeVersion {
    Exchange2010,
    Exchange2013,
    #[default]
    Exchange2016,
    Exchange2019,
}

impl ExchangeVersion {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exchange2010 => "Exchange2010",
            Self::Exchange2013 => "Exchange2013",
            Self::Exchange2016 => "Exchange2016",
            Self::Exchange2019 => "Exchange2019",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FolderId(pub String);

impl FolderId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FolderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ChangeKey(pub String);

impl ChangeKey {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ItemId {
    pub id: String,
    pub change_key: Option<ChangeKey>,
}

impl ItemId {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            change_key: None,
        }
    }

    pub fn with_change_key(id: impl Into<String>, change_key: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            change_key: Some(ChangeKey::new(change_key)),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.id
    }
}

impl fmt::Display for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct AttachmentId(pub String);

impl AttachmentId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A folder reference used by read and write requests.
#[derive(Debug, Clone, Copy)]
pub enum FolderRef<'a> {
    /// `inbox`, `drafts`, `sentitems`, `deleteditems`, `calendar`, `contacts`,
    /// `tasks`, `outbox`, `msgfolderroot`, `root`.
    Distinguished(&'a str),
    Id(&'a FolderId),
}

impl<'a> FolderRef<'a> {
    pub fn distinguished(id: &'a str) -> Self {
        Self::Distinguished(id)
    }

    pub fn id(id: &'a FolderId) -> Self {
        Self::Id(id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseShape {
    IdOnly,
    Default,
    AllProperties,
}

impl BaseShape {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::IdOnly => "IdOnly",
            Self::Default => "Default",
            Self::AllProperties => "AllProperties",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyType {
    Text,
    Html,
}

impl BodyType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Html => "HTML",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemBody {
    pub kind: BodyType,
    pub value: String,
}

impl ItemBody {
    pub fn html(value: impl Into<String>) -> Self {
        Self {
            kind: BodyType::Html,
            value: value.into(),
        }
    }

    pub fn text(value: impl Into<String>) -> Self {
        Self {
            kind: BodyType::Text,
            value: value.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ItemShape {
    pub base_shape: BaseShape,
    pub body_type: BodyType,
    pub include_mime_content: bool,
    pub additional_properties: Vec<String>,
}

impl Default for ItemShape {
    fn default() -> Self {
        Self {
            base_shape: BaseShape::Default,
            body_type: BodyType::Text,
            include_mime_content: false,
            // Exchange omits these from the default shape. Without ConversationId
            // every message is its own conversation and threads cannot open;
            // without DateTimeReceived the inbox has no received time to sort by.
            additional_properties: vec![
                "item:ConversationId".to_owned(),
                "item:DateTimeReceived".to_owned(),
            ],
        }
    }
}

impl ItemShape {
    pub fn id_only() -> Self {
        Self {
            base_shape: BaseShape::IdOnly,
            ..Self::default()
        }
    }

    pub fn all_properties() -> Self {
        Self {
            base_shape: BaseShape::AllProperties,
            ..Self::default()
        }
    }

    /// The shape the item sync feed is read with.
    ///
    /// The default shape leaves `From` and `DateTimeSent` out for meeting
    /// messages (cancellations, replies), so they were stored with no sender.
    /// `AllProperties` returns them for every item type, and the extra
    /// properties `default()` adds (conversation id, received time) come with it.
    pub fn sync_feed() -> Self {
        Self::all_properties()
    }

    pub fn html_body(mut self) -> Self {
        self.body_type = BodyType::Html;
        self
    }

    /// The shape the reader needs for one message: all header properties, the
    /// HTML body, and the fields that identify the unique part of a reply.
    pub fn message_detail() -> Self {
        let mut shape = Self::all_properties().html_body();
        shape
            .additional_properties
            .push("item:UniqueBody".to_owned());
        shape
            .additional_properties
            .push("message:ReplyTo".to_owned());
        shape
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    pub offset: u32,
    pub max_entries: u32,
}

impl Page {
    pub fn new(offset: u32, max_entries: u32) -> Self {
        Self {
            offset,
            max_entries: max_entries.min(1000),
        }
    }
}

impl Default for Page {
    fn default() -> Self {
        Self {
            offset: 0,
            max_entries: 50,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restriction {
    SubjectContains(String),
    SubjectEquals(String),
    FromContains(String),
    MessageClassEquals(String),
    IsRead(bool),
    HasAttachments(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortOrder {
    pub field_uri: String,
    pub descending: bool,
}

impl SortOrder {
    pub fn new(field_uri: impl Into<String>, descending: bool) -> Self {
        Self {
            field_uri: field_uri.into(),
            descending,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarView {
    pub start: String,
    pub end: String,
    pub max_entries: u32,
}

impl CalendarView {
    pub fn new(start: impl Into<String>, end: impl Into<String>, max_entries: u32) -> Self {
        Self {
            start: start.into(),
            end: end.into(),
            max_entries: max_entries.min(1000),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FindItemsOptions {
    pub page: Page,
    pub restriction: Option<Restriction>,
    pub sort: Vec<SortOrder>,
    pub shape: ItemShape,
    /// When set, `FindItem` sends a `CalendarView` instead of an
    /// `IndexedPageItemView`.
    pub calendar_view: Option<CalendarView>,
}

impl FindItemsOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn page(mut self, offset: u32, max_entries: u32) -> Self {
        self.page = Page::new(offset, max_entries);
        self
    }

    pub fn restriction(mut self, restriction: Restriction) -> Self {
        self.restriction = Some(restriction);
        self
    }

    pub fn sort(mut self, order: SortOrder) -> Self {
        self.sort.push(order);
        self
    }

    pub fn shape(mut self, shape: ItemShape) -> Self {
        self.shape = shape;
        self
    }

    pub fn calendar_view(mut self, view: CalendarView) -> Self {
        self.calendar_view = Some(view);
        self
    }
}

#[derive(Debug, Clone, Default)]
pub struct FindItemsResult {
    pub items: Vec<Item>,
    pub total_items_in_view: u32,
    pub indexed_paging_offset: u32,
    pub includes_last_item_in_range: bool,
}

impl FindItemsResult {
    pub fn item_ids(&self) -> Vec<ItemId> {
        self.items.iter().map(|item| item.id.clone()).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Traversal {
    Shallow,
    Deep,
    SoftDeleted,
}

impl Traversal {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shallow => "Shallow",
            Self::Deep => "Deep",
            Self::SoftDeleted => "SoftDeleted",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Folder {
    pub id: FolderId,
    pub parent_id: Option<FolderId>,
    pub display_name: Option<String>,
    pub folder_class: Option<String>,
    pub total_count: Option<u32>,
    pub unread_count: Option<u32>,
    pub child_folder_count: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Message,
    CalendarItem,
    Contact,
    Task,
}

impl ItemKind {
    pub fn element(self) -> &'static str {
        match self {
            Self::Message => "Message",
            Self::CalendarItem => "CalendarItem",
            Self::Contact => "Contact",
            Self::Task => "Task",
        }
    }
}

/// One invitee of a meeting, with the answer Exchange has recorded for them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attendee {
    pub mailbox: Mailbox,
    /// `Accept`, `Tentative`, `Decline`, `NoResponseReceived`, `Organizer` or
    /// `Unknown`. Only the organizer's own copy of an event carries it.
    pub response: Option<String>,
}

/// What Exchange knows about a meeting that is not a plain message field.
///
/// A meeting request, a reply and a cancellation each carry the meeting they
/// are about. They come with the item, so nothing extra is fetched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MeetingInfo {
    /// `NewMeetingRequest`, `FullUpdate`, `InformationalUpdate`, `SilentUpdate`,
    /// `Outdated`, `PrincipalWantsCopy` or `None`.
    pub request_type: Option<String>,
    /// The answer of the mailbox owner: `NoResponseReceived`, `Accept`,
    /// `Tentative`, `Decline`, `Organizer`. On a reply it is the replier's.
    pub response_type: Option<String>,
    pub organizer: Option<Mailbox>,
    pub is_out_of_date: bool,
    pub is_cancelled: bool,
    pub is_recurring: bool,
    pub is_online_meeting: bool,
    pub has_been_processed: bool,
    pub conflicting_meetings: u32,
    pub adjacent_meetings: u32,
    /// A human-readable zone name such as `(UTC+03:30) Tehran`.
    pub time_zone: Option<String>,
    pub required: Vec<Attendee>,
    pub optional: Vec<Attendee>,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub id: ItemId,
    pub kind: ItemKind,
    pub subject: Option<String>,
    pub body: Option<ItemBody>,
    /// The part of the body Exchange considers unique to this message.
    pub unique_body: Option<ItemBody>,
    pub body_preview: Option<String>,
    pub from: Option<Mailbox>,
    pub reply_to: Vec<Mailbox>,
    pub to: Vec<Mailbox>,
    pub cc: Vec<Mailbox>,
    pub bcc: Vec<Mailbox>,
    pub received_at: Option<String>,
    pub sent_at: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub is_all_day: Option<bool>,
    pub location: Option<String>,
    pub reminder_minutes: Option<u32>,
    pub required_attendees: Vec<Mailbox>,
    pub optional_attendees: Vec<Mailbox>,
    pub is_read: Option<bool>,
    pub has_attachments: Option<bool>,
    pub importance: Option<String>,
    pub item_class: Option<String>,
    pub conversation_id: Option<String>,
    pub categories: Vec<String>,
    pub attachments: Vec<Attachment>,
    /// Set for meeting requests, replies and cancellations.
    pub meeting: Option<MeetingInfo>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mailbox {
    pub name: Option<String>,
    pub address: Option<String>,
    pub routing_type: Option<String>,
}

impl Mailbox {
    pub fn new(address: impl Into<String>) -> Self {
        Self {
            name: None,
            address: Some(address.into()),
            routing_type: None,
        }
    }

    pub fn named(name: impl Into<String>, address: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            address: Some(address.into()),
            routing_type: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Attachment {
    pub id: AttachmentId,
    pub name: Option<String>,
    pub content_type: Option<String>,
    pub size: Option<u64>,
    pub is_inline: bool,
    pub content_id: Option<String>,
    pub content: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderChangeKind {
    Create,
    Update,
    Delete,
}

#[derive(Debug, Clone)]
pub struct FolderChange {
    pub kind: FolderChangeKind,
    pub folder: Folder,
}

#[derive(Debug, Clone, Default)]
pub struct SyncItemsResult {
    pub sync_state: String,
    pub items: Vec<Item>,
    pub deleted_ids: Vec<ItemId>,
    pub read_flag_changes: Vec<ReadFlagChange>,
    pub includes_last_item_in_range: bool,
}

#[derive(Debug, Clone)]
pub struct ReadFlagChange {
    pub id: ItemId,
    pub is_read: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SyncHierarchyResult {
    pub sync_state: String,
    pub changes: Vec<FolderChange>,
    pub includes_last_item_in_range: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveMode {
    /// Save a draft and do not send it.
    SaveOnly,
    /// Send immediately and save a copy to Sent Items.
    SendAndSaveCopy,
    /// Send immediately without saving a copy.
    SendOnly,
}

impl SaveMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SaveOnly => "SaveOnly",
            Self::SendAndSaveCopy => "SendAndSaveCopy",
            Self::SendOnly => "SendOnly",
        }
    }
}

#[derive(Debug, Clone)]
pub struct NewMessage {
    pub subject: String,
    pub body: ItemBody,
    pub to: Vec<Mailbox>,
    pub cc: Vec<Mailbox>,
    pub bcc: Vec<Mailbox>,
    pub importance: Option<String>,
    pub categories: Vec<String>,
}

impl NewMessage {
    pub fn new(subject: impl Into<String>, body: ItemBody) -> Self {
        Self {
            subject: subject.into(),
            body,
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            importance: None,
            categories: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct NewCalendarEvent {
    pub subject: String,
    pub body: ItemBody,
    pub start: String,
    pub end: String,
    pub location: Option<String>,
    pub required_attendees: Vec<Mailbox>,
    pub optional_attendees: Vec<Mailbox>,
    pub is_all_day: bool,
    pub reminder_minutes: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct NewContact {
    pub display_name: String,
    pub given_name: Option<String>,
    pub surname: Option<String>,
    pub email: Option<String>,
    pub company: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewTask {
    pub subject: String,
    pub body: ItemBody,
    pub due_date: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CreatedItem {
    pub id: ItemId,
    pub change_key: Option<ChangeKey>,
}

#[derive(Debug, Clone)]
pub struct ChangedItem {
    pub id: ItemId,
    pub change_key: Option<ChangeKey>,
}

#[derive(Debug, Clone)]
pub struct ItemChange {
    pub kind: ItemKind,
    pub id: ItemId,
    /// When present, Exchange rejects the update if the item has moved on.
    pub change_key: Option<ChangeKey>,
    pub subject: Option<String>,
    pub body: Option<ItemBody>,
    /// `None` leaves the field unchanged. `Some(vec![])` clears all
    /// recipients; a non-empty vector replaces the full list.
    pub to: Option<Vec<Mailbox>>,
    /// See [`ItemChange::to`].
    pub cc: Option<Vec<Mailbox>>,
    /// See [`ItemChange::to`].
    pub bcc: Option<Vec<Mailbox>>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub is_all_day: Option<bool>,
    pub location: Option<String>,
    pub reminder_minutes: Option<u32>,
    /// `Some(vec![])` clears all required attendees.
    pub required_attendees: Option<Vec<Mailbox>>,
    /// `Some(vec![])` clears all optional attendees.
    pub optional_attendees: Option<Vec<Mailbox>>,
    pub is_read: Option<bool>,
    pub categories: Option<Vec<String>>,
    pub importance: Option<String>,
}

impl ItemChange {
    pub fn new(kind: ItemKind, id: ItemId) -> Self {
        Self {
            kind,
            id,
            change_key: None,
            subject: None,
            body: None,
            to: None,
            cc: None,
            bcc: None,
            start: None,
            end: None,
            is_all_day: None,
            location: None,
            reminder_minutes: None,
            required_attendees: None,
            optional_attendees: None,
            is_read: None,
            categories: None,
            importance: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteMode {
    MoveToDeletedItems,
    SoftDelete,
    HardDelete,
}

impl DeleteMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MoveToDeletedItems => "MoveToDeletedItems",
            Self::SoftDelete => "SoftDelete",
            Self::HardDelete => "HardDelete",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ReplyDraft {
    pub body: Option<ItemBody>,
    pub recipients: Vec<Mailbox>,
}

#[derive(Debug, Clone, Default)]
pub struct ForwardDraft {
    pub body: Option<ItemBody>,
    pub to: Vec<Mailbox>,
    pub cc: Vec<Mailbox>,
}

#[derive(Debug, Clone)]
pub struct NewAttachment {
    pub name: String,
    pub content_type: String,
    pub content: Vec<u8>,
    pub is_inline: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeetingResponse {
    Accept,
    Tentative,
    Decline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OofState {
    Disabled,
    Enabled,
    Scheduled,
}

impl OofState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "Disabled",
            Self::Enabled => "Enabled",
            Self::Scheduled => "Scheduled",
        }
    }
}

#[derive(Debug, Clone)]
pub struct OofReply {
    pub message: String,
    pub body_type: BodyType,
}

#[derive(Debug, Clone)]
pub struct OofSettings {
    pub state: OofState,
    pub external_audience: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub internal_reply: Option<OofReply>,
    pub external_reply: Option<OofReply>,
}

#[derive(Debug, Clone)]
pub struct InboxRule {
    pub id: Option<String>,
    pub display_name: Option<String>,
    pub priority: Option<i32>,
    pub enabled: bool,
    pub conditions_summary: Option<String>,
    pub actions_summary: Option<String>,
}

#[derive(Debug, Clone)]
pub enum InboxRuleOperation {
    Create {
        display_name: String,
        priority: i32,
        from_contains: Option<String>,
        move_to_folder: Option<FolderId>,
        mark_as_read: bool,
    },
    SetEnabled {
        id: String,
        enabled: bool,
    },
    Delete {
        id: String,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct UserConfigurationName<'a> {
    pub name: &'a str,
    pub folder: FolderRef<'a>,
}

#[derive(Debug, Clone, Default)]
pub struct UserConfiguration {
    pub id: Option<String>,
    pub dictionary: Vec<(String, Vec<String>)>,
    pub xml_data: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Room {
    pub name: Option<String>,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RoomList {
    pub name: Option<String>,
    pub address: Option<String>,
}

/// One event from a streaming subscription. Events wake the scheduler; they
/// never carry message bodies into the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEvent {
    NewMail {
        item_id: String,
        folder_id: Option<String>,
    },
    Created {
        item_id: String,
        folder_id: Option<String>,
    },
    Modified {
        item_id: String,
        folder_id: Option<String>,
    },
    Deleted {
        item_id: String,
        folder_id: Option<String>,
    },
    Moved {
        item_id: String,
        old_folder_id: Option<String>,
        new_folder_id: Option<String>,
    },
    Status,
    /// The server closed the long-poll; reopen with the same subscription.
    Closed,
}
