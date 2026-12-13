//! Typed parsers for EWS responses.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::error::MailError;
use crate::types::*;
use crate::xml::XmlNode;

pub fn parse_folder(node: &XmlNode) -> Result<Folder, MailError> {
    let id_node = node
        .child("FolderId")
        .ok_or(MailError::Missing("FolderId"))?;
    let id = FolderId::new(
        id_node
            .attr("Id")
            .ok_or(MailError::Missing("FolderId.Id"))?,
    );
    Ok(Folder {
        id,
        parent_id: node
            .child("ParentFolderId")
            .and_then(|n| n.attr("Id"))
            .map(FolderId::new),
        display_name: node.child_text("DisplayName"),
        folder_class: node.child_text("FolderClass"),
        total_count: child_u32(node, "TotalCount"),
        unread_count: child_u32(node, "UnreadCount"),
        child_folder_count: child_u32(node, "ChildFolderCount"),
    })
}

pub fn parse_item(node: &XmlNode) -> Result<Item, MailError> {
    let kind = match node.name.as_str() {
        "CalendarItem" => ItemKind::CalendarItem,
        "Contact" => ItemKind::Contact,
        "Task" => ItemKind::Task,
        _ => ItemKind::Message,
    };
    let id_node = node.child("ItemId").ok_or(MailError::Missing("ItemId"))?;
    let id = ItemId {
        id: id_node
            .attr("Id")
            .ok_or(MailError::Missing("ItemId.Id"))?
            .to_owned(),
        change_key: id_node.attr("ChangeKey").map(ChangeKey::new),
    };

    let body = node.child("Body").map(|body| ItemBody {
        kind: match body.attr("BodyType") {
            Some("HTML") | Some("Html") => BodyType::Html,
            _ => BodyType::Text,
        },
        value: body.text.clone(),
    });
    let unique_body = node.child("UniqueBody").map(|body| ItemBody {
        kind: match body.attr("BodyType") {
            Some("HTML") | Some("Html") => BodyType::Html,
            _ => BodyType::Text,
        },
        value: body.text.clone(),
    });

    Ok(Item {
        id,
        kind,
        subject: node.child_text("Subject"),
        body,
        unique_body,
        body_preview: node.child_text("BodyPreview"),
        from: node
            .child("From")
            .and_then(parse_mailbox)
            .or_else(|| node.child("Sender").and_then(parse_mailbox))
            // A meeting message in the sync feed names its sender as the
            // organizer and carries no `From`.
            .or_else(|| {
                node.name
                    .starts_with("Meeting")
                    .then(|| node.child("Organizer").and_then(parse_mailbox))
                    .flatten()
            }),
        reply_to: parse_mailboxes(node, "ReplyTo"),
        to: parse_mailboxes(node, "ToRecipients"),
        cc: parse_mailboxes(node, "CcRecipients"),
        bcc: parse_mailboxes(node, "BccRecipients"),
        received_at: node.child_text("DateTimeReceived"),
        sent_at: node.child_text("DateTimeSent"),
        start: node.child_text("Start"),
        end: node.child_text("End"),
        is_all_day: node
            .child_text("IsAllDayEvent")
            .and_then(|v| parse_bool(&v)),
        location: node.child_text("Location"),
        reminder_minutes: node
            .child_text("ReminderMinutesBeforeStart")
            .and_then(|v| v.parse().ok()),
        required_attendees: attendee_mailboxes(node, "RequiredAttendees"),
        optional_attendees: attendee_mailboxes(node, "OptionalAttendees"),
        is_read: node.child_text("IsRead").and_then(|v| parse_bool(&v)),
        has_attachments: node
            .child_text("HasAttachments")
            .and_then(|v| parse_bool(&v)),
        importance: node.child_text("Importance"),
        item_class: node.child_text("ItemClass"),
        conversation_id: node
            .child("ConversationId")
            .and_then(|n| n.attr("Id"))
            .map(str::to_owned),
        categories: parse_categories(node),
        attachments: node
            .child("Attachments")
            .map(parse_attachments)
            .unwrap_or_default(),
        meeting: parse_meeting(node),
    })
}

fn parse_flag(node: &XmlNode, name: &str) -> bool {
    node.child_text(name)
        .and_then(|value| parse_bool(&value))
        .unwrap_or(false)
}

fn parse_count(node: &XmlNode, name: &str) -> u32 {
    node.child_text(name)
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0)
}

/// `<Attendee><Mailbox>…</Mailbox><ResponseType>…</ResponseType></Attendee>`
fn parse_attendees(node: &XmlNode, container: &str) -> Vec<Attendee> {
    node.child(container)
        .map(|container| {
            container
                .children_named("Attendee")
                .filter_map(|attendee| {
                    Some(Attendee {
                        mailbox: parse_mailbox(attendee)?,
                        response: attendee
                            .child_text("ResponseType")
                            .map(|value| value.trim().to_owned())
                            .filter(|value| !value.is_empty()),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Meeting details, for the item types that have them. A plain message has none.
fn parse_meeting(node: &XmlNode) -> Option<MeetingInfo> {
    if !node.name.starts_with("Meeting") {
        return None;
    }
    let text = |name: &str| {
        node.child_text(name)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    Some(MeetingInfo {
        request_type: text("MeetingRequestType"),
        response_type: text("ResponseType"),
        organizer: node.child("Organizer").and_then(parse_mailbox),
        is_out_of_date: parse_flag(node, "IsOutOfDate"),
        is_cancelled: parse_flag(node, "IsCancelled") || node.name == "MeetingCancellation",
        is_recurring: parse_flag(node, "IsRecurring"),
        is_online_meeting: parse_flag(node, "IsOnlineMeeting"),
        has_been_processed: parse_flag(node, "HasBeenProcessed"),
        conflicting_meetings: parse_count(node, "ConflictingMeetingCount"),
        adjacent_meetings: parse_count(node, "AdjacentMeetingCount"),
        time_zone: text("TimeZone").or_else(|| text("MeetingTimeZone")),
        required: parse_attendees(node, "RequiredAttendees"),
        optional: parse_attendees(node, "OptionalAttendees"),
    })
}

pub fn parse_mailbox(node: &XmlNode) -> Option<Mailbox> {
    let mailbox = if node.name == "Mailbox" {
        node
    } else {
        node.child("Mailbox")?
    };
    Some(Mailbox {
        name: mailbox.child_text("Name"),
        address: mailbox.child_text("EmailAddress"),
        routing_type: mailbox.child_text("RoutingType"),
    })
}

/// Attendees of a calendar item or meeting message. Exchange wraps each mailbox
/// in an `Attendee` element; the older flat form is still read.
fn attendee_mailboxes(node: &XmlNode, container: &str) -> Vec<Mailbox> {
    let wrapped = parse_attendees(node, container);
    if wrapped.is_empty() {
        parse_mailboxes(node, container)
    } else {
        wrapped.into_iter().map(|attendee| attendee.mailbox).collect()
    }
}

pub fn parse_mailboxes(node: &XmlNode, container: &str) -> Vec<Mailbox> {
    node.child(container)
        .map(|container| {
            container
                .children_named("Mailbox")
                .filter_map(parse_mailbox)
                .collect()
        })
        .unwrap_or_default()
}

fn parse_categories(node: &XmlNode) -> Vec<String> {
    node.child("Categories")
        .map(|categories| {
            categories
                .children_named("String")
                .map(|item| item.text.trim().to_owned())
                .filter(|item| !item.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_attachments(node: &XmlNode) -> Vec<Attachment> {
    node.children
        .iter()
        .filter(|child| child.name.ends_with("Attachment"))
        .filter_map(|child| parse_attachment(child).ok())
        .collect()
}

pub fn parse_attachment(node: &XmlNode) -> Result<Attachment, MailError> {
    let id = node
        .child("AttachmentId")
        .and_then(|n| n.attr("Id"))
        .ok_or(MailError::Missing("AttachmentId"))?;
    let content = node.child("Content").and_then(|n| {
        let text = n.text.trim();
        if text.is_empty() {
            None
        } else {
            BASE64.decode(text).ok()
        }
    });
    Ok(Attachment {
        id: AttachmentId::new(id),
        name: node.child_text("Name"),
        content_type: node.child_text("ContentType"),
        size: node.child_text("Size").and_then(|v| v.parse().ok()),
        is_inline: node
            .child_text("IsInline")
            .and_then(|v| parse_bool(&v))
            .unwrap_or(false),
        content_id: node.child_text("ContentId"),
        content,
    })
}

pub fn parse_find_items(root: &XmlNode, shape: &ItemShape) -> Result<FindItemsResult, MailError> {
    let root_folder = root
        .descendant("RootFolder")
        .ok_or(MailError::Missing("RootFolder"))?;
    let includes_last = root_folder
        .attr("IncludesLastItemInRange")
        .and_then(parse_bool)
        .unwrap_or(true);
    let items = if shape.base_shape == BaseShape::IdOnly {
        root_folder
            .children_named("Items")
            .flat_map(|items| items.children.iter())
            .filter_map(|node| {
                let id = node.child("ItemId")?;
                Some(Item {
                    id: ItemId {
                        id: id.attr("Id")?.to_owned(),
                        change_key: id.attr("ChangeKey").map(ChangeKey::new),
                    },
                    kind: ItemKind::Message,
                    subject: None,
                    body: None,
                    unique_body: None,
                    body_preview: None,
                    from: None,
                    reply_to: Vec::new(),
                    to: Vec::new(),
                    cc: Vec::new(),
                    bcc: Vec::new(),
                    received_at: None,
                    sent_at: None,
                    start: None,
                    end: None,
                    is_all_day: None,
                    location: None,
                    reminder_minutes: None,
                    required_attendees: Vec::new(),
                    optional_attendees: Vec::new(),
                    is_read: None,
                    has_attachments: None,
                    importance: None,
                    item_class: None,
                    conversation_id: None,
                    categories: Vec::new(),
                    attachments: Vec::new(),
                    meeting: None,
                })
            })
            .collect()
    } else {
        root_folder
            .children_named("Items")
            .flat_map(|items| items.children.iter())
            .map(parse_item)
            .collect::<Result<Vec<_>, _>>()?
    };
    Ok(FindItemsResult {
        items,
        total_items_in_view: root_folder
            .attr("TotalItemsInView")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        indexed_paging_offset: root_folder
            .attr("IndexedPagingOffset")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        includes_last_item_in_range: includes_last,
    })
}

pub fn parse_find_folders(root: &XmlNode) -> Result<Vec<Folder>, MailError> {
    let root_folder = root
        .descendant("RootFolder")
        .ok_or(MailError::Missing("RootFolder"))?;
    root_folder
        .children_named("Folders")
        .flat_map(|folders| folders.children.iter())
        .map(parse_folder)
        .collect()
}

pub fn parse_get_item(root: &XmlNode) -> Result<Vec<Item>, MailError> {
    let mut out = Vec::new();
    for message in crate::xml::response_messages(root) {
        if let Some(items) = message.child("Items") {
            for item in &items.children {
                out.push(parse_item(item)?);
            }
        }
    }
    Ok(out)
}

pub fn parse_get_attachment(root: &XmlNode) -> Result<Vec<Attachment>, MailError> {
    let mut out = Vec::new();
    for message in crate::xml::response_messages(root) {
        if let Some(attachments) = message.child("Attachments") {
            for attachment in &attachments.children {
                out.push(parse_attachment(attachment)?);
            }
        }
    }
    Ok(out)
}

pub fn parse_sync_items(root: &XmlNode) -> Result<SyncItemsResult, MailError> {
    let message = crate::xml::first_message(root)?;
    let sync_state = message
        .child_text("SyncState")
        .ok_or(MailError::Missing("SyncState"))?;
    let includes_last = message
        .child_text("IncludesLastItemInRange")
        .as_deref()
        .and_then(parse_bool)
        .unwrap_or(true);

    let mut items = Vec::new();
    let mut deleted_ids = Vec::new();
    let mut read_flag_changes = Vec::new();
    for changes in message.children_named("Changes") {
        for change in &changes.children {
            match change.name.as_str() {
                "Create" | "Update" => {
                    // Exchange names the element after the item's type: a
                    // meeting invite is `MeetingRequest`, a reply is
                    // `MeetingResponse`, and so on. Any element that carries an
                    // item id is an item; matching a fixed list of names would
                    // drop mail that is simply of another type, while the
                    // cursor moves on past it.
                    if let Some(item) = change
                        .children
                        .iter()
                        .find(|child| child.child("ItemId").is_some())
                    {
                        items.push(parse_item(item)?);
                    } else if std::env::var("MAIL_AGENT_SYNC_LOG").is_ok_and(|value| value == "1") {
                        let kinds: Vec<&str> =
                            change.children.iter().map(|child| child.name.as_str()).collect();
                        eprintln!("[sync] skipped {} change without an item id {kinds:?}", change.name);
                    }
                }
                "Delete" => {
                    if let Some(id) = change.child("ItemId").and_then(|n| n.attr("Id")) {
                        deleted_ids.push(ItemId::new(id));
                    }
                }
                "ReadFlagChange" => {
                    if let Some(id) = change.child("ItemId").and_then(|n| n.attr("Id")) {
                        read_flag_changes.push(ReadFlagChange {
                            id: ItemId::new(id),
                            is_read: change
                                .child_text("IsRead")
                                .and_then(|v| parse_bool(&v))
                                .unwrap_or(false),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    Ok(SyncItemsResult {
        sync_state,
        items,
        deleted_ids,
        read_flag_changes,
        includes_last_item_in_range: includes_last,
    })
}

pub fn parse_sync_hierarchy(root: &XmlNode) -> Result<SyncHierarchyResult, MailError> {
    let message = crate::xml::first_message(root)?;
    let sync_state = message
        .child_text("SyncState")
        .ok_or(MailError::Missing("SyncState"))?;
    let includes_last = message
        .child_text("IncludesLastFolderInRange")
        .as_deref()
        .and_then(parse_bool)
        .unwrap_or(true);

    let mut changes = Vec::new();
    for container in message.children_named("Changes") {
        for change in &container.children {
            let kind = match change.name.as_str() {
                "Create" => FolderChangeKind::Create,
                "Update" => FolderChangeKind::Update,
                "Delete" => FolderChangeKind::Delete,
                _ => continue,
            };
            if let Some(folder) = change.child("Folder") {
                changes.push(FolderChange {
                    kind,
                    folder: parse_folder(folder)?,
                });
            }
        }
    }

    Ok(SyncHierarchyResult {
        sync_state,
        changes,
        includes_last_item_in_range: includes_last,
    })
}

pub fn parse_created_item(root: &XmlNode) -> Result<CreatedItem, MailError> {
    let item = first_item_in_messages(root)?;
    let id_node = item.child("ItemId").ok_or(MailError::Missing("ItemId"))?;
    Ok(CreatedItem {
        id: ItemId {
            id: id_node
                .attr("Id")
                .ok_or(MailError::Missing("ItemId.Id"))?
                .to_owned(),
            change_key: id_node.attr("ChangeKey").map(ChangeKey::new),
        },
        change_key: id_node.attr("ChangeKey").map(ChangeKey::new),
    })
}

pub fn parse_changed_item(root: &XmlNode) -> Result<ChangedItem, MailError> {
    let created = parse_created_item(root)?;
    Ok(ChangedItem {
        id: created.id,
        change_key: created.change_key,
    })
}

pub fn parse_moved_item(root: &XmlNode) -> Result<CreatedItem, MailError> {
    parse_created_item(root)
}

pub fn first_item_in_messages(root: &XmlNode) -> Result<&XmlNode, MailError> {
    for message in crate::xml::response_messages(root) {
        if let Some(items) = message.child("Items")
            && let Some(item) = items.children.first()
        {
            return Ok(item);
        }
    }
    Err(MailError::Missing("Items"))
}

pub fn parse_folder_from_response(root: &XmlNode) -> Result<Folder, MailError> {
    let message = crate::xml::first_message(root)?;
    let folder = message
        .child("Folders")
        .and_then(|folders| folders.children.first())
        .ok_or(MailError::Missing("Folders"))?;
    parse_folder(folder)
}

pub fn parse_oof(root: &XmlNode) -> Result<OofSettings, MailError> {
    let oof = root
        .descendant("UserOofSettings")
        .or_else(|| root.descendant("OofSettings"))
        .ok_or(MailError::Missing("UserOofSettings"))?;
    Ok(OofSettings {
        state: match oof.child_text("OofState").as_deref() {
            Some("Enabled") => OofState::Enabled,
            Some("Scheduled") => OofState::Scheduled,
            _ => OofState::Disabled,
        },
        external_audience: oof.child_text("ExternalAudience"),
        start_time: oof
            .descendant("StartTime")
            .map(|n| n.text.trim().to_owned()),
        end_time: oof.descendant("EndTime").map(|n| n.text.trim().to_owned()),
        internal_reply: oof.child("InternalReply").map(|reply| OofReply {
            message: reply.child_text("Message").unwrap_or_default(),
            body_type: BodyType::Text,
        }),
        external_reply: oof.child("ExternalReply").map(|reply| OofReply {
            message: reply.child_text("Message").unwrap_or_default(),
            body_type: BodyType::Text,
        }),
    })
}

pub fn parse_inbox_rules(root: &XmlNode) -> Result<Vec<InboxRule>, MailError> {
    let mut out = Vec::new();
    let mut rules = Vec::new();
    root.descendants("Rule", &mut rules);
    for rule in rules {
        if rule.child("RuleId").is_none() {
            continue;
        }
        out.push(InboxRule {
            id: rule
                .child("RuleId")
                .and_then(|n| n.attr("Id"))
                .map(str::to_owned),
            display_name: rule.child_text("DisplayName"),
            priority: rule.child_text("Priority").and_then(|v| v.parse().ok()),
            enabled: rule
                .child_text("IsEnabled")
                .and_then(|v| parse_bool(&v))
                .unwrap_or(false),
            conditions_summary: rule.child_text("Description"),
            actions_summary: None,
        });
    }
    Ok(out)
}

pub fn parse_user_configuration(root: &XmlNode) -> Result<UserConfiguration, MailError> {
    let config = root
        .descendant("UserConfiguration")
        .ok_or(MailError::Missing("UserConfiguration"))?;
    let mut dictionary = Vec::new();
    if let Some(entries) = config.child("Dictionary") {
        for entry in entries.children_named("DictionaryEntry") {
            let key = entry.child_text("DictionaryKey").unwrap_or_default();
            let values = entry
                .child("DictionaryValue")
                .map(|value| {
                    value
                        .children_named("String")
                        .map(|item| item.text.trim().to_owned())
                        .collect()
                })
                .unwrap_or_default();
            dictionary.push((key, values));
        }
    }
    Ok(UserConfiguration {
        id: config
            .child("UserConfigurationName")
            .and_then(|n| n.attr("Name"))
            .map(str::to_owned),
        dictionary,
        xml_data: config.child_text("XmlData"),
    })
}

pub fn parse_resolutions(root: &XmlNode) -> Vec<Mailbox> {
    let mut out = Vec::new();
    let mut resolutions = Vec::new();
    root.descendants("Resolution", &mut resolutions);
    for resolution in resolutions {
        if let Some(mailbox) = resolution.child("Mailbox").and_then(parse_mailbox) {
            out.push(mailbox);
        }
    }
    out
}

pub fn parse_rooms(root: &XmlNode) -> Vec<Room> {
    let mut rooms = Vec::new();
    let mut nodes = Vec::new();
    root.descendants("Room", &mut nodes);
    for node in nodes {
        rooms.push(Room {
            name: node.child_text("Name"),
            address: node.child_text("EmailAddress"),
        });
    }
    rooms
}

pub fn parse_room_lists(root: &XmlNode) -> Vec<RoomList> {
    let mut lists = Vec::new();
    let mut nodes = Vec::new();
    root.descendants("RoomList", &mut nodes);
    for node in nodes {
        lists.push(RoomList {
            name: node.child_text("Name"),
            address: node.child_text("EmailAddress"),
        });
    }
    lists
}

fn child_u32(node: &XmlNode, name: &str) -> Option<u32> {
    node.child_text(name).and_then(|value| value.parse().ok())
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// The subscription id from a `Subscribe` response.
pub fn parse_subscription_id(root: &XmlNode) -> Result<String, MailError> {
    root.descendant("SubscriptionId")
        .map(|node| node.text.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or(MailError::Missing("SubscriptionId"))
}

/// Parse all events in one `GetStreamingEventsResponse` document.
///
/// Unknown event elements are ignored on purpose: a newer Exchange may add
/// events and an older client must keep working.
pub fn parse_streaming_events(root: &XmlNode) -> Vec<StreamEvent> {
    let mut events = Vec::new();
    let folder = |node: &XmlNode, name: &str| {
        node.descendant(name)
            .and_then(|folder| folder.attr("Id"))
            .map(str::to_owned)
    };
    let item = |node: &XmlNode| {
        node.descendant("ItemId")
            .and_then(|item| item.attr("Id"))
            .map(str::to_owned)
            .unwrap_or_default()
    };

    for node in root.descendants_named("NewMailEvent") {
        events.push(StreamEvent::NewMail {
            item_id: item(node),
            folder_id: folder(node, "ParentFolderId"),
        });
    }
    for node in root.descendants_named("CreatedEvent") {
        events.push(StreamEvent::Created {
            item_id: item(node),
            folder_id: folder(node, "ParentFolderId"),
        });
    }
    for node in root.descendants_named("ModifiedEvent") {
        events.push(StreamEvent::Modified {
            item_id: item(node),
            folder_id: folder(node, "ParentFolderId"),
        });
    }
    for node in root.descendants_named("DeletedEvent") {
        events.push(StreamEvent::Deleted {
            item_id: item(node),
            folder_id: folder(node, "ParentFolderId"),
        });
    }
    for node in root.descendants_named("MovedEvent") {
        events.push(StreamEvent::Moved {
            item_id: item(node),
            old_folder_id: folder(node, "OldParentFolderId"),
            new_folder_id: folder(node, "NewParentFolderId"),
        });
    }
    if !root.descendants_named("StatusEvent").is_empty() {
        events.push(StreamEvent::Status);
    }
    let closed = root
        .descendant("ConnectionStatus")
        .map(|node| node.text.trim().eq_ignore_ascii_case("Closed"))
        .unwrap_or(false);
    if closed {
        events.push(StreamEvent::Closed);
    }
    events
}

#[cfg(test)]
mod sync_tests {
    use super::*;

    fn envelope(message: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><m:Response xmlns:m="http://schemas.microsoft.com/exchange/services/2006/messages" xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types"><m:ResponseMessages>{message}</m:ResponseMessages></m:Response></s:Body></s:Envelope>"#
        )
    }

    #[test]
    fn sync_hierarchy_reads_documented_message_shape_without_root_folder() {
        let body = envelope(
            r#"<m:SyncFolderHierarchyResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:SyncState>H4sIAAA==</m:SyncState><m:IncludesLastFolderInRange>true</m:IncludesLastFolderInRange><m:Changes><t:Create><t:Folder><t:FolderId Id="AQApAHR=" ChangeKey="AQAAABY"/><t:DisplayName>NewFolder</t:DisplayName></t:Folder></t:Create></m:Changes></m:SyncFolderHierarchyResponseMessage>"#,
        );
        let parsed = crate::xml::parse_response(body.as_bytes(), crate::xml::MAX_RESPONSE_BYTES)
            .expect("parse");
        let result = parse_sync_hierarchy(&parsed.root).expect("hierarchy");
        assert_eq!(result.sync_state, "H4sIAAA==");
        assert!(result.includes_last_item_in_range);
        assert_eq!(result.changes.len(), 1);
    }

    fn sync_items_body(changes: &str) -> String {
        envelope(&format!(
            r#"<m:SyncFolderItemsResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:SyncState>S1</m:SyncState><m:IncludesLastItemInRange>true</m:IncludesLastItemInRange><m:Changes>{changes}</m:Changes></m:SyncFolderItemsResponseMessage>"#
        ))
    }

    fn sync_items_of(changes: &str) -> SyncItemsResult {
        let body = sync_items_body(changes);
        let parsed = crate::xml::parse_response(body.as_bytes(), crate::xml::MAX_RESPONSE_BYTES)
            .expect("parse");
        parse_sync_items(&parsed.root).expect("items")
    }

    #[test]
    fn sync_keeps_meeting_messages_and_every_other_item_type_in_the_feed() {
        for element in [
            "Message",
            "MeetingRequest",
            "MeetingResponse",
            "MeetingCancellation",
            "PostItem",
            "Item",
            "SomeFutureItemType",
        ] {
            for change in ["Create", "Update"] {
                let result = sync_items_of(&format!(
                    r#"<t:{change}><t:{element}><t:ItemId Id="id-{element}" ChangeKey="ck"/><t:Subject>Budget Q3</t:Subject></t:{element}></t:{change}>"#
                ));
                assert_eq!(result.items.len(), 1, "{change} {element} was dropped");
                assert_eq!(result.items[0].id.id, format!("id-{element}"));
                assert_eq!(result.items[0].subject.as_deref(), Some("Budget Q3"));
            }
        }
    }

    #[test]
    fn sync_reads_a_meeting_request_shaped_like_microsofts_example() {
        let result = sync_items_of(
            r#"<t:Create><t:MeetingRequest><t:ItemId Id="AQApAHRwA==" ChangeKey="CwAAABYA"/><t:Subject>Budget Q3</t:Subject><t:Start>2006-08-02T17:30:00Z</t:Start><t:Location>Conference Room 2</t:Location><t:Organizer><t:Mailbox><t:Name>Dan Park</t:Name><t:EmailAddress>dpark@example.com</t:EmailAddress></t:Mailbox></t:Organizer></t:MeetingRequest></t:Create>"#,
        );
        assert_eq!(result.items.len(), 1);
        assert_eq!(result.items[0].kind, ItemKind::Message);
        assert_eq!(result.items[0].location.as_deref(), Some("Conference Room 2"));
    }

    #[test]
    fn sync_keeps_a_mixed_page_in_order_and_still_reads_deletes_and_read_flags() {
        let result = sync_items_of(
            r#"<t:Create><t:Message><t:ItemId Id="a" ChangeKey="1"/></t:Message></t:Create><t:Create><t:MeetingRequest><t:ItemId Id="b" ChangeKey="1"/></t:MeetingRequest></t:Create><t:Update><t:MeetingCancellation><t:ItemId Id="c" ChangeKey="2"/></t:MeetingCancellation></t:Update><t:Delete><t:ItemId Id="d"/></t:Delete><t:ReadFlagChange><t:ItemId Id="a"/><t:IsRead>true</t:IsRead></t:ReadFlagChange>"#,
        );
        let ids: Vec<&str> = result.items.iter().map(|item| item.id.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        assert_eq!(result.deleted_ids.len(), 1);
        assert_eq!(result.read_flag_changes.len(), 1);
    }

    #[test]
    fn a_meeting_message_without_from_is_attributed_to_its_organizer() {
        let result = sync_items_of(
            r#"<t:Create><t:MeetingRequest><t:ItemId Id="m1" ChangeKey="1"/><t:Organizer><t:Mailbox><t:Name>Dan Park</t:Name><t:EmailAddress>dpark@example.com</t:EmailAddress></t:Mailbox></t:Organizer></t:MeetingRequest></t:Create>"#,
        );
        let from = result.items[0].from.as_ref().expect("a sender");
        assert_eq!(from.address.as_deref(), Some("dpark@example.com"));
        assert_eq!(from.name.as_deref(), Some("Dan Park"));
    }

    #[test]
    fn from_wins_over_organizer_and_sender_is_the_fallback() {
        let both = sync_items_of(
            r#"<t:Create><t:MeetingRequest><t:ItemId Id="m1"/><t:From><t:Mailbox><t:EmailAddress>from@example.com</t:EmailAddress></t:Mailbox></t:From><t:Organizer><t:Mailbox><t:EmailAddress>org@example.com</t:EmailAddress></t:Mailbox></t:Organizer></t:MeetingRequest></t:Create>"#,
        );
        assert_eq!(both.items[0].from.as_ref().unwrap().address.as_deref(), Some("from@example.com"));
        let sender_only = sync_items_of(
            r#"<t:Create><t:Message><t:ItemId Id="m2"/><t:Sender><t:Mailbox><t:EmailAddress>sender@example.com</t:EmailAddress></t:Mailbox></t:Sender></t:Message></t:Create>"#,
        );
        assert_eq!(sender_only.items[0].from.as_ref().unwrap().address.as_deref(), Some("sender@example.com"));
    }

    #[test]
    fn a_calendar_item_organizer_is_not_taken_for_a_sender() {
        let result = sync_items_of(
            r#"<t:Create><t:CalendarItem><t:ItemId Id="c1"/><t:Organizer><t:Mailbox><t:EmailAddress>org@example.com</t:EmailAddress></t:Mailbox></t:Organizer></t:CalendarItem></t:Create>"#,
        );
        assert!(result.items[0].from.is_none());
    }

    fn get_item_body(item: &str) -> String {
        envelope(&format!(
            r#"<m:GetItemResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:Items>{item}</m:Items></m:GetItemResponseMessage>"#
        ))
    }

    fn meeting_of(item: &str) -> Item {
        let body = get_item_body(item);
        let parsed = crate::xml::parse_response(body.as_bytes(), crate::xml::MAX_RESPONSE_BYTES)
            .expect("parse");
        parse_get_item(&parsed.root).expect("items").remove(0)
    }

    const REQUEST: &str = r#"<t:MeetingRequest><t:ItemId Id="req" ChangeKey="ck"/><t:ItemClass>IPM.Schedule.Meeting.Request</t:ItemClass><t:Subject>yoo</t:Subject><t:From><t:Mailbox><t:Name>Ashkan</t:Name><t:EmailAddress>a@example.test</t:EmailAddress></t:Mailbox></t:From><t:IsOutOfDate>false</t:IsOutOfDate><t:HasBeenProcessed>true</t:HasBeenProcessed><t:ResponseType>NoResponseReceived</t:ResponseType><t:MeetingRequestType>NewMeetingRequest</t:MeetingRequestType><t:Start>2026-12-17T09:00:00Z</t:Start><t:End>2026-12-17T10:30:00Z</t:End><t:Location></t:Location><t:IsCancelled>false</t:IsCancelled><t:IsRecurring>false</t:IsRecurring><t:Organizer><t:Mailbox><t:Name>Ashkan</t:Name><t:EmailAddress>a@example.test</t:EmailAddress></t:Mailbox></t:Organizer><t:RequiredAttendees><t:Attendee><t:Mailbox><t:Name>Ashkan</t:Name><t:EmailAddress>a@example.test</t:EmailAddress></t:Mailbox><t:ResponseType>Organizer</t:ResponseType></t:Attendee><t:Attendee><t:Mailbox><t:Name>Mehdi</t:Name><t:EmailAddress>m@example.test</t:EmailAddress></t:Mailbox></t:Attendee></t:RequiredAttendees><t:OptionalAttendees><t:Attendee><t:Mailbox><t:EmailAddress>o@example.test</t:EmailAddress></t:Mailbox><t:ResponseType>Accept</t:ResponseType></t:Attendee></t:OptionalAttendees><t:ConflictingMeetingCount>2</t:ConflictingMeetingCount><t:AdjacentMeetingCount>1</t:AdjacentMeetingCount><t:TimeZone>(UTC+03:30) Tehran</t:TimeZone><t:IsOnlineMeeting>true</t:IsOnlineMeeting></t:MeetingRequest>"#;

    #[test]
    fn a_meeting_request_carries_who_when_and_how_you_stand() {
        let item = meeting_of(REQUEST);
        assert_eq!(item.start.as_deref(), Some("2026-12-17T09:00:00Z"));
        assert_eq!(item.end.as_deref(), Some("2026-12-17T10:30:00Z"));
        let meeting = item.meeting.expect("a meeting");
        assert_eq!(meeting.request_type.as_deref(), Some("NewMeetingRequest"));
        assert_eq!(meeting.response_type.as_deref(), Some("NoResponseReceived"));
        assert_eq!(meeting.organizer.as_ref().and_then(|o| o.address.as_deref()), Some("a@example.test"));
        assert!(meeting.has_been_processed && meeting.is_online_meeting);
        assert!(!meeting.is_out_of_date && !meeting.is_cancelled && !meeting.is_recurring);
        assert_eq!((meeting.conflicting_meetings, meeting.adjacent_meetings), (2, 1));
        assert_eq!(meeting.time_zone.as_deref(), Some("(UTC+03:30) Tehran"));
        assert_eq!(meeting.required.len(), 2);
        assert_eq!(meeting.required[0].response.as_deref(), Some("Organizer"));
        assert_eq!(meeting.required[1].response, None, "no answer recorded yet");
        assert_eq!(meeting.optional[0].response.as_deref(), Some("Accept"));
    }

    #[test]
    fn attendees_wrapped_in_attendee_elements_are_read_as_mailboxes() {
        let item = meeting_of(REQUEST);
        let required: Vec<_> = item.required_attendees.iter().filter_map(|m| m.address.as_deref()).collect();
        assert_eq!(required, ["a@example.test", "m@example.test"], "this was read as none before");
        assert_eq!(item.optional_attendees.len(), 1);
    }

    #[test]
    fn a_calendar_item_with_attendees_keeps_them_too() {
        let item = meeting_of(
            r#"<t:CalendarItem><t:ItemId Id="c"/><t:RequiredAttendees><t:Attendee><t:Mailbox><t:EmailAddress>x@example.test</t:EmailAddress></t:Mailbox><t:ResponseType>Accept</t:ResponseType></t:Attendee></t:RequiredAttendees></t:CalendarItem>"#,
        );
        assert_eq!(item.required_attendees.len(), 1);
        assert!(item.meeting.is_none(), "a calendar item is not a meeting message");
    }

    #[test]
    fn the_older_flat_attendee_form_still_reads() {
        let item = meeting_of(
            r#"<t:CalendarItem><t:ItemId Id="c"/><t:RequiredAttendees><t:Mailbox><t:EmailAddress>x@example.test</t:EmailAddress></t:Mailbox></t:RequiredAttendees></t:CalendarItem>"#,
        );
        assert_eq!(item.required_attendees.len(), 1);
    }

    #[test]
    fn a_cancellation_and_a_reply_are_marked_as_such() {
        let cancelled = meeting_of(
            r#"<t:MeetingCancellation><t:ItemId Id="x"/><t:Start>2026-12-12T06:30:00Z</t:Start><t:End>2026-12-12T08:00:00Z</t:End><t:Location>5</t:Location></t:MeetingCancellation>"#,
        );
        let meeting = cancelled.meeting.expect("meeting");
        assert!(meeting.is_cancelled, "a cancellation does not say IsCancelled itself");
        assert_eq!(cancelled.location.as_deref(), Some("5"));

        let reply = meeting_of(
            r#"<t:MeetingResponse><t:ItemId Id="y"/><t:ResponseType>Tentative</t:ResponseType><t:Start>2025-12-17T09:30:00Z</t:Start><t:End>2025-12-17T11:00:00Z</t:End></t:MeetingResponse>"#,
        );
        let meeting = reply.meeting.expect("meeting");
        assert_eq!(meeting.response_type.as_deref(), Some("Tentative"));
        assert!(!meeting.is_cancelled);
    }

    #[test]
    fn a_plain_message_has_no_meeting_and_blank_fields_are_not_values() {
        assert!(meeting_of(r#"<t:Message><t:ItemId Id="m"/></t:Message>"#).meeting.is_none());
        let sparse = meeting_of(r#"<t:MeetingRequest><t:ItemId Id="s"/><t:TimeZone>  </t:TimeZone></t:MeetingRequest>"#)
            .meeting
            .expect("meeting");
        assert_eq!(sparse.time_zone, None);
        assert_eq!(sparse.conflicting_meetings, 0);
        assert!(sparse.required.is_empty());
    }

    #[test]
    fn sync_ignores_a_change_that_holds_no_item() {
        let result = sync_items_of(r#"<t:Create><t:Unrelated/></t:Create>"#);
        assert!(result.items.is_empty());
    }

    #[test]
    fn sync_items_reads_documented_message_shape_without_root_folder() {
        let body = envelope(
            r#"<m:SyncFolderItemsResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:SyncState>H4sIAAA==</m:SyncState><m:IncludesLastItemInRange>false</m:IncludesLastItemInRange><m:Changes></m:Changes></m:SyncFolderItemsResponseMessage>"#,
        );
        let parsed = crate::xml::parse_response(body.as_bytes(), crate::xml::MAX_RESPONSE_BYTES)
            .expect("parse");
        let result = parse_sync_items(&parsed.root).expect("items");
        assert_eq!(result.sync_state, "H4sIAAA==");
        assert!(!result.includes_last_item_in_range);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn node(name: &str) -> XmlNode {
        XmlNode {
            name: name.to_owned(),
            attrs: BTreeMap::new(),
            children: Vec::new(),
            text: String::new(),
        }
    }

    fn mailbox(name: &str, address: &str) -> XmlNode {
        let mut mailbox = node("Mailbox");
        let mut name_node = node("Name");
        name_node.text = name.to_owned();
        let mut address_node = node("EmailAddress");
        address_node.text = address.to_owned();
        mailbox.children.push(name_node);
        mailbox.children.push(address_node);
        mailbox
    }

    #[test]
    fn parses_unique_body_and_reply_to() {
        let mut item = node("Message");
        let mut id = node("ItemId");
        id.attrs.insert("Id".to_owned(), "m1".to_owned());
        item.children.push(id);

        let mut body = node("Body");
        body.attrs.insert("BodyType".to_owned(), "HTML".to_owned());
        body.text = "<p>full</p>".to_owned();
        item.children.push(body);

        let mut unique = node("UniqueBody");
        unique
            .attrs
            .insert("BodyType".to_owned(), "HTML".to_owned());
        unique.text = "<p>unique</p>".to_owned();
        item.children.push(unique);

        let mut reply_to = node("ReplyTo");
        reply_to.children.push(mailbox("Sara", "sara@example.test"));
        item.children.push(reply_to);

        let parsed = parse_item(&item).expect("item");
        assert_eq!(parsed.unique_body.expect("unique").value, "<p>unique</p>");
        assert_eq!(
            parsed.reply_to[0].address.as_deref(),
            Some("sara@example.test")
        );
    }
}
