//! Request builders for the standard EWS operations used through D4.
//!
//! Every builder returns the *inner* request XML. The transport wraps it in the
//! common SOAP envelope with the negotiated server version and optional time
//! zone.

use std::fmt::Write as _;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::envelope::xml_escape;
use crate::types::*;

pub fn folder_ref(folder: FolderRef<'_>) -> String {
    match folder {
        FolderRef::Distinguished(id) => {
            format!(r#"<t:DistinguishedFolderId Id="{}"/>"#, xml_escape(id))
        }
        FolderRef::Id(id) => format!(r#"<t:FolderId Id="{}"/>"#, xml_escape(id.as_str())),
    }
}

pub fn item_id(id: &ItemId, with_change_key: bool) -> String {
    let change_key = if with_change_key {
        id.change_key
            .as_ref()
            .map(|key| format!(r#" ChangeKey="{}""#, xml_escape(key.as_str())))
            .unwrap_or_default()
    } else {
        String::new()
    };
    format!(r#"<t:ItemId Id="{}"{change_key}/>"#, xml_escape(&id.id))
}

pub fn item_shape(shape: &ItemShape) -> String {
    let mut xml = format!(
        r#"<m:ItemShape><t:BaseShape>{}</t:BaseShape>"#,
        shape.base_shape.as_str()
    );
    if shape.include_mime_content {
        xml.push_str("<t:IncludeMimeContent>true</t:IncludeMimeContent>");
    }
    if shape.base_shape != BaseShape::IdOnly {
        let _ = write!(xml, "<t:BodyType>{}</t:BodyType>", shape.body_type.as_str());
    }
    if !shape.additional_properties.is_empty() {
        xml.push_str("<t:AdditionalProperties>");
        for property in &shape.additional_properties {
            let _ = write!(xml, r#"<t:FieldURI FieldURI="{}"/>"#, xml_escape(property));
        }
        xml.push_str("</t:AdditionalProperties>");
    }
    xml.push_str("</m:ItemShape>");
    xml
}

/// Exchange leaves `FolderClass` out of the default folder shape, so ask for it
/// by name. Without it a calendar, a contact list and a mail folder look alike.
pub fn folder_shape(base_shape: BaseShape) -> String {
    format!(
        r#"<m:FolderShape><t:BaseShape>{}</t:BaseShape><t:AdditionalProperties><t:FieldURI FieldURI="folder:FolderClass"/></t:AdditionalProperties></m:FolderShape>"#,
        base_shape.as_str()
    )
}

pub fn get_folder(folder: FolderRef<'_>) -> String {
    format!(
        "{}<m:FolderIds>{}</m:FolderIds>",
        folder_shape(BaseShape::Default),
        folder_ref(folder)
    )
}

pub(crate) fn get_folder_for_write(id: &FolderId) -> String {
    format!(
        concat!(
            r#"<m:FolderShape><t:BaseShape>Default</t:BaseShape><t:AdditionalProperties>"#,
            r#"<t:FieldURI FieldURI="folder:ParentFolderId"/><t:FieldURI FieldURI="folder:FolderClass"/>"#,
            r#"<t:ExtendedFieldURI PropertyTag="0x10F4" PropertyType="Boolean"/>"#, // Hidden
            r#"<t:ExtendedFieldURI PropertyTag="0x10F5" PropertyType="Boolean"/>"#, // System
            r#"<t:ExtendedFieldURI PropertyTag="0x3617" PropertyType="Integer"/>"#, // Associated items
            r#"<t:ExtendedFieldURI PropertyTag="0x66A8" PropertyType="Integer"/>"#, // Folder flags
            r#"<t:ExtendedFieldURI PropertyTag="0x0FFF" PropertyType="Binary"/>"#, // Folder EntryID
            r#"<t:ExtendedFieldURI PropertyTag="0x35FF" PropertyType="Binary"/>"#, // Primary Archive EntryID (Inbox)
            r#"</t:AdditionalProperties></m:FolderShape><m:FolderIds>{}</m:FolderIds>"#,
        ),
        folder_ref(FolderRef::Id(id))
    )
}

pub(crate) fn get_folder_with_parent(id: &FolderId) -> String {
    format!(
        r#"<m:FolderShape><t:BaseShape>Default</t:BaseShape><t:AdditionalProperties><t:FieldURI FieldURI="folder:ParentFolderId"/><t:FieldURI FieldURI="folder:FolderClass"/></t:AdditionalProperties></m:FolderShape><m:FolderIds>{}</m:FolderIds>"#,
        folder_ref(FolderRef::Id(id))
    )
}

pub(crate) fn get_distinguished_ids(names: &[&str]) -> String {
    let mut xml = String::from(
        "<m:FolderShape><t:BaseShape>IdOnly</t:BaseShape></m:FolderShape><m:FolderIds>",
    );
    for name in names {
        xml.push_str(&folder_ref(FolderRef::distinguished(name)));
    }
    xml.push_str("</m:FolderIds>");
    xml
}

pub fn find_folder(parent: FolderRef<'_>, _depth: Traversal) -> String {
    format!(
        r#"{}<m:IndexedPageFolderView MaxEntriesReturned="512" Offset="0" BasePoint="Beginning"/>
<m:ParentFolderIds>{}</m:ParentFolderIds>"#,
        folder_shape(BaseShape::Default),
        folder_ref(parent)
    )
}

pub fn find_items(folder: FolderRef<'_>, options: &FindItemsOptions) -> String {
    let mut xml = item_shape(&options.shape);
    if let Some(view) = &options.calendar_view {
        let _ = write!(
            xml,
            r#"<m:CalendarView StartDate="{}" EndDate="{}" MaxEntriesReturned="{}"/>"#,
            xml_escape(&view.start),
            xml_escape(&view.end),
            view.max_entries
        );
    } else {
        let _ = write!(
            xml,
            r#"<m:IndexedPageItemView MaxEntriesReturned="{}" Offset="{}" BasePoint="Beginning"/>"#,
            options.page.max_entries, options.page.offset
        );
        if let Some(restriction) = &options.restriction {
            xml.push_str(&restriction_xml(restriction));
        }
        if !options.sort.is_empty() {
            xml.push_str("<m:SortOrder>");
            for order in &options.sort {
                let order_attr = if order.descending {
                    "Descending"
                } else {
                    "Ascending"
                };
                let _ = write!(
                    xml,
                    r#"<t:FieldOrder Order="{order_attr}"><t:FieldURI FieldURI="{}"/></t:FieldOrder>"#,
                    xml_escape(&order.field_uri)
                );
            }
            xml.push_str("</m:SortOrder>");
        }
    }
    let _ = write!(
        xml,
        "<m:ParentFolderIds>{}</m:ParentFolderIds>",
        folder_ref(folder)
    );
    xml
}

fn restriction_xml(restriction: &Restriction) -> String {
    match restriction {
        Restriction::SubjectContains(value) => contains("item:Subject", value),
        Restriction::SubjectEquals(value) => is_equal_to("item:Subject", value),
        Restriction::FromContains(value) => contains("message:From", value),
        Restriction::MessageClassEquals(value) => is_equal_to("item:ItemClass", value),
        Restriction::IsRead(value) => {
            is_equal_to("message:IsRead", if *value { "true" } else { "false" })
        }
        Restriction::HasAttachments(value) => {
            is_equal_to("item:HasAttachments", if *value { "true" } else { "false" })
        }
    }
}

fn contains(field: &str, value: &str) -> String {
    format!(
        r#"<m:Restriction><t:Contains ContainmentMode="Substring" ContainmentComparison="IgnoreCase"><t:FieldURI FieldURI="{field}"/><t:Constant Value="{}"/></t:Contains></m:Restriction>"#,
        xml_escape(value)
    )
}

fn is_equal_to(field: &str, value: &str) -> String {
    format!(
        r#"<m:Restriction><t:IsEqualTo><t:FieldURI FieldURI="{field}"/><t:FieldURIOrConstant><t:Constant Value="{}"/></t:FieldURIOrConstant></t:IsEqualTo></m:Restriction>"#,
        xml_escape(value)
    )
}

pub fn get_item(ids: &[ItemId], shape: &ItemShape) -> String {
    let mut xml = item_shape(shape);
    xml.push_str("<m:ItemIds>");
    for id in ids {
        xml.push_str(&item_id(id, true));
    }
    xml.push_str("</m:ItemIds>");
    xml
}

pub fn get_attachment(ids: &[AttachmentId]) -> String {
    let mut xml = String::from("<m:AttachmentIds>");
    for id in ids {
        let _ = write!(xml, r#"<t:AttachmentId Id="{}"/>"#, xml_escape(id.as_str()));
    }
    xml.push_str("</m:AttachmentIds>");
    xml
}

pub fn resolve_names(query: &str) -> String {
    format!(
        r#"<m:UnresolvedEntry>{}</m:UnresolvedEntry>"#,
        xml_escape(query)
    )
}

pub fn sync_folder_hierarchy(state: Option<&str>) -> String {
    let mut xml = folder_shape(BaseShape::Default);
    if let Some(state) = state {
        let _ = write!(xml, "<m:SyncState>{}</m:SyncState>", xml_escape(state));
    }
    xml
}

pub fn sync_folder_items(folder: FolderRef<'_>, state: Option<&str>, shape: &ItemShape) -> String {
    let mut xml = item_shape(shape);
    let _ = write!(
        xml,
        "<m:SyncFolderId>{}</m:SyncFolderId>",
        folder_ref(folder)
    );
    if let Some(state) = state {
        let _ = write!(xml, "<m:SyncState>{}</m:SyncState>", xml_escape(state));
    }
    xml.push_str(
        "<m:MaxChangesReturned>512</m:MaxChangesReturned><m:SyncScope>NormalItems</m:SyncScope>",
    );
    xml
}

// ---------------------------------------------------------------------------
// Writes
// ---------------------------------------------------------------------------

pub fn create_message(message: &NewMessage, mode: SaveMode) -> (String, String) {
    let mut xml = String::new();
    let _ = write!(
        xml,
        "<m:Items><t:Message><t:Subject>{}</t:Subject>",
        xml_escape(&message.subject)
    );
    append_body(&mut xml, &message.body);
    append_mailboxes(&mut xml, "ToRecipients", &message.to);
    append_mailboxes(&mut xml, "CcRecipients", &message.cc);
    append_mailboxes(&mut xml, "BccRecipients", &message.bcc);
    if let Some(importance) = &message.importance {
        let _ = write!(
            xml,
            "<t:Importance>{}</t:Importance>",
            xml_escape(importance)
        );
    }
    append_categories(&mut xml, &message.categories);
    xml.push_str("</t:Message></m:Items>");
    (format!(r#" MessageDisposition="{}""#, mode.as_str()), xml)
}

pub fn create_calendar_event(event: &NewCalendarEvent) -> (String, String) {
    let mut xml = String::from("<m:Items><t:CalendarItem>");
    let _ = write!(xml, "<t:Subject>{}</t:Subject>", xml_escape(&event.subject));
    append_body(&mut xml, &event.body);
    let _ = write!(
        xml,
        "<t:Start>{}</t:Start><t:End>{}</t:End><t:IsAllDayEvent>{}</t:IsAllDayEvent>",
        xml_escape(&event.start),
        xml_escape(&event.end),
        event.is_all_day
    );
    if let Some(location) = &event.location {
        let _ = write!(xml, "<t:Location>{}</t:Location>", xml_escape(location));
    }
    if !event.required_attendees.is_empty() {
        xml.push_str(&attendees_xml(
            "RequiredAttendees",
            &event.required_attendees,
        ));
    }
    if !event.optional_attendees.is_empty() {
        xml.push_str(&attendees_xml(
            "OptionalAttendees",
            &event.optional_attendees,
        ));
    }
    if let Some(minutes) = event.reminder_minutes {
        let _ = write!(
            xml,
            "<t:ReminderMinutesBeforeStart>{minutes}</t:ReminderMinutesBeforeStart><t:ReminderIsSet>true</t:ReminderIsSet>"
        );
    }
    xml.push_str("</t:CalendarItem></m:Items>");
    (
        r#" SendMeetingInvitations="SendToAllAndSaveCopy""#.to_owned(),
        xml,
    )
}

pub fn create_contact(contact: &NewContact) -> String {
    let mut xml = String::from("<m:Items><t:Contact>");
    let _ = write!(
        xml,
        "<t:DisplayName>{}</t:DisplayName>",
        xml_escape(&contact.display_name)
    );
    if let Some(value) = &contact.given_name {
        let _ = write!(xml, "<t:GivenName>{}</t:GivenName>", xml_escape(value));
    }
    if let Some(value) = &contact.surname {
        let _ = write!(xml, "<t:Surname>{}</t:Surname>", xml_escape(value));
    }
    if let Some(value) = &contact.company {
        let _ = write!(xml, "<t:CompanyName>{}</t:CompanyName>", xml_escape(value));
    }
    if let Some(value) = &contact.email {
        let _ = write!(
            xml,
            r#"<t:EmailAddresses><t:Entry Key="EmailAddress1">{}</t:Entry></t:EmailAddresses>"#,
            xml_escape(value)
        );
    }
    xml.push_str("</t:Contact></m:Items>");
    xml
}

pub fn create_task(task: &NewTask) -> String {
    let mut xml = String::from("<m:Items><t:Task>");
    let _ = write!(xml, "<t:Subject>{}</t:Subject>", xml_escape(&task.subject));
    append_body(&mut xml, &task.body);
    if let Some(value) = &task.due_date {
        let _ = write!(xml, "<t:DueDate>{}</t:DueDate>", xml_escape(value));
    }
    if let Some(value) = &task.status {
        let _ = write!(xml, "<t:Status>{}</t:Status>", xml_escape(value));
    }
    xml.push_str("</t:Task></m:Items>");
    xml
}

/// `UpdateItem` attributes. `ConflictResolution` takes only `NeverOverwrite`,
/// `AutoResolve` or `AlwaysOverwrite`; any other value fails schema validation
/// on the server, and that failure reaches the caller as an HTTP 5xx that looks
/// like an ambiguous write ("Exchange may have applied the change"). The value
/// used to be `AutoDetect`, which is not in the enumeration.
///
/// `AutoResolve` is the server's documented default and the closest match to
/// what `AutoDetect` was meant to say.
pub const UPDATE_ITEM_ATTRS: &str =
    r#" ConflictResolution="AutoResolve" MessageDisposition="SaveOnly""#;

pub(crate) const UPDATE_FLAG_ATTRS: &str =
    r#" ConflictResolution="NeverOverwrite" MessageDisposition="SaveOnly""#;

pub(crate) const UPDATE_DRAFT_ATTRS: &str =
    r#" ConflictResolution="NeverOverwrite" MessageDisposition="SaveOnly""#;

/// A follow-up flag with no app-assigned dates, or an explicit clear. Do not
/// add other fields (including reminder fields) to this update.
pub(crate) fn update_message_flag(id: &ItemId, element: &str, flagged: bool) -> String {
    let status = if flagged { "Flagged" } else { "NotFlagged" };
    format!(
        r#"<m:ItemChanges><t:ItemChange>{}<t:Updates><t:SetItemField><t:FieldURI FieldURI="item:Flag"/><t:{element}><t:Flag><t:FlagStatus>{status}</t:FlagStatus></t:Flag></t:{element}></t:SetItemField></t:Updates></t:ItemChange></m:ItemChanges>"#,
        item_id(id, true)
    )
}

pub fn update_item(change: &ItemChange) -> String {
    update_item_fields(change, false)
}

pub(crate) fn update_exact_draft(change: &ItemChange) -> String {
    update_item_fields(change, true)
}

fn update_item_fields(change: &ItemChange, delete_empty_recipients: bool) -> String {
    let mut xml = String::from(r#"<m:ItemChanges><t:ItemChange><t:ItemId Id=""#);
    xml.push_str(&xml_escape(&change.id.id));
    xml.push('"');
    if let Some(key) = change.change_key.as_ref().or(change.id.change_key.as_ref()) {
        let _ = write!(xml, r#" ChangeKey="{}""#, xml_escape(key.as_str()));
    }
    xml.push_str("/><t:Updates>");

    let wrapper = change.kind.element();
    if let Some(subject) = &change.subject {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="item:Subject"/><t:{wrapper}><t:Subject>{}</t:Subject></t:{wrapper}></t:SetItemField>"#,
            xml_escape(subject)
        );
    }
    if let Some(body) = &change.body {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="item:Body"/><t:{wrapper}><t:Body BodyType="{}">{}</t:Body></t:{wrapper}></t:SetItemField>"#,
            body.kind.as_str(),
            xml_escape(&body.value)
        );
    }
    if let Some(start) = &change.start {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="calendar:Start"/><t:{wrapper}><t:Start>{}</t:Start></t:{wrapper}></t:SetItemField>"#,
            xml_escape(start)
        );
    }
    if let Some(end) = &change.end {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="calendar:End"/><t:{wrapper}><t:End>{}</t:End></t:{wrapper}></t:SetItemField>"#,
            xml_escape(end)
        );
    }
    if let Some(is_all_day) = change.is_all_day {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="calendar:IsAllDayEvent"/><t:{wrapper}><t:IsAllDayEvent>{is_all_day}</t:IsAllDayEvent></t:{wrapper}></t:SetItemField>"#
        );
    }
    if let Some(location) = &change.location {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="calendar:Location"/><t:{wrapper}><t:Location>{}</t:Location></t:{wrapper}></t:SetItemField>"#,
            xml_escape(location)
        );
    }
    if let Some(minutes) = change.reminder_minutes {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="calendar:ReminderIsSet"/><t:{wrapper}><t:ReminderIsSet>true</t:ReminderIsSet></t:{wrapper}></t:SetItemField><t:SetItemField><t:FieldURI FieldURI="calendar:ReminderMinutesBeforeStart"/><t:{wrapper}><t:ReminderMinutesBeforeStart>{minutes}</t:ReminderMinutesBeforeStart></t:{wrapper}></t:SetItemField>"#
        );
    }
    if let Some(recipients) = &change.required_attendees {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="calendar:RequiredAttendees"/><t:{wrapper}>{}</t:{wrapper}></t:SetItemField>"#,
            attendees_xml("RequiredAttendees", recipients)
        );
    }
    if let Some(recipients) = &change.optional_attendees {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="calendar:OptionalAttendees"/><t:{wrapper}>{}</t:{wrapper}></t:SetItemField>"#,
            attendees_xml("OptionalAttendees", recipients)
        );
    }
    if let Some(is_read) = change.is_read {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="message:IsRead"/><t:{wrapper}><t:IsRead>{is_read}</t:IsRead></t:{wrapper}></t:SetItemField>"#
        );
    }
    for (field, recipients) in [
        ("ToRecipients", &change.to),
        ("CcRecipients", &change.cc),
        ("BccRecipients", &change.bcc),
    ] {
        if let Some(recipients) = recipients {
            if recipients.is_empty() && delete_empty_recipients {
                let _ = write!(
                    xml,
                    r#"<t:DeleteItemField><t:FieldURI FieldURI="message:{field}"/></t:DeleteItemField>"#
                );
            } else {
                let _ = write!(
                    xml,
                    r#"<t:SetItemField><t:FieldURI FieldURI="message:{field}"/><t:{wrapper}>{}</t:{wrapper}></t:SetItemField>"#,
                    mailboxes_xml(field, recipients)
                );
            }
        }
    }
    if let Some(categories) = &change.categories {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="item:Categories"/><t:{wrapper}><t:Categories>"#
        );
        for category in categories {
            let _ = write!(xml, "<t:String>{}</t:String>", xml_escape(category));
        }
        let _ = write!(xml, "</t:Categories></t:{wrapper}></t:SetItemField>");
    }
    if let Some(importance) = &change.importance {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="item:Importance"/><t:{wrapper}><t:Importance>{}</t:Importance></t:{wrapper}></t:SetItemField>"#,
            xml_escape(importance)
        );
    }
    xml.push_str("</t:Updates></t:ItemChange></m:ItemChanges>");
    xml
}

pub fn send_item(id: &ItemId, save_copy: bool) -> String {
    let mut xml = String::from("<m:ItemIds>");
    xml.push_str(&item_id(id, true));
    xml.push_str("</m:ItemIds>");
    if save_copy {
        xml.push_str(
            r#"<m:SavedItemFolderId><t:DistinguishedFolderId Id="sentitems"/></m:SavedItemFolderId>"#,
        );
    }
    xml
}

pub fn move_or_copy_item(id: &ItemId, destination: FolderRef<'_>) -> String {
    let mut xml = format!(
        "<m:ToFolderId>{}</m:ToFolderId><m:ItemIds>",
        folder_ref(destination)
    );
    xml.push_str(&item_id(id, true));
    xml.push_str("</m:ItemIds>");
    xml
}

pub fn delete_item(id: &ItemId) -> String {
    format!("<m:ItemIds>{}</m:ItemIds>", item_id(id, true))
}

pub fn reply_to_item(
    id: &ItemId,
    reply: &ReplyDraft,
    all: bool,
    forward: bool,
) -> (String, String) {
    let kind = if forward {
        MessageResponseKind::Forward
    } else if all {
        MessageResponseKind::ReplyAll
    } else {
        MessageResponseKind::Reply
    };
    let xml = message_response(
        id,
        kind,
        None,
        reply.body.as_ref(),
        &reply.recipients,
        &[],
        &[],
    );
    (r#" MessageDisposition="SendAndSaveCopy""#.to_owned(), xml)
}

pub fn forward_item(id: &ItemId, forward: &ForwardDraft) -> (String, String) {
    let xml = message_response(
        id,
        MessageResponseKind::Forward,
        None,
        forward.body.as_ref(),
        &forward.to,
        &forward.cc,
        &[],
    );
    (r#" MessageDisposition="SendAndSaveCopy""#.to_owned(), xml)
}

pub(crate) fn save_message_response(
    id: &ItemId,
    kind: MessageResponseKind,
    message: &NewMessage,
) -> String {
    let items = message_response(
        id,
        kind,
        Some(&message.subject),
        Some(&message.body),
        &message.to,
        &message.cc,
        &message.bcc,
    );
    format!(
        r#"<m:SavedItemFolderId><t:DistinguishedFolderId Id="drafts"/></m:SavedItemFolderId>{items}"#
    )
}

fn message_response(
    id: &ItemId,
    kind: MessageResponseKind,
    subject: Option<&str>,
    prefix: Option<&ItemBody>,
    to: &[Mailbox],
    cc: &[Mailbox],
    bcc: &[Mailbox],
) -> String {
    let element = match kind {
        MessageResponseKind::Reply => "ReplyToItem",
        MessageResponseKind::ReplyAll => "ReplyAllToItem",
        MessageResponseKind::Forward => "ForwardItem",
    };
    let mut xml = String::from("<m:Items>");
    let _ = write!(xml, "<t:{element}>");
    if let Some(subject) = subject {
        let _ = write!(xml, "<t:Subject>{}</t:Subject>", xml_escape(subject));
    }
    append_mailboxes(&mut xml, "ToRecipients", to);
    append_mailboxes(&mut xml, "CcRecipients", cc);
    append_mailboxes(&mut xml, "BccRecipients", bcc);
    let _ = write!(xml, "<t:ReferenceItemId Id=\"{}\"", xml_escape(&id.id));
    if let Some(key) = id.change_key.as_ref() {
        let _ = write!(xml, r#" ChangeKey="{}""#, xml_escape(key.as_str()));
    }
    xml.push_str("/>");
    if let Some(body) = prefix.filter(|body| !body.value.is_empty()) {
        let _ = write!(
            xml,
            r#"<t:NewBodyContent BodyType="{}">{}</t:NewBodyContent>"#,
            body.kind.as_str(),
            xml_escape(&body.value)
        );
    }
    let _ = write!(xml, "</t:{element}></m:Items>");
    xml
}

pub fn create_attachment(parent: &ItemId, attachment: &NewAttachment) -> String {
    let content = BASE64.encode(&attachment.content);
    format!(
        r#"<m:ParentItemId Id="{}"/><m:Attachments><t:FileAttachment><t:Name>{}</t:Name><t:ContentType>{}</t:ContentType><t:Content>{content}</t:Content><t:IsInline>{}</t:IsInline></t:FileAttachment></m:Attachments>"#,
        xml_escape(&parent.id),
        xml_escape(&attachment.name),
        xml_escape(&attachment.content_type),
        attachment.is_inline
    )
}

/// Answer a meeting request.
///
/// A response is not an operation of its own: Exchange lists `AcceptItem`,
/// `TentativelyAcceptItem` and `DeclineItem` as items of `CreateItem`, each
/// pointing at the request it answers through `ReferenceItemId`. The
/// disposition sends the answer to the organizer and keeps a copy.
pub fn meeting_response(id: &ItemId, response: MeetingResponse) -> (String, String) {
    let element = match response {
        MeetingResponse::Accept => "AcceptItem",
        MeetingResponse::Tentative => "TentativelyAcceptItem",
        MeetingResponse::Decline => "DeclineItem",
    };
    let change_key = id
        .change_key
        .as_ref()
        .map(|key| format!(r#" ChangeKey="{}""#, xml_escape(key.as_str())))
        .unwrap_or_default();
    (
        r#" MessageDisposition="SendAndSaveCopy""#.to_owned(),
        format!(
            r#"<m:Items><t:{element}><t:ReferenceItemId Id="{}"{change_key}/></t:{element}></m:Items>"#,
            xml_escape(&id.id)
        ),
    )
}

pub fn create_folder(parent: FolderRef<'_>, name: &str) -> String {
    format!(
        r#"<m:ParentFolderId>{}</m:ParentFolderId><m:Folders><t:Folder><t:FolderClass>IPF.Note</t:FolderClass><t:DisplayName>{}</t:DisplayName></t:Folder></m:Folders>"#,
        folder_ref(parent),
        xml_escape(name)
    )
}

pub fn update_folder(id: &FolderId, name: &str) -> String {
    update_folder_at_revision(id, None, name)
}

pub(crate) fn update_folder_at_revision(
    id: &FolderId,
    key: Option<&ChangeKey>,
    name: &str,
) -> String {
    format!(
        r#"<m:FolderChanges><t:FolderChange>{}<t:Updates><t:SetFolderField><t:FieldURI FieldURI="folder:DisplayName"/><t:Folder><t:DisplayName>{}</t:DisplayName></t:Folder></t:SetFolderField></t:Updates></t:FolderChange></m:FolderChanges>"#,
        folder_id_at_revision(id, key),
        xml_escape(name)
    )
}

pub(crate) const DELETE_FOLDER_ATTRS: &str = r#" DeleteType="MoveToDeletedItems""#;

pub(crate) fn delete_folder(id: &FolderId, key: &ChangeKey) -> String {
    format!(
        "<m:FolderIds>{}</m:FolderIds>",
        folder_id_at_revision(id, Some(key))
    )
}

fn folder_id_at_revision(id: &FolderId, key: Option<&ChangeKey>) -> String {
    match key {
        Some(key) => format!(
            r#"<t:FolderId Id="{}" ChangeKey="{}"/>"#,
            xml_escape(id.as_str()),
            xml_escape(key.as_str())
        ),
        None => folder_ref(FolderRef::Id(id)),
    }
}

#[cfg(test)]
#[test]
fn folder_write_requests_use_the_canonical_id_and_reversible_delete() {
    use crate::{Operation, envelope::Envelope};
    let id = FolderId::new("opaque&");
    let revision = ChangeKey::new("current\"");
    let operation = Operation::DeleteFolder;
    assert!(operation.is_write());
    let delete = Envelope::new(ExchangeVersion::Exchange2016).wrap_with(
        operation,
        DELETE_FOLDER_ATTRS,
        &delete_folder(&id, &revision),
    );
    assert!(delete.contains(r#"<m:DeleteFolder DeleteType="MoveToDeletedItems">"#));
    assert!(delete.contains(
        r#"<m:FolderIds><t:FolderId Id="opaque&amp;" ChangeKey="current&quot;"/></m:FolderIds>"#
    ));
    let rename = update_folder_at_revision(&id, Some(&revision), "الف & ب");
    assert!(rename.contains(r#"<t:FolderId Id="opaque&amp;" ChangeKey="current&quot;"/>"#));
    assert!(rename.contains("<t:DisplayName>الف &amp; ب</t:DisplayName>"));
    let create = create_folder(FolderRef::Id(&id), "A < B");
    assert!(
        create.contains(r#"<m:ParentFolderId><t:FolderId Id="opaque&amp;"/></m:ParentFolderId>"#)
    );
    assert!(create.contains(
        "<t:FolderClass>IPF.Note</t:FolderClass><t:DisplayName>A &lt; B</t:DisplayName>"
    ));
}

pub fn move_folder(id: &FolderId, destination: FolderRef<'_>) -> String {
    format!(
        r#"<m:ToFolderId>{}</m:ToFolderId><m:FolderIds><t:FolderId Id="{}"/></m:FolderIds>"#,
        folder_ref(destination),
        xml_escape(id.as_str())
    )
}

pub fn get_oof_settings(address: &str) -> String {
    format!(
        "<m:Mailbox><t:Address>{}</t:Address></m:Mailbox>",
        xml_escape(address)
    )
}

pub fn set_oof_settings(address: &str, settings: &OofSettings) -> String {
    let mut xml = format!(
        "<m:Mailbox><t:Address>{}</t:Address></m:Mailbox><m:UserOofSettings><t:OofState>{}</t:OofState>",
        xml_escape(address),
        settings.state.as_str()
    );
    if let Some(value) = &settings.external_audience {
        let _ = write!(
            xml,
            "<t:ExternalAudience>{}</t:ExternalAudience>",
            xml_escape(value)
        );
    }
    if let Some(value) = &settings.start_time {
        let _ = write!(
            xml,
            "<t:Duration><t:StartTime>{}</t:StartTime>",
            xml_escape(value)
        );
        if let Some(end) = &settings.end_time {
            let _ = write!(xml, "<t:EndTime>{}</t:EndTime>", xml_escape(end));
        }
        xml.push_str("</t:Duration>");
    }
    if let Some(reply) = &settings.internal_reply {
        let _ = write!(
            xml,
            "<t:InternalReply><t:Message>{}</t:Message></t:InternalReply>",
            xml_escape(&reply.message)
        );
    }
    if let Some(reply) = &settings.external_reply {
        let _ = write!(
            xml,
            "<t:ExternalReply><t:Message>{}</t:Message></t:ExternalReply>",
            xml_escape(&reply.message)
        );
    }
    xml.push_str("</m:UserOofSettings>");
    xml
}

pub fn get_inbox_rules(address: &str) -> String {
    format!(
        "<m:MailboxSmtpAddress>{}</m:MailboxSmtpAddress>",
        xml_escape(address)
    )
}

pub fn update_inbox_rules(address: &str, operations: &[InboxRuleOperation]) -> String {
    let mut xml = format!(
        "<m:MailboxSmtpAddress>{}</m:MailboxSmtpAddress><m:Operations>",
        xml_escape(address)
    );
    for operation in operations {
        match operation {
            InboxRuleOperation::Create {
                display_name,
                priority,
                from_contains,
                move_to_folder,
                mark_as_read,
            } => {
                let _ = write!(
                    xml,
                    r#"<t:CreateRuleOperation><t:Rule><t:DisplayName>{}</t:DisplayName><t:Priority>{priority}</t:Priority><t:IsEnabled>true</t:IsEnabled><t:Conditions>"#,
                    xml_escape(display_name)
                );
                if let Some(from) = from_contains {
                    let _ = write!(
                        xml,
                        r#"<t:FromAddresses><t:Address><t:Name>{}</t:Name></t:Address></t:FromAddresses>"#,
                        xml_escape(from)
                    );
                }
                xml.push_str("</t:Conditions><t:Actions>");
                if let Some(folder) = move_to_folder {
                    let _ = write!(
                        xml,
                        "<t:MoveToFolder><t:FolderId Id=\"{}\"/></t:MoveToFolder>",
                        xml_escape(folder.as_str())
                    );
                }
                if *mark_as_read {
                    xml.push_str("<t:MarkAsRead>true</t:MarkAsRead>");
                }
                xml.push_str("</t:Actions></t:Rule></t:CreateRuleOperation>");
            }
            InboxRuleOperation::SetEnabled { id, enabled } => {
                let _ = write!(
                    xml,
                    r#"<t:SetRuleOperation><t:Rule><t:RuleId Id="{}"/><t:IsEnabled>{enabled}</t:IsEnabled></t:Rule></t:SetRuleOperation>"#,
                    xml_escape(id)
                );
            }
            InboxRuleOperation::Delete { id } => {
                let _ = write!(
                    xml,
                    r#"<t:DeleteRuleOperation><t:RuleId Id="{}"/></t:DeleteRuleOperation>"#,
                    xml_escape(id)
                );
            }
        }
    }
    xml.push_str("</m:Operations>");
    xml
}

pub fn get_user_configuration(name: &UserConfigurationName<'_>) -> String {
    format!(
        r#"<m:UserConfigurationName Name="{}">{}</m:UserConfigurationName><m:UserConfigurationProperties>All</m:UserConfigurationProperties>"#,
        xml_escape(name.name),
        folder_ref(name.folder)
    )
}

/// Update one user configuration item. `xml_data` is already the base64 XmlData
/// payload; `change_key` is the item's current ChangeKey (the mock and server
/// tests reject a stale one).
pub fn update_user_configuration(
    name: &UserConfigurationName<'_>,
    xml_data: &str,
    change_key: Option<&str>,
) -> String {
    let change_key = change_key
        .filter(|key| !key.is_empty())
        .map(|key| format!("<m:ChangeKey>{}</m:ChangeKey>", xml_escape(key)))
        .unwrap_or_default();
    format!(
        r#"<m:UserConfigurationName Name="{}">{}</m:UserConfigurationName><m:UserConfigurationProperties>XmlData</m:UserConfigurationProperties>{change_key}<m:XmlData>{}</m:XmlData>"#,
        xml_escape(name.name),
        folder_ref(name.folder),
        xml_escape(xml_data)
    )
}

pub fn get_rooms(room_list: &str) -> String {
    format!(
        "<m:RoomList><t:EmailAddress>{}</t:EmailAddress></m:RoomList>",
        xml_escape(room_list)
    )
}

// ---------------------------------------------------------------------------
// Small shared fragments
// ---------------------------------------------------------------------------

fn append_body(xml: &mut String, body: &ItemBody) {
    let _ = write!(
        xml,
        "<t:Body BodyType=\"{}\">{}</t:Body>",
        body.kind.as_str(),
        xml_escape(&body.value)
    );
}

fn append_mailboxes(xml: &mut String, container: &str, mailboxes: &[Mailbox]) {
    if mailboxes.is_empty() {
        return;
    }
    xml.push_str(&mailboxes_xml(container, mailboxes));
}

/// `RequiredAttendees` and `OptionalAttendees` hold `Attendee` elements, each
/// wrapping one `Mailbox` (`NonEmptyArrayOfAttendeesType`). A bare `Mailbox`
/// list is not what the schema allows for these two containers.
fn attendees_xml(container: &str, mailboxes: &[Mailbox]) -> String {
    let mut xml = format!("<t:{container}>");
    for mailbox in mailboxes {
        xml.push_str("<t:Attendee>");
        xml.push_str(&mailbox_xml(mailbox));
        xml.push_str("</t:Attendee>");
    }
    let _ = write!(xml, "</t:{container}>");
    xml
}

fn mailbox_xml(mailbox: &Mailbox) -> String {
    let mut xml = String::from("<t:Mailbox>");
    if let Some(name) = &mailbox.name {
        let _ = write!(xml, "<t:Name>{}</t:Name>", xml_escape(name));
    }
    if let Some(address) = &mailbox.address {
        let _ = write!(
            xml,
            "<t:EmailAddress>{}</t:EmailAddress>",
            xml_escape(address)
        );
    }
    if let Some(routing) = &mailbox.routing_type {
        let _ = write!(
            xml,
            "<t:RoutingType>{}</t:RoutingType>",
            xml_escape(routing)
        );
    }
    xml.push_str("</t:Mailbox>");
    xml
}

fn mailboxes_xml(container: &str, mailboxes: &[Mailbox]) -> String {
    let mut xml = format!("<t:{container}>");
    for mailbox in mailboxes {
        xml.push_str("<t:Mailbox>");
        if let Some(name) = &mailbox.name {
            let _ = write!(xml, "<t:Name>{}</t:Name>", xml_escape(name));
        }
        if let Some(address) = &mailbox.address {
            let _ = write!(
                xml,
                "<t:EmailAddress>{}</t:EmailAddress>",
                xml_escape(address)
            );
        }
        if let Some(routing) = &mailbox.routing_type {
            let _ = write!(
                xml,
                "<t:RoutingType>{}</t:RoutingType>",
                xml_escape(routing)
            );
        }
        xml.push_str("</t:Mailbox>");
    }
    let _ = write!(xml, "</t:{container}>");
    xml
}

fn append_categories(xml: &mut String, categories: &[String]) {
    if categories.is_empty() {
        return;
    }
    xml.push_str("<t:Categories>");
    for category in categories {
        let _ = write!(xml, "<t:String>{}</t:String>", xml_escape(category));
    }
    xml.push_str("</t:Categories>");
}

pub fn subscribe_streaming(folder: FolderRef<'_>, event_types: &[&str]) -> String {
    let mut xml = String::from("<m:StreamingSubscriptionRequest><t:FolderIds>");
    xml.push_str(&folder_ref(folder));
    xml.push_str("</t:FolderIds><t:EventTypes>");
    for event_type in event_types {
        let _ = write!(xml, "<t:EventType>{}</t:EventType>", xml_escape(event_type));
    }
    xml.push_str("</t:EventTypes></m:StreamingSubscriptionRequest>");
    xml
}

pub fn unsubscribe(subscription_id: &str) -> String {
    format!(
        "<m:SubscriptionIds><t:SubscriptionId>{}</t:SubscriptionId></m:SubscriptionIds>",
        xml_escape(subscription_id)
    )
}

pub fn get_streaming_events(subscription_id: &str, connection_timeout_minutes: u8) -> String {
    let minutes = connection_timeout_minutes.clamp(1, 30);
    format!(
        "<m:SubscriptionIds><t:SubscriptionId>{}</t:SubscriptionId></m:SubscriptionIds>\
         <m:ConnectionTimeout>{minutes}</m:ConnectionTimeout>",
        xml_escape(subscription_id)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_draft_xml_preserves_reference_prefix_recipient_roles_and_schema_order() {
        let id = ItemId::with_change_key("orig&1", "rev\"1");
        let mut message = NewMessage::new("RE: A & B", ItemBody::html("Hi<br>there"));
        message.to.push(Mailbox::new("to@example.test"));
        message.cc.push(Mailbox::new("cc@example.test"));
        message.bcc.push(Mailbox::new("bcc@example.test"));
        for (kind, element) in [
            (MessageResponseKind::Reply, "ReplyToItem"),
            (MessageResponseKind::ReplyAll, "ReplyAllToItem"),
            (MessageResponseKind::Forward, "ForwardItem"),
        ] {
            assert_eq!(
                save_message_response(&id, kind, &message),
                format!(
                    concat!(
                        r#"<m:SavedItemFolderId><t:DistinguishedFolderId Id="drafts"/></m:SavedItemFolderId><m:Items><t:{0}><t:Subject>RE: A &amp; B</t:Subject>"#,
                        "<t:ToRecipients><t:Mailbox><t:EmailAddress>to@example.test</t:EmailAddress></t:Mailbox></t:ToRecipients>",
                        "<t:CcRecipients><t:Mailbox><t:EmailAddress>cc@example.test</t:EmailAddress></t:Mailbox></t:CcRecipients>",
                        "<t:BccRecipients><t:Mailbox><t:EmailAddress>bcc@example.test</t:EmailAddress></t:Mailbox></t:BccRecipients>",
                        r#"<t:ReferenceItemId Id="orig&amp;1" ChangeKey="rev&quot;1"/><t:NewBodyContent BodyType="HTML">Hi&lt;br&gt;there</t:NewBodyContent></t:{0}></m:Items>"#
                    ),
                    element
                )
            );
        }
    }

    #[test]
    fn response_draft_reconciliation_can_clear_server_defaults_without_replacing_body() {
        let mut change = ItemChange::new(
            ItemKind::Message,
            ItemId::with_change_key("draft-id", "draft-key"),
        );
        change.cc = Some(vec![Mailbox::new("cc@example.test")]);
        change.bcc = Some(Vec::new());
        let xml = update_exact_draft(&change);
        assert!(xml.contains(r#"<t:ItemId Id="draft-id" ChangeKey="draft-key"/>"#));
        assert!(xml.contains(r#"<t:SetItemField><t:FieldURI FieldURI="message:CcRecipients"/>"#));
        assert!(xml.contains(r#"<t:DeleteItemField><t:FieldURI FieldURI="message:BccRecipients"/></t:DeleteItemField>"#));
        assert!(!xml.contains("item:Body"));
        assert!(UPDATE_DRAFT_ATTRS.contains(r#"ConflictResolution="NeverOverwrite""#));
    }

    #[test]
    fn find_item_request_has_page_restriction_and_sort() {
        let options = FindItemsOptions::new()
            .page(20, 25)
            .restriction(Restriction::SubjectContains("سلام & hi".to_owned()))
            .sort(SortOrder::new("item:DateTimeReceived", true));
        let xml = find_items(FolderRef::distinguished("inbox"), &options);
        assert!(xml.contains(r#"MaxEntriesReturned="25" Offset="20""#));
        assert!(xml.contains("سلام &amp; hi"));
        assert!(xml.contains(r#"Order="Descending""#));
    }

    #[test]
    fn message_detail_shape_requests_unique_body_and_reply_to() {
        let xml = item_shape(&ItemShape::message_detail());
        assert!(xml.contains(r#"FieldURI="item:UniqueBody""#));
        assert!(xml.contains(r#"FieldURI="message:ReplyTo""#));
        assert!(xml.contains("<t:BodyType>HTML</t:BodyType>"));
        assert!(xml.contains("<t:BaseShape>AllProperties</t:BaseShape>"));
    }

    #[test]
    fn create_message_has_disposition_and_recipients() {
        let mut message = NewMessage::new("Hi", ItemBody::text("body"));
        message.to.push(Mailbox::new("a@example.com"));
        let (attrs, xml) = create_message(&message, SaveMode::SendAndSaveCopy);
        assert!(attrs.contains("SendAndSaveCopy"));
        assert!(xml.contains("<t:EmailAddress>a@example.com</t:EmailAddress>"));
    }

    /// The values the EWS schema accepts for `ConflictResolution`. A value
    /// outside this set is refused by the server with an HTTP 5xx fault, which
    /// the app reports as "Exchange may have applied the change".
    const CONFLICT_RESOLUTIONS: [&str; 3] = ["NeverOverwrite", "AutoResolve", "AlwaysOverwrite"];

    #[test]
    fn update_item_uses_a_schema_valid_conflict_resolution() {
        let value = UPDATE_ITEM_ATTRS
            .split('"')
            .nth(1)
            .expect("ConflictResolution value");
        assert!(UPDATE_ITEM_ATTRS.contains("ConflictResolution="));
        assert!(
            CONFLICT_RESOLUTIONS.contains(&value),
            "{value} is not a valid ConflictResolution"
        );
        assert!(UPDATE_ITEM_ATTRS.contains(r#"MessageDisposition="SaveOnly""#));
    }

    #[test]
    fn attendees_are_wrapped_in_attendee_elements() {
        let mut change = ItemChange::new(ItemKind::CalendarItem, ItemId::new("e1"));
        change.required_attendees = Some(vec![Mailbox::named("Sara", "sara@example.test")]);
        change.optional_attendees = Some(Vec::new());
        let xml = update_item(&change);
        assert!(xml.contains(
            "<t:RequiredAttendees><t:Attendee><t:Mailbox><t:Name>Sara</t:Name><t:EmailAddress>sara@example.test</t:EmailAddress></t:Mailbox></t:Attendee></t:RequiredAttendees>"
        ));
        assert!(xml.contains("<t:OptionalAttendees></t:OptionalAttendees>"));

        let event = NewCalendarEvent {
            subject: "Sync".to_owned(),
            body: ItemBody::text("notes"),
            start: "2026-12-22T10:00:00Z".to_owned(),
            end: "2026-12-22T11:00:00Z".to_owned(),
            location: None,
            required_attendees: vec![Mailbox::new("a@example.test")],
            optional_attendees: Vec::new(),
            is_all_day: false,
            reminder_minutes: None,
        };
        let (_, xml) = create_calendar_event(&event);
        assert!(xml.contains(
            "<t:RequiredAttendees><t:Attendee><t:Mailbox><t:EmailAddress>a@example.test</t:EmailAddress></t:Mailbox></t:Attendee></t:RequiredAttendees>"
        ));
        assert!(!xml.contains("OptionalAttendees"));
    }

    #[test]
    fn message_recipients_stay_bare_mailbox_lists() {
        let mut message = NewMessage::new("Hi", ItemBody::text("body"));
        message.to.push(Mailbox::new("a@example.com"));
        let (_, xml) = create_message(&message, SaveMode::SendAndSaveCopy);
        assert!(xml.contains("<t:ToRecipients><t:Mailbox>"));
        assert!(!xml.contains("<t:Attendee>"));
    }

    #[test]
    fn update_item_carries_change_key() {
        let mut change = ItemChange::new(ItemKind::Message, ItemId::with_change_key("i1", "ck1"));
        change.subject = Some("new".to_owned());
        let xml = update_item(&change);
        assert!(xml.contains(r#"Id="i1" ChangeKey="ck1""#));
        assert!(xml.contains("item:Subject"));
    }

    #[test]
    fn update_item_replaces_and_clears_recipient_fields() {
        let id = ItemId::with_change_key("i1", "ck1");
        let mut change = ItemChange::new(ItemKind::Message, id.clone());
        change.to = Some(vec![Mailbox::new("to@example.test")]);
        change.cc = Some(Vec::new());
        change.bcc = Some(vec![Mailbox::new("bcc@example.test")]);
        let xml = update_item(&change);
        assert!(xml.contains(r#"FieldURI="message:ToRecipients""#));
        assert!(xml.contains(r#"FieldURI="message:CcRecipients""#));
        assert!(xml.contains(r#"FieldURI="message:BccRecipients""#));
        assert!(xml.contains("<t:ToRecipients><t:Mailbox>"));
        assert!(xml.contains("<t:CcRecipients></t:CcRecipients>"));
        assert!(xml.contains("bcc@example.test"));

        let untouched = ItemChange::new(ItemKind::Message, id);
        let xml = update_item(&untouched);
        assert!(!xml.contains("message:ToRecipients"));
        assert!(!xml.contains("message:CcRecipients"));
        assert!(!xml.contains("message:BccRecipients"));
    }

    #[test]
    fn update_item_emits_calendar_fields() {
        let mut change = ItemChange::new(ItemKind::CalendarItem, ItemId::new("e1"));
        change.start = Some("2026-12-22T10:00:00Z".to_owned());
        change.end = Some("2026-12-22T11:00:00Z".to_owned());
        change.is_all_day = Some(true);
        change.location = Some("Room 2".to_owned());
        change.reminder_minutes = Some(15);
        change.required_attendees = Some(vec![Mailbox::new("sara@example.test")]);
        change.optional_attendees = Some(Vec::new());
        let xml = update_item(&change);
        for field in [
            "calendar:Start",
            "calendar:End",
            "calendar:IsAllDayEvent",
            "calendar:Location",
            "calendar:ReminderIsSet",
            "calendar:ReminderMinutesBeforeStart",
            "calendar:RequiredAttendees",
            "calendar:OptionalAttendees",
        ] {
            assert!(xml.contains(field), "missing {field}");
        }
        assert!(xml.contains("<t:OptionalAttendees></t:OptionalAttendees>"));
        assert!(xml.contains("<t:ReminderMinutesBeforeStart>15</t:ReminderMinutesBeforeStart>"));
    }

    #[test]
    fn find_item_uses_calendar_view_instead_of_indexed_page() {
        let options = FindItemsOptions::new().calendar_view(CalendarView::new(
            "2026-12-22T00:00:00Z",
            "2026-12-23T00:00:00Z",
            25,
        ));
        let xml = find_items(FolderRef::distinguished("calendar"), &options);
        assert!(xml.contains(
            r#"<m:CalendarView StartDate="2026-12-22T00:00:00Z" EndDate="2026-12-23T00:00:00Z" MaxEntriesReturned="25"/>"#
        ));
        assert!(!xml.contains("IndexedPageItemView"));
    }

    #[test]
    fn attachment_is_base64_encoded() {
        let attachment = NewAttachment {
            name: "a.txt".to_owned(),
            content_type: "text/plain".to_owned(),
            content: b"hello".to_vec(),
            is_inline: false,
        };
        let xml = create_attachment(&ItemId::new("i1"), &attachment);
        assert!(xml.contains("<t:Content>aGVsbG8=</t:Content>"));
    }
}

#[cfg(test)]
mod conversation_shape_tests {
    use super::*;
    use crate::types::ItemShape;

    #[test]
    fn default_item_shape_requests_conversation_id() {
        let xml = item_shape(&ItemShape::default());
        assert!(
            xml.contains(r#"<t:FieldURI FieldURI="item:ConversationId"/>"#),
            "sync and fetch must ask Exchange for ConversationId: {xml}"
        );
    }

    #[test]
    fn default_item_shape_requests_received_time() {
        let xml = item_shape(&ItemShape::default());
        assert!(
            xml.contains(r#"<t:FieldURI FieldURI="item:DateTimeReceived"/>"#),
            "sync must ask Exchange for DateTimeReceived: {xml}"
        );
    }

    #[test]
    fn a_meeting_answer_is_a_create_item_with_a_reference_to_the_request() {
        let id = ItemId::with_change_key("req-1", "ck&1");
        for (response, element) in [
            (MeetingResponse::Accept, "AcceptItem"),
            (MeetingResponse::Tentative, "TentativelyAcceptItem"),
            (MeetingResponse::Decline, "DeclineItem"),
        ] {
            let (attrs, body) = meeting_response(&id, response);
            assert_eq!(attrs, r#" MessageDisposition="SendAndSaveCopy""#);
            assert_eq!(
                body,
                format!(
                    r#"<m:Items><t:{element}><t:ReferenceItemId Id="req-1" ChangeKey="ck&amp;1"/></t:{element}></m:Items>"#
                )
            );
        }
        let (_, bare) = meeting_response(&ItemId::new("req-2"), MeetingResponse::Accept);
        assert!(bare.contains(r#"<t:ReferenceItemId Id="req-2"/>"#));
    }

    #[test]
    fn flag_requests_touch_only_the_exact_item_and_native_flag() {
        let id = ItemId::with_change_key("msg<&", "rev&");
        for (value, status) in [(true, "Flagged"), (false, "NotFlagged")] {
            assert_eq!(
                update_message_flag(&id, "Message", value),
                format!(
                    concat!(
                        r#"<m:ItemChanges><t:ItemChange><t:ItemId Id="msg&lt;&amp;" ChangeKey="rev&amp;"/>"#,
                        r#"<t:Updates><t:SetItemField><t:FieldURI FieldURI="item:Flag"/><t:Message><t:Flag>"#,
                        "<t:FlagStatus>{}</t:FlagStatus></t:Flag></t:Message></t:SetItemField></t:Updates></t:ItemChange></m:ItemChanges>"
                    ),
                    status
                )
            );
        }
        assert_eq!(
            UPDATE_FLAG_ATTRS,
            r#" ConflictResolution="NeverOverwrite" MessageDisposition="SaveOnly""#
        );
        assert_eq!(ItemShape::flag_only().additional_properties, ["item:Flag"]);
        assert!(
            ItemShape::sync_feed()
                .without_meeting_identity()
                .asks_for_flag()
        );
        assert!(
            ItemShape::message_detail()
                .without_flag()
                .asks_for_meeting_identity()
        );
    }

    #[test]
    fn the_sync_feed_asks_for_every_property_so_meeting_messages_keep_their_sender() {
        let xml = sync_folder_items(
            FolderRef::distinguished("inbox"),
            None,
            &ItemShape::sync_feed(),
        );
        assert!(xml.contains("<t:BaseShape>AllProperties</t:BaseShape>"));
        assert!(xml.contains("item:ConversationId"));
        assert!(xml.contains("item:DateTimeReceived"));
        assert_eq!(
            xml.matches("item:ConversationId").count(),
            1,
            "no duplicate property"
        );
    }

    #[test]
    fn meeting_reads_ask_for_the_properties_that_identify_a_meeting() {
        for shape in [ItemShape::sync_feed(), ItemShape::message_detail()] {
            let xml = item_shape(&shape);
            for property in [
                "calendar:UID",
                "calendar:RecurrenceId",
                "calendar:CalendarItemType",
                "calendar:AppointmentSequenceNumber",
                "calendar:DateTimeStamp",
                "meeting:AssociatedCalendarItemId",
            ] {
                assert_eq!(
                    xml.matches(&format!(r#"FieldURI="{property}""#)).count(),
                    1,
                    "{property}"
                );
            }
        }
        let fallback = ItemShape::sync_feed().without_meeting_identity();
        assert!(!fallback.asks_for_meeting_identity());
        assert!(
            item_shape(&fallback).contains("item:ConversationId"),
            "the rest of the shape stays"
        );
    }

    #[test]
    fn folder_requests_name_the_folder_class_because_the_default_shape_omits_it() {
        for xml in [
            get_folder(FolderRef::distinguished("inbox")),
            find_folder(FolderRef::distinguished("msgfolderroot"), Traversal::Deep),
            sync_folder_hierarchy(None),
        ] {
            assert!(xml.contains(r#"FieldURI="folder:FolderClass""#), "{xml}");
        }
    }

    #[test]
    fn sync_items_request_includes_conversation_id() {
        let xml = sync_folder_items(
            FolderRef::distinguished("inbox"),
            None,
            &ItemShape::default(),
        );
        assert!(xml.contains("item:ConversationId"));
    }
}
