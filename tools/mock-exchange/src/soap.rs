//! SOAP response rendering for the mock Exchange server.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::model::{AttachmentRecord, FolderRecord, ItemRecord, Mailbox};

pub const EWS_NS_MESSAGES: &str = "http://schemas.microsoft.com/exchange/services/2006/messages";
pub const EWS_NS_TYPES: &str = "http://schemas.microsoft.com/exchange/services/2006/types";
pub const SOAP_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";

pub fn envelope(action: &str, inner: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="{SOAP_NS}">
  <s:Header>
    <h:ServerVersionInfo xmlns:h="{EWS_NS_TYPES}" MajorVersion="15" MinorVersion="2" MajorBuildNumber="2562" MinorBuildNumber="57"/>
  </s:Header>
  <s:Body>
    <m:{action}Response xmlns:m="{EWS_NS_MESSAGES}" xmlns:t="{EWS_NS_TYPES}">
      <m:ResponseMessages>
        <m:{action}ResponseMessage ResponseClass="Success">
          <m:ResponseCode>NoError</m:ResponseCode>
          {inner}
        </m:{action}ResponseMessage>
      </m:ResponseMessages>
    </m:{action}Response>
  </s:Body>
</s:Envelope>"#
    )
}

pub fn error(action: &str, code: &str, message: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="{SOAP_NS}">
  <s:Body>
    <m:{action}Response xmlns:m="{EWS_NS_MESSAGES}" xmlns:t="{EWS_NS_TYPES}">
      <m:ResponseMessages>
        <m:{action}ResponseMessage ResponseClass="Error">
          <m:ResponseCode>{}</m:ResponseCode>
          <m:MessageText>{}</m:MessageText>
        </m:{action}ResponseMessage>
      </m:ResponseMessages>
    </m:{action}Response>
  </s:Body>
</s:Envelope>"#,
        escape(code),
        escape(message)
    )
}

pub fn item_xml(mailbox: &Mailbox, item: &ItemRecord, base_shape: &str, body_type: &str) -> String {
    // Exchange converts the stored body to the requested type. HTML stays HTML
    // only when the caller asks for it.
    if body_type != "HTML" && item.body_type == "HTML" {
        let mut converted = item.clone();
        converted.body = html_to_text(&item.body);
        converted.body_type = "Text".to_owned();
        return render_item(mailbox, &converted, base_shape, true);
    }
    render_item(mailbox, item, base_shape, true)
}

/// A small HTML to text conversion for the mock: drops `<head>`, `<style>`
/// and `<script>` content, turns block ends into line breaks, decodes the
/// common entities.
fn html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[start + 1..start + end].trim().to_ascii_lowercase();
        rest = &rest[start + end + 1..];
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if !tag.starts_with('/') && matches!(name.as_str(), "head" | "style" | "script") {
            let close = format!("</{name}");
            let lower = rest.to_ascii_lowercase();
            match lower.find(&close) {
                Some(at) => {
                    rest = &rest[at..];
                }
                None => rest = "",
            }
        } else if matches!(
            name.as_str(),
            "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3"
        ) && !out.ends_with('\n')
        {
            out.push('\n');
        }
    }
    out.push_str(rest);
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

pub fn sync_item_xml(mailbox: &Mailbox, item: &ItemRecord, base_shape: &str) -> String {
    render_item(mailbox, item, base_shape, false)
}

fn render_item(
    mailbox: &Mailbox,
    item: &ItemRecord,
    base_shape: &str,
    include_body: bool,
) -> String {
    // Exchange names the element after the item's class, so a meeting invite
    // is a `MeetingRequest` and not a `Message`. Only the sync feed does this
    // here: it is where a client that reads a fixed list of names loses mail.
    let element = match (item.kind.as_str(), item.item_class.as_str()) {
        ("CalendarItem", _) => "CalendarItem",
        ("Contact", _) => "Contact",
        ("Task", _) => "Task",
        (_, "IPM.Schedule.Meeting.Request") => "MeetingRequest",
        (_, class) if class.starts_with("IPM.Schedule.Meeting.Resp") => "MeetingResponse",
        (_, "IPM.Schedule.Meeting.Canceled") => "MeetingCancellation",
        _ => "Message",
    };
    // The sync feed read with the default shape describes a meeting message as
    // Microsoft's example does: an invitation names its `Organizer` and has no
    // `From` or sent time, and a cancellation or reply names nobody. Reading it
    // with `AllProperties` (or fetching the item) returns the real `From`.
    let meeting_feed = !include_body
        && base_shape != "AllProperties"
        && element != "Message"
        && element.starts_with("Meeting");
    let mut xml = format!("<t:{element}>");
    xml.push_str(&item_id_xml(item));
    if base_shape == "IdOnly" {
        xml.push_str(&format!("</t:{element}>"));
        return xml;
    }

    xml.push_str(&format!("<t:Subject>{}</t:Subject>", escape(&item.subject)));
    if include_body {
        xml.push_str(&format!(
            "<t:Body BodyType=\"{}\">{}</t:Body>",
            escape(&item.body_type),
            escape(&item.body)
        ));
    }
    let preview = item
        .body_preview
        .clone()
        .unwrap_or_else(|| plain_preview(&item.body));
    xml.push_str(&format!(
        "<t:BodyPreview>{}</t:BodyPreview>",
        escape(&preview)
    ));

    if include_body && let Some(unique) = &item.unique_body {
        xml.push_str(&format!(
            "<t:UniqueBody BodyType=\"{}\">{}</t:UniqueBody>",
            escape(item.unique_body_type.as_deref().unwrap_or(&item.body_type)),
            escape(unique)
        ));
    }
    if let Some((name, address)) = &item.from {
        let wrapper =
            if item.kind == "CalendarItem" || (meeting_feed && element == "MeetingRequest") {
                Some("Organizer")
            } else if meeting_feed {
                None
            } else {
                Some("From")
            };
        if let Some(wrapper) = wrapper {
            xml.push_str(&mailbox_wrapper(wrapper, name.as_deref(), address));
        }
        // A full read of an invitation names the organizer as well as the
        // sender, as the live server does.
        if element == "MeetingRequest" && !meeting_feed {
            xml.push_str(&mailbox_wrapper("Organizer", name.as_deref(), address));
        }
    }
    xml.push_str(&mailboxes_xml("ReplyTo", &item.reply_to));
    xml.push_str(&mailboxes_xml("ToRecipients", &item.to));
    xml.push_str(&mailboxes_xml("CcRecipients", &item.cc));
    xml.push_str(&mailboxes_xml("BccRecipients", &item.bcc));
    xml.push_str(&format!(
        "<t:DateTimeReceived>{}</t:DateTimeReceived>",
        escape(&item.received_at)
    ));
    if let Some(sent) = item.sent_at.as_ref().filter(|_| !meeting_feed) {
        xml.push_str(&format!(
            "<t:DateTimeSent>{}</t:DateTimeSent>",
            escape(sent)
        ));
    }
    xml.push_str(&format!("<t:IsRead>{}</t:IsRead>", item.is_read));
    if include_body {
        let is_draft = item.folder == "drafts";
        xml.push_str(&format!(
            "<t:IsSubmitted>false</t:IsSubmitted><t:IsDraft>{is_draft}</t:IsDraft>"
        ));
    }
    xml.push_str(&format!(
        "<t:HasAttachments>{}</t:HasAttachments>",
        item.has_attachments
    ));
    xml.push_str(&format!(
        "<t:Importance>{}</t:Importance>",
        escape(&item.importance)
    ));
    xml.push_str(&format!(
        "<t:ItemClass>{}</t:ItemClass>",
        escape(&item.item_class)
    ));
    if let Some(conversation) = &item.conversation_id {
        xml.push_str(&format!(
            r#"<t:ConversationId Id="{}"/>"#,
            escape(conversation)
        ));
    }
    if !item.categories.is_empty() {
        xml.push_str("<t:Categories>");
        for category in &item.categories {
            xml.push_str(&format!("<t:String>{}</t:String>", escape(category)));
        }
        xml.push_str("</t:Categories>");
    }
    if let Some(start) = &item.start {
        xml.push_str(&format!("<t:Start>{}</t:Start>", escape(start)));
    }
    if let Some(end) = &item.end {
        xml.push_str(&format!("<t:End>{}</t:End>", escape(end)));
    }
    if item.kind == "CalendarItem" {
        xml.push_str(&format!(
            "<t:IsAllDayEvent>{}</t:IsAllDayEvent>",
            item.is_all_day
        ));
    }
    if let Some(location) = &item.location {
        xml.push_str(&format!("<t:Location>{}</t:Location>", escape(location)));
    }
    xml.push_str(&attendees_xml(
        "RequiredAttendees",
        &item.required_attendees,
    ));
    xml.push_str(&attendees_xml(
        "OptionalAttendees",
        &item.optional_attendees,
    ));
    if element.starts_with("Meeting") {
        if let Some(response) = &item.meeting_response {
            xml.push_str(&format!(
                "<t:ResponseType>{}</t:ResponseType>",
                escape(response)
            ));
        }
        xml.push_str(&format!(
            "<t:IsOutOfDate>{}</t:IsOutOfDate><t:HasBeenProcessed>true</t:HasBeenProcessed><t:IsCancelled>{}</t:IsCancelled><t:IsRecurring>false</t:IsRecurring><t:IsOnlineMeeting>{}</t:IsOnlineMeeting><t:ConflictingMeetingCount>{}</t:ConflictingMeetingCount><t:AdjacentMeetingCount>0</t:AdjacentMeetingCount>",
            item.meeting_out_of_date,
            element == "MeetingCancellation",
            item.meeting_online,
            item.meeting_conflicts
        ));
        if element == "MeetingRequest" {
            xml.push_str("<t:MeetingRequestType>NewMeetingRequest</t:MeetingRequestType>");
        }
        if let Some(zone) = &item.meeting_time_zone {
            xml.push_str(&format!("<t:TimeZone>{}</t:TimeZone>", escape(zone)));
        }
        if let Some(kind) = &item.meeting_calendar_item_type {
            xml.push_str(&format!(
                "<t:CalendarItemType>{}</t:CalendarItemType>",
                escape(kind)
            ));
        }
        if let Some(sequence) = item.meeting_sequence {
            xml.push_str(&format!(
                "<t:AppointmentSequenceNumber>{sequence}</t:AppointmentSequenceNumber>"
            ));
        }
        if let Some(uid) = &item.meeting_uid {
            xml.push_str(&format!("<t:UID>{}</t:UID>", escape(uid)));
        }
        if let Some(recurrence_id) = &item.meeting_recurrence_id {
            xml.push_str(&format!(
                "<t:RecurrenceId>{}</t:RecurrenceId>",
                escape(recurrence_id)
            ));
        }
        if let Some(stamp) = &item.meeting_stamp {
            xml.push_str(&format!(
                "<t:DateTimeStamp>{}</t:DateTimeStamp>",
                escape(stamp)
            ));
        }
    }
    if let Some(minutes) = item.reminder_minutes {
        xml.push_str(&format!(
            "<t:ReminderIsSet>true</t:ReminderIsSet><t:ReminderMinutesBeforeStart>{minutes}</t:ReminderMinutesBeforeStart>"
        ));
    }
    if include_body && !item.attachments.is_empty() {
        let mut attachments = String::from("<t:Attachments>");
        for id in &item.attachments {
            if let Some(attachment) = mailbox.attachments.get(id) {
                attachments.push_str(&attachment_xml(attachment, None));
            }
        }
        attachments.push_str("</t:Attachments>");
        xml.push_str(&attachments);
    }
    xml.push_str(&format!("</t:{element}>"));
    xml
}

pub fn item_id_xml(item: &ItemRecord) -> String {
    format!(
        r#"<t:ItemId Id="{}" ChangeKey="{}"/>"#,
        escape(&item.id),
        escape(&item.change_key)
    )
}

pub fn folder_xml(folder: &FolderRecord, mailbox: &Mailbox) -> String {
    let items = mailbox.folder_items(&folder.id);
    let total = items.len();
    let unread = items.iter().filter(|item| !item.is_read).count();
    let children = mailbox
        .folders
        .values()
        .filter(|child| child.parent_id.as_deref() == Some(folder.id.as_str()))
        .count();
    let parent = folder
        .parent_id
        .as_ref()
        .map(|id| format!(r#"<t:ParentFolderId Id="{}"/>"#, escape(id)))
        .unwrap_or_default();
    format!(
        r#"<t:Folder><t:FolderId Id="{}"/>{parent}<t:DisplayName>{}</t:DisplayName><t:FolderClass>{}</t:FolderClass><t:TotalCount>{total}</t:TotalCount><t:UnreadCount>{unread}</t:UnreadCount><t:ChildFolderCount>{children}</t:ChildFolderCount></t:Folder>"#,
        escape(&folder.id),
        escape(&folder.display_name),
        escape(&folder.folder_class)
    )
}

pub fn attachment_xml(attachment: &AttachmentRecord, content: Option<&[u8]>) -> String {
    let mut xml = format!(
        r#"<t:FileAttachment><t:AttachmentId Id="{}"/><t:Name>{}</t:Name><t:ContentType>{}</t:ContentType><t:Size>{}</t:Size><t:IsInline>{}</t:IsInline>"#,
        escape(&attachment.id),
        escape(&attachment.name),
        escape(&attachment.content_type),
        attachment.content.size(),
        attachment.is_inline
    );
    if let Some(content_id) = &attachment.content_id {
        xml.push_str(&format!(
            "<t:ContentId>{}</t:ContentId>",
            escape(content_id)
        ));
    }
    if let Some(content) = content {
        xml.push_str(&format!(
            "<t:Content>{}</t:Content>",
            BASE64.encode(content)
        ));
    }
    xml.push_str("</t:FileAttachment>");
    xml
}

pub fn mailbox_xml(name: Option<&str>, address: &str) -> String {
    let mut xml = String::from("<t:Mailbox>");
    if let Some(name) = name {
        xml.push_str(&format!("<t:Name>{}</t:Name>", escape(name)));
    }
    xml.push_str(&format!(
        "<t:EmailAddress>{}</t:EmailAddress><t:RoutingType>SMTP</t:RoutingType></t:Mailbox>",
        escape(address)
    ));
    xml
}

fn mailbox_wrapper(container: &str, name: Option<&str>, address: &str) -> String {
    format!(
        "<t:{container}>{}</t:{container}>",
        mailbox_xml(name, address)
    )
}

fn mailboxes_xml(container: &str, mailboxes: &[(Option<String>, String)]) -> String {
    if mailboxes.is_empty() {
        return String::new();
    }
    let mut xml = format!("<t:{container}>");
    for (name, address) in mailboxes {
        xml.push_str(&mailbox_xml(name.as_deref(), address));
    }
    xml.push_str(&format!("</t:{container}>"));
    xml
}

/// Real Exchange wraps every attendee in an `Attendee` element; a bare
/// `Mailbox` list is what a client sends when it creates an event.
fn attendees_xml(container: &str, mailboxes: &[(Option<String>, String)]) -> String {
    if mailboxes.is_empty() {
        return String::new();
    }
    let mut xml = format!("<t:{container}>");
    for (name, address) in mailboxes {
        xml.push_str(&format!(
            "<t:Attendee>{}</t:Attendee>",
            mailbox_xml(name.as_deref(), address)
        ));
    }
    xml.push_str(&format!("</t:{container}>"));
    xml
}

fn plain_preview(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for character in html.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(character),
            _ => {}
        }
    }
    out.trim().chars().take(200).collect()
}

pub fn escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\t'
            | '\n'
            | '\r'
            | '\u{20}'..='\u{D7FF}'
            | '\u{E000}'..='\u{FFFD}'
            | '\u{10000}'..='\u{10FFFF}' => escaped.push(ch),
            _ => {}
        }
    }
    escaped
}
