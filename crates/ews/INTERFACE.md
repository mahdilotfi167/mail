# `mail-agent-ews` — low-level client interface (for wiring)

Status: **draft for lead wiring**. This file is intentionally in the crate so it
can be reviewed before the root workspace is created. The crate is standalone
(`cargo test --manifest-path crates/ews/Cargo.toml`) and does not edit the
repository root.

## Boundary

`mail-agent-ews` owns SOAP envelopes, EWS request/response types, credentials,
HTTP/NTLM/Basic transport, error mapping and the two sync operations. It does
**not** own the local store, sync policy, throttling queues, UI or agent tools.

The public API is deliberately typed and operation-oriented. Callers never build
XML or parse `ResponseClass`/`ResponseCode` themselves.

```rust
use mail_agent_ews::{
    Auth, EwsClient, EwsClientConfig, ExchangeVersion, FolderRef, FindItemsOptions,
    NewMessage, SaveMode, ItemId, ChangeKey, MailError,
};

let mut client = EwsClient::new(EwsClientConfig {
    endpoint: "https://exchange.example/EWS/Exchange.asmx".parse()?,
    auth: Auth::ntlm("DOMAIN\\user", password), // or Auth::basic(...)
    exchange_version: ExchangeVersion::Exchange2016,
    ..EwsClientConfig::default()
})?;

let inbox = client.get_folder(FolderRef::distinguished("inbox")).await?;
let page = client
    .find_items(FolderRef::id(&inbox.id), FindItemsOptions::new().page(0, 50))
    .await?;
let full = client.get_items(&page.item_ids(), Default::default()).await?;

let mut state = None;
loop {
    let delta = client.sync_folder_items(FolderRef::id(&inbox.id), state.as_deref()).await?;
    state = Some(delta.sync_state);
    // upsert delta.items, remove delta.deleted_ids
    if !delta.includes_last_item_in_range { break; }
}
```

### Reads

```rust
async fn get_folder(&mut self, folder: FolderRef<'_>) -> Result<Folder, MailError>;
async fn find_folders(&mut self, parent: FolderRef<'_>, traversal: Traversal) -> Result<Vec<Folder>, MailError>;
async fn find_items(&mut self, folder: FolderRef<'_>, options: FindItemsOptions) -> Result<FindItemsResult, MailError>;
async fn get_item(&mut self, id: &ItemId, shape: ItemShape) -> Result<Option<Item>, MailError>;
async fn get_items(&mut self, ids: &[ItemId], shape: ItemShape) -> Result<Vec<Item>, MailError>;
async fn get_attachment(&mut self, id: &AttachmentId) -> Result<Attachment, MailError>;
async fn resolve_names(&mut self, query: &str) -> Result<Vec<Mailbox>, MailError>;
```

### Sync

```rust
async fn sync_folder_hierarchy(&mut self, state: Option<&str>)
    -> Result<SyncHierarchyResult, MailError>;
async fn sync_folder_items(&mut self, folder: FolderRef<'_>, state: Option<&str>)
    -> Result<SyncItemsResult, MailError>;
```

`SyncItemsResult` contains `sync_state`, `items`, `deleted_ids`,
`includes_last_item_in_range` and `read_flag_changes`. A caller must persist
each page's `sync_state` only after applying that page.

### Writes

Every write is **one HTTP attempt**. `MailError::retryable()` exists for the
caller, but this crate never retries a write automatically after an ambiguous
failure. A successful write returns the new `ChangeKey` so the store can avoid
a stale-key conflict.

```rust
async fn create_message(&mut self, message: NewMessage, mode: SaveMode)
    -> Result<CreatedItem, MailError>;
async fn create_calendar_event(&mut self, event: NewCalendarEvent)
    -> Result<CreatedItem, MailError>;
async fn create_contact(&mut self, contact: NewContact) -> Result<CreatedItem, MailError>;
async fn create_task(&mut self, task: NewTask) -> Result<CreatedItem, MailError>;

async fn update_item(&mut self, change: ItemChange) -> Result<ChangedItem, MailError>;
async fn send_item(&mut self, id: &ItemId, save_copy: bool) -> Result<(), MailError>;
async fn move_item(&mut self, id: &ItemId, destination: FolderRef<'_>)
    -> Result<MovedItem, MailError>;
async fn copy_item(&mut self, id: &ItemId, destination: FolderRef<'_>)
    -> Result<MovedItem, MailError>;
async fn delete_item(&mut self, id: &ItemId, mode: DeleteMode) -> Result<(), MailError>;

async fn reply_to_item(&mut self, id: &ItemId, reply: ReplyDraft, all: bool)
    -> Result<CreatedItem, MailError>;
async fn forward_item(&mut self, id: &ItemId, forward: ForwardDraft)
    -> Result<CreatedItem, MailError>;
async fn create_attachment(&mut self, parent: &ItemId, attachment: NewAttachment)
    -> Result<AttachmentId, MailError>;
async fn respond_to_meeting(&mut self, id: &ItemId, response: MeetingResponse)
    -> Result<(), MailError>;

async fn create_folder(&mut self, parent: FolderRef<'_>, name: &str)
    -> Result<Folder, MailError>;
async fn update_folder(&mut self, id: &FolderId, name: Option<&str>)
    -> Result<Folder, MailError>;
async fn move_folder(&mut self, id: &FolderId, destination: FolderRef<'_>)
    -> Result<Folder, MailError>;
```

For composer wiring, `ItemChange` recipient semantics are explicit:

- `to`/`cc`/`bcc = None` leaves that field unchanged.
- `Some(vec![])` clears the field (empty `*Recipients` element).
- `Some(non_empty)` replaces the entire list, not append.
- A supplied stale `change_key` fails with `ErrorIrresolvableConflict`; the
  caller must re-read and reapply the intended composer change.

### Calendar slice (D4)

`Item` exposes calendar fields parsed from `CalendarItem` responses:

```rust
pub struct Item {
    // ...
    pub start: Option<String>,
    pub end: Option<String>,
    pub is_all_day: Option<bool>,
    pub location: Option<String>,
    pub reminder_minutes: Option<u32>,
    pub required_attendees: Vec<Mailbox>,
    pub optional_attendees: Vec<Mailbox>,
}
```

`ItemChange` calendar updates use the same `Option` convention (`None` =
unchanged, `Some(vec![])` clears attendees):

```rust
let mut change = ItemChange::new(ItemKind::CalendarItem, event_id);
change.start = Some("2026-12-22T10:00:00Z".to_owned());
change.end = Some("2026-12-22T11:00:00Z".to_owned());
change.is_all_day = Some(false);
change.location = Some("Room 2".to_owned());
change.reminder_minutes = Some(15); // emits ReminderIsSet + minutes
change.required_attendees = Some(vec![Mailbox::new("sara@example.test")]);
change.optional_attendees = Some(Vec::new()); // clear
client.update_item(change).await?;
```

Bounded calendar list uses a `CalendarView` in `FindItemsOptions` (emitted
instead of `IndexedPageItemView`):

```rust
let page = client.find_items(
    FolderRef::distinguished("calendar"),
    FindItemsOptions::new().calendar_view(CalendarView::new(
        "2026-12-22T00:00:00Z",
        "2026-12-23T00:00:00Z",
        50,
    )),
).await?;
```

The mock returns `CalendarItem`s overlapping the half-open `[start, end)`
interval and hides `SoftDelete` items from normal `FindItem`/`GetItem`.

### Settings (D4 settings surface)

```rust
async fn get_oof_settings(&mut self) -> Result<OofSettings, MailError>;
async fn set_oof_settings(&mut self, settings: &OofSettings) -> Result<(), MailError>;
async fn get_inbox_rules(&mut self) -> Result<Vec<InboxRule>, MailError>;
async fn update_inbox_rules(&mut self, operations: &[InboxRuleOperation]) -> Result<(), MailError>;
async fn get_user_configuration(&mut self, name: UserConfigurationName<'_>)
    -> Result<UserConfiguration, MailError>;
async fn get_rooms(&mut self) -> Result<Vec<Room>, MailError>;
async fn get_room_lists(&mut self) -> Result<Vec<RoomList>, MailError>;
```

## Error contract

`MailError` variants carry the EWS `ResponseCode`, optional `MessageText`,
`BackOffMilliseconds` for `ErrorServerBusy`, HTTP status classification, and a
`WriteDisposition` hint:

```rust
match client.send_item(&id, true).await {
    Err(e) if e.may_have_succeeded() => { /* do not retry blindly; reconcile via sync */ }
    Err(e) => return Err(e),
    Ok(()) => { /* mark outbox row sent */ }
}
```

HTTP 401/403/440, SOAP faults, malformed XML, oversized responses and
`ResponseClass="Error"` are all `MailError`; callers never see raw XML.

## Mock compatibility

`tools/mock-exchange` implements this same SOAP surface over Basic and NTLM,
with stateful folders/items, change keys, sync state, conflicts, throttling and
session expiry. Its library (`mock_exchange`) is a dev-dependency of this crate,
so the end-to-end tests start the real axum server in-process.
