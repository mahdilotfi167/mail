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
    append_mailboxes(&mut xml, "RequiredAttendees", &event.required_attendees);
    append_mailboxes(&mut xml, "OptionalAttendees", &event.optional_attendees);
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

pub fn update_item(change: &ItemChange) -> String {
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
            mailboxes_xml("RequiredAttendees", recipients)
        );
    }
    if let Some(recipients) = &change.optional_attendees {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="calendar:OptionalAttendees"/><t:{wrapper}>{}</t:{wrapper}></t:SetItemField>"#,
            mailboxes_xml("OptionalAttendees", recipients)
        );
    }
    if let Some(is_read) = change.is_read {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="message:IsRead"/><t:{wrapper}><t:IsRead>{is_read}</t:IsRead></t:{wrapper}></t:SetItemField>"#
        );
    }
    if let Some(recipients) = &change.to {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="message:ToRecipients"/><t:{wrapper}>{}</t:{wrapper}></t:SetItemField>"#,
            mailboxes_xml("ToRecipients", recipients)
        );
    }
    if let Some(recipients) = &change.cc {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="message:CcRecipients"/><t:{wrapper}>{}</t:{wrapper}></t:SetItemField>"#,
            mailboxes_xml("CcRecipients", recipients)
        );
    }
    if let Some(recipients) = &change.bcc {
        let _ = write!(
            xml,
            r#"<t:SetItemField><t:FieldURI FieldURI="message:BccRecipients"/><t:{wrapper}>{}</t:{wrapper}></t:SetItemField>"#,
            mailboxes_xml("BccRecipients", recipients)
        );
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
    let element = if forward {
        "ForwardItem"
    } else if all {
        "ReplyAllToItem"
    } else {
        "ReplyToItem"
    };
    let mut xml = String::from("<m:Items>");
    let _ = write!(
        xml,
        "<t:{element}><t:ReferenceItemId Id=\"{}\"",
        xml_escape(&id.id)
    );
    if let Some(key) = id.change_key.as_ref() {
        let _ = write!(xml, r#" ChangeKey="{}""#, xml_escape(key.as_str()));
    }
    xml.push_str("/>");
    if let Some(body) = &reply.body {
        append_body(&mut xml, body);
    }
    if !reply.recipients.is_empty() {
        append_mailboxes(&mut xml, "ToRecipients", &reply.recipients);
    }
    let _ = write!(xml, "</t:{element}></m:Items>");
    (r#" MessageDisposition="SendAndSaveCopy""#.to_owned(), xml)
}

pub fn forward_item(id: &ItemId, forward: &ForwardDraft) -> (String, String) {
    let reply = ReplyDraft {
        body: forward.body.clone(),
        recipients: forward.to.clone(),
    };
    let (attrs, mut xml) = reply_to_item(id, &reply, false, true);
    if !forward.cc.is_empty() {
        // Insert the CC list before the closing ForwardItem element.
        xml = xml.replace(
            "</t:ForwardItem>",
            &format!(
                "{}</t:ForwardItem>",
                mailboxes_xml("CcRecipients", &forward.cc)
            ),
        );
    }
    (attrs, xml)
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
        r#"<m:ParentFolderId>{}</m:ParentFolderId><m:Folders><t:Folder><t:DisplayName>{}</t:DisplayName></t:Folder></m:Folders>"#,
        folder_ref(parent),
        xml_escape(name)
    )
}

pub fn update_folder(id: &FolderId, name: &str) -> String {
    format!(
        r#"<m:FolderChanges><t:FolderChange><t:FolderId Id="{}"/><t:Updates><t:SetFolderField><t:FieldURI FieldURI="folder:DisplayName"/><t:Folder><t:DisplayName>{}</t:DisplayName></t:Folder></t:SetFolderField></t:Updates></t:FolderChange></m:FolderChanges>"#,
        xml_escape(id.as_str()),
        xml_escape(name)
    )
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
    fn the_sync_feed_asks_for_every_property_so_meeting_messages_keep_their_sender() {
        let xml = sync_folder_items(
            FolderRef::distinguished("inbox"),
            None,
            &ItemShape::sync_feed(),
        );
        assert!(xml.contains("<t:BaseShape>AllProperties</t:BaseShape>"));
        assert!(xml.contains("item:ConversationId"));
        assert!(xml.contains("item:DateTimeReceived"));
        assert_eq!(xml.matches("item:ConversationId").count(), 1, "no duplicate property");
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
