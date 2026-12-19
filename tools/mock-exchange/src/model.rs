//! Synthetic mailbox state for the mock Exchange server.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

#[derive(Debug, Clone)]
pub struct FolderRecord {
    pub id: String,
    pub parent_id: Option<String>,
    pub display_name: String,
    pub folder_class: String,
}

#[derive(Debug, Clone)]
pub struct AttachmentRecord {
    pub id: String,
    pub parent_id: String,
    pub name: String,
    pub content_type: String,
    pub content: AttachmentContent,
    pub is_inline: bool,
    pub content_id: Option<String>,
}

#[derive(Debug, Clone)]
pub enum AttachmentContent {
    InMemory(Vec<u8>),
    DumpFile(crate::dump::DumpFile),
}

impl AttachmentContent {
    pub fn size(&self) -> u64 {
        match self {
            Self::InMemory(bytes) => bytes.len() as u64,
            Self::DumpFile(file) => file.size(),
        }
    }

    pub fn read(&self) -> io::Result<std::borrow::Cow<'_, [u8]>> {
        match self {
            Self::InMemory(bytes) => Ok(std::borrow::Cow::Borrowed(bytes)),
            Self::DumpFile(file) => Ok(std::borrow::Cow::Owned(file.read()?)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ItemRecord {
    pub id: String,
    pub kind: String,
    pub folder: String,
    pub subject: String,
    pub body: String,
    pub body_type: String,
    pub body_preview: Option<String>,
    /// The unique part of a reply, when the fixture models one.
    pub unique_body: Option<String>,
    pub unique_body_type: Option<String>,
    pub from: Option<(Option<String>, String)>,
    pub reply_to: Vec<(Option<String>, String)>,
    pub to: Vec<(Option<String>, String)>,
    pub cc: Vec<(Option<String>, String)>,
    pub bcc: Vec<(Option<String>, String)>,
    pub received_at: String,
    pub sent_at: Option<String>,
    pub is_read: bool,
    pub has_attachments: bool,
    pub importance: String,
    pub item_class: String,
    pub conversation_id: Option<String>,
    pub categories: Vec<String>,
    pub change_key: String,
    pub revision: u64,
    pub attachments: Vec<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub is_all_day: bool,
    pub location: Option<String>,
    pub reminder_minutes: Option<u32>,
    pub required_attendees: Vec<(Option<String>, String)>,
    pub optional_attendees: Vec<(Option<String>, String)>,
    /// For a meeting message: the answer recorded for the mailbox owner, as
    /// Exchange names it (`NoResponseReceived`, `Accept`, `Tentative`,
    /// `Decline`) or, on a reply, the replier's answer.
    pub meeting_response: Option<String>,
    pub meeting_conflicts: u32,
    pub meeting_online: bool,
    pub meeting_out_of_date: bool,
    pub meeting_time_zone: Option<String>,
    /// What names the meeting. Absent models a server that does not say.
    pub meeting_uid: Option<String>,
    pub meeting_recurrence_id: Option<String>,
    pub meeting_calendar_item_type: Option<String>,
    pub meeting_sequence: Option<i64>,
    pub meeting_stamp: Option<String>,
    pub deleted: bool,
}

/// An answer to a meeting request that a client sent through `CreateItem`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeetingAnswer {
    pub request_id: String,
    /// `AcceptItem`, `TentativelyAcceptItem` or `DeclineItem`.
    pub element: String,
    pub change_key: Option<String>,
    pub disposition: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalKind {
    Create,
    Update,
    Delete,
}

#[derive(Debug, Clone)]
pub struct ItemJournalEntry {
    pub folder: String,
    pub item_id: String,
    pub kind: JournalKind,
}

#[derive(Debug, Clone)]
pub struct FolderJournalEntry {
    pub folder_id: String,
    pub kind: JournalKind,
}

#[derive(Debug, Clone)]
pub struct InboxRuleRecord {
    pub id: String,
    pub display_name: String,
    pub priority: i32,
    pub enabled: bool,
    pub from_contains: Option<String>,
    pub move_to_folder: Option<String>,
    pub mark_as_read: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryRecord {
    pub name: String,
    pub color: u8,
    pub guid: String,
}

#[derive(Debug, Clone)]
pub struct OofRecord {
    pub state: String,
    pub external_audience: String,
    pub internal_reply: String,
    pub external_reply: String,
}

#[derive(Debug, Clone)]
pub struct RoomRecord {
    pub name: String,
    pub address: String,
}

#[derive(Debug, Clone)]
pub struct RoomListRecord {
    pub name: String,
    pub address: String,
}

#[derive(Debug, Clone)]
pub struct Mailbox {
    pub meeting_answers: Vec<MeetingAnswer>,
    pub folders: BTreeMap<String, FolderRecord>,
    pub items: BTreeMap<String, ItemRecord>,
    pub attachments: BTreeMap<String, AttachmentRecord>,
    pub item_journal: Vec<ItemJournalEntry>,
    pub folder_journal: Vec<FolderJournalEntry>,
    pub rules: Vec<InboxRuleRecord>,
    pub oof: OofRecord,
    pub categories: Vec<CategoryRecord>,
    pub category_change_key: String,
    pub rooms: Vec<RoomRecord>,
    pub room_lists: Vec<RoomListRecord>,
    next_item: u64,
    next_folder: u64,
    next_attachment: u64,
    next_revision: u64,
    next_rule: u64,
}

impl Default for Mailbox {
    fn default() -> Self {
        Self::seeded()
    }
}

impl Mailbox {
    pub fn empty() -> Self {
        Self {
            meeting_answers: Vec::new(),
            folders: BTreeMap::new(),
            items: BTreeMap::new(),
            attachments: BTreeMap::new(),
            item_journal: Vec::new(),
            folder_journal: Vec::new(),
            rules: Vec::new(),
            oof: OofRecord {
                state: "Disabled".to_owned(),
                external_audience: "All".to_owned(),
                internal_reply: String::new(),
                external_reply: String::new(),
            },
            categories: vec![
                CategoryRecord {
                    name: "Work".into(),
                    color: 7,
                    guid: "{11111111-1111-1111-1111-111111111111}".into(),
                },
                CategoryRecord {
                    name: "Personal".into(),
                    color: 4,
                    guid: "{22222222-2222-2222-2222-222222222222}".into(),
                },
                CategoryRecord {
                    name: "Newsletter".into(),
                    color: 12,
                    guid: "{33333333-3333-3333-3333-333333333333}".into(),
                },
                CategoryRecord {
                    name: "Notification".into(),
                    color: 2,
                    guid: "{44444444-4444-4444-4444-444444444444}".into(),
                },
            ],
            category_change_key: "catlist-ck-0".to_owned(),
            rooms: Vec::new(),
            room_lists: Vec::new(),
            next_item: 1,
            next_folder: 1,
            next_attachment: 1,
            next_revision: 1,
            next_rule: 1,
        }
    }

    pub fn seeded() -> Self {
        let mut mailbox = Self::with_standard_folders();
        mailbox.create_folder_record(Some("msgfolderroot"), "Projects", "IPF.Note");

        Self::seed_synthetic(mailbox)
    }

    pub(crate) fn with_standard_folders() -> Self {
        let mut mailbox = Self::empty();
        for (id, parent, name, class) in [
            (
                "msgfolderroot",
                None,
                "Top of Information Store",
                "IPF.Note",
            ),
            ("inbox", Some("msgfolderroot"), "Inbox", "IPF.Note"),
            ("drafts", Some("msgfolderroot"), "Drafts", "IPF.Note"),
            ("sentitems", Some("msgfolderroot"), "Sent Items", "IPF.Note"),
            (
                "deleteditems",
                Some("msgfolderroot"),
                "Deleted Items",
                "IPF.Note",
            ),
            (
                "calendar",
                Some("msgfolderroot"),
                "Calendar",
                "IPF.Appointment",
            ),
            ("contacts", Some("msgfolderroot"), "Contacts", "IPF.Contact"),
            ("tasks", Some("msgfolderroot"), "Tasks", "IPF.Task"),
            ("outbox", Some("msgfolderroot"), "Outbox", "IPF.Note"),
        ] {
            mailbox.folders.insert(
                id.to_owned(),
                FolderRecord {
                    id: id.to_owned(),
                    parent_id: parent.map(str::to_owned),
                    display_name: name.to_owned(),
                    folder_class: class.to_owned(),
                },
            );
        }
        mailbox
    }

    fn seed_synthetic(mut mailbox: Self) -> Self {
        let inbox_messages = [
            (
                "Sara Ahmadi",
                "sara@example.test",
                "جلسه تیمی فردا",
                "<p>سلام، جلسه فردا ساعت ۱۰ در اتاق ۲ برگزار می‌شود.</p><p><img src=\"cid:logo@1x\" alt=\"logo\"></p>",
                false,
                "2026-12-08T09:30:00Z",
                vec!["Work".to_owned()],
            ),
            (
                "Newsletter",
                "digest@example.test",
                "Weekly digest",
                "<p>This week in engineering: three releases and one incident review.</p>",
                true,
                "2026-12-07T07:00:00Z",
                vec!["Newsletter".to_owned()],
            ),
            (
                "IT Support",
                "it@example.test",
                "Password expiry notice",
                "<p>Your password expires in five days.</p>",
                false,
                "2026-12-06T16:20:00Z",
                vec!["Notification".to_owned()],
            ),
        ];
        for (name, address, subject, body, read, received, categories) in inbox_messages {
            let mut item = mailbox.new_item_record(
                "Message",
                "inbox",
                subject,
                body,
                "HTML",
                Some(name.to_owned()),
                address,
                read,
                received,
            );
            item.categories = categories;
            if item.subject == "جلسه تیمی فردا" {
                item.to = vec![(Some("Mina".to_owned()), "me@example.test".to_owned())];
                item.reply_to = vec![(Some("Team".to_owned()), "team@example.test".to_owned())];
                item.unique_body = Some(item.body.clone());
            }
            mailbox.add_item(item);
        }

        // An inline `cid:` image, so detail fetches and the reader can be
        // exercised end to end.
        let inline_parent = mailbox
            .items
            .values()
            .find(|item| item.subject == "جلسه تیمی فردا")
            .map(|item| item.id.clone());
        if let Some(parent) = inline_parent {
            let attachment = AttachmentRecord {
                id: mailbox.next_attachment_id(),
                parent_id: parent.clone(),
                name: "logo.png".to_owned(),
                content_type: "image/png".to_owned(),
                content: AttachmentContent::InMemory(b"\x89PNG\r\n\x1a\nfake-logo".to_vec()),
                is_inline: true,
                content_id: Some("logo@1x".to_owned()),
            };
            if let Some(item) = mailbox.items.get_mut(&parent) {
                item.attachments.push(attachment.id.clone());
                item.has_attachments = true;
            }
            mailbox
                .attachments
                .insert(attachment.id.clone(), attachment);
        }

        let mut draft = mailbox.new_item_record(
            "Message",
            "drafts",
            "Draft reply",
            "<p>Draft body</p>",
            "HTML",
            None,
            "me@example.test",
            false,
            "2026-12-08T10:00:00Z",
        );
        draft
            .to
            .push(("Sara".to_owned().into(), "sara@example.test".to_owned()));
        mailbox.add_item(draft);

        let mut sent = mailbox.new_item_record(
            "Message",
            "sentitems",
            "Re: Contract",
            "<p>Attached is the signed contract.</p>",
            "HTML",
            None,
            "me@example.test",
            true,
            "2026-12-05T12:00:00Z",
        );
        sent.to
            .push((Some("Legal".to_owned()), "legal@example.test".to_owned()));
        sent.sent_at = Some("2026-12-05T12:00:01Z".to_owned());
        mailbox.add_item(sent);

        let mut event = mailbox.new_item_record(
            "CalendarItem",
            "calendar",
            "Planning",
            "<p>Quarterly planning.</p>",
            "HTML",
            None,
            "me@example.test",
            true,
            "2026-12-09T08:00:00Z",
        );
        event.start = Some("2026-12-10T08:00:00Z".to_owned());
        event.end = Some("2026-12-10T09:00:00Z".to_owned());
        event.location = Some("Room 2".to_owned());
        event.item_class = "IPM.Appointment".to_owned();
        mailbox.add_item(event);

        let mut contact = mailbox.new_item_record(
            "Contact",
            "contacts",
            "Ali Rezaei",
            "",
            "Text",
            None,
            "me@example.test",
            true,
            "2026-12-01T08:00:00Z",
        );
        contact.item_class = "IPM.Contact".to_owned();
        contact
            .to
            .push((Some("Ali Rezaei".to_owned()), "ali@example.test".to_owned()));
        mailbox.add_item(contact);

        let mut task = mailbox.new_item_record(
            "Task",
            "tasks",
            "Prepare report",
            "<p>Compile the monthly report.</p>",
            "HTML",
            None,
            "me@example.test",
            false,
            "2026-12-03T08:00:00Z",
        );
        task.item_class = "IPM.Task".to_owned();
        mailbox.add_item(task);

        let deleted = mailbox.new_item_record(
            "Message",
            "deleteditems",
            "Old item",
            "<p>Archived.</p>",
            "HTML",
            None,
            "me@example.test",
            true,
            "2026-11-20T08:00:00Z",
        );
        mailbox.add_item(deleted);

        let attachment_item = mailbox
            .items
            .values()
            .find(|item| item.subject == "Password expiry notice")
            .map(|item| item.id.clone());
        if let Some(parent) = attachment_item {
            let attachment = AttachmentRecord {
                id: mailbox.next_attachment_id(),
                parent_id: parent.clone(),
                name: "policy.txt".to_owned(),
                content_type: "text/plain".to_owned(),
                content: AttachmentContent::InMemory(b"Change your password.".to_vec()),
                is_inline: false,
                content_id: None,
            };
            if let Some(item) = mailbox.items.get_mut(&parent) {
                item.attachments.push(attachment.id.clone());
                item.has_attachments = true;
            }
            mailbox
                .attachments
                .insert(attachment.id.clone(), attachment);
        }

        mailbox.rooms.push(RoomRecord {
            name: "Room 2".to_owned(),
            address: "room2@example.test".to_owned(),
        });
        mailbox.room_lists.push(RoomListRecord {
            name: "Default Rooms".to_owned(),
            address: "rooms@example.test".to_owned(),
        });
        mailbox.rules.push(InboxRuleRecord {
            id: "rule-1".to_owned(),
            display_name: "Newsletters".to_owned(),
            priority: 1,
            enabled: true,
            from_contains: Some("digest@example.test".to_owned()),
            move_to_folder: Some("inbox".to_owned()),
            mark_as_read: false,
        });
        mailbox
    }

    pub fn update_category_list(
        &mut self,
        categories: Vec<CategoryRecord>,
        expected_change_key: Option<&str>,
    ) -> Result<String, ModelError> {
        if let Some(expected) = expected_change_key.filter(|key| !key.is_empty())
            && expected != self.category_change_key
        {
            return Err(ModelError::conflict("stale ChangeKey"));
        }
        self.categories = categories;
        let revision = self.next_revision();
        self.category_change_key = format!("catlist-ck-{revision}");
        Ok(self.category_change_key.clone())
    }

    fn next_revision(&mut self) -> u64 {
        let value = self.next_revision;
        self.next_revision += 1;
        value
    }

    fn next_item_id(&mut self) -> String {
        loop {
            let value = self.next_item;
            self.next_item += 1;
            let id = format!("item-{value}");
            if !self.items.contains_key(&id) {
                return id;
            }
        }
    }

    fn next_folder_id(&mut self) -> String {
        let value = self.next_folder;
        self.next_folder += 1;
        format!("folder-{value}")
    }

    fn next_attachment_id(&mut self) -> String {
        let value = self.next_attachment;
        self.next_attachment += 1;
        format!("att-{value}")
    }

    pub(crate) fn insert_attachment(
        &mut self,
        mut attachment: AttachmentRecord,
    ) -> AttachmentRecord {
        attachment.id = self.next_attachment_id();
        if let Some(item) = self.items.get_mut(&attachment.parent_id) {
            item.attachments.push(attachment.id.clone());
            item.has_attachments = true;
        }
        self.attachments
            .insert(attachment.id.clone(), attachment.clone());
        attachment
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_item_record(
        &mut self,
        kind: &str,
        folder: &str,
        subject: &str,
        body: &str,
        body_type: &str,
        from_name: Option<String>,
        from_address: &str,
        is_read: bool,
        received_at: &str,
    ) -> ItemRecord {
        let revision = self.next_revision();
        let id = self.next_item_id();
        ItemRecord {
            id,
            kind: kind.to_owned(),
            folder: folder.to_owned(),
            subject: subject.to_owned(),
            body: body.to_owned(),
            body_type: body_type.to_owned(),
            body_preview: None,
            unique_body: None,
            unique_body_type: None,
            from: Some((from_name, from_address.to_owned())),
            reply_to: Vec::new(),
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            received_at: received_at.to_owned(),
            sent_at: None,
            is_read,
            has_attachments: false,
            importance: "Normal".to_owned(),
            item_class: match kind {
                "CalendarItem" => "IPM.Appointment".to_owned(),
                "Contact" => "IPM.Contact".to_owned(),
                "Task" => "IPM.Task".to_owned(),
                _ => "IPM.Note".to_owned(),
            },
            conversation_id: Some(format!("conv-{revision}")),
            categories: Vec::new(),
            change_key: format!("ck-{revision}"),
            revision,
            attachments: Vec::new(),
            start: None,
            end: None,
            is_all_day: false,
            location: None,
            reminder_minutes: None,
            required_attendees: Vec::new(),
            optional_attendees: Vec::new(),
            meeting_response: None,
            meeting_conflicts: 0,
            meeting_online: false,
            meeting_out_of_date: false,
            meeting_time_zone: None,
            meeting_uid: None,
            meeting_recurrence_id: None,
            meeting_calendar_item_type: None,
            meeting_sequence: None,
            meeting_stamp: None,
            deleted: false,
        }
    }

    pub fn add_item(&mut self, item: ItemRecord) {
        let folder = item.folder.clone();
        let id = item.id.clone();
        self.items.insert(id.clone(), item);
        self.item_journal.push(ItemJournalEntry {
            folder,
            item_id: id,
            kind: JournalKind::Create,
        });
    }

    pub fn add_attachment(
        &mut self,
        parent: &str,
        name: &str,
        content_type: &str,
        content: Vec<u8>,
        is_inline: bool,
    ) -> Result<AttachmentRecord, ModelError> {
        if !self.items.contains_key(parent) {
            return Err(ModelError::not_found("item"));
        }
        Ok(self.insert_attachment(AttachmentRecord {
            id: String::new(),
            parent_id: parent.to_owned(),
            name: name.to_owned(),
            content_type: content_type.to_owned(),
            content: AttachmentContent::InMemory(content),
            is_inline,
            content_id: None,
        }))
    }

    pub fn allocate_rule_id(&mut self) -> String {
        let value = self.next_rule;
        self.next_rule += 1;
        format!("rule-{value}")
    }

    pub fn create_item(&mut self, mut item: ItemRecord) -> ItemRecord {
        let revision = self.next_revision();
        item.revision = revision;
        item.change_key = format!("ck-{revision}");
        if item.id.is_empty() {
            item.id = self.next_item_id();
        }
        self.add_item(item.clone());
        item
    }

    pub fn create_folder_record(
        &mut self,
        parent: Option<&str>,
        name: &str,
        class: &str,
    ) -> FolderRecord {
        let id = self.next_folder_id();
        let folder = FolderRecord {
            id: id.clone(),
            parent_id: parent.map(str::to_owned),
            display_name: name.to_owned(),
            folder_class: class.to_owned(),
        };
        self.folders.insert(id.clone(), folder.clone());
        self.folder_journal.push(FolderJournalEntry {
            folder_id: id,
            kind: JournalKind::Create,
        });
        folder
    }

    pub fn resolve_folder(&self, kind: &str, id: &str) -> Option<String> {
        let key = match kind {
            "DistinguishedFolderId" => match id {
                "root" => "msgfolderroot",
                other => other,
            },
            _ => id,
        };
        self.folders.contains_key(key).then(|| key.to_owned())
    }

    pub fn folder_items(&self, folder: &str) -> Vec<&ItemRecord> {
        self.items
            .values()
            .filter(|item| item.folder == folder && !item.deleted)
            .collect()
    }

    pub fn update_item(
        &mut self,
        id: &str,
        expected_change_key: Option<&str>,
        apply: impl FnOnce(&mut ItemRecord),
    ) -> Result<ItemRecord, ModelError> {
        {
            let item = self
                .items
                .get(id)
                .ok_or_else(|| ModelError::not_found("item"))?;
            if let Some(expected) = expected_change_key
                && expected != item.change_key
            {
                return Err(ModelError::conflict("stale ChangeKey"));
            }
        }
        let revision = self.next_revision();
        let item = self
            .items
            .get_mut(id)
            .ok_or_else(|| ModelError::not_found("item"))?;
        apply(item);
        item.revision = revision;
        item.change_key = format!("ck-{revision}");
        let item = item.clone();
        self.item_journal.push(ItemJournalEntry {
            folder: item.folder.clone(),
            item_id: item.id.clone(),
            kind: JournalKind::Update,
        });
        Ok(item)
    }

    pub fn move_item(&mut self, id: &str, destination: &str) -> Result<ItemRecord, ModelError> {
        if !self.folders.contains_key(destination) {
            return Err(ModelError::not_found("folder"));
        }
        let old_folder = {
            let item = self
                .items
                .get(id)
                .ok_or_else(|| ModelError::not_found("item"))?;
            item.folder.clone()
        };
        let revision = self.next_revision();
        let item = self.items.get_mut(id).expect("checked item");
        item.folder = destination.to_owned();
        item.revision = revision;
        item.change_key = format!("ck-{revision}");
        let item = item.clone();
        self.item_journal.push(ItemJournalEntry {
            folder: old_folder,
            item_id: id.to_owned(),
            kind: JournalKind::Delete,
        });
        self.item_journal.push(ItemJournalEntry {
            folder: destination.to_owned(),
            item_id: id.to_owned(),
            kind: JournalKind::Create,
        });
        Ok(item)
    }

    pub fn copy_item(&mut self, id: &str, destination: &str) -> Result<ItemRecord, ModelError> {
        if !self.folders.contains_key(destination) {
            return Err(ModelError::not_found("folder"));
        }
        let mut item = self
            .items
            .get(id)
            .ok_or_else(|| ModelError::not_found("item"))?
            .clone();
        item.id = self.next_item_id();
        item.folder = destination.to_owned();
        let revision = self.next_revision();
        item.revision = revision;
        item.change_key = format!("ck-{revision}");
        item.attachments.clear();
        self.add_item(item.clone());
        Ok(item)
    }

    pub fn delete_item(&mut self, id: &str, mode: &str) -> Result<(), ModelError> {
        let item = self
            .items
            .get(id)
            .ok_or_else(|| ModelError::not_found("item"))?
            .clone();
        match mode {
            "MoveToDeletedItems" => {
                self.move_item(id, "deleteditems")?;
            }
            "SoftDelete" => {
                let folder = item.folder.clone();
                self.update_item(id, None, |item| item.deleted = true)?;
                self.item_journal.push(ItemJournalEntry {
                    folder,
                    item_id: id.to_owned(),
                    kind: JournalKind::Delete,
                });
            }
            _ => {
                self.items.remove(id);
                for attachment in &item.attachments {
                    self.attachments.remove(attachment);
                }
                self.item_journal.push(ItemJournalEntry {
                    folder: item.folder,
                    item_id: id.to_owned(),
                    kind: JournalKind::Delete,
                });
            }
        }
        Ok(())
    }

    pub fn sync_state(&self, folder: &str, index: usize) -> String {
        format!("sync:{folder}:{index}")
    }

    pub fn parse_sync_state(&self, folder: &str, state: &str) -> Result<usize, ModelError> {
        let mut parts = state.split(':');
        if parts.next() != Some("sync") || parts.next() != Some(folder) {
            return Err(ModelError::invalid_sync_state());
        }
        let index = parts
            .next()
            .and_then(|value| value.parse::<usize>().ok())
            .ok_or_else(ModelError::invalid_sync_state)?;
        if index > self.item_journal.len() {
            return Err(ModelError::invalid_sync_state());
        }
        Ok(index)
    }

    pub fn hierarchy_state(&self, index: usize) -> String {
        format!("hier:{index}")
    }

    pub fn parse_hierarchy_state(&self, state: &str) -> Result<usize, ModelError> {
        let mut parts = state.split(':');
        if parts.next() != Some("hier") {
            return Err(ModelError::invalid_sync_state());
        }
        let index = parts
            .next()
            .and_then(|value| value.parse::<usize>().ok())
            .ok_or_else(ModelError::invalid_sync_state)?;
        if index > self.folder_journal.len() {
            return Err(ModelError::invalid_sync_state());
        }
        Ok(index)
    }

    pub fn folder_descendants(&self, folder: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for child in self.folders.values() {
            if child.parent_id.as_deref() == Some(folder) {
                out.insert(child.id.clone());
                out.extend(self.folder_descendants(&child.id));
            }
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct ModelError {
    pub code: &'static str,
    pub message: String,
}

impl ModelError {
    pub fn not_found(what: &str) -> Self {
        Self {
            code: "ErrorItemNotFound",
            message: format!("{what} not found"),
        }
    }

    pub fn conflict(message: &str) -> Self {
        Self {
            code: "ErrorIrresolvableConflict",
            message: message.to_owned(),
        }
    }

    pub fn invalid_sync_state() -> Self {
        Self {
            code: "ErrorInvalidSyncStateData",
            message: "invalid sync state".to_owned(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self {
            code: "ErrorInvalidRequest",
            message: message.into(),
        }
    }
}
