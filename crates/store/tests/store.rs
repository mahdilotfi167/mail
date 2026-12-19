use std::path::Path;
use std::sync::Arc;

use mail_agent_store::{
    ConflictDraft, ConflictResolution, ConflictStatus, FolderRecord, ItemRecord,
    MAX_CONVERSATION_ITEMS, MessageBody, OutboxDraft, OutboxStatus, Participant, SearchQuery,
    Store, StoreError, StoreKey, SyncBatch, SyncChange, SyncScope, now_millis,
};
use serde_json::json;
use tempfile::TempDir;

const KEY_TEXT: &str = "mail-agent-store-test-key-not-a-production-secret";

fn key() -> StoreKey {
    StoreKey::from_passphrase(KEY_TEXT)
}

fn temp_store() -> (TempDir, Store) {
    let directory = tempfile::tempdir().expect("temp dir");
    let store = Store::open(directory.path().join("mail.db"), &key()).expect("open store");
    (directory, store)
}

fn participant(name: &str, address: &str) -> Participant {
    Participant {
        name: Some(name.to_string()),
        address: address.to_string(),
    }
}

fn item(id: &str, folder: &str, subject: &str, received_at: i64) -> ItemRecord {
    ItemRecord {
        id: id.to_string(),
        folder_id: folder.to_string(),
        subject: subject.to_string(),
        sender: Some(participant("Sender Name", "sender@example.test")),
        to: vec![participant("Recipient", "recipient@example.test")],
        received_at: Some(received_at),
        ..ItemRecord::default()
    }
}

fn folder(id: &str, name: &str, order: i64) -> FolderRecord {
    FolderRecord {
        id: id.to_string(),
        display_name: name.to_string(),
        sort_order: order,
        ..FolderRecord::default()
    }
}

#[test]
fn flag_updates_and_filter_are_folder_scoped_and_preserve_other_fields() {
    let store = Store::open_in_memory(&key()).unwrap();
    let mut older = item("old", "inbox", "Older message", 1);
    older.conversation_id = Some("thread".into());
    older.is_read = true;
    older.categories = vec!["Blue".into()];
    older.flagged = Some(true);
    let newest = ItemRecord {
        id: "new".into(),
        received_at: Some(2),
        flagged: Some(false),
        ..older.clone()
    };
    let other_folder = ItemRecord {
        id: "sent".into(),
        folder_id: "sent".into(),
        ..older.clone()
    };
    store
        .upsert_items(&[older.clone(), newest, other_folder])
        .unwrap();
    let mut incomplete = older.clone();
    incomplete.flagged = None;
    store.upsert_item(&incomplete).unwrap();
    assert_eq!(store.get_item("old").unwrap(), Some(older.clone()));
    let query = SearchQuery {
        flagged_only: true,
        group_by_conversation: true,
        folder_id: Some("inbox".into()),
        ..Default::default()
    };
    let results = store.search(&query).unwrap();
    assert_eq!(results.total, 1);
    assert_eq!(
        results.hits[0].item.id, "new",
        "keep the newest message as the listing representative"
    );
    assert_eq!(
        store
            .latest_flagged_item_id("inbox", "thread")
            .unwrap()
            .as_deref(),
        Some("old")
    );
    older.flagged = Some(false);
    store.upsert_item(&older).unwrap();
    assert_eq!(store.get_item("old").unwrap(), Some(older));
    assert_eq!(
        store.search(&query).unwrap().total,
        0,
        "a flag in Sent does not flag the Inbox row"
    );
    assert!(
        store
            .latest_flagged_item_id("inbox", "thread")
            .unwrap()
            .is_none()
    );
}

fn attachment(id: &str, item_id: &str, name: &str) -> mail_agent_store::AttachmentRecord {
    mail_agent_store::AttachmentRecord {
        id: id.to_string(),
        item_id: item_id.to_string(),
        name: name.to_string(),
        content_type: Some("application/pdf".to_string()),
        ..mail_agent_store::AttachmentRecord::default()
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn read_database_files(directory: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(directory).expect("read temp dir") {
        let entry = entry.expect("entry");
        let path = entry.path();
        if path.is_file() {
            files.push((
                path.file_name().unwrap().to_string_lossy().to_string(),
                std::fs::read(&path).expect("read database file"),
            ));
        }
    }
    files
}

#[test]
fn sqlcipher_rejects_wrong_and_missing_keys_and_hides_plaintext() {
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("mail.db");
    let sentinel = "STORE-PLAINTEXT-SENTINEL-7f3c9b1e";
    let store_key = key();

    {
        let store = Store::open(&path, &store_key).expect("open store");
        let item = item("i1", "inbox", sentinel, 1);
        store.upsert_item(&item).expect("insert item");
        store
            .put_body(&MessageBody {
                item_id: "i1".to_string(),
                html: Some(format!("<p>{sentinel}</p>")),
                text: Some(sentinel.to_string()),
                ..MessageBody::default()
            })
            .expect("insert body");
    }

    let wrong = StoreKey::from_passphrase("definitely-the-wrong-key");
    assert!(Store::open(&path, &wrong).is_err());

    let unkeyed = rusqlite::Connection::open(&path).expect("open raw file");
    assert!(
        unkeyed
            .query_row("SELECT count(*) FROM sqlite_master", [], |row| {
                row.get::<_, i64>(0)
            })
            .is_err(),
        "an unkeyed connection must not read the database"
    );
    drop(unkeyed);

    let files = read_database_files(directory.path());
    assert!(!files.is_empty());
    for (name, bytes) in &files {
        assert!(
            !bytes.starts_with(b"SQLite format 3\0"),
            "{name} has a SQLite header"
        );
        assert!(
            !contains(bytes, sentinel.as_bytes()),
            "{name} contains plaintext"
        );
    }

    let reopened = Store::open(&path, &store_key).expect("reopen with correct key");
    assert_eq!(reopened.get_item("i1").unwrap().unwrap().subject, sentinel);
    assert_eq!(
        reopened.get_body("i1").unwrap().unwrap().text.as_deref(),
        Some(sentinel)
    );
}

#[test]
fn migrations_are_idempotent_and_data_survives_reopen() {
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("mail.db");

    let (version, expected) = {
        let store = Store::open(&path, &key()).expect("open store");
        let version = store.schema_version().expect("schema version");
        assert!(version >= 1);
        store
            .upsert_item(&item("i1", "inbox", "persisted", 1))
            .expect("insert");
        (version, "persisted")
    };

    let store = Store::open(&path, &key()).expect("reopen store");
    assert_eq!(store.schema_version().unwrap(), version);
    assert_eq!(store.get_item("i1").unwrap().unwrap().subject, expected);
    assert_eq!(store.integrity_check().unwrap(), "ok");
}

#[test]
fn composer_write_guard_survives_reopen_and_only_confirmed_send_can_be_acknowledged() {
    let (dir, store) = temp_store();
    let path = dir.path().join("mail.db");
    let uncertain = store
        .reserve_composer_write("draft:pending")
        .unwrap()
        .unwrap();
    let confirmed = store
        .reserve_composer_write("new:v1:confirmed")
        .unwrap()
        .unwrap();
    store.confirm_composer_send(&confirmed).unwrap();
    let rejected = store
        .reserve_composer_write("draft:rejected")
        .unwrap()
        .unwrap();
    store.release_composer_write(&rejected).unwrap();
    drop(store);

    let store = Store::open(path, &key()).unwrap();
    store.clear_all_sync_cursors().unwrap();
    assert!(
        store
            .reserve_composer_write("draft:rejected")
            .unwrap()
            .is_some()
    );
    assert!(!store.acknowledge_composer_send(&uncertain).unwrap());
    assert!(
        store
            .reserve_composer_write("draft:pending")
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .reserve_composer_write("new:v1:confirmed")
            .unwrap()
            .is_none()
    );
    assert!(store.acknowledge_composer_send(&confirmed).unwrap());
    assert!(
        store
            .reserve_composer_write("new:v1:confirmed")
            .unwrap()
            .is_some()
    );
}

#[test]
fn folder_counts_update_in_place_and_report_only_real_changes() {
    let (_directory, store) = temp_store();
    let mut inbox = folder("inbox", "Inbox", 1);
    inbox.change_key = Some("ck".to_string());
    store.upsert_folder(&inbox).expect("folder");

    assert!(store.update_folder_counts("inbox", 2, 7).unwrap());
    let row = store.get_folder("inbox").unwrap().unwrap();
    assert_eq!((row.unread_count, row.total_count), (2, 7));
    assert_eq!(row.display_name, "Inbox");
    assert_eq!(row.change_key.as_deref(), Some("ck"));

    assert!(!store.update_folder_counts("inbox", 2, 7).unwrap());
    assert!(store.update_folder_counts("inbox", 1, 7).unwrap());
    assert!(!store.update_folder_counts("missing", 1, 1).unwrap());
    assert!(store.get_folder("missing").unwrap().is_none());
}

#[test]
fn a_revision_change_makes_only_a_cached_meeting_body_stale() {
    let (_directory, store) = temp_store();
    let batch = |expected: Option<&str>, next: &str, changes: Vec<SyncChange>| SyncBatch {
        scope: SyncScope::folder("inbox"),
        expected_state: expected.map(str::to_string),
        next_state: next.to_string(),
        changes,
        report_new_unread: false,
        report_new_items_in: Vec::new(),
    };
    let upsert = |id: &str, key: &str| {
        let mut row = item(id, "inbox", "Subject", 10);
        row.change_key = Some(key.to_string());
        SyncChange::ItemUpserted {
            item: Box::new(row),
        }
    };
    let body = |id: &str, parts: &str| MessageBody {
        item_id: id.to_string(),
        text: Some("kept for search".to_string()),
        parts_json: Some(parts.to_string()),
        version: mail_agent_store::CURRENT_BODY_VERSION,
        fetched_at: 1,
        ..MessageBody::default()
    };

    store
        .apply_sync_batch(&batch(
            None,
            "s1",
            vec![upsert("meeting", "k1"), upsert("plain", "k1")],
        ))
        .unwrap();
    store
        .put_body(&body(
            "meeting",
            r#"{"split":"none","quoted":[],"meeting":{"kind":"request"}}"#,
        ))
        .unwrap();
    store
        .put_body(&body("plain", r#"{"split":"none","quoted":[]}"#))
        .unwrap();

    // The same revision again changes nothing about the cached bodies.
    store
        .apply_sync_batch(&batch(
            Some("s1"),
            "s2",
            vec![upsert("meeting", "k1"), upsert("plain", "k1")],
        ))
        .unwrap();
    for id in ["meeting", "plain"] {
        let cached = store.get_body(id).unwrap().unwrap();
        assert_eq!(
            cached.version,
            mail_agent_store::CURRENT_BODY_VERSION,
            "{id}"
        );
    }

    // A newer revision (the organizer sent an update) invalidates the meeting
    // body only. The text stays so search keeps working until it is re-read.
    store
        .apply_sync_batch(&batch(
            Some("s2"),
            "s3",
            vec![upsert("meeting", "k2"), upsert("plain", "k2")],
        ))
        .unwrap();
    let meeting = store.get_body("meeting").unwrap().unwrap();
    assert!(meeting.version < mail_agent_store::CURRENT_BODY_VERSION);
    assert_eq!(meeting.text.as_deref(), Some("kept for search"));
    assert_eq!(
        store.get_body("plain").unwrap().unwrap().version,
        mail_agent_store::CURRENT_BODY_VERSION,
        "an ordinary message keeps its cached body"
    );
}

#[test]
fn folders_items_bodies_and_attachments_round_trip() {
    let (_directory, store) = temp_store();

    store
        .upsert_folders(&[folder("inbox", "Inbox", 1), folder("archive", "Archive", 2)])
        .expect("folders");
    assert_eq!(
        store.get_folder("inbox").unwrap().unwrap().display_name,
        "Inbox"
    );
    assert_eq!(store.list_folders().unwrap().len(), 2);

    let mut message = item("i1", "inbox", "موضوع پیام", 1_700_000_000_000);
    message.cc = vec![participant("Cc", "cc@example.test")];
    message.bcc = vec![participant("Bcc", "bcc@example.test")];
    message.categories = vec!["کار".to_string(), "مهم".to_string()];
    message.change_key = Some("ck-1".to_string());
    message.is_read = true;
    message.has_attachments = true;
    store.upsert_item(&message).expect("item");

    let loaded = store.get_item("i1").unwrap().unwrap();
    assert_eq!(loaded, message);
    assert_eq!(
        store.get_item_change_key("i1").unwrap().as_deref(),
        Some("ck-1")
    );
    assert_eq!(store.list_items_in_folder("inbox", 10, 0).unwrap().len(), 1);
    assert_eq!(store.list_recent_items(10).unwrap().len(), 1);

    let body = MessageBody {
        item_id: "i1".to_string(),
        html: Some("<p>سلام</p>".to_string()),
        text: Some("سلام دنیا".to_string()),
        unique_html: Some("<p>سلام</p>".to_string()),
        unique_text: Some("سلام دنیا".to_string()),
        parts_json: Some("[]".to_string()),
        version: 1,
        fetched_at: 42,
    };
    store.put_body(&body).expect("body");
    assert_eq!(store.get_body("i1").unwrap().unwrap(), body);

    store
        .replace_attachments("i1", &[attachment("a1", "i1", "گزارش.pdf")])
        .expect("attachments");
    assert_eq!(store.list_attachments("i1").unwrap().len(), 1);

    message.subject = "موضوع ویرایش‌شده".to_string();
    message.is_read = false;
    store.upsert_item(&message).expect("update");
    assert_eq!(
        store.get_item("i1").unwrap().unwrap().subject,
        message.subject
    );

    assert!(store.delete_item("i1").unwrap());
    assert!(store.get_item("i1").unwrap().is_none());
    assert!(store.get_body("i1").unwrap().is_none());
    assert!(store.list_attachments("i1").unwrap().is_empty());
    assert!(!store.delete_item("i1").unwrap());
}

#[test]
fn conversation_items_prefer_true_conversation_ids_and_guard_item_fallback() {
    let (_directory, store) = temp_store();

    let mut first = item("c1", "inbox", "first", 300);
    first.conversation_id = Some("conv-1".to_string());
    let mut second = item("c2", "inbox", "second", 100);
    second.conversation_id = Some("conv-1".to_string());
    let mut third = item("c3", "inbox", "third", 200);
    third.conversation_id = Some("conv-1".to_string());

    // An item whose own id matches the conversation id must not shadow the
    // real conversation when it belongs to another thread.
    let mut shadow = item("conv-1", "inbox", "shadow", 50);
    shadow.conversation_id = Some("other-conversation".to_string());

    // Local-only items are reachable by id as a fallback.
    let mut draft = item("draft-1", "drafts", "draft", 400);
    draft.conversation_id = None;
    let mut blank = item("draft-blank", "drafts", "blank", 450);
    blank.conversation_id = Some(String::new());
    let mut whitespace = item("draft-space", "drafts", "space", 460);
    whitespace.conversation_id = Some("   ".to_string());

    // An item id fallback must not be used when the item has a real thread.
    let mut threaded = item("draft-threaded", "drafts", "threaded", 500);
    threaded.conversation_id = Some("conv-2".to_string());
    let mut threaded_sibling = item("c4", "inbox", "sibling", 600);
    threaded_sibling.conversation_id = Some("conv-2".to_string());

    store
        .upsert_items(&[
            first,
            second,
            third,
            shadow,
            draft,
            blank,
            whitespace,
            threaded,
            threaded_sibling,
        ])
        .expect("items");

    let conversation = store
        .list_conversation_items("conv-1")
        .expect("conversation");
    let ids = conversation
        .iter()
        .map(|item| item.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(ids, vec!["c2", "c3", "c1"]);

    assert_eq!(
        store
            .list_conversation_items("conv-2")
            .unwrap()
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec!["draft-threaded", "c4"]
    );

    for draft_id in ["draft-1", "draft-blank", "draft-space"] {
        let items = store.list_conversation_items(draft_id).expect("fallback");
        assert_eq!(items.len(), 1, "{draft_id}");
        assert_eq!(items[0].id, draft_id);
    }

    // The item belongs to a real conversation, so its id is not a conversation
    // alias and this must not fall back.
    assert_eq!(
        store.list_conversation_items("draft-threaded").unwrap(),
        Vec::new()
    );
    assert_eq!(
        store.list_conversation_items("missing").unwrap(),
        Vec::new()
    );
    assert_eq!(store.list_conversation_items("   ").unwrap(), Vec::new());
}

#[test]
fn conversation_items_are_bounded_and_oldest_first() {
    let (_directory, store) = temp_store();
    let total = MAX_CONVERSATION_ITEMS + 7;
    let items = (0..total)
        .map(|index| {
            let mut item = item(
                &format!("item-{index:04}"),
                "inbox",
                "conversation item",
                i64::from(index),
            );
            item.conversation_id = Some("large-conversation".to_string());
            item
        })
        .collect::<Vec<_>>();
    store.upsert_items(&items).expect("items");

    let conversation = store
        .list_conversation_items("large-conversation")
        .expect("bounded conversation");
    assert_eq!(conversation.len(), MAX_CONVERSATION_ITEMS as usize);
    assert_eq!(conversation.first().unwrap().id, "item-0000");
    assert_eq!(
        conversation.last().unwrap().id,
        format!("item-{:04}", MAX_CONVERSATION_ITEMS - 1)
    );
}

#[test]
fn persian_search_matches_variants_and_filters() {
    let (_directory, store) = temp_store();
    store
        .upsert_folders(&[folder("inbox", "Inbox", 1), folder("archive", "Archive", 2)])
        .expect("folders");

    let mut alpha = item("a", "inbox", "گزارش جلسه پروژه آلفا", 400);
    alpha.sender = Some(participant("مریم", "maryam@example.test"));
    let mut beta = item("b", "inbox", "همكاري تيم", 300);
    beta.is_read = false;
    let mut budget = item("c", "archive", "Project budget review", 200);
    budget.is_read = true;
    budget.has_attachments = true;
    let mut delta = item("d", "archive", "صورت جلسه", 100);
    delta.is_read = true;
    store
        .upsert_items(&[alpha, beta, budget, delta])
        .expect("items");

    store
        .put_body(&MessageBody {
            item_id: "b".to_string(),
            html: None,
            text: Some("می\u{200C}خواهم صورت\u{200C}جلسه را ببینم".to_string()),
            ..MessageBody::default()
        })
        .expect("body b");
    store
        .put_body(&MessageBody {
            item_id: "d".to_string(),
            html: None,
            text: Some("بودجه پروژه".to_string()),
            ..MessageBody::default()
        })
        .expect("body d");
    store
        .replace_attachments("c", &[attachment("c1", "c", "گزارش-مالی.pdf")])
        .expect("attachment c");

    let ids = |query: SearchQuery| {
        let result = store.search(&query).expect("search");
        result
            .hits
            .iter()
            .map(|hit| hit.item.id.clone())
            .collect::<Vec<_>>()
    };
    let sorted_ids = |query: SearchQuery| {
        let mut ids = ids(query);
        ids.sort();
        ids
    };

    // Arabic kaf/yeh in the index, Persian forms in the query.
    assert_eq!(ids(SearchQuery::text("همکاری")), vec!["b"]);
    // ZWNJ is ignored on both sides.
    assert_eq!(ids(SearchQuery::text("میخواهم")), vec!["b"]);
    // Body text and English case folding. Rank order is not part of the public
    // contract beyond bm25 ordering, so compare the set for multi-hit queries.
    assert_eq!(sorted_ids(SearchQuery::text("پروژه")), vec!["a", "d"]);
    assert_eq!(ids(SearchQuery::text("PROJECT")), vec!["c"]);
    // Attachment names are indexed.
    assert_eq!(ids(SearchQuery::text("مالی")), vec!["c"]);

    let mut query = SearchQuery::text("پروژه");
    query.folder_id = Some("archive".to_string());
    assert_eq!(ids(query), vec!["d"]);

    let mut query = SearchQuery::text("");
    query.received_after = Some(250);
    query.received_before = Some(350);
    assert_eq!(ids(query), vec!["b"]);

    let mut query = SearchQuery::text("");
    query.unread_only = true;
    assert_eq!(ids(query), vec!["a", "b"]);

    let mut query = SearchQuery::text("");
    query.has_attachments = Some(true);
    assert_eq!(ids(query), vec!["c"]);

    let mut query = SearchQuery::text("");
    query.limit = 1;
    query.offset = 1;
    let page = store.search(&query).expect("page");
    assert_eq!(page.total, 4);
    assert_eq!(page.hits.len(), 1);
    assert_eq!(page.hits[0].item.id, "b");
    assert!(page.hits[0].rank.is_none());

    let ranked = store.search(&SearchQuery::text("پروژه")).expect("ranked");
    assert!(ranked.hits.iter().all(|hit| hit.rank.is_some()));

    // Updating an item replaces its index row instead of orphaning the old one.
    let mut updated = store.get_item("a").unwrap().unwrap();
    updated.subject = "گزارش جلسه".to_string();
    store.upsert_item(&updated).expect("update");
    assert_eq!(ids(SearchQuery::text("آلفا")), Vec::<String>::new());
    assert_eq!(sorted_ids(SearchQuery::text("جلسه")), vec!["a", "d"]);

    assert!(store.delete_item("d").unwrap());
    assert_eq!(ids(SearchQuery::text("بودجه")), Vec::<String>::new());

    // A query made only of ignored characters must not become "match all".
    assert_eq!(ids(SearchQuery::text("\u{200C}")), Vec::<String>::new());
}

#[test]
fn sync_batch_updates_rows_and_cursor_atomically() {
    let (_directory, store) = temp_store();
    let scope = SyncScope::folder("inbox");

    let initial = SyncBatch {
        scope: scope.clone(),
        expected_state: None,
        next_state: "state-1".to_string(),
        changes: vec![
            SyncChange::FolderUpserted {
                folder: folder("inbox", "Inbox", 1),
            },
            SyncChange::ItemUpserted {
                item: Box::new(item("i1", "inbox", "first", 1)),
            },
            SyncChange::ItemUpserted {
                item: Box::new(item("i2", "inbox", "second", 2)),
            },
        ],
        report_new_unread: false,
        report_new_items_in: Vec::new(),
    };
    let outcome = store.apply_sync_batch(&initial).expect("initial batch");
    assert_eq!(outcome.upserted_items, 2);
    assert_eq!(outcome.upserted_folders, 1);
    assert_eq!(
        store.get_sync_cursor(&scope).unwrap().unwrap().state,
        "state-1"
    );

    // A stale expected state must not change rows or the cursor.
    let stale = SyncBatch {
        scope: scope.clone(),
        expected_state: Some("state-0".to_string()),
        next_state: "state-2".to_string(),
        changes: vec![SyncChange::ItemDeleted {
            item_id: "i1".to_string(),
        }],
        report_new_unread: true,
        report_new_items_in: Vec::new(),
    };
    let error = store.apply_sync_batch(&stale).unwrap_err();
    assert!(matches!(error, StoreError::SyncCursorConflict { .. }));
    assert!(store.get_item("i1").unwrap().is_some());
    assert_eq!(
        store.get_sync_cursor(&scope).unwrap().unwrap().state,
        "state-1"
    );

    // Invalid next state is rejected before any change is applied.
    let invalid = SyncBatch {
        scope: scope.clone(),
        expected_state: Some("state-1".to_string()),
        next_state: "   ".to_string(),
        changes: vec![SyncChange::ItemDeleted {
            item_id: "i1".to_string(),
        }],
        report_new_unread: true,
        report_new_items_in: Vec::new(),
    };
    let error = store.apply_sync_batch(&invalid).unwrap_err();
    assert!(matches!(error, StoreError::InvalidSyncBatch(_)));
    assert!(store.get_item("i1").unwrap().is_some());

    let mut updated = item("i1", "inbox", "first edited", 1);
    updated.is_read = true;
    let next = SyncBatch {
        scope: scope.clone(),
        expected_state: Some("state-1".to_string()),
        next_state: "state-2".to_string(),
        changes: vec![
            SyncChange::ItemUpserted {
                item: Box::new(updated),
            },
            SyncChange::ItemDeleted {
                item_id: "i2".to_string(),
            },
        ],
        report_new_unread: true,
        report_new_items_in: Vec::new(),
    };
    let outcome = store.apply_sync_batch(&next).expect("next batch");
    assert_eq!(outcome.upserted_items, 1);
    assert_eq!(outcome.deleted_items, 1);
    assert_eq!(
        store.get_item("i1").unwrap().unwrap().subject,
        "first edited"
    );
    assert!(store.get_item("i2").unwrap().is_none());
    assert_eq!(
        store.get_sync_cursor(&scope).unwrap().unwrap().state,
        "state-2"
    );

    assert!(store.clear_sync_cursor(&scope).unwrap());
    assert!(store.get_sync_cursor(&scope).unwrap().is_none());
}

#[test]
fn sync_batch_reports_only_genuinely_new_unread_mail() {
    let (_directory, store) = temp_store();
    let scope = SyncScope::folder("inbox");

    let mut initial_unread = item("i1", "inbox", "already there", 1);
    initial_unread.preview = Some("old preview".to_string());
    let initial = SyncBatch {
        scope: scope.clone(),
        expected_state: None,
        next_state: "state-1".to_string(),
        changes: vec![SyncChange::ItemUpserted {
            item: Box::new(initial_unread),
        }],
        report_new_unread: true,
        report_new_items_in: Vec::new(),
    };
    let outcome = store.apply_sync_batch(&initial).expect("initial batch");
    assert!(
        outcome.new_unread.is_empty(),
        "the first sync of a scope must never look like new mail"
    );

    let mut fresh = item("i2", "inbox", "just arrived", 2);
    fresh.preview = Some("<b>plain text</b>".to_string());
    let mut read = item("i3", "inbox", "read already", 3);
    read.is_read = true;
    let mut draft = item("i4", "inbox", "draft", 4);
    draft.is_draft = true;
    let mut existing = item("i1", "inbox", "already there, edited", 1);
    existing.is_read = false;
    let next = SyncBatch {
        scope: scope.clone(),
        expected_state: Some("state-1".to_string()),
        next_state: "state-2".to_string(),
        changes: vec![
            SyncChange::ItemUpserted {
                item: Box::new(fresh),
            },
            SyncChange::ItemUpserted {
                item: Box::new(read),
            },
            SyncChange::ItemUpserted {
                item: Box::new(draft),
            },
            SyncChange::ItemUpserted {
                item: Box::new(existing),
            },
        ],
        report_new_unread: true,
        report_new_items_in: Vec::new(),
    };
    let outcome = store.apply_sync_batch(&next).expect("next batch");
    assert_eq!(outcome.new_unread.len(), 1);
    let mail = &outcome.new_unread[0];
    assert_eq!(mail.item_id, "i2");
    assert_eq!(mail.folder_id, "inbox");
    assert_eq!(mail.sender_address, "sender@example.test");
    assert_eq!(mail.subject, "just arrived");
    assert_eq!(mail.preview, "<b>plain text</b>");
    assert_eq!(mail.received_at_ms, 2);

    // A caller that did not ask for reporting gets no refs even for new mail.
    let mut quiet = item("i5", "inbox", "quiet", 5);
    quiet.preview = Some("x".repeat(500));
    let quiet_batch = SyncBatch {
        scope,
        expected_state: Some("state-2".to_string()),
        next_state: "state-3".to_string(),
        changes: vec![SyncChange::ItemUpserted {
            item: Box::new(quiet),
        }],
        report_new_unread: false,
        report_new_items_in: Vec::new(),
    };
    let outcome = store.apply_sync_batch(&quiet_batch).expect("quiet batch");
    assert!(outcome.new_unread.is_empty());

    // The report path caps the preview so a hostile header cannot grow a
    // broadcast payload.
    let mut long = item("i6", "inbox", "long", 6);
    long.preview = Some("y".repeat(500));
    let capped = SyncBatch {
        scope: SyncScope::folder("inbox"),
        expected_state: Some("state-3".to_string()),
        next_state: "state-4".to_string(),
        changes: vec![SyncChange::ItemUpserted {
            item: Box::new(long),
        }],
        report_new_unread: true,
        report_new_items_in: Vec::new(),
    };
    let outcome = store.apply_sync_batch(&capped).expect("capped batch");
    assert_eq!(outcome.new_unread.len(), 1);
    assert_eq!(outcome.new_unread[0].preview.chars().count(), 200);
}

#[test]
fn detail_write_is_rejected_after_a_newer_sync() {
    let (_directory, store) = temp_store();
    let mut current = item("i1", "inbox", "subject", 10);
    current.change_key = Some("k1".to_string());
    store.upsert_item(&current).expect("seed item");

    let fetched = current.clone();
    let body = MessageBody {
        item_id: "i1".to_string(),
        text: Some("fetched body".to_string()),
        version: 4,
        fetched_at: 1,
        ..MessageBody::default()
    };
    assert!(
        store
            .put_details_if_current(Some("k1"), &fetched, &body, &[])
            .expect("current detail write")
    );
    assert_eq!(
        store.get_body("i1").unwrap().unwrap().text.as_deref(),
        Some("fetched body")
    );

    // A delta sync changed the read flag and revision while the body was being
    // sanitized. The stale write must not overwrite the newer row or body.
    let mut newer = current.clone();
    newer.is_read = true;
    newer.change_key = Some("k2".to_string());
    store.upsert_item(&newer).expect("newer sync row");

    let mut stale = fetched;
    stale.is_read = false;
    stale.change_key = Some("k1".to_string());
    let stale_body = MessageBody {
        text: Some("stale body".to_string()),
        ..body.clone()
    };
    assert!(
        !store
            .put_details_if_current(Some("k1"), &stale, &stale_body, &[])
            .expect("stale detail write")
    );
    assert_eq!(
        store.get_body("i1").unwrap().unwrap().text.as_deref(),
        Some("fetched body"),
        "the stale body must not replace the committed one"
    );
    let row = store.get_item("i1").unwrap().unwrap();
    assert!(row.is_read, "the newer sync read flag must survive");
    assert_eq!(row.change_key.as_deref(), Some("k2"));

    // A deleted item is not resurrected by a late detail fetch.
    store.delete_item("i1").expect("delete item");
    assert!(
        !store
            .put_details_if_current(Some("k2"), &newer, &body, &[])
            .expect("deleted detail write")
    );
    assert!(store.get_item("i1").unwrap().is_none());
}

#[test]
fn a_row_without_a_sender_accepts_the_one_the_detail_fetch_found() {
    let (_directory, store) = temp_store();
    let mut current = item("i1", "inbox", "subject", 10);
    current.change_key = Some("k1".to_string());
    current.sender = None;
    store.upsert_item(&current).expect("seed item");

    let mut fetched = current.clone();
    fetched.sender = Some(Participant {
        name: Some("Dan Park".to_string()),
        address: "dpark@example.com".to_string(),
    });
    let body = MessageBody {
        item_id: "i1".to_string(),
        text: Some("body".to_string()),
        version: 4,
        fetched_at: 1,
        ..MessageBody::default()
    };
    assert!(
        store
            .put_details_if_current(Some("k1"), &fetched, &body, &[])
            .expect("detail write"),
        "a missing sender is not a conflicting edit"
    );
    let row = store.get_item("i1").unwrap().unwrap();
    assert_eq!(row.sender.unwrap().address, "dpark@example.com");
    assert!(store.get_body("i1").unwrap().is_some());

    // A different sender than the one already known is still a real change.
    let mut other = fetched.clone();
    other.sender = Some(Participant {
        name: None,
        address: "someone-else@example.com".to_string(),
    });
    assert!(
        !store
            .put_details_if_current(Some("k1"), &other, &body, &[])
            .expect("conflicting write")
    );
}

#[test]
fn deleting_a_folders_items_keeps_the_folder_and_other_folders() {
    let (_directory, store) = temp_store();
    store
        .upsert_item(&item("a", "calendar", "event", 1))
        .unwrap();
    store
        .upsert_item(&item("b", "calendar", "event two", 2))
        .unwrap();
    store.upsert_item(&item("c", "inbox", "mail", 3)).unwrap();
    assert_eq!(store.delete_folder_items("calendar").unwrap(), 2);
    assert_eq!(store.delete_folder_items("calendar").unwrap(), 0);
    assert!(store.get_item("a").unwrap().is_none());
    assert!(store.get_item("c").unwrap().is_some());
    let found = store.search(&SearchQuery::text("event")).unwrap();
    assert!(
        found.hits.is_empty(),
        "removed rows leave the search index too"
    );
    assert_eq!(
        store.search(&SearchQuery::text("mail")).unwrap().hits.len(),
        1
    );
}

#[test]
fn sync_cursors_and_outbox_survive_reopen() {
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("mail.db");
    let scope = SyncScope::folder("inbox");
    let draft = {
        let mut draft = OutboxDraft::new("SendItem", json!({"id": "i1"}));
        draft.id = Some("op-persisted".to_string());
        draft
    };

    {
        let store = Store::open(&path, &key()).expect("open");
        store
            .set_sync_cursor(&scope, "persisted-state", 123)
            .expect("cursor");
        store.enqueue_outbox(&draft, 10).expect("enqueue");
    }

    let store = Store::open(&path, &key()).expect("reopen");
    let cursor = store.get_sync_cursor(&scope).unwrap().unwrap();
    assert_eq!(cursor.state, "persisted-state");
    assert_eq!(cursor.updated_at, 123);
    let entry = store.get_outbox("op-persisted").unwrap().unwrap();
    assert_eq!(entry.status, OutboxStatus::Pending);
    assert_eq!(entry.created_at, 10);

    assert_eq!(store.clear_all_sync_cursors().unwrap(), 1);
    assert!(store.get_sync_cursor(&scope).unwrap().is_none());
}

#[test]
fn one_time_markers_persist_and_survive_a_cursor_reset() {
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("mail.db");
    let scope = SyncScope::folder("inbox");
    {
        let store = Store::open(&path, &key()).unwrap();
        assert!(!store.has_marker("job:inbox").unwrap());
        store.set_marker("job:inbox", 5).unwrap();
        store.set_marker("job:inbox", 6).unwrap();
        store.set_sync_cursor(&scope, "state", 7).unwrap();
        assert!(store.has_marker("job:inbox").unwrap());
        assert!(!store.has_marker("job:other").unwrap());
        // A marker is not a cursor: it is not counted, and a full cursor reset
        // keeps it, so a finished job does not run again.
        assert_eq!(store.clear_all_sync_cursors().unwrap(), 1);
        assert!(store.has_marker("job:inbox").unwrap());
    }
    let store = Store::open(&path, &key()).unwrap();
    assert!(store.has_marker("job:inbox").unwrap());
    assert!(store.get_sync_cursor(&scope).unwrap().is_none());
}

#[test]
fn outbox_dedupes_claims_and_retries() {
    let (_directory, store) = temp_store();

    let mut draft = OutboxDraft::new("UpdateItem", json!({"id": "i1"}));
    draft.id = Some("op-1".to_string());
    draft.dedupe_key = Some("same-write".to_string());
    draft.not_before = Some(1_000);

    let first = store.enqueue_outbox(&draft, 500).expect("enqueue");
    assert!(first.created);
    assert_eq!(first.entry.status, OutboxStatus::Pending);
    assert_eq!(first.entry.next_attempt_at, 1_000);

    let duplicate = store.enqueue_outbox(&draft, 600).expect("dedupe");
    assert!(!duplicate.created);
    assert_eq!(duplicate.entry.id, first.entry.id);

    assert!(store.claim_due_outbox(999, 10).unwrap().is_empty());
    let claimed = store.claim_due_outbox(1_000, 10).unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].status, OutboxStatus::InFlight);
    assert_eq!(claimed[0].attempts, 1);
    assert_eq!(claimed[0].claimed_at, Some(1_000));
    assert!(store.claim_due_outbox(1_000, 10).unwrap().is_empty());

    let done = store.complete_outbox("op-1", 1_100).unwrap();
    assert_eq!(done.status, OutboxStatus::Done);
    assert_eq!(done.completed_at, Some(1_100));
    assert_eq!(
        store.complete_outbox("op-1", 1_200).unwrap().status,
        OutboxStatus::Done
    );

    let mut retry = OutboxDraft::new("MoveItem", json!({"id": "i2"}));
    retry.id = Some("op-2".to_string());
    retry.max_attempts = 2;
    store.enqueue_outbox(&retry, 0).expect("enqueue retry");

    assert_eq!(store.claim_due_outbox(2_000, 10).unwrap()[0].attempts, 1);
    let pending = store
        .fail_outbox("op-2", "ErrorServerBusy", Some(3_000), 2_100)
        .unwrap();
    assert_eq!(pending.status, OutboxStatus::Pending);
    assert_eq!(pending.next_attempt_at, 3_000);
    assert!(store.claim_due_outbox(2_999, 10).unwrap().is_empty());

    assert_eq!(store.claim_due_outbox(3_000, 10).unwrap()[0].attempts, 2);
    let failed = store
        .fail_outbox("op-2", "ErrorIrresolvableConflict", Some(4_000), 3_100)
        .unwrap();
    assert_eq!(failed.status, OutboxStatus::Failed);
    assert_eq!(
        failed.last_error.as_deref(),
        Some("ErrorIrresolvableConflict")
    );

    // A manual requeue starts a fresh attempt budget.
    let requeued = store.requeue_outbox("op-2", 3_200).unwrap();
    assert_eq!(requeued.status, OutboxStatus::Pending);
    assert_eq!(requeued.attempts, 0);
    assert!(requeued.last_error.is_none());

    // Cancel and invalid transitions.
    let claimed = store.claim_due_outbox(3_200, 10).unwrap();
    assert_eq!(claimed.len(), 1);
    let cancelled = store.cancel_outbox("op-2", 3_300).unwrap();
    assert_eq!(cancelled.status, OutboxStatus::Cancelled);
    assert!(matches!(
        store.fail_outbox("op-2", "late", None, 3_400),
        Err(StoreError::InvalidOutboxTransition { .. })
    ));
    assert!(store.get_outbox("missing").unwrap().is_none());
    assert!(matches!(
        store.complete_outbox("missing", 1),
        Err(StoreError::OutboxNotFound(_))
    ));
}

#[test]
fn stale_in_flight_outbox_is_recovered() {
    let (_directory, store) = temp_store();
    let mut draft = OutboxDraft::new("UpdateItem", json!({}));
    draft.id = Some("op-stale".to_string());
    store.enqueue_outbox(&draft, 0).expect("enqueue");

    assert_eq!(store.claim_due_outbox(5_000, 10).unwrap().len(), 1);
    assert_eq!(store.requeue_stale_outbox(5_001, 6_000).unwrap(), 1);
    let entry = store.get_outbox("op-stale").unwrap().unwrap();
    assert_eq!(entry.status, OutboxStatus::Pending);
    assert!(entry.claimed_at.is_none());
    assert_eq!(entry.next_attempt_at, 6_000);
    assert_eq!(store.claim_due_outbox(6_000, 10).unwrap()[0].attempts, 2);
}

#[test]
fn concurrent_claims_do_not_double_claim() {
    let directory = Arc::new(tempfile::tempdir().expect("temp dir"));
    let store =
        Arc::new(Store::open(directory.path().join("mail.db"), &key()).expect("open store"));

    for index in 0..4 {
        let mut draft = OutboxDraft::new("UpdateItem", json!({"index": index}));
        draft.id = Some(format!("op-{index}"));
        store.enqueue_outbox(&draft, 0).expect("enqueue");
    }

    let mut claimed = std::thread::scope(|scope| {
        let first = {
            let store = Arc::clone(&store);
            scope.spawn(move || store.claim_due_outbox(1_000, 2).expect("first claim"))
        };
        let second = {
            let store = Arc::clone(&store);
            scope.spawn(move || store.claim_due_outbox(1_000, 2).expect("second claim"))
        };
        let mut claimed = first.join().expect("first thread");
        claimed.extend(second.join().expect("second thread"));
        claimed
    });

    claimed.sort_by(|a, b| a.id.cmp(&b.id));
    let ids = claimed
        .iter()
        .map(|entry| entry.id.clone())
        .collect::<Vec<_>>();
    assert_eq!(ids, vec!["op-0", "op-1", "op-2", "op-3"]);
    assert!(claimed.iter().all(|entry| entry.attempts == 1));
}

#[test]
fn conflicts_park_and_requeue_outbox_writes() {
    let (_directory, store) = temp_store();
    let mut draft = OutboxDraft::new("UpdateItem", json!({"change": "local"}));
    draft.id = Some("op-conflict".to_string());
    store.enqueue_outbox(&draft, 0).expect("enqueue");
    assert_eq!(store.claim_due_outbox(1_000, 10).unwrap().len(), 1);

    let mut conflict = ConflictDraft::new(
        "change_key",
        json!({"body": "local"}),
        json!({"body": "remote"}),
    );
    conflict.outbox_id = Some("op-conflict".to_string());
    conflict.item_id = Some("i1".to_string());
    conflict.base_change_key = Some("ck-base".to_string());
    conflict.local_change_key = Some("ck-local".to_string());
    conflict.remote_change_key = Some("ck-remote".to_string());

    let recorded = store.record_conflict(&conflict, 1_100).unwrap();
    assert_eq!(recorded.status, ConflictStatus::Open);
    assert_eq!(
        store.get_outbox("op-conflict").unwrap().unwrap().status,
        OutboxStatus::AwaitingConflict
    );
    assert_eq!(
        store
            .list_conflicts(Some(ConflictStatus::Open), 10)
            .unwrap()
            .len(),
        1
    );

    let resolved = store
        .resolve_conflict(
            &recorded.id,
            ConflictResolution::KeepLocal,
            Some(json!({"body": "local"})),
            true,
            1_200,
        )
        .unwrap();
    assert_eq!(resolved.status, ConflictStatus::Resolved);
    assert_eq!(resolved.resolution, Some(ConflictResolution::KeepLocal));
    assert_eq!(
        store.get_outbox("op-conflict").unwrap().unwrap().status,
        OutboxStatus::Pending
    );
    // Resolving twice is idempotent.
    assert_eq!(
        store
            .resolve_conflict(
                &recorded.id,
                ConflictResolution::KeepRemote,
                None,
                true,
                1_300
            )
            .unwrap()
            .resolution,
        Some(ConflictResolution::KeepLocal)
    );

    // A pending write cannot be parked as a conflict.
    let mut pending = OutboxDraft::new("CreateItem", json!({}));
    pending.id = Some("op-pending".to_string());
    store.enqueue_outbox(&pending, 2_000).expect("enqueue");
    let mut bad = ConflictDraft::new("change_key", json!({}), json!({}));
    bad.outbox_id = Some("op-pending".to_string());
    assert!(matches!(
        store.record_conflict(&bad, 2_100),
        Err(StoreError::InvalidOutboxTransition { .. })
    ));

    assert!(matches!(
        store.resolve_conflict("missing", ConflictResolution::Discarded, None, false, 2_200),
        Err(StoreError::ConflictNotFound(_))
    ));
}

#[test]
fn domain_values_serialize_as_snake_case() {
    let message = item("i1", "inbox", "hello", 1);
    let value = serde_json::to_value(&message).expect("serialize item");
    assert!(value.get("folder_id").is_some());
    assert!(value.get("folderId").is_none());
    assert_eq!(value["sender"]["address"], "sender@example.test");

    assert_eq!(
        serde_json::to_value(SyncScope::folder("inbox")).unwrap(),
        json!({"scope": "folder", "folder_id": "inbox"})
    );
    assert_eq!(
        serde_json::to_value(OutboxStatus::AwaitingConflict).unwrap(),
        json!("awaiting_conflict")
    );
    assert_eq!(
        serde_json::to_value(ConflictResolution::KeepRemote).unwrap(),
        json!("keep_remote")
    );

    let query: SearchQuery = serde_json::from_value(json!({"text": "x"})).expect("query");
    assert_eq!(query.limit, 50);
    let batch: SyncBatch = serde_json::from_value(json!({
        "scope": {"scope": "hierarchy"},
        "expected_state": null,
        "next_state": "s1",
        "changes": []
    }))
    .expect("batch");
    assert_eq!(batch.scope, SyncScope::Hierarchy);
}

#[test]
fn store_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Store>();
    let _ = StoreKey::from_bytes(vec![1, 2, 3]);
    assert!(now_millis() > 0);
}

#[test]
fn v2_migration_is_recorded_and_keeps_synced_items() {
    use mail_agent_store::{SyncBatch, SyncScope};

    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("mail.db");
    let scope = SyncScope::folder("inbox");

    {
        let store = Store::open(&path, &key()).expect("open store");
        assert!(store.schema_version().unwrap() >= 2);
        store
            .upsert_item(&item("i1", "inbox", "kept", 1))
            .expect("insert");
        store
            .apply_sync_batch(&SyncBatch {
                scope: scope.clone(),
                expected_state: None,
                next_state: "state-1".to_owned(),
                changes: Vec::new(),
                report_new_unread: false,
                report_new_items_in: Vec::new(),
            })
            .expect("cursor");
    }

    // Reopening runs no migration again, so the cursor written above survives,
    // and the synced item is untouched.
    let store = Store::open(&path, &key()).expect("reopen store");
    assert!(store.get_sync_cursor(&scope).unwrap().is_some());
    assert_eq!(store.get_item("i1").unwrap().unwrap().subject, "kept");
}

#[test]
fn grouped_listing_returns_one_row_per_conversation_with_newest_item() {
    let (_directory, store) = temp_store();

    let mut older = item("m1", "inbox", "Re: plan", 100);
    older.conversation_id = Some("thread-a".to_string());
    let mut newest = item("m2", "inbox", "Re: plan", 300);
    newest.conversation_id = Some("thread-a".to_string());
    let mut middle = item("m3", "inbox", "Re: plan", 200);
    middle.conversation_id = Some("thread-a".to_string());
    let mut other = item("m4", "inbox", "Other", 250);
    other.conversation_id = Some("thread-b".to_string());
    let loose = item("m5", "inbox", "No thread", 50);
    let mut blank = item("m6", "inbox", "Blank thread", 40);
    blank.conversation_id = Some("  ".to_string());
    // The same thread in another folder is a separate row there.
    let mut sent = item("m7", "sent", "Re: plan", 400);
    sent.conversation_id = Some("thread-a".to_string());

    store
        .upsert_items(&[older, newest, middle, other, loose, blank, sent])
        .expect("items");

    let flat = store
        .search(&SearchQuery {
            folder_id: Some("inbox".to_string()),
            ..SearchQuery::default()
        })
        .unwrap();
    assert_eq!(
        flat.total, 6,
        "ungrouped listing still returns every message"
    );

    let grouped = store
        .search(&SearchQuery {
            folder_id: Some("inbox".to_string()),
            group_by_conversation: true,
            ..SearchQuery::default()
        })
        .unwrap();
    let ids: Vec<_> = grouped
        .hits
        .iter()
        .map(|hit| hit.item.id.as_str())
        .collect();
    assert_eq!(ids, vec!["m2", "m4", "m5", "m6"]);
    assert_eq!(grouped.total, 4, "total counts conversations, not messages");

    let page = store
        .search(&SearchQuery {
            folder_id: Some("inbox".to_string()),
            group_by_conversation: true,
            limit: 2,
            offset: 2,
            ..SearchQuery::default()
        })
        .unwrap();
    let ids: Vec<_> = page.hits.iter().map(|hit| hit.item.id.as_str()).collect();
    assert_eq!(ids, vec!["m5", "m6"], "paging works over conversations");
}

#[test]
fn listing_orders_by_sent_time_when_received_time_is_missing() {
    let (_directory, store) = temp_store();

    // Rows synced before DateTimeReceived was requested only carry a sent time.
    let mut sent_only_new = item("a", "inbox", "sent only, newest", 0);
    sent_only_new.received_at = None;
    sent_only_new.sent_at = Some(3_000);
    let mut sent_only_old = item("b", "inbox", "sent only, oldest", 0);
    sent_only_old.received_at = None;
    sent_only_old.sent_at = Some(1_000);
    let received = item("c", "inbox", "received", 2_000);

    store
        .upsert_items(&[sent_only_old, received, sent_only_new])
        .expect("items");

    let ids = |query: SearchQuery| {
        store
            .search(&query)
            .unwrap()
            .hits
            .into_iter()
            .map(|hit| hit.item.id)
            .collect::<Vec<_>>()
    };
    let listing = SearchQuery {
        folder_id: Some("inbox".to_string()),
        ..SearchQuery::default()
    };
    assert_eq!(ids(listing.clone()), vec!["a", "c", "b"]);
    assert_eq!(
        ids(SearchQuery {
            group_by_conversation: true,
            ..listing
        }),
        vec!["a", "c", "b"]
    );
    let folder: Vec<_> = store
        .list_items_in_folder("inbox", 10, 0)
        .unwrap()
        .into_iter()
        .map(|item| item.id)
        .collect();
    assert_eq!(folder, vec!["a", "c", "b"]);
}

fn meeting_row(
    id: &str,
    kind: &str,
    key: Option<&str>,
    sequence: Option<i64>,
    stamp: Option<i64>,
    received_at: i64,
) -> ItemRecord {
    let mut row = item(id, "inbox", "Weekly sync", received_at);
    row.meeting = Some(mail_agent_store::MeetingIdentity {
        kind: kind.to_string(),
        key: key.map(str::to_string),
        sequence,
        stamp,
    });
    row
}

#[test]
fn a_meeting_message_is_replaced_only_by_a_later_one_of_the_same_occurrence() {
    let (_directory, store) = temp_store();
    let rows = [
        meeting_row("old", "request", Some("uid:a"), Some(0), Some(100), 10),
        meeting_row("update", "request", Some("uid:a"), Some(1), Some(200), 20),
        meeting_row(
            "other-occ",
            "request",
            Some("uid:a|occ:2"),
            Some(0),
            Some(100),
            10,
        ),
        meeting_row(
            "other-meeting",
            "request",
            Some("uid:b"),
            Some(9),
            Some(900),
            90,
        ),
        meeting_row("no-identity-1", "request", None, None, None, 10),
        meeting_row("no-identity-2", "request", None, None, None, 99),
        meeting_row("reply", "response", Some("uid:c"), Some(1), None, 50),
        meeting_row("reply-target", "request", Some("uid:c"), Some(0), None, 40),
    ];
    store.upsert_items(&rows).unwrap();

    assert_eq!(
        store.meeting_replacement("old").unwrap().as_deref(),
        Some("request")
    );
    assert_eq!(
        store.meeting_replacement("update").unwrap(),
        None,
        "the newest stays current"
    );
    assert_eq!(
        store.meeting_replacement("other-occ").unwrap(),
        None,
        "another occurrence"
    );
    assert_eq!(
        store.meeting_replacement("other-meeting").unwrap(),
        None,
        "another meeting"
    );
    assert_eq!(
        store.meeting_replacement("no-identity-1").unwrap(),
        None,
        "never guessed by subject"
    );
    assert_eq!(store.meeting_replacement("no-identity-2").unwrap(), None);
    assert_eq!(
        store.meeting_replacement("reply-target").unwrap(),
        None,
        "a reply is not a replacement"
    );
    assert_eq!(store.meeting_replacement("missing").unwrap(), None);
}

#[test]
fn the_organizers_counters_decide_before_arrival_order_and_a_cancellation_replaces() {
    let (_directory, store) = temp_store();
    store
        .upsert_items(&[
            meeting_row(
                "newer-first",
                "request",
                Some("uid:a"),
                Some(4),
                Some(400),
                10,
            ),
            meeting_row(
                "older-later",
                "request",
                Some("uid:a"),
                Some(3),
                Some(300),
                30,
            ),
            meeting_row("req", "request", Some("uid:z"), Some(0), Some(1), 10),
            meeting_row(
                "cancel",
                "cancellation",
                Some("uid:z"),
                Some(1),
                Some(2),
                20,
            ),
            meeting_row("copy-1", "request", Some("uid:t"), Some(2), Some(5), 10),
            meeting_row("copy-2", "request", Some("uid:t"), Some(2), Some(5), 11),
        ])
        .unwrap();
    assert_eq!(
        store.meeting_replacement("older-later").unwrap().as_deref(),
        Some("request")
    );
    assert_eq!(store.meeting_replacement("newer-first").unwrap(), None);
    assert_eq!(
        store.meeting_replacement("req").unwrap().as_deref(),
        Some("cancellation")
    );
    assert_eq!(store.meeting_replacement("cancel").unwrap(), None);
    assert_eq!(
        store.meeting_replacement("copy-1").unwrap().as_deref(),
        Some("request")
    );
    assert_eq!(
        store.meeting_replacement("copy-2").unwrap(),
        None,
        "exactly one copy stays current"
    );
}

#[test]
fn a_deleted_or_draft_message_does_not_replace_a_request() {
    let (_directory, store) = temp_store();
    let mut draft = meeting_row("draft", "request", Some("uid:a"), Some(5), Some(500), 50);
    draft.is_draft = true;
    store
        .upsert_items(&[
            meeting_row("old", "request", Some("uid:a"), Some(0), Some(1), 10),
            draft,
        ])
        .unwrap();
    assert_eq!(store.meeting_replacement("old").unwrap(), None);
    store
        .upsert_item(&meeting_row(
            "update",
            "request",
            Some("uid:a"),
            Some(1),
            Some(2),
            20,
        ))
        .unwrap();
    assert!(store.meeting_replacement("old").unwrap().is_some());
    store.delete_item("update").unwrap();
    assert_eq!(
        store.meeting_replacement("old").unwrap(),
        None,
        "a deleted update no longer replaces it"
    );
}

#[test]
fn meeting_identity_survives_a_later_read_that_lacks_it() {
    let (_directory, store) = temp_store();
    store
        .upsert_item(&meeting_row(
            "m",
            "request",
            Some("uid:a"),
            Some(2),
            Some(7),
            10,
        ))
        .unwrap();
    // A read from a server that omitted the identity must not erase it.
    let mut bare = meeting_row("m", "request", None, None, None, 10);
    bare.change_key = Some("k2".to_string());
    store.upsert_item(&bare).unwrap();
    let kept = store.get_item("m").unwrap().unwrap().meeting.unwrap();
    assert_eq!(kept.key.as_deref(), Some("uid:a"));
    assert_eq!((kept.sequence, kept.stamp), (Some(2), Some(7)));
    assert!(store.get_item("plain-missing").unwrap().is_none());
    store
        .upsert_item(&item("plain", "inbox", "Lunch", 5))
        .unwrap();
    assert!(store.get_item("plain").unwrap().unwrap().meeting.is_none());
}

#[test]
fn new_items_reports_inbox_and_sent_arrivals_but_not_first_sync_or_drafts() {
    let store = Store::open_in_memory(&key()).unwrap();
    let mut sent = item("s1", "sent", "Reply", 2);
    sent.sender = Some(participant("Me", "me@example.test"));
    let inbox = item("i1", "inbox", "Hello", 3);
    let mut draft = item("d1", "inbox", "Draft", 4);
    draft.is_draft = true;
    let mut other = item("o1", "archive", "Archived", 5);
    other.is_draft = false;
    let make = |expected: Option<&str>, next: &str, rows: Vec<ItemRecord>| SyncBatch {
        scope: SyncScope::folder("inbox"),
        expected_state: expected.map(str::to_owned),
        next_state: next.to_owned(),
        changes: rows
            .into_iter()
            .map(|item| SyncChange::ItemUpserted {
                item: Box::new(item),
            })
            .collect(),
        report_new_unread: false,
        report_new_items_in: vec!["inbox".into(), "sent".into()],
    };
    let first = store
        .apply_sync_batch(&make(None, "s1", vec![inbox.clone(), sent.clone()]))
        .unwrap();
    assert!(
        first.new_items.is_empty(),
        "first sync must not report new items"
    );
    let later = store
        .apply_sync_batch(&make(
            Some("s1"),
            "s2",
            vec![
                ItemRecord {
                    id: "i2".into(),
                    received_at: Some(10),
                    is_read: true,
                    ..inbox.clone()
                },
                ItemRecord {
                    id: "s2".into(),
                    received_at: Some(11),
                    is_read: true,
                    ..sent.clone()
                },
                draft.clone(),
                other.clone(),
            ],
        ))
        .unwrap();
    let ids: Vec<&str> = later
        .new_items
        .iter()
        .map(|item| item.item_id.as_str())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(
        ids.contains(&"i2") && ids.contains(&"s2"),
        "read Inbox and Sent items count"
    );
    assert!(!ids.contains(&"d1") && !ids.contains(&"o1"));
}

#[test]
fn category_meta_and_item_categories_work_with_persian_names() {
    let store = Store::open_in_memory(&key()).unwrap();
    let mut mail = item("m1", "inbox", "Subject", 1);
    mail.categories = vec!["Finance".into(), "پروژه".into()];
    store.upsert_item(&mail).unwrap();
    let counts = store.category_item_counts().unwrap();
    assert!(
        counts
            .iter()
            .any(|(key, count)| key == "finance" && *count == 1)
    );
    assert!(
        counts
            .iter()
            .any(|(key, count)| key == "پروژه" && *count == 1)
    );
    let raw = store.raw_category_counts().unwrap();
    assert!(
        raw.iter()
            .any(|(name, count)| name == "پروژه" && *count == 1)
    );
    let meta = mail_agent_store::CategoryMeta {
        name_key: String::new(),
        name: "Finance".into(),
        description: "Invoices".into(),
        ai_enabled: false,
        color: Some("blue".into()),
        created_at: 1,
        updated_at: 1,
    };
    store.upsert_category_meta(&meta).unwrap();
    let loaded = store.get_category_meta("finance").unwrap().unwrap();
    assert_eq!(loaded.description, "Invoices");
    assert!(!loaded.ai_enabled);
    assert!(store.delete_category_meta("Finance").unwrap());
}

#[test]
fn triage_results_queue_feedback_usage_and_clear_round_trip() {
    let store = Store::open_in_memory(&key()).unwrap();
    let record = mail_agent_store::TriageResultRecord {
        conversation_id: "c1".into(),
        fingerprint: "fp".into(),
        prompt_version: 1,
        covered_through: 100,
        view: "needs-reply".into(),
        user_view: None,
        reason: "asks a question".into(),
        summary: "Summary".into(),
        summary_state: "present".into(),
        action_needed: Some("Reply".into()),
        categories: vec![mail_agent_store::TriageCategoryEntry {
            name: "Finance".into(),
            state: "suggested".into(),
        }],
        actions: vec![mail_agent_store::TriageActionEntry {
            id: "a1".into(),
            kind: "draft_reply".into(),
            hint: None,
        }],
        last_from_me: false,
        my_last_sent_at: None,
        done_at: None,
        status: "ready".into(),
        error_kind: None,
        provider: Some("local".into()),
        model: Some("small".into()),
        input_tokens: Some(10),
        output_tokens: Some(20),
        cost_micros: Some(0),
        updated_at: 1,
    };
    store.put_triage_result(&record).unwrap();
    let loaded = store.get_triage_result("c1").unwrap().unwrap();
    assert_eq!(loaded.summary, "Summary");
    assert_eq!(loaded.categories[0].name, "Finance");
    assert_eq!(loaded.actions[0].kind, "draft_reply");
    assert_eq!(
        store.triage_view_counts().unwrap(),
        vec![("needs-reply".to_owned(), 1)]
    );
    assert!(
        store
            .set_triage_user_view("c1", Some("done"), 2)
            .unwrap()
            .unwrap()
            .user_view
            .as_deref()
            == Some("done")
    );
    assert_eq!(
        store.triage_view_counts().unwrap(),
        vec![("done".to_owned(), 1)]
    );
    assert!(
        store
            .set_triage_done("c1", true, 3)
            .unwrap()
            .unwrap()
            .done_at
            == Some(3)
    );
    assert!(store.triage_view_counts().unwrap().is_empty());

    for index in 0..3 {
        store
            .enqueue_triage(&mail_agent_store::TriageQueueEntry {
                conversation_id: format!("q{index}"),
                reason: if index == 0 {
                    "arrival".into()
                } else {
                    "backfill".into()
                },
                enqueued_at: index as i64,
                not_before: 0,
                attempts: 0,
                force_summary: false,
            })
            .unwrap();
    }
    store
        .enqueue_triage(&mail_agent_store::TriageQueueEntry {
            conversation_id: "q2".into(),
            reason: "user".into(),
            enqueued_at: 10,
            not_before: 0,
            attempts: 0,
            force_summary: true,
        })
        .unwrap();
    let next = store.next_due_triage(10).unwrap().unwrap();
    assert_eq!(next.conversation_id, "q2");
    assert_eq!(next.reason, "user");
    assert!(next.force_summary);
    assert_eq!(store.triage_queue_len().unwrap(), 3);

    store
        .insert_triage_feedback(&mail_agent_store::NewTriageFeedback {
            conversation_id: "c1".into(),
            kind: "view".into(),
            from_value: Some("fyi".into()),
            to_value: Some("done".into()),
            sender_domain: Some("example.test".into()),
            subject_hint: Some("Invoice".into()),
            at: 5,
        })
        .unwrap();
    assert_eq!(store.recent_triage_feedback(6).unwrap().len(), 1);
    assert_eq!(
        store.triage_feedback_for_conversation("c1").unwrap().len(),
        1
    );

    store
        .record_triage_usage("2026-12-19", false, 11, 22, 33)
        .unwrap();
    store
        .record_triage_usage("2026-12-19", true, 1, 2, 3)
        .unwrap();
    let usage = store.triage_usage_for_day("2026-12-19").unwrap();
    assert_eq!(usage.calls, 2);
    assert_eq!(usage.failures, 1);
    assert_eq!(usage.input_tokens, 12);
    assert_eq!(usage.output_tokens, 24);
    assert_eq!(usage.cost_micros, 36);

    assert_eq!(store.clear_triage_results().unwrap(), 1);
    assert!(store.get_triage_result("c1").unwrap().is_none());
    assert_eq!(store.triage_queue_len().unwrap(), 0);
}

#[test]
fn remove_local_data_deletes_triage_summaries_and_categories() {
    let store = Store::open_in_memory(&key()).unwrap();
    store
        .put_triage_result(&mail_agent_store::TriageResultRecord {
            conversation_id: "c1".into(),
            fingerprint: "fp".into(),
            prompt_version: 1,
            covered_through: 1,
            view: "fyi".into(),
            user_view: None,
            reason: String::new(),
            summary: "SECRET-SUMMARY".into(),
            summary_state: "present".into(),
            action_needed: None,
            categories: vec![],
            actions: vec![],
            last_from_me: false,
            my_last_sent_at: None,
            done_at: None,
            status: "ready".into(),
            error_kind: None,
            provider: None,
            model: None,
            input_tokens: None,
            output_tokens: None,
            cost_micros: None,
            updated_at: 1,
        })
        .unwrap();
    let mut mail = item("m1", "inbox", "Subject", 1);
    mail.categories = vec!["Finance".into()];
    store.upsert_item(&mail).unwrap();
    store.remove_local_data().unwrap();
    assert!(store.list_triage_results().unwrap().is_empty());
    assert!(store.list_category_meta().unwrap().is_empty());
    assert!(
        store
            .list_items_in_folder("inbox", 10, 0)
            .unwrap()
            .is_empty()
    );
}
