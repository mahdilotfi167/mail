//! End-to-end tests for dump-backed EWS; the fixture contains only invented data.

use std::path::{Path, PathBuf};

use mail_agent_ews::{
    Auth, BodyType, CalendarView, EwsClient, EwsClientConfig, FindItemsOptions, FolderRef,
    ItemChange, ItemId, ItemKind, ItemShape, ProxyMode, Traversal,
};
use mock_exchange::{AuthMode, MockConfig, MockServer};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mailbox-dump")
}

async fn server() -> MockServer {
    MockServer::start_dump(
        MockConfig {
            auth: AuthMode::None,
            ..MockConfig::default()
        },
        &fixture(),
    )
    .await
    .unwrap()
}

fn client(server: &MockServer) -> EwsClient {
    let mut config = EwsClientConfig::new(server.endpoint().clone(), Auth::None);
    config.proxy = ProxyMode::None;
    EwsClient::new(config).unwrap()
}

#[tokio::test]
async fn preserves_dump_folders_thread_details_and_attachment_content() {
    let server = server().await;
    let mut client = client(&server);
    let folders = client
        .find_folders(FolderRef::distinguished("inbox"), Traversal::Shallow)
        .await
        .unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].display_name.as_deref(), Some("Builds"));
    let child = client
        .find_items(FolderRef::id(&folders[0].id), FindItemsOptions::new())
        .await
        .unwrap();
    assert_eq!(child.items[0].id.id, "export-child");

    let inbox = client
        .sync_folder_items(FolderRef::distinguished("inbox"), None)
        .await
        .unwrap();
    assert_eq!(inbox.items.len(), 1);
    assert!(inbox.items[0].body.is_none());
    assert_eq!(inbox.items[0].body_preview.as_deref(), Some("سلام & hello"));
    let sent = client
        .sync_folder_items(FolderRef::distinguished("sentitems"), None)
        .await
        .unwrap();
    assert_eq!(
        sent.items[0].conversation_id,
        inbox.items[0].conversation_id
    );
    assert_eq!(sent.items[0].is_read, Some(true));

    let item = client
        .get_item(&inbox.items[0].id, ItemShape::message_detail())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(item.id.id, "export-inbox");
    assert!(item.body.unwrap().value.contains("cid:example-id"));
    assert_eq!(item.unique_body.unwrap().value, "<p>سلام</p>");
    assert_eq!(item.to[0].address.as_deref(), Some("demo@example.test"));
    assert_eq!(item.cc[0].address.as_deref(), Some("copy@example.test"));
    assert_eq!(
        item.reply_to[0].address.as_deref(),
        Some("reply@example.test")
    );
    assert_eq!(item.attachments.len(), 1);
    let attachment = &item.attachments[0];
    assert_eq!(attachment.content_id.as_deref(), Some("example-id"));
    assert!(attachment.is_inline);
    assert_eq!(attachment.size, Some(8));
    assert!(attachment.content.is_none());
    assert_eq!(
        client
            .get_attachment(&attachment.id)
            .await
            .unwrap()
            .content
            .as_deref(),
        Some(&b"example\n"[..])
    );

    let sent = client
        .get_item(&sent.items[0].id, ItemShape::message_detail())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(sent.body.unwrap().kind, BodyType::Text);
    assert_eq!(sent.unique_body.unwrap().kind, BodyType::Html);
}

#[tokio::test]
async fn replays_calendar_with_offsets_and_keeps_writes_ephemeral() {
    let first = server().await;
    let mut ews = client(&first);
    let find_events =
        |start, end| FindItemsOptions::new().calendar_view(CalendarView::new(start, end, 10));
    let during = ews
        .find_items(
            FolderRef::distinguished("calendar"),
            find_events("2026-12-09T10:15:00Z", "2026-12-09T10:45:00Z"),
        )
        .await
        .unwrap();
    assert_eq!(during.items[0].id.id, "export-event");
    assert_eq!(during.items[0].location.as_deref(), Some("Room 1"));
    let after = ews
        .find_items(
            FolderRef::distinguished("calendar"),
            find_events("2026-12-09T11:00:00Z", "2026-12-09T11:30:00Z"),
        )
        .await
        .unwrap();
    assert!(after.items.is_empty());

    let id = ItemId::new("export-inbox");
    let mut change = ItemChange::new(ItemKind::Message, id.clone());
    change.is_read = Some(true);
    ews.update_item(change).await.unwrap();
    assert_eq!(
        ews.get_item(&id, ItemShape::default())
            .await
            .unwrap()
            .unwrap()
            .is_read,
        Some(true)
    );
    first.shutdown().await;
    let second = server().await;
    assert_eq!(
        client(&second)
            .get_item(&id, ItemShape::default())
            .await
            .unwrap()
            .unwrap()
            .is_read,
        Some(false)
    );
}

#[tokio::test]
async fn paginates_dump_sync_and_rejects_non_loopback_bindings() {
    for auth in [AuthMode::None, MockConfig::default().auth] {
        assert!(
            MockServer::start_dump(
                MockConfig {
                    listen: "0.0.0.0:0".into(),
                    auth,
                    ..MockConfig::default()
                },
                &fixture()
            )
            .await
            .is_err()
        );
    }
    let server = server().await;
    for _ in 0..512 {
        server
            .exchange()
            .deliver_message("inbox", "New mail", "2026-12-09T10:00:00Z");
    }
    let mut client = client(&server);
    let first = client
        .sync_folder_items(FolderRef::distinguished("inbox"), None)
        .await
        .unwrap();
    assert_eq!(first.items.len(), 512);
    assert!(!first.includes_last_item_in_range);
    let last = client
        .sync_folder_items(FolderRef::distinguished("inbox"), Some(&first.sync_state))
        .await
        .unwrap();
    assert_eq!(last.items.len(), 1);
    assert!(last.includes_last_item_in_range);
    assert!(first.items.iter().all(|item| item.id != last.items[0].id));
}

#[tokio::test]
async fn converts_html_bodies_to_text_unless_html_is_requested() {
    let server = server().await;
    let mut ews = client(&server);
    let inbox = ews
        .sync_folder_items(FolderRef::distinguished("inbox"), None)
        .await
        .unwrap();
    let id = &inbox.items[0].id;
    let text = ews
        .get_item(id, ItemShape::all_properties())
        .await
        .unwrap()
        .unwrap()
        .body
        .unwrap();
    assert_eq!(text.kind, BodyType::Text);
    assert!(text.value.contains("سلام") && !text.value.contains('<'));
    let html = ews
        .get_item(id, ItemShape::all_properties().html_body())
        .await
        .unwrap()
        .unwrap()
        .body
        .unwrap();
    assert_eq!(html.kind, BodyType::Html);
    assert!(html.value.contains("<p>"));
}
