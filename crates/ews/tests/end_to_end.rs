//! End-to-end tests against the in-process synthetic Exchange server.
//!
//! These use standard EWS SOAP over real loopback HTTP, Basic and NTLM. No
//! external host or real credential is involved.

use mail_agent_ews::{
    Auth, CalendarView, DeleteMode, EwsClient, EwsClientConfig, FindItemsOptions, FolderRef,
    ItemBody, ItemChange, ItemId, ItemKind, ItemShape, MailError, Mailbox, MeetingResponse,
    NewAttachment, NewCalendarEvent, NewContact, NewMessage, NewTask, OofSettings, OofState,
    ProxyMode, ReplyDraft, Restriction, SaveMode, Traversal, UserConfigurationName,
};
use mock_exchange::{MockConfig, MockServer};

async fn basic_server() -> MockServer {
    MockServer::start(MockConfig::basic("mock", "mock"))
        .await
        .expect("start mock")
}

fn client(endpoint: &url::Url, auth: Auth, address: bool) -> EwsClient {
    EwsClient::new(EwsClientConfig {
        endpoint: endpoint.clone(),
        auth,
        proxy: ProxyMode::None,
        mailbox_address: address.then(|| "me@example.test".to_owned()),
        room_list_address: address.then(|| "rooms@example.test".to_owned()),
        ..EwsClientConfig::default()
    })
    .expect("client")
}

#[tokio::test]
async fn reads_search_and_attachments_over_soap() {
    let server = basic_server().await;
    let mut client = client(server.endpoint(), Auth::basic("mock", "mock"), true);

    let inbox = client
        .get_folder(FolderRef::distinguished("inbox"))
        .await
        .expect("get inbox");
    assert_eq!(inbox.display_name.as_deref(), Some("Inbox"));
    assert!(client.server_version().is_some());

    let folders = client
        .find_folders(
            FolderRef::distinguished("msgfolderroot"),
            Traversal::Shallow,
        )
        .await
        .expect("find folders");
    assert!(
        folders
            .iter()
            .any(|folder| folder.display_name.as_deref() == Some("Projects"))
    );

    let persian = client
        .find_items(
            FolderRef::distinguished("inbox"),
            FindItemsOptions::new()
                .restriction(Restriction::SubjectContains("جلسه".to_owned()))
                .page(0, 10),
        )
        .await
        .expect("find persian");
    assert_eq!(persian.total_items_in_view, 1);
    assert_eq!(persian.items[0].subject.as_deref(), Some("جلسه تیمی فردا"));

    let digest = client
        .find_items(
            FolderRef::distinguished("inbox"),
            FindItemsOptions::new().restriction(Restriction::SubjectContains("digest".to_owned())),
        )
        .await
        .expect("find digest");
    let item = client
        .get_item(&digest.items[0].id, ItemShape::default().html_body())
        .await
        .expect("get item")
        .expect("item exists");
    assert_eq!(item.subject.as_deref(), Some("Weekly digest"));
    assert!(
        item.body
            .as_ref()
            .is_some_and(|body| body.value.contains("engineering"))
    );
    assert_eq!(
        item.from.as_ref().and_then(|from| from.address.as_deref()),
        Some("digest@example.test")
    );

    let password = client
        .find_items(
            FolderRef::distinguished("inbox"),
            FindItemsOptions::new()
                .restriction(Restriction::SubjectContains("Password".to_owned())),
        )
        .await
        .expect("find attachment item");
    let item = client
        .get_item(&password.items[0].id, ItemShape::all_properties())
        .await
        .expect("get item")
        .expect("item");
    let attachment = item.attachments.first().expect("attachment metadata");
    let full = client
        .get_attachment(&attachment.id)
        .await
        .expect("get attachment");
    assert_eq!(full.name.as_deref(), Some("policy.txt"));
    assert_eq!(
        full.content.as_deref(),
        Some(b"Change your password.".as_slice())
    );

    let resolved = client.resolve_names("Sara").await.expect("resolve");
    assert!(
        resolved
            .iter()
            .any(|mailbox| mailbox.address.as_deref() == Some("sara@example.test"))
    );

    server.shutdown().await;
}

#[tokio::test]
async fn sync_reports_updates_and_deletes() {
    let server = basic_server().await;
    let mut client = client(server.endpoint(), Auth::basic("mock", "mock"), true);

    let initial = client
        .sync_folder_items(FolderRef::distinguished("inbox"), None)
        .await
        .expect("initial sync");
    assert_eq!(initial.items.len(), 3);
    assert!(!initial.sync_state.is_empty());
    let state = initial.sync_state.clone();

    let found = client
        .find_items(
            FolderRef::distinguished("inbox"),
            FindItemsOptions::new().restriction(Restriction::SubjectContains("digest".to_owned())),
        )
        .await
        .expect("find");
    let digest = found.items[0].id.clone();
    let mut change = ItemChange::new(ItemKind::Message, digest.clone());
    change.is_read = Some(false);
    let changed = client.update_item(change).await.expect("update");
    assert_ne!(changed.change_key, digest.change_key);

    let delta = client
        .sync_folder_items(FolderRef::distinguished("inbox"), Some(&state))
        .await
        .expect("delta sync");
    assert!(delta.items.iter().any(|item| item.id.id == digest.id));
    assert!(
        delta
            .items
            .iter()
            .any(|item| item.subject.as_deref() == Some("Weekly digest"))
    );

    let inbox_items = client
        .find_items(FolderRef::distinguished("inbox"), FindItemsOptions::new())
        .await
        .expect("list");
    let to_delete = inbox_items
        .items
        .iter()
        .find(|item| item.subject.as_deref() == Some("Password expiry notice"))
        .expect("item")
        .id
        .clone();
    client
        .delete_item(&to_delete, DeleteMode::MoveToDeletedItems)
        .await
        .expect("delete");
    let delta = client
        .sync_folder_items(FolderRef::distinguished("inbox"), Some(&delta.sync_state))
        .await
        .expect("delete delta");
    assert!(delta.deleted_ids.iter().any(|id| id.id == to_delete.id));

    let error = client
        .sync_folder_items(FolderRef::distinguished("inbox"), Some("bad-state"))
        .await
        .expect_err("invalid state");
    assert_eq!(error.ews_code(), Some("ErrorInvalidSyncStateData"));

    let hierarchy = client
        .sync_folder_hierarchy(None)
        .await
        .expect("initial hierarchy");
    assert!(!hierarchy.changes.is_empty());
    assert!(!hierarchy.sync_state.is_empty());
    assert!(
        hierarchy
            .changes
            .iter()
            .any(|change| change.folder.display_name.as_deref() == Some("Inbox")),
        "first hierarchy snapshot must include seeded distinguished folders"
    );
    assert!(
        hierarchy
            .changes
            .iter()
            .any(|change| change.folder.display_name.as_deref() == Some("Projects"))
    );

    server.shutdown().await;
}

#[tokio::test]
async fn update_recipients_replaces_and_clears_lists_and_checks_change_key() {
    let server = basic_server().await;
    let mut client = client(server.endpoint(), Auth::basic("mock", "mock"), true);

    let drafts = client
        .find_items(FolderRef::distinguished("drafts"), FindItemsOptions::new())
        .await
        .expect("drafts");
    let original = client
        .get_item(&drafts.items[0].id, ItemShape::all_properties())
        .await
        .expect("get draft")
        .expect("draft");
    assert!(!original.to.is_empty());

    let mut change = ItemChange::new(ItemKind::Message, original.id.clone());
    change.to = Some(vec![Mailbox::named("New To", "to@example.test")]);
    change.cc = Some(vec![Mailbox::named("New Cc", "cc@example.test")]);
    change.bcc = Some(vec![Mailbox::named("New Bcc", "bcc@example.test")]);
    let updated = client.update_item(change).await.expect("update recipients");

    let loaded = client
        .get_item(&updated.id, ItemShape::all_properties())
        .await
        .expect("get updated")
        .expect("updated item");
    assert_eq!(
        loaded
            .to
            .first()
            .and_then(|mailbox| mailbox.address.as_deref()),
        Some("to@example.test")
    );
    assert_eq!(
        loaded
            .cc
            .first()
            .and_then(|mailbox| mailbox.address.as_deref()),
        Some("cc@example.test")
    );
    assert_eq!(
        loaded
            .bcc
            .first()
            .and_then(|mailbox| mailbox.address.as_deref()),
        Some("bcc@example.test")
    );

    let mut clear = ItemChange::new(ItemKind::Message, loaded.id.clone());
    clear.to = Some(Vec::new());
    clear.cc = Some(Vec::new());
    clear.bcc = Some(Vec::new());
    let cleared = client.update_item(clear).await.expect("clear recipients");
    let loaded = client
        .get_item(&cleared.id, ItemShape::all_properties())
        .await
        .expect("get cleared")
        .expect("cleared item");
    assert!(
        loaded.to.is_empty(),
        "empty ToRecipients must clear the field"
    );
    assert!(
        loaded.cc.is_empty(),
        "empty CcRecipients must clear the field"
    );
    assert!(
        loaded.bcc.is_empty(),
        "empty BccRecipients must clear the field"
    );

    let mut stale = ItemChange::new(ItemKind::Message, loaded.id.clone());
    stale.change_key = original.id.change_key.clone();
    stale.cc = Some(vec![Mailbox::new("stale@example.test")]);
    let error = client
        .update_item(stale)
        .await
        .expect_err("stale change key must fail");
    assert_eq!(error.ews_code(), Some("ErrorIrresolvableConflict"));

    server.shutdown().await;
}

#[tokio::test]
async fn calendar_view_update_attendees_and_soft_delete() {
    let server = basic_server().await;
    let mut client = client(server.endpoint(), Auth::basic("mock", "mock"), true);

    let event = client
        .create_calendar_event(NewCalendarEvent {
            subject: "Calendar wiring".to_owned(),
            body: ItemBody::text("Slice"),
            start: "2026-12-22T10:00:00Z".to_owned(),
            end: "2026-12-22T11:00:00Z".to_owned(),
            location: Some("Room 2".to_owned()),
            required_attendees: vec![Mailbox::named("Sara", "sara@example.test")],
            optional_attendees: vec![Mailbox::named("Ali", "ali@example.test")],
            is_all_day: false,
            reminder_minutes: Some(15),
        })
        .await
        .expect("create event");

    let view = CalendarView::new("2026-12-22T09:00:00Z", "2026-12-22T12:00:00Z", 10);
    let list = client
        .find_items(
            FolderRef::distinguished("calendar"),
            FindItemsOptions::new().calendar_view(view.clone()),
        )
        .await
        .expect("calendar view");
    let listed = list
        .items
        .iter()
        .find(|item| item.id.id == event.id.id)
        .expect("created event in view");
    assert_eq!(listed.start.as_deref(), Some("2026-12-22T10:00:00Z"));
    assert_eq!(listed.end.as_deref(), Some("2026-12-22T11:00:00Z"));
    assert_eq!(listed.is_all_day, Some(false));
    assert_eq!(listed.location.as_deref(), Some("Room 2"));
    assert_eq!(
        listed
            .required_attendees
            .first()
            .and_then(|mailbox| mailbox.address.as_deref()),
        Some("sara@example.test")
    );
    assert_eq!(
        listed
            .optional_attendees
            .first()
            .and_then(|mailbox| mailbox.address.as_deref()),
        Some("ali@example.test")
    );

    let outside = client
        .find_items(
            FolderRef::distinguished("calendar"),
            FindItemsOptions::new().calendar_view(CalendarView::new(
                "2026-12-23T09:00:00Z",
                "2026-12-23T12:00:00Z",
                10,
            )),
        )
        .await
        .expect("outside view");
    assert!(!outside.items.iter().any(|item| item.id.id == event.id.id));

    let mut change = ItemChange::new(ItemKind::CalendarItem, event.id.clone());
    change.start = Some("2026-12-22T13:00:00Z".to_owned());
    change.end = Some("2026-12-22T14:00:00Z".to_owned());
    change.is_all_day = Some(true);
    change.location = Some("Room 3".to_owned());
    change.reminder_minutes = Some(30);
    change.required_attendees = Some(vec![Mailbox::new("new-required@example.test")]);
    change.optional_attendees = Some(Vec::new());
    let updated = client.update_item(change).await.expect("update event");

    let loaded = client
        .get_item(&updated.id, ItemShape::all_properties())
        .await
        .expect("get event")
        .expect("event");
    assert_eq!(loaded.start.as_deref(), Some("2026-12-22T13:00:00Z"));
    assert_eq!(loaded.end.as_deref(), Some("2026-12-22T14:00:00Z"));
    assert_eq!(loaded.is_all_day, Some(true));
    assert_eq!(loaded.location.as_deref(), Some("Room 3"));
    assert_eq!(loaded.reminder_minutes, Some(30));
    assert_eq!(
        loaded
            .required_attendees
            .first()
            .and_then(|mailbox| mailbox.address.as_deref()),
        Some("new-required@example.test")
    );
    assert!(loaded.optional_attendees.is_empty());

    let mut stale = ItemChange::new(ItemKind::CalendarItem, loaded.id.clone());
    stale.change_key = event.change_key.clone();
    stale.location = Some("stale".to_owned());
    let error = client
        .update_item(stale)
        .await
        .expect_err("stale calendar key");
    assert_eq!(error.ews_code(), Some("ErrorIrresolvableConflict"));

    client
        .delete_item(&loaded.id, DeleteMode::SoftDelete)
        .await
        .expect("soft delete event");
    let after = client
        .find_items(
            FolderRef::distinguished("calendar"),
            FindItemsOptions::new().calendar_view(CalendarView::new(
                "2026-12-22T12:00:00Z",
                "2026-12-22T15:00:00Z",
                10,
            )),
        )
        .await
        .expect("after soft delete");
    assert!(!after.items.iter().any(|item| item.id.id == loaded.id.id));
    let error = client
        .get_item(&loaded.id, ItemShape::default())
        .await
        .expect_err("soft-deleted item must be hidden");
    assert_eq!(error.ews_code(), Some("ErrorItemNotFound"));

    server.shutdown().await;
}

#[tokio::test]
async fn create_folder_reads_nested_display_name() {
    let server = basic_server().await;
    let mut client = client(server.endpoint(), Auth::basic("mock", "mock"), true);

    let folder = client
        .create_folder(FolderRef::distinguished("msgfolderroot"), "Created Folder")
        .await
        .expect("CreateFolder must read Folders/Folder/DisplayName");
    assert_eq!(folder.display_name.as_deref(), Some("Created Folder"));

    let children = client
        .find_folders(
            FolderRef::distinguished("msgfolderroot"),
            Traversal::Shallow,
        )
        .await
        .expect("find children");
    assert!(children.iter().any(|child| child.id == folder.id));

    let nested = client
        .create_folder(FolderRef::id(&folder.id), "Nested")
        .await
        .expect("create nested folder");
    let shallow = client
        .find_folders(
            FolderRef::distinguished("msgfolderroot"),
            Traversal::Shallow,
        )
        .await
        .expect("shallow folders");
    assert!(!shallow.iter().any(|child| child.id == nested.id));
    let deep = client
        .find_folders(FolderRef::distinguished("msgfolderroot"), Traversal::Deep)
        .await
        .expect("deep folders");
    assert!(deep.iter().any(|child| child.id == nested.id));

    server.shutdown().await;
}

#[tokio::test]
async fn writes_cover_messages_calendar_contacts_tasks_and_folders() {
    let server = basic_server().await;
    let mut client = client(server.endpoint(), Auth::basic("mock", "mock"), true);

    let mut message = NewMessage::new("Hello from test", ItemBody::html("<p>Body</p>"));
    message.to.push(Mailbox::new("sara@example.test"));
    let draft = client
        .create_message(message.clone(), SaveMode::SaveOnly)
        .await
        .expect("create draft");
    assert!(draft.change_key.is_some());

    let mut change = ItemChange::new(ItemKind::Message, draft.id.clone());
    change.subject = Some("Hello edited".to_owned());
    change.categories = Some(vec!["Test".to_owned()]);
    let changed = client.update_item(change).await.expect("update");
    assert!(changed.change_key.is_some());
    assert_ne!(changed.change_key, draft.change_key);

    let mut stale = ItemChange::new(ItemKind::Message, draft.id.clone());
    stale.change_key = draft.change_key.clone();
    stale.subject = Some("stale".to_owned());
    let error = client
        .update_item(stale)
        .await
        .expect_err("stale change key");
    assert_eq!(error.ews_code(), Some("ErrorIrresolvableConflict"));

    let moved = client
        .move_item(&draft.id, FolderRef::distinguished("inbox"))
        .await
        .expect("move draft to inbox");
    let moved_id = moved.id.clone();
    let copied = client
        .copy_item(&moved_id, FolderRef::distinguished("drafts"))
        .await
        .expect("copy to drafts");
    assert_ne!(copied.id.id, moved_id.id);

    let mut message = NewMessage::new("Send me", ItemBody::text("Send body"));
    message.to.push(Mailbox::new("sara@example.test"));
    let sent = client
        .create_message(message, SaveMode::SendAndSaveCopy)
        .await
        .expect("send message");
    let sent_items = client
        .find_items(
            FolderRef::distinguished("sentitems"),
            FindItemsOptions::new(),
        )
        .await
        .expect("sent items");
    assert!(sent_items.items.iter().any(|item| item.id.id == sent.id.id));

    let reply = client
        .reply_to_item(
            &moved_id,
            ReplyDraft {
                body: Some(ItemBody::text("Replying")),
                recipients: vec![Mailbox::new("sara@example.test")],
            },
            false,
        )
        .await
        .expect("reply");
    assert_ne!(reply.id.id, moved_id.id);

    let task = client
        .create_task(NewTask {
            subject: "Task from test".to_owned(),
            body: ItemBody::text("Do it"),
            due_date: Some("2026-12-20T00:00:00Z".to_owned()),
            status: Some("NotStarted".to_owned()),
        })
        .await
        .expect("task");
    assert!(task.id.id.starts_with("item-"));

    let contact = client
        .create_contact(NewContact {
            display_name: "New Person".to_owned(),
            given_name: Some("New".to_owned()),
            surname: Some("Person".to_owned()),
            email: Some("new@example.test".to_owned()),
            company: Some("Example".to_owned()),
        })
        .await
        .expect("contact");
    assert!(contact.id.id.starts_with("item-"));

    let event = client
        .create_calendar_event(NewCalendarEvent {
            subject: "Event from test".to_owned(),
            body: ItemBody::text("Meet"),
            start: "2026-12-22T10:00:00Z".to_owned(),
            end: "2026-12-22T11:00:00Z".to_owned(),
            location: Some("Room 2".to_owned()),
            required_attendees: vec![Mailbox::new("sara@example.test")],
            optional_attendees: Vec::new(),
            is_all_day: false,
            reminder_minutes: Some(15),
        })
        .await
        .expect("event");
    assert!(event.id.id.starts_with("item-"));

    let attachment = client
        .create_attachment(
            &moved_id,
            NewAttachment {
                name: "note.txt".to_owned(),
                content_type: "text/plain".to_owned(),
                content: b"hello".to_vec(),
                is_inline: false,
            },
        )
        .await
        .expect("attachment");
    let loaded = client
        .get_attachment(&attachment)
        .await
        .expect("load attachment");
    assert_eq!(loaded.content.as_deref(), Some(b"hello".as_slice()));

    // A plain event is not something to answer: only a meeting request is.
    let not_a_request = client
        .respond_to_meeting(&event.id, MeetingResponse::Accept)
        .await;
    assert!(
        not_a_request.is_err(),
        "an answer must point at a meeting request"
    );
    assert!(server.exchange().meeting_answers().is_empty());

    let request =
        server
            .exchange()
            .deliver_meeting_request("inbox", "Please answer", "2026-12-09T10:00:00Z");
    for (response, element) in [
        (MeetingResponse::Accept, "AcceptItem"),
        (MeetingResponse::Tentative, "TentativelyAcceptItem"),
        (MeetingResponse::Decline, "DeclineItem"),
    ] {
        let id = ItemId::new(request.clone());
        // The mock files an answered request in Deleted Items, so each answer
        // needs a request that is still in place.
        let target = if server.exchange().meeting_answers().is_empty() {
            id
        } else {
            ItemId::new(server.exchange().deliver_meeting_request(
                "inbox",
                "Please answer again",
                "2026-12-09T10:00:00Z",
            ))
        };
        client
            .respond_to_meeting(&target, response)
            .await
            .expect("answer the request");
        let sent = server.exchange().meeting_answers();
        assert_eq!(sent.last().expect("recorded").element, element);
        assert_eq!(sent.last().unwrap().request_id, target.id);
    }
    assert_eq!(server.exchange().meeting_answers().len(), 3);

    let folder = client
        .create_folder(FolderRef::distinguished("msgfolderroot"), "Test Folder")
        .await
        .expect("create folder");
    let renamed = client
        .update_folder(&folder.id, Some("Renamed Folder"))
        .await
        .expect("rename folder");
    assert_eq!(renamed.display_name.as_deref(), Some("Renamed Folder"));
    let moved_folder = client
        .move_folder(&folder.id, FolderRef::distinguished("inbox"))
        .await
        .expect("move folder");
    assert_eq!(moved_folder.id, folder.id);

    client
        .delete_item(&copied.id, DeleteMode::MoveToDeletedItems)
        .await
        .expect("delete copy");
    let deleted = client
        .find_items(
            FolderRef::distinguished("deleteditems"),
            FindItemsOptions::new(),
        )
        .await
        .expect("deleted items");
    assert!(deleted.items.iter().any(|item| item.id.id == copied.id.id));

    server.shutdown().await;
}

#[tokio::test]
async fn write_is_not_retried_after_http_500() {
    let server = basic_server().await;
    let mut client = client(server.endpoint(), Auth::basic("mock", "mock"), true);
    let before = server.exchange().item_count("drafts");
    server.exchange().fail_next_writes(1);

    let message = NewMessage::new("must not duplicate", ItemBody::text("once"));
    let error = client
        .create_message(message, SaveMode::SaveOnly)
        .await
        .expect_err("injected 500");
    assert!(matches!(error, MailError::HttpStatus { status: 500, .. }));
    assert_eq!(server.exchange().write_attempts(), 1);
    assert_eq!(server.exchange().item_count("drafts"), before);

    let message = NewMessage::new("second attempt", ItemBody::text("ok"));
    client
        .create_message(message, SaveMode::SaveOnly)
        .await
        .expect("second attempt succeeds");
    assert_eq!(server.exchange().write_attempts(), 2);
    assert_eq!(server.exchange().item_count("drafts"), before + 1);

    server.shutdown().await;
}

#[tokio::test]
async fn settings_surface_round_trips() {
    let server = basic_server().await;
    let mut client = client(server.endpoint(), Auth::basic("mock", "mock"), true);

    let oof = client.get_oof_settings().await.expect("get oof");
    assert_eq!(oof.state, OofState::Disabled);
    client
        .set_oof_settings(&OofSettings {
            state: OofState::Enabled,
            external_audience: Some("All".to_owned()),
            start_time: None,
            end_time: None,
            internal_reply: Some(mail_agent_ews::OofReply {
                message: "Away".to_owned(),
                body_type: mail_agent_ews::BodyType::Text,
            }),
            external_reply: None,
        })
        .await
        .expect("set oof");
    assert_eq!(
        client.get_oof_settings().await.expect("get oof 2").state,
        OofState::Enabled
    );

    let rules = client.get_inbox_rules().await.expect("rules");
    assert_eq!(rules.len(), 1);
    client
        .update_inbox_rules(&[mail_agent_ews::InboxRuleOperation::Create {
            display_name: "From test".to_owned(),
            priority: 2,
            from_contains: Some("test@example.test".to_owned()),
            move_to_folder: Some(mail_agent_ews::FolderId::new("inbox")),
            mark_as_read: true,
        }])
        .await
        .expect("update rules");
    assert_eq!(client.get_inbox_rules().await.expect("rules 2").len(), 2);

    let configuration = client
        .get_user_configuration(UserConfigurationName {
            name: "CategoryList",
            folder: FolderRef::distinguished("inbox"),
        })
        .await
        .expect("configuration");
    let mut categories =
        mail_agent_ews::decode_category_list(configuration.xml_data.as_deref().expect("XmlData"))
            .expect("category list");
    assert!(categories.iter().any(|category| category.name == "Work"));
    let change_key = configuration.change_key.clone().expect("change key");
    categories.push(mail_agent_ews::MasterCategory::new("Finance", 0));
    let encoded = mail_agent_ews::encode_category_list(&categories);
    client
        .update_user_configuration(
            UserConfigurationName {
                name: "CategoryList",
                folder: FolderRef::distinguished("calendar"),
            },
            &encoded,
            Some(&change_key),
        )
        .await
        .expect("update category list");
    let updated = client
        .get_user_configuration(UserConfigurationName {
            name: "CategoryList",
            folder: FolderRef::distinguished("calendar"),
        })
        .await
        .expect("configuration 2");
    let decoded =
        mail_agent_ews::decode_category_list(updated.xml_data.as_deref().unwrap()).unwrap();
    assert!(
        decoded
            .iter()
            .any(|category| category.name == "Finance" && category.color == 0)
    );
    // A stale change key is rejected cleanly and leaves the list untouched.
    assert!(
        client
            .update_user_configuration(
                UserConfigurationName {
                    name: "CategoryList",
                    folder: FolderRef::distinguished("calendar"),
                },
                &encoded,
                Some(&change_key),
            )
            .await
            .is_err()
    );
    let after_conflict = client
        .get_user_configuration(UserConfigurationName {
            name: "CategoryList",
            folder: FolderRef::distinguished("calendar"),
        })
        .await
        .expect("configuration 3");
    let decoded_after =
        mail_agent_ews::decode_category_list(after_conflict.xml_data.as_deref().unwrap()).unwrap();
    assert_eq!(
        decoded_after.last().map(|c| c.name.as_str()),
        Some("Finance")
    );

    assert_eq!(client.get_rooms().await.expect("rooms").len(), 1);
    assert_eq!(client.get_room_lists().await.expect("room lists").len(), 1);

    server.shutdown().await;
}

#[tokio::test]
async fn ntlm_session_works_against_mock() {
    let server = MockServer::start(MockConfig::ntlm("TESTDOMAIN\\testuser", "Password123!"))
        .await
        .expect("start ntlm mock");
    let mut client = client(
        server.endpoint(),
        Auth::ntlm("TESTDOMAIN\\testuser", "Password123!"),
        true,
    );

    let inbox = client
        .get_folder(FolderRef::distinguished("inbox"))
        .await
        .expect("ntlm get folder");
    assert_eq!(inbox.display_name.as_deref(), Some("Inbox"));
    let items = client
        .find_items(FolderRef::distinguished("inbox"), FindItemsOptions::new())
        .await
        .expect("ntlm find");
    assert_eq!(items.items.len(), 3);
    assert!(client.stats().handshakes() >= 1);

    server.shutdown().await;
}

#[tokio::test]
async fn expired_session_is_reported_without_retry() {
    let server = basic_server().await;
    server.exchange().expire_session_after(1);
    let mut client = client(server.endpoint(), Auth::basic("mock", "mock"), true);
    let error = client
        .get_folder(FolderRef::distinguished("inbox"))
        .await
        .expect_err("440");
    assert!(matches!(error, MailError::HttpStatus { status: 440, .. }));
    assert_eq!(server.exchange().requests(), 1);
    server.shutdown().await;
}
