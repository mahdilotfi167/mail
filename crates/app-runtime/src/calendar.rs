//! D4 calendar read/write slice over the typed EWS client.
//!
//! The desktop contract exposes three operations:
//! `list_calendar_events`, `save_calendar_event` and `delete_calendar_event`.
//! This module owns their validation, EWS mapping and user-facing failure
//! semantics. Wiring code only needs to resolve the account's EWS client and
//! the calendar folder id.
//!
//! # Supported behaviour
//!
//! * **List** asks Exchange for calendar items that overlap a required
//!   `[start, end)` range and maps them to [`presentation::CalendarEvent`].
//! * **Create** is one `CreateItem(CalendarItem)` attempt with meeting
//!   invitations sent to the attendee list.
//! * **Update** loads the current item for a fresh `ChangeKey`, then applies
//!   title, notes, start/end, all-day, location, reminder and attendees in one
//!   `UpdateItem` attempt.
//! * **Delete** is a user-initiated EWS `SoftDelete`, not a move to Deleted
//!   Items. The item keeps its id and change key but disappears from normal
//!   calendar views and can be recovered by Exchange retention.
//!
//! No operation is retried. A write that may have reached Exchange is reported
//! with [`CalendarError::Ambiguous`]; the caller must reconcile through a
//! calendar read before offering the action again. Errors from a read never
//! imply that a write happened.
//!
//! The low-level client deliberately does not surface meeting response state
//! (`response`, `tentative`, `declined`) as editable fields. They are accepted
//! on input so the UI can round-trip an event, but they are read-only here and
//! meeting responses use the dedicated EWS accept/tentative/decline path.
//!
//! # Honest gaps
//!
//! * `onlineUrl` is rejected instead of silently dropped: the typed EWS client
//!   does not yet model the online-meeting property.
//! * The desktop contract has one flat attendee list. A save treats that list
//!   as required attendees and clears optional attendees, so a hidden optional
//!   recipient cannot survive an edit. A future contract may separate them.
//! * One request returns at most [`CALENDAR_PAGE_SIZE`] events; a wider range
//!   fails with [`CalendarError::RangeTooLarge`] rather than truncating.
//!
//! # Wiring example
//!
//! ```ignore
//! // `calendar_id` comes from `bootstrap.calendars` or the distinguished
//! // "calendar" folder. The runtime already holds the account's EwsClient.
//! let mut calendar = calendar::CalendarService::discover(&mut state.client).await?;
//! let events = calendar.list(&request.start, &request.end).await?;
//!
//! let event = calendar.save(&request.event).await?;
//! calendar.delete(&request.event_id).await?;
//! ```

use std::fmt;

use mail_agent_ews::{
    BodyType, CalendarView, DeleteMode, EwsClient, FindItemsOptions, FolderId, FolderRef, Item,
    ItemBody, ItemChange, ItemId, ItemKind, ItemShape, MailError, Mailbox, NewCalendarEvent,
};
use serde::Deserialize;

use crate::presentation::{CalendarEvent, Contact, ContentSplit, MailContent, MeetingResponse};
use crate::writes::WriteFailure;

/// Maximum number of items requested for one calendar view.
pub const CALENDAR_PAGE_SIZE: u32 = 1_000;

/// Upper bound for a user-visible event title.
pub const MAX_TITLE_LEN: usize = 255;
/// Upper bound for a location value.
pub const MAX_LOCATION_LEN: usize = 1_024;
/// Upper bound for an online meeting URL.
pub const MAX_ONLINE_URL_LEN: usize = 2_048;
/// Upper bound for plain-text notes.
pub const MAX_NOTES_LEN: usize = 100_000;
/// Upper bound for attendees on one event.
pub const MAX_ATTENDEES: usize = 100;
/// EWS accepts a reminder up to four weeks before the event.
pub const MAX_REMINDER_MINUTES: u32 = 4 * 7 * 24 * 60;
/// Opaque Exchange ids are bounded so a malformed request cannot become an
/// unbounded SOAP document.
const MAX_EVENT_ID_LEN: usize = 4_096;
/// `xs:dateTime` values used by EWS are comfortably shorter than this.
const MAX_TIMESTAMP_LEN: usize = 64;

/// A calendar event exactly as the desktop UI sends it to `save_calendar_event`.
///
/// This mirrors `CalendarEvent` in `apps/desktop/ui/src/api/types.ts` with an
/// optional `id`. A missing `id` creates a new event; a present `id` updates
/// the existing event. `response`, `tentative` and `declined` are read-only
/// meeting state and are echoed back untouched.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CalendarEventInput {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub calendar_id: Option<String>,
    pub title: String,
    pub start: String,
    pub end: String,
    #[serde(default)]
    pub all_day: Option<bool>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub attendees: Option<Vec<Contact>>,
    #[serde(default)]
    pub notes: Option<String>,
    /// Read-only rendering of the body. The UI echoes whole events back on a
    /// move, so it is accepted and ignored; `notes` is the only body input.
    #[serde(default)]
    pub content: Option<serde::de::IgnoredAny>,
    #[serde(default)]
    pub online_url: Option<String>,
    /// Optional EWS reminder in minutes. The UI may omit it.
    #[serde(default)]
    pub reminder_minutes: Option<u32>,
    #[serde(default)]
    pub response: Option<MeetingResponse>,
    #[serde(default)]
    pub tentative: Option<bool>,
    #[serde(default)]
    pub declined: Option<bool>,
}

impl CalendarEventInput {
    /// Validate everything that would otherwise become a malformed or unsafe
    /// SOAP write. This runs before any EWS request is made.
    pub fn validate(&self) -> Result<(), CalendarError> {
        if !valid_title(&self.title) {
            return Err(CalendarError::Invalid(
                "The event title is empty or too long.",
            ));
        }
        if !valid_timestamp(&self.start) || !valid_timestamp(&self.end) {
            return Err(CalendarError::Invalid(
                "The event start and end must be ISO 8601 date-times.",
            ));
        }
        let start = parse_timestamp(&self.start).ok_or(CalendarError::Invalid(
            "The event start is not a valid date-time.",
        ))?;
        let end = parse_timestamp(&self.end).ok_or(CalendarError::Invalid(
            "The event end is not a valid date-time.",
        ))?;
        if end <= start {
            return Err(CalendarError::Invalid(
                "The event end must be after its start.",
            ));
        }
        if let Some(location) = &self.location
            && !valid_optional_text(location, MAX_LOCATION_LEN)
        {
            return Err(CalendarError::Invalid("The event location is too long."));
        }
        if let Some(notes) = &self.notes
            && !valid_optional_text(notes, MAX_NOTES_LEN)
        {
            return Err(CalendarError::Invalid("The event notes are too long."));
        }
        if let Some(url) = &self.online_url
            && !url.trim().is_empty()
        {
            // The typed EWS client does not yet model the online-meeting
            // property. Reject the field instead of silently losing it.
            if url.len() > MAX_ONLINE_URL_LEN
                || url.chars().any(char::is_control)
                || !url::Url::parse(url)
                    .is_ok_and(|parsed| matches!(parsed.scheme(), "http" | "https"))
            {
                return Err(CalendarError::Invalid(
                    "The online meeting link must be an http(s) URL.",
                ));
            }
            return Err(CalendarError::Invalid(
                "Online meeting links aren't supported yet.",
            ));
        }
        if self
            .reminder_minutes
            .is_some_and(|minutes| minutes > MAX_REMINDER_MINUTES)
        {
            return Err(CalendarError::Invalid(
                "The reminder is longer than the supported four weeks.",
            ));
        }
        let attendees = self.attendees.as_deref().unwrap_or_default();
        if attendees.len() > MAX_ATTENDEES {
            return Err(CalendarError::Invalid("Too many attendees on this event."));
        }
        if attendees.iter().any(|contact| !valid_email(&contact.email)) {
            return Err(CalendarError::Invalid(
                "One of the attendee addresses isn't valid.",
            ));
        }
        if let Some(id) = &self.id
            && !valid_event_id(id)
        {
            return Err(CalendarError::Invalid("The event ID isn't valid."));
        }
        if let Some(calendar_id) = &self.calendar_id
            && !valid_event_id(calendar_id)
        {
            return Err(CalendarError::Invalid("The calendar ID isn't valid."));
        }
        Ok(())
    }

    fn attendees(&self) -> &[Contact] {
        self.attendees.as_deref().unwrap_or_default()
    }

    fn is_all_day(&self) -> bool {
        self.all_day.unwrap_or(false)
    }

    fn new_event(&self) -> NewCalendarEvent {
        NewCalendarEvent {
            subject: self.title.trim().to_owned(),
            body: ItemBody::text(self.notes.clone().unwrap_or_default()),
            start: self.start.clone(),
            end: self.end.clone(),
            location: self.location.clone(),
            required_attendees: self.attendees().iter().map(mailbox_from_contact).collect(),
            optional_attendees: Vec::new(),
            is_all_day: self.is_all_day(),
            reminder_minutes: self.reminder_minutes,
        }
    }

    fn item_change(&self, item: &Item) -> Result<ItemChange, CalendarError> {
        let change_key = item
            .id
            .change_key
            .as_ref()
            .filter(|key| !key.as_str().trim().is_empty())
            .ok_or(CalendarError::MissingChangeKey)?;
        let mut change = ItemChange::new(
            ItemKind::CalendarItem,
            ItemId {
                id: item.id.id.clone(),
                change_key: Some(change_key.clone()),
            },
        );
        change.subject = Some(self.title.trim().to_owned());
        // Notes are shown as plain text, so writing them back would flatten a
        // formatted body. Only replace the body when the text really changed.
        if normalized_notes(self.notes.as_deref())
            != normalized_notes(notes_from_body(item.body.as_ref()).as_deref())
        {
            change.body = Some(ItemBody::text(self.notes.clone().unwrap_or_default()));
        }
        change.start = Some(self.start.clone());
        change.end = Some(self.end.clone());
        change.is_all_day = Some(self.is_all_day());
        change.location = Some(self.location.clone().unwrap_or_default());
        change.reminder_minutes = self.reminder_minutes;
        change.required_attendees =
            Some(self.attendees().iter().map(mailbox_from_contact).collect());
        change.optional_attendees = Some(Vec::new());
        Ok(change)
    }

    fn into_event(self, id: String, calendar_id: String) -> CalendarEvent {
        let attendees = (!self.attendees().is_empty()).then(|| self.attendees().to_vec());
        let all_day = self.is_all_day();
        CalendarEvent {
            id,
            calendar_id,
            title: self.title.trim().to_owned(),
            start: self.start,
            end: self.end,
            all_day: Some(all_day),
            location: self.location.filter(|value| !value.trim().is_empty()),
            attendees,
            notes: self.notes.filter(|value| !value.trim().is_empty()),
            content: None,
            online_url: self.online_url.filter(|value| !value.trim().is_empty()),
            response: self.response,
            tentative: self.tentative,
            declined: self.declined,
        }
    }
}

/// The write operation that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarWriteStage {
    Create,
    Update,
    Delete,
}

/// A calendar failure safe to show to the user.
#[derive(Debug)]
pub enum CalendarError {
    /// Request validation failed before any network access.
    Invalid(&'static str),
    /// Exchange returned no item for an id that should exist.
    ItemNotFound,
    /// The id points at a message, task or contact rather than an event.
    NotCalendarItem,
    /// Exchange returned a calendar item without a usable revision.
    MissingChangeKey,
    /// The requested view exceeded one bounded Exchange calendar page.
    RangeTooLarge,
    /// The item could not be loaded before a write was attempted.
    Read(WriteFailure),
    /// Exchange definitively rejected the write; nothing was applied.
    Rejected {
        stage: CalendarWriteStage,
        failure: WriteFailure,
    },
    /// The write may have applied. Do not retry; reconcile through a read.
    Ambiguous {
        stage: CalendarWriteStage,
        failure: WriteFailure,
    },
}

impl CalendarError {
    fn write(stage: CalendarWriteStage, error: MailError) -> Self {
        let failure = WriteFailure::from(&error);
        if failure.may_have_succeeded {
            Self::Ambiguous { stage, failure }
        } else {
            Self::Rejected { stage, failure }
        }
    }

    fn read(error: MailError) -> Self {
        let mut failure = WriteFailure::from(&error);
        failure.message = "The calendar couldn't be loaded. Synchronize and try again.".to_owned();
        failure.may_have_succeeded = false;
        Self::Read(failure)
    }

    /// True when a create/update/delete may have reached Exchange.
    /// Never retry such an action automatically.
    pub fn may_have_succeeded(&self) -> bool {
        matches!(self, Self::Ambiguous { .. })
    }

    /// The write stage that failed, if this is a write error.
    pub fn stage(&self) -> Option<CalendarWriteStage> {
        match self {
            Self::Rejected { stage, .. } | Self::Ambiguous { stage, .. } => Some(*stage),
            _ => None,
        }
    }

    /// EWS response code for audit/logging only. Never send it to the UI.
    pub fn ews_code(&self) -> Option<&str> {
        match self {
            Self::Read(failure)
            | Self::Rejected { failure, .. }
            | Self::Ambiguous { failure, .. } => failure.ews_code.as_deref(),
            _ => None,
        }
    }
}

impl fmt::Display for CalendarError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => formatter.write_str(message),
            Self::ItemNotFound => formatter.write_str("The event is no longer available."),
            Self::NotCalendarItem => formatter.write_str("The selected item isn't an event."),
            Self::MissingChangeKey => formatter.write_str(
                "The event revision is missing. Synchronize the calendar and try again.",
            ),
            Self::RangeTooLarge => formatter
                .write_str("The calendar range contains too many events. Narrow the range."),
            Self::Read(failure)
            | Self::Rejected { failure, .. }
            | Self::Ambiguous { failure, .. } => formatter.write_str(&failure.message),
        }
    }
}

impl std::error::Error for CalendarError {}

/// A calendar folder bound to one EWS client.
///
/// Create one per request; it borrows the account's client and never stores
/// credentials or event data beyond the call.
pub struct CalendarService<'a> {
    client: &'a mut EwsClient,
    calendar_id: String,
}

impl<'a> CalendarService<'a> {
    /// Bind to a known calendar folder id.
    pub fn new(
        client: &'a mut EwsClient,
        calendar_id: impl Into<String>,
    ) -> Result<Self, CalendarError> {
        let calendar_id = calendar_id.into();
        if !valid_event_id(&calendar_id) {
            return Err(CalendarError::Invalid("The calendar ID isn't valid."));
        }
        Ok(Self {
            client,
            calendar_id,
        })
    }

    /// Discover the account's distinguished calendar folder.
    pub async fn discover(client: &'a mut EwsClient) -> Result<Self, CalendarError> {
        let folder = client
            .get_folder(FolderRef::distinguished("calendar"))
            .await
            .map_err(CalendarError::read)?;
        Self::new(client, folder.id.0)
    }

    pub fn calendar_id(&self) -> &str {
        &self.calendar_id
    }

    /// List events overlapping the required `[start, end)` range.
    ///
    /// The range is validated locally and evaluated by Exchange's calendar
    /// view. Items that are not calendar items, or that Exchange returned
    /// without a start/end pair, are skipped instead of failing the whole view.
    pub async fn list(
        &mut self,
        start: &str,
        end: &str,
    ) -> Result<Vec<CalendarEvent>, CalendarError> {
        validate_range(start, end)?;
        let folder = FolderId::new(self.calendar_id.clone());
        let options = FindItemsOptions::new()
            .calendar_view(CalendarView::new(start, end, CALENDAR_PAGE_SIZE))
            .shape(ItemShape::all_properties().html_body());
        let found = self
            .client
            .find_items(FolderRef::id(&folder), options)
            .await
            .map_err(CalendarError::read)?;
        if !found.includes_last_item_in_range {
            return Err(CalendarError::RangeTooLarge);
        }
        Ok(found
            .items
            .iter()
            .filter(|item| item.kind == ItemKind::CalendarItem)
            .filter_map(|item| event_from_item(item, &self.calendar_id).ok())
            .collect())
    }

    /// Create a new event or update the event named by `input.id`.
    pub async fn save(
        &mut self,
        input: &CalendarEventInput,
    ) -> Result<CalendarEvent, CalendarError> {
        input.validate()?;
        if let Some(calendar_id) = &input.calendar_id
            && calendar_id != &self.calendar_id
        {
            return Err(CalendarError::Invalid(
                "The event belongs to a different calendar.",
            ));
        }

        if let Some(id) = &input.id {
            let current = self.load_event(id).await?;
            let change = input.item_change(&current)?;
            let changed = self
                .client
                .update_item(change)
                .await
                .map_err(|error| CalendarError::write(CalendarWriteStage::Update, error))?;
            return Ok(input
                .clone()
                .into_event(changed.id.id, self.calendar_id.clone()));
        }

        let created = self
            .client
            .create_calendar_event(input.new_event())
            .await
            .map_err(|error| CalendarError::write(CalendarWriteStage::Create, error))?;
        Ok(input
            .clone()
            .into_event(created.id.id, self.calendar_id.clone()))
    }

    /// Soft-delete an event by id.
    ///
    /// The item is loaded first so the delete uses its current `ChangeKey`.
    /// `SoftDelete` keeps the item recoverable but removes it from normal
    /// calendar views; it is not a move to Deleted Items.
    pub async fn delete(&mut self, event_id: &str) -> Result<(), CalendarError> {
        if !valid_event_id(event_id) {
            return Err(CalendarError::Invalid("The event ID isn't valid."));
        }
        let current = self.load_event(event_id).await?;
        let id = ItemId {
            id: current.id.id,
            change_key: current.id.change_key,
        };
        self.client
            .delete_item(&id, DeleteMode::SoftDelete)
            .await
            .map_err(|error| CalendarError::write(CalendarWriteStage::Delete, error))
    }

    async fn load_event(&mut self, event_id: &str) -> Result<Item, CalendarError> {
        let item = self
            .client
            .get_item(
                &ItemId::new(event_id),
                ItemShape::all_properties().html_body(),
            )
            .await
            .map_err(CalendarError::read)?
            .ok_or(CalendarError::ItemNotFound)?;
        if item.kind != ItemKind::CalendarItem {
            return Err(CalendarError::NotCalendarItem);
        }
        if item
            .id
            .change_key
            .as_ref()
            .is_none_or(|key| key.as_str().trim().is_empty())
        {
            return Err(CalendarError::MissingChangeKey);
        }
        Ok(item)
    }
}

/// Wiring alias for `list_calendar_events`.
///
/// `calendar_id` comes from `bootstrap.calendars`; [`CalendarService::discover`]
/// resolves the distinguished primary calendar when the caller has no id yet.
pub async fn list_calendar_events(
    client: &mut EwsClient,
    calendar_id: &str,
    start: &str,
    end: &str,
) -> Result<Vec<CalendarEvent>, CalendarError> {
    CalendarService::new(client, calendar_id)?
        .list(start, end)
        .await
}

/// Wiring alias for `save_calendar_event` (create when `input.id` is absent).
pub async fn save_calendar_event(
    client: &mut EwsClient,
    calendar_id: &str,
    input: &CalendarEventInput,
) -> Result<CalendarEvent, CalendarError> {
    CalendarService::new(client, calendar_id)?.save(input).await
}

/// Wiring alias for `delete_calendar_event` (EWS `SoftDelete`).
pub async fn delete_calendar_event(
    client: &mut EwsClient,
    calendar_id: &str,
    event_id: &str,
) -> Result<(), CalendarError> {
    CalendarService::new(client, calendar_id)?
        .delete(event_id)
        .await
}

/// Map one EWS calendar item to the desktop contract.
///
/// This is public so presentation tests and future local-cache reads can reuse
/// the exact same mapping.
pub fn event_from_item(item: &Item, calendar_id: &str) -> Result<CalendarEvent, CalendarError> {
    if item.kind != ItemKind::CalendarItem {
        return Err(CalendarError::NotCalendarItem);
    }
    let start = item
        .start
        .clone()
        .filter(|value| !value.trim().is_empty())
        .ok_or(CalendarError::Invalid("The event has no start time."))?;
    let end = item
        .end
        .clone()
        .filter(|value| !value.trim().is_empty())
        .ok_or(CalendarError::Invalid("The event has no end time."))?;
    let attendees = attendees_from_mailboxes(&item.required_attendees, &item.optional_attendees);
    let content = content_from_body(item.body.as_ref());
    Ok(CalendarEvent {
        id: item.id.id.clone(),
        calendar_id: calendar_id.to_owned(),
        title: item
            .subject
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("Untitled event")
            .to_owned(),
        start,
        end,
        all_day: item.is_all_day,
        location: item
            .location
            .clone()
            .filter(|value| !value.trim().is_empty()),
        attendees,
        notes: notes_from_body(item.body.as_ref()),
        content,
        online_url: None,
        response: None,
        tentative: None,
        declined: None,
    })
}

/// Sanitize an event body with the same code that prepares mail bodies. The
/// whole body is kept: an invitation is not a reply, so nothing is split off.
fn content_from_body(body: Option<&ItemBody>) -> Option<MailContent> {
    let body = body?;
    let (html, text, simplified) = match body.kind {
        BodyType::Html => {
            let parts = mail_agent_sanitize::sanitize_mail(&body.value, None);
            (
                Some(parts.full_html),
                parts.full_text.trim().to_owned(),
                parts.simplified,
            )
        }
        BodyType::Text => (None, body.value.trim().to_owned(), false),
    };
    let html = html.filter(|value| !value.trim().is_empty());
    if html.is_none() && text.is_empty() {
        return None;
    }
    Some(MailContent {
        html,
        text: Some(text).filter(|value| !value.is_empty()),
        split: ContentSplit::None,
        quoted: Vec::new(),
        forwarded: None,
        simplified,
    })
}

/// The plain-text notes shown in the editor.
fn notes_from_body(body: Option<&ItemBody>) -> Option<String> {
    content_from_body(body).and_then(|content| content.text)
}

fn normalized_notes(notes: Option<&str>) -> Option<String> {
    notes
        .map(|value| value.replace("\r\n", "\n").trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn attendees_from_mailboxes(required: &[Mailbox], optional: &[Mailbox]) -> Option<Vec<Contact>> {
    let contacts: Vec<Contact> = required
        .iter()
        .chain(optional)
        .filter_map(|mailbox| {
            let email = mailbox.address.as_deref()?.trim();
            (!email.is_empty()).then(|| Contact {
                id: None,
                name: mailbox
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .unwrap_or(email)
                    .to_owned(),
                email: email.to_owned(),
                title: None,
                company: None,
                external: None,
                directory: None,
            })
        })
        .collect();
    (!contacts.is_empty()).then_some(contacts)
}

fn mailbox_from_contact(contact: &Contact) -> Mailbox {
    let email = contact.email.trim();
    if contact.name.trim().is_empty() {
        Mailbox::new(email)
    } else {
        Mailbox::named(contact.name.trim(), email)
    }
}

fn validate_range(start: &str, end: &str) -> Result<(), CalendarError> {
    if !valid_timestamp(start) || !valid_timestamp(end) {
        return Err(CalendarError::Invalid(
            "The calendar range must use ISO 8601 date-times.",
        ));
    }
    let start = parse_timestamp(start).ok_or(CalendarError::Invalid(
        "The calendar range start is invalid.",
    ))?;
    let end =
        parse_timestamp(end).ok_or(CalendarError::Invalid("The calendar range end is invalid."))?;
    if end <= start {
        return Err(CalendarError::Invalid(
            "The calendar range end must be after its start.",
        ));
    }
    Ok(())
}

fn valid_title(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty() && value.len() <= MAX_TITLE_LEN && !value.chars().any(char::is_control)
}

fn valid_optional_text(value: &str, max: usize) -> bool {
    value.len() <= max && !value.chars().any(|character| character == '\0')
}

fn valid_event_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_EVENT_ID_LEN
        && value.trim() == value
        && !value
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
}

fn valid_email(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.len() > 320 || value.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    !local.is_empty() && !domain.is_empty() && !domain.contains('@')
}

fn valid_timestamp(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_TIMESTAMP_LEN
        && value.trim() == value
        && !value.chars().any(char::is_control)
        && parse_timestamp(value).is_some()
}

/// Parse the EWS `xs:dateTime` subset we accept into UTC seconds.
///
/// Supported forms: `YYYY-MM-DDTHH:MM:SS`, an optional fractional second, and
/// an optional `Z` or `±HH:MM` offset. A missing offset is treated as UTC; the
/// EWS client's time-zone context governs server interpretation on the wire.
fn parse_timestamp(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() < 19
        || bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || !matches!(bytes.get(10), Some(b'T' | b't' | b' '))
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
    {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let text = value.get(range)?;
        if !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        text.parse().ok()
    };
    let year = number(0..4)?;
    let month = number(5..7)?;
    let day = number(8..10)?;
    let hour = number(11..13)?;
    let minute = number(14..16)?;
    let second = number(17..19)?;
    if !(1..=12).contains(&month)
        || day < 1
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }

    let mut index = 19;
    if matches!(bytes.get(index), Some(b'.' | b',')) {
        index += 1;
        let start = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        if index == start {
            return None;
        }
    }

    let offset_seconds = match bytes.get(index) {
        None => 0,
        Some(b'Z' | b'z') if index + 1 == bytes.len() => 0,
        Some(sign @ (b'+' | b'-')) => {
            let sign = if *sign == b'-' { -1 } else { 1 };
            if bytes.len() != index + 6 || bytes.get(index + 3) != Some(&b':') {
                return None;
            }
            let offset_hour = number(index + 1..index + 3)?;
            let offset_minute = number(index + 4..index + 6)?;
            if offset_hour > 23 || offset_minute > 59 {
                return None;
            }
            sign * (offset_hour * 3_600 + offset_minute * 60)
        }
        _ => return None,
    };

    let days = days_from_civil(year, month, day)?;
    let seconds = days
        .checked_mul(86_400)?
        .checked_add(hour * 3_600 + minute * 60 + second)?
        .checked_sub(offset_seconds)?;
    Some(seconds)
}

fn days_in_month(year: i64, month: i64) -> i64 {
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
fn days_from_civil(year: i64, month: i64, day: i64) -> Option<i64> {
    let year = year - i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mail_agent_ews::{Auth, EwsClientConfig, ProxyMode};
    use mock_exchange::{AuthMode, MockConfig, MockServer};

    fn contact(name: &str, email: &str) -> Contact {
        Contact {
            id: None,
            name: name.to_owned(),
            email: email.to_owned(),
            title: None,
            company: None,
            external: None,
            directory: None,
        }
    }

    fn input(title: &str, start: &str, end: &str) -> CalendarEventInput {
        CalendarEventInput {
            id: None,
            calendar_id: None,
            title: title.to_owned(),
            start: start.to_owned(),
            end: end.to_owned(),
            all_day: Some(false),
            location: Some("Room 2".to_owned()),
            attendees: Some(vec![contact("Sara Ahmadi", "sara@example.test")]),
            notes: Some("Synthetic calendar test".to_owned()),
            content: None,
            online_url: None,
            reminder_minutes: Some(10),
            response: None,
            tentative: None,
            declined: None,
        }
    }

    async fn mock_client() -> (MockServer, EwsClient) {
        let server = MockServer::start(MockConfig {
            auth: AuthMode::None,
            ..MockConfig::default()
        })
        .await
        .unwrap();
        let mut config = EwsClientConfig::new(server.endpoint().clone(), Auth::None);
        config.proxy = ProxyMode::None;
        config.mailbox_address = Some("demo@example.test".to_owned());
        let client = EwsClient::new(config).unwrap();
        (server, client)
    }

    #[test]
    fn validates_event_fields_and_ranges() {
        let valid = input("Planning", "2026-12-10T08:00:00Z", "2026-12-10T09:00:00Z");
        assert!(valid.validate().is_ok());

        for start in [
            "2026-12-10",
            "2026-13-01T08:00:00Z",
            "2026-02-30T08:00:00Z",
            "2026-12-10T24:00:00Z",
            " 2026-12-10T08:00:00Z",
            "2026-12-10T08:00:00+25:00",
        ] {
            let mut event = valid.clone();
            event.start = start.to_owned();
            assert!(event.validate().is_err(), "{start} should be rejected");
        }

        let mut backwards = valid.clone();
        backwards.end = "2026-12-10T07:59:59Z".to_owned();
        assert!(backwards.validate().is_err());

        let mut bad_attendee = valid.clone();
        bad_attendee.attendees = Some(vec![contact("Nobody", "not-an-address")]);
        assert!(bad_attendee.validate().is_err());

        let mut bad_url = valid.clone();
        bad_url.online_url = Some("javascript:alert(1)".to_owned());
        assert!(bad_url.validate().is_err());
    }

    #[test]
    fn parses_timezone_offsets() {
        assert_eq!(
            parse_timestamp("2026-12-10T08:00:00Z"),
            parse_timestamp("2026-12-10T11:30:00+03:30")
        );
        assert_eq!(parse_timestamp("2024-02-29T00:00:00Z"), Some(1_709_164_800));
        assert!(parse_timestamp("2023-02-29T00:00:00Z").is_none());
    }

    #[tokio::test]
    async fn synthetic_ews_calendar_create_list_update_soft_delete() {
        let (_server, mut client) = mock_client().await;
        let mut calendar = CalendarService::discover(&mut client).await.unwrap();
        let calendar_id = calendar.calendar_id().to_owned();

        let created = calendar
            .save(&input(
                "Synthetic sync",
                "2026-12-15T08:00:00Z",
                "2026-12-15T09:00:00Z",
            ))
            .await
            .unwrap();
        assert!(!created.id.is_empty());
        assert_eq!(created.calendar_id, calendar_id);
        assert_eq!(created.title, "Synthetic sync");
        assert_eq!(created.location.as_deref(), Some("Room 2"));
        assert_eq!(
            created.attendees.as_deref().and_then(|list| list.first()),
            Some(&contact("Sara Ahmadi", "sara@example.test"))
        );

        let list = calendar
            .list("2026-12-15T00:00:00Z", "2026-12-16T00:00:00Z")
            .await
            .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, created.id);
        assert_eq!(list[0].start, "2026-12-15T08:00:00Z");
        assert_eq!(list[0].end, "2026-12-15T09:00:00Z");
        assert_eq!(list[0].notes.as_deref(), Some("Synthetic calendar test"));

        let mut update = input(
            "Synthetic sync moved",
            "2026-12-15T10:00:00Z",
            "2026-12-15T11:30:00Z",
        );
        update.id = Some(created.id.clone());
        update.location = Some("Room 4".to_owned());
        update.attendees = Some(vec![
            contact("Sara Ahmadi", "sara@example.test"),
            contact("Ali Rezaei", "ali@example.test"),
        ]);
        let updated = calendar.save(&update).await.unwrap();
        assert_eq!(updated.id, created.id);
        assert_eq!(updated.start, "2026-12-15T10:00:00Z");

        let list = calendar
            .list("2026-12-15T00:00:00Z", "2026-12-16T00:00:00Z")
            .await
            .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Synthetic sync moved");
        assert_eq!(list[0].location.as_deref(), Some("Room 4"));
        assert_eq!(list[0].attendees.as_deref().map(<[Contact]>::len), Some(2));

        calendar.delete(&created.id).await.unwrap();
        let after = calendar
            .list("2026-12-15T00:00:00Z", "2026-12-16T00:00:00Z")
            .await
            .unwrap();
        assert!(after.is_empty());
    }

    const HTML_NOTES: &str = "<html><head><style>p { margin: 0 }</style></head><body dir=\"ltr\"><p dir=\"RTL\" style=\"text-align:right\"><span lang=\"AR-SA\">سلام دوستان</span></p><p>Agenda &amp; goals</p><script>alert(1)</script></body></html>";

    fn event_with_body(body: ItemBody) -> NewCalendarEvent {
        NewCalendarEvent {
            subject: "Beyond Scrum".to_owned(),
            body,
            start: "2026-12-15T08:00:00Z".to_owned(),
            end: "2026-12-15T09:00:00Z".to_owned(),
            location: None,
            required_attendees: Vec::new(),
            optional_attendees: Vec::new(),
            is_all_day: false,
            reminder_minutes: None,
        }
    }

    #[tokio::test]
    async fn html_event_bodies_use_the_mail_sanitizer() {
        let (_server, mut client) = mock_client().await;
        client
            .create_calendar_event(event_with_body(ItemBody::html(HTML_NOTES)))
            .await
            .unwrap();
        let mut calendar = CalendarService::discover(&mut client).await.unwrap();
        let list = calendar
            .list("2026-12-15T00:00:00Z", "2026-12-16T00:00:00Z")
            .await
            .unwrap();
        let content = list[0].content.as_ref().expect("event content");
        let html = content.html.as_deref().expect("sanitized html");
        assert!(html.contains("سلام دوستان"));
        assert!(!html.contains("<script") && !html.contains("alert(1)"));
        assert!(!html.contains("margin: 0"), "style sheets are not content");
        let text = content.text.as_deref().unwrap();
        assert!(text.contains("سلام دوستان") && text.contains("Agenda & goals"));
        assert!(!text.contains('<') && !text.contains("&amp;"));
        assert_eq!(list[0].notes.as_deref(), Some(text));
        assert_eq!(content.split, ContentSplit::None);
    }

    #[tokio::test]
    async fn plain_text_event_bodies_have_text_content_only() {
        let (_server, mut client) = mock_client().await;
        client
            .create_calendar_event(event_with_body(ItemBody::text("Bring slides")))
            .await
            .unwrap();
        let mut calendar = CalendarService::discover(&mut client).await.unwrap();
        let list = calendar
            .list("2026-12-15T00:00:00Z", "2026-12-16T00:00:00Z")
            .await
            .unwrap();
        let content = list[0].content.as_ref().unwrap();
        assert_eq!(content.html, None);
        assert_eq!(content.text.as_deref(), Some("Bring slides"));
        assert_eq!(list[0].notes.as_deref(), Some("Bring slides"));

        let empty = event_with_body(ItemBody::text(""));
        assert!(content_from_body(Some(&empty.body)).is_none());
    }

    #[tokio::test]
    async fn an_update_that_keeps_the_notes_keeps_the_formatted_body() {
        let (_server, mut client) = mock_client().await;
        client
            .create_calendar_event(event_with_body(ItemBody::html(HTML_NOTES)))
            .await
            .unwrap();
        let mut calendar = CalendarService::discover(&mut client).await.unwrap();
        let shown = calendar
            .list("2026-12-15T00:00:00Z", "2026-12-16T00:00:00Z")
            .await
            .unwrap()
            .remove(0);

        // The editor sends back the notes it was given with a new title.
        let mut keep = input("Renamed", &shown.start, &shown.end);
        keep.id = Some(shown.id.clone());
        keep.notes = shown.notes.clone();
        calendar.save(&keep).await.unwrap();
        let item = calendar.load_event(&shown.id).await.unwrap();
        let body = item.body.expect("body");
        assert_eq!(item.subject.as_deref(), Some("Renamed"));
        assert_eq!(body.kind, BodyType::Html, "body must not be flattened");
        assert!(body.value.contains("alert(1)") || body.value.contains("سلام"));

        // A real edit still replaces the body.
        let mut edit = keep.clone();
        edit.notes = Some("New notes".to_owned());
        calendar.save(&edit).await.unwrap();
        let body = calendar.load_event(&shown.id).await.unwrap().body.unwrap();
        assert_eq!(
            (body.kind, body.value.as_str()),
            (BodyType::Text, "New notes")
        );
    }

    #[test]
    fn accepts_an_echoed_content_field_without_using_it() {
        let input: CalendarEventInput = serde_json::from_value(serde_json::json!({
            "id": "e1", "calendarId": "c1", "title": "T",
            "start": "2026-12-15T08:00:00Z", "end": "2026-12-15T09:00:00Z",
            "notes": "n", "content": {"html": "<p>x</p>", "split": "none", "quoted": []}
        }))
        .unwrap();
        assert!(input.validate().is_ok());
    }

    #[tokio::test]
    async fn runtime_calendar_commands_round_trip_against_mock() {
        use serde_json::json;
        use std::sync::Arc;

        let server = MockServer::start(MockConfig {
            auth: AuthMode::None,
            ..MockConfig::default()
        })
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let runtime = crate::Runtime::open_with_secrets(
            dir.path().into(),
            Arc::new(mail_agent_secrets::MemoryStore::default()),
        )
        .unwrap();
        runtime
            .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
            .await
            .unwrap();
        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap();

        let saved = runtime
            .dispatch(json!({
                "op": "save_calendar_event",
                "accountId": account_id,
                "event": {
                    "calendarId": "calendar",
                    "title": "Runtime calendar wiring",
                    "start": "2026-12-18T09:00:00Z",
                    "end": "2026-12-18T10:00:00Z",
                    "location": "Room 1",
                    "attendees": [{"name":"Sara Ahmadi","email":"sara@example.test"}],
                    "notes": "Synthetic runtime event"
                }
            }))
            .await
            .unwrap();
        let event_id = saved["event"]["id"].as_str().unwrap().to_owned();
        assert_eq!(saved["event"]["title"], "Runtime calendar wiring");

        let page = runtime
            .dispatch(json!({
                "op": "list_calendar_events",
                "accountId": account_id,
                "start": "2026-12-18T00:00:00Z",
                "end": "2026-12-19T00:00:00Z"
            }))
            .await
            .unwrap();
        assert_eq!(page["events"].as_array().unwrap().len(), 1);
        assert_eq!(page["events"][0]["id"], event_id);

        let deleted = runtime
            .dispatch(json!({
                "op": "delete_calendar_event",
                "accountId": account_id,
                "eventId": event_id
            }))
            .await
            .unwrap();
        assert_eq!(deleted["deleted"], true);

        let page = runtime
            .dispatch(json!({
                "op": "list_calendar_events",
                "accountId": account_id,
                "start": "2026-12-18T00:00:00Z",
                "end": "2026-12-19T00:00:00Z"
            }))
            .await
            .unwrap();
        assert!(page["events"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn rejects_non_calendar_ids_without_writing() {
        let (_server, mut client) = mock_client().await;
        let inbox = client
            .get_folder(FolderRef::distinguished("inbox"))
            .await
            .unwrap();
        let page = client
            .find_items(FolderRef::id(&inbox.id), FindItemsOptions::new().page(0, 1))
            .await
            .unwrap();
        let message_id = page.items[0].id.id.clone();
        let mut calendar = CalendarService::discover(&mut client).await.unwrap();
        assert!(matches!(
            calendar.delete(&message_id).await,
            Err(CalendarError::NotCalendarItem)
        ));
    }
}
