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
        change_key: id_node
            .attr("ChangeKey")
            .filter(|key| !key.is_empty())
            .map(ChangeKey::new),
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
            // An invitation or cancellation in the sync feed may name its
            // sender only as the organizer. A response comes from an attendee.
            .or_else(|| {
                (node.name.starts_with("Meeting") && node.name != "MeetingResponse")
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
        flag_status: node
            .child("Flag")
            .and_then(|flag| flag.child_text("FlagStatus"))
            .and_then(|status| FlagStatus::parse(&status)),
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
        uid: text("UID"),
        recurrence_id: text("RecurrenceId"),
        original_start: text("OriginalStart"),
        calendar_item_type: text("CalendarItemType"),
        sequence: text("AppointmentSequenceNumber").and_then(|value| value.parse().ok()),
        date_time_stamp: text("DateTimeStamp"),
        associated_calendar_item: node
            .child("AssociatedCalendarItemId")
            .and_then(|id| id.attr("Id"))
            .map(str::to_owned)
            .filter(|value| !value.is_empty()),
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
        wrapped
            .into_iter()
            .map(|attendee| attendee.mailbox)
            .collect()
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
                    flag_status: None,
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
    parse_get_item_with_flags(root, false)
}

pub(crate) fn parse_get_item_with_flags(
    root: &XmlNode,
    requested_flags: bool,
) -> Result<Vec<Item>, MailError> {
    let mut out = Vec::new();
    for message in crate::xml::response_messages(root) {
        if let Some(items) = message.child("Items") {
            for item in &items.children {
                out.push(parse_item_with_flags(item, requested_flags)?);
            }
        }
    }
    Ok(out)
}

fn parse_item_with_flags(node: &XmlNode, requested_flags: bool) -> Result<Item, MailError> {
    let mut item = parse_item(node)?;
    // Exchange can omit an unset optional flag. An omitted field in a
    // fallback shape (or a present but invalid value) remains unknown.
    if requested_flags && node.child("Flag").is_none() {
        item.flag_status = Some(FlagStatus::NotFlagged);
    }
    Ok(item)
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
    parse_sync_items_with_flags(root, false)
}

pub(crate) fn parse_sync_items_with_flags(
    root: &XmlNode,
    requested_flags: bool,
) -> Result<SyncItemsResult, MailError> {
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
                        items.push(parse_item_with_flags(item, requested_flags)?);
                    } else if std::env::var("MAIL_AGENT_SYNC_LOG").is_ok_and(|value| value == "1") {
                        let kinds: Vec<&str> = change
                            .children
                            .iter()
                            .map(|child| child.name.as_str())
                            .collect();
                        eprintln!(
                            "[sync] skipped {} change without an item id {kinds:?}",
                            change.name
                        );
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

/// Like [`parse_created_item`] for a response that has already been checked
/// for success, where the item id is optional. `CreateItem` with a send
/// disposition returns `<m:Items />` on Exchange.
pub fn parse_optional_created_item(root: &XmlNode) -> Option<CreatedItem> {
    parse_created_item(root).ok()
}

pub fn parse_changed_item(root: &XmlNode) -> Result<ChangedItem, MailError> {
    let created = parse_created_item(root)?;
    Ok(ChangedItem {
        id: created.id,
        change_key: created.change_key,
    })
}

pub(crate) fn parse_message_flag_snapshot(
    root: &XmlNode,
    expected: &ItemId,
) -> Result<MessageFlagSnapshot, MailError> {
    let node = single_response_item(root, "GetItem")?;
    let element = match node.name.as_str() {
        "Message" => "Message",
        "MeetingMessage" => "MeetingMessage",
        "MeetingRequest" => "MeetingRequest",
        "MeetingResponse" => "MeetingResponse",
        "MeetingCancellation" => "MeetingCancellation",
        _ => {
            return Err(MailError::Config(
                "Only mail messages can be flagged".into(),
            ));
        }
    };
    let id = matching_revision(node, expected)?;
    let status = match node.child("Flag") {
        // GetItem explicitly requested the property. An unset flag can be
        // omitted; a present but invalid value is not a known status.
        None => FlagStatus::NotFlagged,
        Some(flag) => flag
            .child_text("FlagStatus")
            .and_then(|status| FlagStatus::parse(&status))
            .ok_or(MailError::InvalidResponse("invalid item flag".into()))?,
    };
    Ok(MessageFlagSnapshot {
        id,
        element,
        status,
    })
}

pub(crate) fn confirm_message_flag_update(
    root: &XmlNode,
    expected: &ItemId,
) -> Result<ItemId, MailError> {
    let item = single_response_item(root, "UpdateItem")?;
    matching_revision(item, expected)
}

fn single_response_item<'a>(root: &'a XmlNode, operation: &str) -> Result<&'a XmlNode, MailError> {
    let message = single_success_message(root, operation)?;
    match message
        .child("Items")
        .map(|items| items.children.as_slice())
    {
        Some([item]) => Ok(item),
        _ => Err(MailError::Missing("one item result")),
    }
}

fn single_success_message<'a>(
    root: &'a XmlNode,
    operation: &str,
) -> Result<&'a XmlNode, MailError> {
    let message = crate::xml::exact_item_response(root, operation)?;
    if message.attr("ResponseClass") != Some("Success")
        || message.child_text("ResponseCode").as_deref() != Some("NoError")
    {
        return Err(MailError::InvalidResponse(
            "item operation not confirmed".into(),
        ));
    }
    Ok(message)
}

fn matching_revision(item: &XmlNode, expected: &ItemId) -> Result<ItemId, MailError> {
    let mut ids = item.children_named("ItemId");
    let id = ids
        .next()
        .filter(|_| ids.next().is_none())
        .ok_or(MailError::Missing("one item ID"))?;
    if id.attr("Id") != Some(expected.as_str()) {
        return Err(MailError::InvalidResponse("wrong item returned".into()));
    }
    let key = id
        .attr("ChangeKey")
        .filter(|key| !key.trim().is_empty())
        .ok_or(MailError::Missing("item ChangeKey"))?;
    Ok(ItemId::with_change_key(expected.as_str(), key))
}

pub(crate) fn parse_compose_message(
    root: &XmlNode,
    expected: &ItemId,
) -> Result<ComposeMessage, MailError> {
    let node = single_response_item(root, "GetItem")?;
    if node.name != "Message" {
        return Err(MailError::Config(
            "Only ordinary messages are supported".into(),
        ));
    }
    matching_revision(node, expected)?;
    for role in ["ToRecipients", "CcRecipients", "BccRecipients"] {
        let mut containers = node.children_named(role);
        if let Some(container) = containers.next()
            && (containers.next().is_some()
                || !container.text.trim().is_empty()
                || container
                    .children
                    .iter()
                    .any(|entry| entry.name != "Mailbox"))
        {
            return Err(MailError::InvalidResponse(
                "unexpected recipient list".into(),
            ));
        }
    }
    Ok(ComposeMessage {
        item: parse_item(node)?,
        is_draft: node
            .child_text("IsDraft")
            .and_then(|value| parse_bool(&value)),
        is_submitted: node
            .child_text("IsSubmitted")
            .and_then(|value| parse_bool(&value)),
        conversation_index: node
            .child_text("ConversationIndex")
            .and_then(|value| BASE64.decode(value).ok()),
        internet_message_id: node.child_text("InternetMessageId"),
        in_reply_to: node.child_text("InReplyTo"),
    })
}

pub(crate) fn parse_saved_response(root: &XmlNode, original: &ItemId) -> Result<ItemId, MailError> {
    let item = single_response_item(root, "CreateItem")?;
    if item.name != "Message" {
        return Err(MailError::InvalidResponse(
            "expected a saved response message".into(),
        ));
    }
    let id = item
        .child("ItemId")
        .and_then(|id| id.attr("Id"))
        .filter(|id| !id.trim().is_empty() && *id != original.as_str())
        .ok_or(MailError::Missing("new response draft id"))?;
    matching_revision(item, &ItemId::new(id))
}

pub(crate) fn confirm_draft_update(root: &XmlNode, expected: &ItemId) -> Result<ItemId, MailError> {
    let item = single_response_item(root, "UpdateItem")?;
    matching_revision(item, expected)
}

pub(crate) fn confirm_send_item(root: &XmlNode) -> Result<(), MailError> {
    single_success_message(root, "SendItem").map(|_| ())
}

pub(crate) fn confirm_create_and_send(root: &XmlNode) -> Result<Option<CreatedItem>, MailError> {
    let acknowledgement = single_success_message(root, "CreateItem")?;
    Ok(acknowledgement
        .child("Items")
        .and_then(|items| items.children.first())
        .and_then(|item| {
            let id = item.child("ItemId")?;
            let value = id.attr("Id").filter(|value| !value.trim().is_empty())?;
            let change_key = id.attr("ChangeKey").map(ChangeKey::new);
            Some(CreatedItem {
                id: ItemId {
                    id: value.to_owned(),
                    change_key: change_key.clone(),
                },
                change_key,
            })
        }))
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

fn folder_message<'a>(root: &'a XmlNode, operation: &str) -> Result<&'a XmlNode, MailError> {
    let messages = folder_messages(root, operation)?;
    let [message] = messages.children.as_slice() else {
        return Err(MailError::InvalidResponse(format!(
            "expected one {operation} result"
        )));
    };
    if !folder_message_success(message, operation) {
        return Err(MailError::InvalidResponse(format!(
            "unconfirmed {operation} result"
        )));
    }
    Ok(message)
}

fn folder_messages<'a>(root: &'a XmlNode, operation: &str) -> Result<&'a XmlNode, MailError> {
    root.child("Body")
        .and_then(|body| body.child(&format!("{operation}Response")))
        .and_then(|response| response.child("ResponseMessages"))
        .ok_or(MailError::Missing("folder operation ResponseMessages"))
}

fn folder_message_success(message: &XmlNode, operation: &str) -> bool {
    message.name == format!("{operation}ResponseMessage")
        && message.attr("ResponseClass") == Some("Success")
        && message.child_text("ResponseCode").as_deref() == Some("NoError")
}

fn single_folder(message: &XmlNode) -> Result<&XmlNode, MailError> {
    let Some([folder]) = message
        .child("Folders")
        .map(|folders| folders.children.as_slice())
    else {
        return Err(MailError::Missing("one folder result"));
    };
    Ok(folder)
}

pub(crate) fn parse_folder_write_result(
    root: &XmlNode,
    operation: &str,
) -> Result<Folder, MailError> {
    let folder = parse_folder(single_folder(folder_message(root, operation)?)?)?;
    if folder.id.as_str().trim().is_empty() {
        return Err(MailError::Missing("folder result ID"));
    }
    Ok(folder)
}

pub(crate) fn parse_delete_folder_result(root: &XmlNode) -> Result<(), MailError> {
    folder_message(root, "DeleteFolder").map(|_| ())
}

pub(crate) fn parse_distinguished_ids(
    root: &XmlNode,
    count: usize,
) -> Result<Vec<Option<FolderId>>, MailError> {
    let messages = folder_messages(root, "GetFolder")?;
    if messages.children.len() != count {
        return Err(MailError::InvalidResponse(
            "incomplete distinguished folder lookup".into(),
        ));
    }
    messages
        .children
        .iter()
        .map(|message| {
            if folder_message_success(message, "GetFolder") {
                let folder = parse_folder(single_folder(message)?)?;
                if !folder.id.as_str().trim().is_empty() {
                    return Ok(Some(folder.id));
                }
            } else if message.name == "GetFolderResponseMessage"
                && message.attr("ResponseClass") == Some("Error")
                && matches!(
                    message.child_text("ResponseCode").as_deref(),
                    Some("ErrorFolderNotFound" | "ErrorItemNotFound")
                )
            {
                return Ok(None);
            }
            Err(MailError::InvalidResponse(
                "unconfirmed distinguished folder lookup".into(),
            ))
        })
        .collect()
}

pub(crate) fn parse_folder_write_state(root: &XmlNode) -> Result<FolderWriteState, MailError> {
    let node = single_folder(folder_message(root, "GetFolder")?)?;
    let property = |tag: u16| -> Result<Option<String>, MailError> {
        let mut matches = node.children_named("ExtendedProperty").filter(|entry| {
            let Some(tag_text) = entry
                .child("ExtendedFieldURI")
                .and_then(|uri| uri.attr("PropertyTag"))
            else {
                return false;
            };
            tag_text
                .strip_prefix("0x")
                .or_else(|| tag_text.strip_prefix("0X"))
                .map_or_else(|| tag_text.parse(), |hex| u16::from_str_radix(hex, 16))
                == Ok(tag)
        });
        let Some(entry) = matches.next() else {
            return Ok(None);
        };
        let value = entry.child_text("Value");
        if value.is_none() || matches.next().is_some() {
            return Err(MailError::InvalidResponse(
                "ambiguous folder property".into(),
            ));
        }
        Ok(value)
    };
    let flag = |tag| -> Result<bool, MailError> {
        match property(tag)?.as_deref() {
            None => Ok(false), // Exchange omits unset optional extended flags.
            Some(value) => parse_bool(value)
                .ok_or_else(|| MailError::InvalidResponse("invalid folder flag".into())),
        }
    };
    let binary = |tag| -> Result<Option<Vec<u8>>, MailError> {
        property(tag)?
            .map(|value| {
                BASE64
                    .decode(value)
                    .ok()
                    .filter(|bytes| !bytes.is_empty())
                    .ok_or_else(|| MailError::InvalidResponse("invalid folder entry ID".into()))
            })
            .transpose()
    };
    Ok(FolderWriteState {
        folder: parse_folder(node)?,
        is_special: node.name != "Folder"
            || node.child("DistinguishedFolderId").is_some()
            || node.child("ManagedFolderInformation").is_some()
            || flag(0x10F4)?
            || flag(0x10F5)?,
        associated_count: property(0x3617)?.and_then(|value| value.parse().ok()),
        folder_flags: property(0x66A8)?.and_then(|value| value.parse().ok()),
        entry_id: binary(0x0FFF)?,
        archive_entry_id: binary(0x35FF)?,
    })
}

pub(crate) fn parse_associated_item_presence(root: &XmlNode) -> Result<bool, MailError> {
    let folder = folder_message(root, "FindItem")?
        .child("RootFolder")
        .ok_or(MailError::Missing("associated RootFolder"))?;
    let count = folder
        .attr("TotalItemsInView")
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or(MailError::Missing("associated TotalItemsInView"))?;
    if count > 0
        || folder
            .children_named("Items")
            .any(|items| !items.children.is_empty())
    {
        return Ok(true);
    }
    if folder.attr("IncludesLastItemInRange").and_then(parse_bool) != Some(true) {
        return Err(MailError::InvalidResponse(
            "incomplete associated item lookup".into(),
        ));
    }
    Ok(false)
}

#[cfg(test)]
mod folder_write_tests {
    use super::*;

    fn body(op: &str, messages: &str) -> XmlNode {
        crate::xml::parse_response(format!("<Envelope><Body><{op}Response><ResponseMessages>{messages}</ResponseMessages></{op}Response></Body></Envelope>").as_bytes(), 8192).unwrap().root
    }

    fn get_folder(contents: &str) -> String {
        format!(
            r#"<GetFolderResponseMessage ResponseClass="Success"><ResponseCode>NoError</ResponseCode><Folders><Folder>{contents}</Folder></Folders></GetFolderResponseMessage>"#
        )
    }

    #[test]
    fn folder_write_ack_is_operation_specific_and_requires_explicit_success() {
        let ack = r#"<DeleteFolderResponseMessage ResponseClass="Success"><ResponseCode>NoError</ResponseCode></DeleteFolderResponseMessage>"#;
        assert!(parse_delete_folder_result(&body("DeleteFolder", ack)).is_ok());
        assert!(
            parse_delete_folder_result(&body(
                "DeleteFolder",
                &ack.replace("<ResponseCode>NoError</ResponseCode>", "")
            ))
            .is_err()
        );
        assert!(parse_delete_folder_result(&body("DeleteFolder", &ack.repeat(2))).is_err());
        assert!(parse_delete_folder_result(&body("UpdateFolder", ack)).is_err());
        for op in ["CreateFolder", "UpdateFolder"] {
            let ack = format!(
                r#"<{op}ResponseMessage ResponseClass="Success"><ResponseCode>NoError</ResponseCode><Folders><Folder><FolderId Id="id" ChangeKey="ck"/></Folder></Folders></{op}ResponseMessage>"#
            );
            let folder = parse_folder_write_result(&body(op, &ack), op).unwrap();
            assert_eq!(folder.id.as_str(), "id");
            assert_eq!(folder.change_key.unwrap().as_str(), "ck");
            assert!(
                parse_folder_write_result(&body(op, &ack.replace(r#"Id="id""#, r#"Id="""#)), op)
                    .is_err()
            );
        }
    }

    #[test]
    fn folder_write_preflight_keeps_missing_counts_distinct_and_detects_hidden() {
        let message = get_folder(
            r#"<FolderId Id="opaque" ChangeKey="fresh"/><ParentFolderId Id="parent"/><FolderClass>IPF.Note</FolderClass><TotalCount>0</TotalCount><ChildFolderCount>0</ChildFolderCount><ExtendedProperty><ExtendedFieldURI PropertyTag="0x10F4" PropertyType="Boolean"/><Value>true</Value></ExtendedProperty><ExtendedProperty><ExtendedFieldURI PropertyTag="13847" PropertyType="Integer"/><Value>0</Value></ExtendedProperty><ExtendedProperty><ExtendedFieldURI PropertyTag="0x35FF" PropertyType="Binary"/><Value>YWJj</Value></ExtendedProperty>"#,
        );
        let state = parse_folder_write_state(&body("GetFolder", &message)).unwrap();
        assert!(state.is_special);
        assert_eq!(state.associated_count, Some(0));
        assert_eq!(state.folder.child_folder_count, Some(0));
        assert_eq!(state.archive_entry_id.as_deref(), Some(b"abc".as_slice()));
        let missing = get_folder(r#"<FolderId Id="opaque"/>"#);
        let state = parse_folder_write_state(&body("GetFolder", &missing)).unwrap();
        assert_eq!(state.folder.child_folder_count, None);
        assert_eq!(state.associated_count, None);
    }

    #[test]
    fn folder_write_distinguished_lookup_retains_order_and_rejects_uncertainty() {
        let found = get_folder(r#"<FolderId Id="opaque"/>"#);
        let missing = r#"<GetFolderResponseMessage ResponseClass="Error"><ResponseCode>ErrorFolderNotFound</ResponseCode></GetFolderResponseMessage>"#;
        let batch = format!("{found}{missing}");
        assert_eq!(
            parse_distinguished_ids(&body("GetFolder", &batch), 2).unwrap(),
            [Some(FolderId::new("opaque")), None]
        );
        assert!(parse_distinguished_ids(&body("GetFolder", &batch), 3).is_err());
        assert!(
            parse_distinguished_ids(
                &body(
                    "GetFolder",
                    &batch.replace("ErrorFolderNotFound", "ErrorAccessDenied")
                ),
                2
            )
            .is_err()
        );
    }

    #[test]
    fn folder_write_associated_lookup_requires_a_complete_empty_result() {
        let response = |attributes: &str, items: &str| {
            body(
                "FindItem",
                &format!(
                    r#"<FindItemResponseMessage ResponseClass="Success"><ResponseCode>NoError</ResponseCode><RootFolder {attributes}><Items>{items}</Items></RootFolder></FindItemResponseMessage>"#
                ),
            )
        };
        let empty = r#"TotalItemsInView="0" IncludesLastItemInRange="true""#;
        assert!(!parse_associated_item_presence(&response(empty, "")).unwrap());
        assert!(parse_associated_item_presence(&response(empty, "<Item/>")).unwrap());
        assert!(parse_associated_item_presence(&response(r#"TotalItemsInView="1""#, "")).unwrap());
        assert!(
            parse_associated_item_presence(&response(
                r#"TotalItemsInView="0" IncludesLastItemInRange="false""#,
                ""
            ))
            .is_err()
        );
        assert!(
            parse_associated_item_presence(&response(r#"IncludesLastItemInRange="true""#, ""))
                .is_err()
        );
    }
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
    let change_key = config
        .child_text("ChangeKey")
        .or_else(|| {
            config
                .child("ItemId")
                .and_then(|node| node.attr("ChangeKey"))
                .filter(|key| !key.is_empty())
                .map(str::to_owned)
        })
        .or_else(|| {
            config
                .attr("ChangeKey")
                .filter(|key| !key.is_empty())
                .map(str::to_owned)
        });
    Ok(UserConfiguration {
        id: config
            .child("UserConfigurationName")
            .and_then(|n| n.attr("Name"))
            .map(str::to_owned),
        change_key,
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

    #[test]
    fn flag_sync_distinguishes_active_cleared_complete_missing_and_read_state() {
        let body = sync_items_body(concat!(
            r#"<t:Create><t:Message><t:ItemId Id="1"/><t:Flag><t:FlagStatus>Flagged</t:FlagStatus></t:Flag></t:Message></t:Create>"#,
            r#"<t:Update><t:Message><t:ItemId Id="2"/><t:Flag><t:FlagStatus>NotFlagged</t:FlagStatus></t:Flag></t:Message></t:Update>"#,
            r#"<t:Update><t:Message><t:ItemId Id="3"/><t:Flag><t:FlagStatus>Complete</t:FlagStatus></t:Flag></t:Message></t:Update>"#,
            r#"<t:Update><t:Message><t:ItemId Id="4"/></t:Message></t:Update>"#,
            r#"<t:Update><t:Message><t:ItemId Id="5"/><t:Flag><t:FlagStatus>Unexpected</t:FlagStatus></t:Flag></t:Message></t:Update>"#,
            r#"<t:ReadFlagChange><t:ItemId Id="1"/><t:IsRead>true</t:IsRead></t:ReadFlagChange>"#,
        ));
        let parsed =
            crate::xml::parse_response(body.as_bytes(), crate::xml::MAX_RESPONSE_BYTES).unwrap();
        let delta = parse_sync_items_with_flags(&parsed.root, true).unwrap();
        let flags: Vec<_> = delta.items.iter().map(|item| item.flag_status).collect();
        assert_eq!(
            flags,
            [
                Some(FlagStatus::Flagged),
                Some(FlagStatus::NotFlagged),
                Some(FlagStatus::Complete),
                Some(FlagStatus::NotFlagged),
                None
            ]
        );
        assert!(delta.read_flag_changes[0].is_read);
        assert!(
            parse_sync_items_with_flags(&parsed.root, false)
                .unwrap()
                .items[3]
                .flag_status
                .is_none()
        );
    }

    #[test]
    fn flag_write_requires_an_operation_specific_confirmation_for_the_same_item() {
        fn response(operation: &str, code: &str, items: &str) -> XmlNode {
            let xml = format!(
                r#"<s:Envelope><s:Body><m:{operation}Response><m:ResponseMessages><m:{operation}ResponseMessage ResponseClass="Success">{code}<m:Items>{items}</m:Items></m:{operation}ResponseMessage></m:ResponseMessages></m:{operation}Response></s:Body></s:Envelope>"#
            );
            crate::xml::parse_response(xml.as_bytes(), crate::xml::MAX_RESPONSE_BYTES)
                .unwrap()
                .root
        }
        let id = ItemId::new("m1");
        let ok = "<m:ResponseCode>NoError</m:ResponseCode>";
        let item = r#"<t:Message><t:ItemId Id="m1" ChangeKey="r2"/></t:Message>"#;
        let snapshot = parse_message_flag_snapshot(&response("GetItem", ok, item), &id).unwrap();
        assert_eq!(snapshot.status, FlagStatus::NotFlagged);
        assert_eq!(snapshot.id.change_key, Some(ChangeKey::new("r2")));
        assert!(
            parse_message_flag_snapshot(
                &response("GetItem", ok, &item.replace("Message", "Task")),
                &id
            )
            .is_err()
        );
        assert!(confirm_message_flag_update(&response("UpdateItem", ok, item), &id).is_ok());
        for (operation, code, payload) in [
            ("GetItem", ok, item),
            ("UpdateItem", "", item),
            ("UpdateItem", ok, ""),
            (
                "UpdateItem",
                ok,
                r#"<t:Message><t:ItemId Id="m1"/></t:Message>"#,
            ),
            (
                "UpdateItem",
                ok,
                r#"<t:Message><t:ItemId Id="other" ChangeKey="r2"/></t:Message>"#,
            ),
        ] {
            assert!(confirm_message_flag_update(&response(operation, code, payload), &id).is_err());
        }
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
        assert_eq!(
            result.items[0].location.as_deref(),
            Some("Conference Room 2")
        );
    }

    #[test]
    fn sync_keeps_a_mixed_page_in_order_and_still_reads_deletes_and_read_flags() {
        let result = sync_items_of(
            r#"<t:Create><t:Message><t:ItemId Id="a" ChangeKey="1"/></t:Message></t:Create><t:Create><t:MeetingRequest><t:ItemId Id="b" ChangeKey="1"/></t:MeetingRequest></t:Create><t:Update><t:MeetingCancellation><t:ItemId Id="c" ChangeKey="2"/></t:MeetingCancellation></t:Update><t:Delete><t:ItemId Id="d"/></t:Delete><t:ReadFlagChange><t:ItemId Id="a"/><t:IsRead>true</t:IsRead></t:ReadFlagChange>"#,
        );
        let ids: Vec<&str> = result
            .items
            .iter()
            .map(|item| item.id.id.as_str())
            .collect();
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
        assert_eq!(
            both.items[0].from.as_ref().unwrap().address.as_deref(),
            Some("from@example.com")
        );
        let sender_only = sync_items_of(
            r#"<t:Create><t:Message><t:ItemId Id="m2"/><t:Sender><t:Mailbox><t:EmailAddress>sender@example.com</t:EmailAddress></t:Mailbox></t:Sender></t:Message></t:Create>"#,
        );
        assert_eq!(
            sender_only.items[0]
                .from
                .as_ref()
                .unwrap()
                .address
                .as_deref(),
            Some("sender@example.com")
        );
    }

    #[test]
    fn a_meeting_response_without_from_never_uses_its_organizer_as_sender() {
        let result = sync_items_of(
            r#"<t:Create><t:MeetingResponse><t:ItemId Id="r1"/><t:Organizer><t:Mailbox><t:EmailAddress>owner@example.test</t:EmailAddress></t:Mailbox></t:Organizer></t:MeetingResponse></t:Create>"#,
        );
        let reply = &result.items[0];
        assert!(reply.from.is_none());
        assert_eq!(
            reply
                .meeting
                .as_ref()
                .and_then(|meeting| meeting.organizer.as_ref())
                .and_then(|organizer| organizer.address.as_deref()),
            Some("owner@example.test")
        );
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
        assert_eq!(
            meeting
                .organizer
                .as_ref()
                .and_then(|o| o.address.as_deref()),
            Some("a@example.test")
        );
        assert!(meeting.has_been_processed && meeting.is_online_meeting);
        assert!(!meeting.is_out_of_date && !meeting.is_cancelled && !meeting.is_recurring);
        assert_eq!(
            (meeting.conflicting_meetings, meeting.adjacent_meetings),
            (2, 1)
        );
        assert_eq!(meeting.time_zone.as_deref(), Some("(UTC+03:30) Tehran"));
        assert_eq!(meeting.required.len(), 2);
        assert_eq!(meeting.required[0].response.as_deref(), Some("Organizer"));
        assert_eq!(meeting.required[1].response, None, "no answer recorded yet");
        assert_eq!(meeting.optional[0].response.as_deref(), Some("Accept"));
    }

    #[test]
    fn a_meeting_names_itself_by_uid_occurrence_and_revision() {
        let xml = REQUEST.replace(
            "<t:IsOnlineMeeting>true</t:IsOnlineMeeting>",
            r#"<t:IsOnlineMeeting>true</t:IsOnlineMeeting><t:UID>040000008200E00074C5B7101A82E008</t:UID><t:RecurrenceId>2026-12-17T09:00:00Z</t:RecurrenceId><t:OriginalStart>2026-12-17T08:00:00Z</t:OriginalStart><t:CalendarItemType>Occurrence</t:CalendarItemType><t:AppointmentSequenceNumber>3</t:AppointmentSequenceNumber><t:DateTimeStamp>2026-12-09T10:05:00Z</t:DateTimeStamp><t:AssociatedCalendarItemId Id="cal-1" ChangeKey="x"/>"#,
        );
        let meeting = meeting_of(&xml).meeting.expect("a meeting");
        assert_eq!(
            meeting.uid.as_deref(),
            Some("040000008200E00074C5B7101A82E008")
        );
        assert_eq!(
            meeting.recurrence_id.as_deref(),
            Some("2026-12-17T09:00:00Z")
        );
        assert_eq!(
            meeting.original_start.as_deref(),
            Some("2026-12-17T08:00:00Z")
        );
        assert_eq!(meeting.calendar_item_type.as_deref(), Some("Occurrence"));
        assert_eq!(meeting.sequence, Some(3));
        assert_eq!(
            meeting.date_time_stamp.as_deref(),
            Some("2026-12-09T10:05:00Z")
        );
        assert_eq!(meeting.associated_calendar_item.as_deref(), Some("cal-1"));
    }

    #[test]
    fn a_server_that_leaves_the_identity_out_gives_none_of_it() {
        let meeting = meeting_of(REQUEST).meeting.expect("a meeting");
        assert!(
            meeting.uid.is_none() && meeting.recurrence_id.is_none() && meeting.sequence.is_none()
        );
        assert!(meeting.associated_calendar_item.is_none() && meeting.date_time_stamp.is_none());
    }

    #[test]
    fn attendees_wrapped_in_attendee_elements_are_read_as_mailboxes() {
        let item = meeting_of(REQUEST);
        let required: Vec<_> = item
            .required_attendees
            .iter()
            .filter_map(|m| m.address.as_deref())
            .collect();
        assert_eq!(
            required,
            ["a@example.test", "m@example.test"],
            "this was read as none before"
        );
        assert_eq!(item.optional_attendees.len(), 1);
    }

    #[test]
    fn a_calendar_item_with_attendees_keeps_them_too() {
        let item = meeting_of(
            r#"<t:CalendarItem><t:ItemId Id="c"/><t:RequiredAttendees><t:Attendee><t:Mailbox><t:EmailAddress>x@example.test</t:EmailAddress></t:Mailbox><t:ResponseType>Accept</t:ResponseType></t:Attendee></t:RequiredAttendees></t:CalendarItem>"#,
        );
        assert_eq!(item.required_attendees.len(), 1);
        assert!(
            item.meeting.is_none(),
            "a calendar item is not a meeting message"
        );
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
        assert!(
            meeting.is_cancelled,
            "a cancellation does not say IsCancelled itself"
        );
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
        assert!(
            meeting_of(r#"<t:Message><t:ItemId Id="m"/></t:Message>"#)
                .meeting
                .is_none()
        );
        let sparse = meeting_of(
            r#"<t:MeetingRequest><t:ItemId Id="s"/><t:TimeZone>  </t:TimeZone></t:MeetingRequest>"#,
        )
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

    /// Exchange confirms `CreateItem` with `SendAndSaveCopy` with a success
    /// response and an empty `Items`, as in Microsoft's own example.
    const SENT_NO_ITEM_ID: &str = r#"<m:CreateItemResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:Items /></m:CreateItemResponseMessage>"#;

    #[test]
    fn a_confirmed_send_without_an_item_id_is_success_not_a_missing_field() {
        let body = envelope(SENT_NO_ITEM_ID);
        let parsed = crate::xml::parse_response(body.as_bytes(), crate::xml::MAX_RESPONSE_BYTES)
            .expect("parse");
        crate::xml::ensure_success(&parsed).expect("Exchange confirmed the send");
        assert!(parse_optional_created_item(&parsed.root).is_none());
        // The strict parser is for operations that must return an id.
        assert!(matches!(
            parse_created_item(&parsed.root),
            Err(MailError::Missing("Items"))
        ));
    }

    #[test]
    fn a_send_that_does_return_an_item_id_still_reports_it() {
        let body = envelope(
            r#"<m:CreateItemResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:Items><t:Message><t:ItemId Id="sent-1" ChangeKey="ck-9"/></t:Message></m:Items></m:CreateItemResponseMessage>"#,
        );
        let parsed = crate::xml::parse_response(body.as_bytes(), crate::xml::MAX_RESPONSE_BYTES)
            .expect("parse");
        let created = parse_optional_created_item(&parsed.root).expect("an id");
        assert_eq!(created.id.id, "sent-1");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn compose_response(op: &str, body: &str) -> XmlNode {
        let xml = format!(
            "<Envelope><Body><{op}Response><ResponseMessages><{op}ResponseMessage ResponseClass=\"Success\"><ResponseCode>NoError</ResponseCode>{body}</{op}ResponseMessage></ResponseMessages></{op}Response></Body></Envelope>"
        );
        crate::xml::parse_response(xml.as_bytes(), 8192)
            .unwrap()
            .root
    }

    #[test]
    fn native_response_draft_requires_a_new_exact_item_and_a_revision() {
        let original = ItemId::new("original");
        let good = compose_response(
            "CreateItem",
            r#"<Items><Message><ItemId Id="draft" ChangeKey="v1"/></Message></Items>"#,
        );
        assert_eq!(
            parse_saved_response(&good, &original).unwrap(),
            ItemId::with_change_key("draft", "v1")
        );
        for body in [
            "<Items/>",
            r#"<Items><Message><ItemId Id="draft"/></Message></Items>"#,
            r#"<Items><Message><ItemId Id="original" ChangeKey="v1"/></Message></Items>"#,
        ] {
            assert!(
                parse_saved_response(&compose_response("CreateItem", body), &original).is_err()
            );
        }
    }

    #[test]
    fn native_response_compose_read_requires_an_exact_message_and_recipient_shape() {
        let item = r#"<Message><ItemId Id="draft" ChangeKey="v1"/><ItemClass>IPM.Note</ItemClass><IsDraft>true</IsDraft><IsSubmitted>false</IsSubmitted><ToRecipients><Mailbox><EmailAddress>a@example.test</EmailAddress></Mailbox></ToRecipients></Message>"#;
        let read = |xml: &str| {
            parse_compose_message(
                &compose_response("GetItem", &format!("<Items>{xml}</Items>")),
                &ItemId::new("draft"),
            )
        };
        let parsed = read(item).unwrap();
        assert_eq!(parsed.is_draft, Some(true));
        assert_eq!(parsed.is_submitted, Some(false));
        assert_eq!(parsed.item.to[0].address.as_deref(), Some("a@example.test"));
        assert!(read(&item.replace("draft\"", "other\"")).is_err());
        assert!(read(&item.replace("Message>", "MeetingRequest>")).is_err());
        assert!(read(&item.replace("Mailbox>", "UnrecognizedRecipient>")).is_err());
        assert_eq!(
            read(&item.replace("<IsDraft>true</IsDraft>", ""))
                .unwrap()
                .is_draft,
            None
        );
    }

    #[test]
    fn native_response_send_acknowledgement_needs_the_operation_but_no_item_id() {
        assert!(confirm_send_item(&compose_response("SendItem", "")).is_ok());
        assert!(confirm_send_item(&compose_response("CreateItem", "<Items/>")).is_err());
        assert!(
            confirm_create_and_send(&compose_response("CreateItem", "<Items/>"))
                .unwrap()
                .is_none()
        );
        assert!(confirm_create_and_send(&compose_response("SendItem", "")).is_err());
    }

    #[test]
    fn a_rejection_for_a_different_operation_does_not_establish_send_failed() {
        let root = compose_response("GetItem", "");
        assert!(crate::xml::exact_item_response(&root, "CreateItem").is_err());
        let malformed = r#"<Envelope><Body><CreateItemResponse><ResponseMessages><CreateItemResponseMessage ResponseClass="Error"/></ResponseMessages></CreateItemResponse></Body></Envelope>"#;
        let malformed = crate::xml::parse_response(malformed.as_bytes(), 8192).unwrap();
        assert!(crate::xml::exact_item_response(&malformed.root, "CreateItem").is_err());
        let refused = r#"<Envelope><Body><CreateItemResponse><ResponseMessages><CreateItemResponseMessage ResponseClass="Error"><ResponseCode>ErrorInvalidRecipients</ResponseCode></CreateItemResponseMessage></ResponseMessages></CreateItemResponse></Body></Envelope>"#;
        let refused = crate::xml::parse_response(refused.as_bytes(), 8192).unwrap();
        assert!(crate::xml::exact_item_response(&refused.root, "CreateItem").is_ok());
        assert_eq!(
            crate::xml::ensure_success(&refused).unwrap_err().ews_code(),
            Some("ErrorInvalidRecipients")
        );
        assert!(crate::xml::parse_response(b"<Envelope/><Envelope/>", 8192).is_err());
    }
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
