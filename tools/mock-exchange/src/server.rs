//! Axum server and EWS operation dispatch for the synthetic mock.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use futures_util::stream;
use roxmltree::{Document, Node};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::sync::{broadcast, oneshot};
use url::Url;

use crate::model::{CategoryRecord, ItemRecord, JournalKind, Mailbox, ModelError};
use crate::ntlm;
use crate::soap;

#[derive(Debug, Clone)]
pub enum AuthMode {
    None,
    Basic { username: String, password: String },
    Ntlm { user: String, password: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seed {
    Synthetic,
    Empty,
}

#[derive(Debug, Clone)]
pub struct MockConfig {
    pub listen: String,
    pub auth: AuthMode,
    pub seed: Seed,
}

impl Default for MockConfig {
    fn default() -> Self {
        Self {
            listen: "127.0.0.1:0".to_owned(),
            auth: AuthMode::Basic {
                username: "mock".to_owned(),
                password: "mock".to_owned(),
            },
            seed: Seed::Synthetic,
        }
    }
}

impl MockConfig {
    pub fn basic(username: impl Into<String>, password: impl Into<String>) -> Self {
        Self {
            auth: AuthMode::Basic {
                username: username.into(),
                password: password.into(),
            },
            ..Self::default()
        }
    }

    pub fn ntlm(user: impl Into<String>, password: impl Into<String>) -> Self {
        Self {
            auth: AuthMode::Ntlm {
                user: user.into(),
                password: password.into(),
            },
            ..Self::default()
        }
    }
}

struct Inner {
    mailbox: Mutex<Mailbox>,
    ntlm: Mutex<HashMap<SocketAddr, ntlm::Connection>>,
    auth: AuthMode,
    stats: Mutex<Stats>,
    behavior: Mutex<Behavior>,
    requests: AtomicU64,
    subscriptions: Mutex<HashMap<String, Subscription>>,
    events: broadcast::Sender<MockStreamEvent>,
    next_subscription: AtomicU64,
}

#[derive(Debug, Clone)]
struct Subscription {
    folder: String,
}

#[derive(Debug, Clone)]
struct MockStreamEvent {
    folder: String,
    item_id: String,
}

#[derive(Default)]
struct Stats {
    requests: u64,
    write_attempts: u64,
    auth_failures: u64,
}

#[derive(Default)]
struct Behavior {
    fail_next_writes: usize,
    expire_after: Option<u64>,
    expired_once: bool,
    delay_sync_items: Option<(usize, u64)>,
    sync_items_started: u64,
    stream_heartbeat_ms: u64,
    stream_timeout_ms: u64,
    reject_subscribe: Option<String>,
    drop_stream_after: Option<usize>,
    send_omits_item_id: bool,
    refuse_meeting_identity: bool,
    identity_refusals: u64,
}

#[derive(Clone)]
pub struct MockExchange {
    inner: Arc<Inner>,
}

impl MockExchange {
    pub fn new(config: MockConfig) -> Self {
        let mailbox = match config.seed {
            Seed::Synthetic => Mailbox::seeded(),
            Seed::Empty => Mailbox::empty(),
        };
        Self::with_mailbox(config.auth, mailbox)
    }

    fn with_mailbox(auth: AuthMode, mailbox: Mailbox) -> Self {
        let (events, _) = broadcast::channel(128);
        Self {
            inner: Arc::new(Inner {
                mailbox: Mutex::new(mailbox),
                ntlm: Mutex::new(HashMap::new()),
                auth,
                stats: Mutex::new(Stats::default()),
                behavior: Mutex::new(Behavior::default()),
                requests: AtomicU64::new(0),
                subscriptions: Mutex::new(HashMap::new()),
                events,
                next_subscription: AtomicU64::new(1),
            }),
        }
    }

    pub fn requests(&self) -> u64 {
        self.inner.requests.load(Ordering::SeqCst)
    }

    pub fn write_attempts(&self) -> u64 {
        self.inner.stats.lock().expect("mock stats").write_attempts
    }

    pub fn auth_failures(&self) -> u64 {
        self.inner.stats.lock().expect("mock stats").auth_failures
    }

    pub fn fail_next_writes(&self, count: usize) {
        self.inner
            .behavior
            .lock()
            .expect("mock behavior")
            .fail_next_writes = count;
    }

    /// Answer a message sent with `CreateItem` (`SendAndSaveCopy` or `SendOnly`)
    /// the way Exchange does: success with an empty `Items`, no item id. Off by
    /// default so existing tests that read the id of a sent message still work.
    pub fn send_omits_item_id(&self, omit: bool) {
        self.inner
            .behavior
            .lock()
            .expect("mock behavior")
            .send_omits_item_id = omit;
    }

    /// Behave like a server that rejects `calendar:UID` and its siblings in an
    /// item shape with a schema fault, so a client has to read without them.
    pub fn refuse_meeting_identity(&self, refuse: bool) {
        self.inner
            .behavior
            .lock()
            .expect("mock behavior")
            .refuse_meeting_identity = refuse;
    }

    /// How many reads were refused for asking for the meeting identity.
    pub fn identity_refusals(&self) -> u64 {
        self.inner
            .behavior
            .lock()
            .expect("mock behavior")
            .identity_refusals
    }

    /// Hold the next `SyncFolderItems` responses for `millis` each. Tests use it
    /// to keep a sync in flight while asserting that reads do not block.
    pub fn delay_sync_items(&self, count: usize, millis: u64) {
        self.inner
            .behavior
            .lock()
            .expect("mock behavior")
            .delay_sync_items = Some((count, millis));
    }

    /// How many `SyncFolderItems` requests have reached the mock.
    pub fn sync_items_started(&self) -> u64 {
        self.inner
            .behavior
            .lock()
            .expect("mock behavior")
            .sync_items_started
    }

    pub fn expire_session_after(&self, requests: u64) {
        self.inner
            .behavior
            .lock()
            .expect("mock behavior")
            .expire_after = Some(requests);
    }

    /// A snapshot for tests and local inspection. The server keeps the real
    /// state; this clone is safe to read.
    pub fn mailbox(&self) -> Mailbox {
        self.inner.mailbox.lock().expect("mock mailbox").clone()
    }

    /// Deliver a new unread message to `folder`, as if it arrived from outside.
    /// Returns the new item id. Use it to test that a resync picks up mail that
    /// reached the server after the client connected.
    pub fn deliver_message(&self, folder: &str, subject: &str, received_at: &str) -> String {
        let mut mailbox = self.inner.mailbox.lock().expect("mock mailbox");
        let item = mailbox.new_item_record(
            "Message",
            folder,
            subject,
            "<p>Delivered after connect.</p>",
            "HTML",
            Some("Late Sender".to_owned()),
            "late@example.test",
            false,
            received_at,
        );
        let id = item.id.clone();
        mailbox.add_item(item);
        let _ = self.inner.events.send(MockStreamEvent {
            folder: folder.to_owned(),
            item_id: id.clone(),
        });
        id
    }

    /// Deliver a new unread meeting invitation, which the sync feed sends as a
    /// `MeetingRequest` element rather than a `Message`. Returns the item id.
    pub fn deliver_meeting_request(
        &self,
        folder: &str,
        subject: &str,
        received_at: &str,
    ) -> String {
        let mut mailbox = self.inner.mailbox.lock().expect("mock mailbox");
        let mut item = mailbox.new_item_record(
            "Message",
            folder,
            subject,
            "<p>You are invited.</p>",
            "HTML",
            Some("Organizer".to_owned()),
            "organizer@example.test",
            false,
            received_at,
        );
        item.item_class = "IPM.Schedule.Meeting.Request".to_owned();
        item.start = Some("2026-12-17T09:00:00Z".to_owned());
        item.end = Some("2026-12-17T10:30:00Z".to_owned());
        item.location = Some("Room 4".to_owned());
        item.required_attendees = vec![
            (
                Some("Organizer".to_owned()),
                "organizer@example.test".to_owned(),
            ),
            (Some("Me".to_owned()), "me@example.test".to_owned()),
        ];
        item.optional_attendees = vec![(None, "optional@example.test".to_owned())];
        item.meeting_response = Some("NoResponseReceived".to_owned());
        item.meeting_time_zone = Some("(UTC+03:30) Tehran".to_owned());
        let id = item.id.clone();
        mailbox.add_item(item);
        let _ = self.inner.events.send(MockStreamEvent {
            folder: folder.to_owned(),
            item_id: id.clone(),
        });
        id
    }

    /// Change what the invitation says, so a test can model a request that
    /// carries a join link, a conflict, or has been replaced by a newer one.
    pub fn tune_meeting(
        &self,
        request_id: &str,
        online: bool,
        conflicts: u32,
        out_of_date: bool,
        body_html: Option<&str>,
    ) {
        let mut mailbox = self.inner.mailbox.lock().expect("mock mailbox");
        if let Some(item) = mailbox.items.get_mut(request_id) {
            item.meeting_online = online;
            item.meeting_conflicts = conflicts;
            item.meeting_out_of_date = out_of_date;
            if let Some(body) = body_html {
                item.body = body.to_owned();
            }
        }
    }

    /// The organizer sent an update: Exchange marks the earlier request out of
    /// date. That is a change to the item, so it gets a new `ChangeKey` and a
    /// journal entry and the next `SyncFolderItems` lists it as updated.
    pub fn supersede_meeting(&self, request_id: &str) {
        let mut mailbox = self.inner.mailbox.lock().expect("mock mailbox");
        let _ = mailbox.update_item(request_id, None, |item| item.meeting_out_of_date = true);
    }

    /// Name the meeting a delivered request or cancellation is about, the way
    /// Exchange does with `UID`, the occurrence and the organizer's revision.
    /// `recurrence_id` is set for one occurrence of a recurring meeting.
    /// Without this call the message carries no identity, as on a server that
    /// leaves those properties out.
    pub fn set_meeting_identity(
        &self,
        item_id: &str,
        uid: &str,
        recurrence_id: Option<&str>,
        sequence: i64,
        stamp: &str,
    ) {
        let mut mailbox = self.inner.mailbox.lock().expect("mock mailbox");
        if let Some(item) = mailbox.items.get_mut(item_id) {
            item.meeting_uid = Some(uid.to_owned());
            item.meeting_recurrence_id = recurrence_id.map(str::to_owned);
            item.meeting_calendar_item_type = Some(
                if recurrence_id.is_some() {
                    "Occurrence"
                } else {
                    "Single"
                }
                .to_owned(),
            );
            item.meeting_sequence = Some(sequence);
            item.meeting_stamp = Some(stamp.to_owned());
        }
    }

    /// Change the time a delivered request announces, as an organizer's update does.
    pub fn set_meeting_time(&self, item_id: &str, start: &str, end: &str) {
        let mut mailbox = self.inner.mailbox.lock().expect("mock mailbox");
        if let Some(item) = mailbox.items.get_mut(item_id) {
            item.start = Some(start.to_owned());
            item.end = Some(end.to_owned());
        }
    }

    /// The answers clients have sent to meeting requests, oldest first.
    pub fn meeting_answers(&self) -> Vec<crate::model::MeetingAnswer> {
        self.inner
            .mailbox
            .lock()
            .expect("mock mailbox")
            .meeting_answers
            .clone()
    }

    /// Deliver a meeting message of another class (a reply or a cancellation)
    /// into `folder`. `class` is the item class, for example
    /// `IPM.Schedule.Meeting.Canceled`. Returns the new item id.
    pub fn deliver_meeting_message(
        &self,
        folder: &str,
        class: &str,
        subject: &str,
        received_at: &str,
    ) -> String {
        let mut mailbox = self.inner.mailbox.lock().expect("mock mailbox");
        let mut item = mailbox.new_item_record(
            "Message",
            folder,
            subject,
            "<p>Meeting update.</p>",
            "HTML",
            Some("Organizer".to_owned()),
            "organizer@example.test",
            false,
            received_at,
        );
        item.item_class = class.to_owned();
        item.start = Some("2026-12-17T09:00:00Z".to_owned());
        item.end = Some("2026-12-17T10:30:00Z".to_owned());
        item.location = Some("Room 4".to_owned());
        item.meeting_response = match class {
            c if c.ends_with("Resp.Pos") => Some("Accept".to_owned()),
            c if c.ends_with("Resp.Tent") => Some("Tentative".to_owned()),
            c if c.ends_with("Resp.Neg") => Some("Decline".to_owned()),
            _ => None,
        };
        let id = item.id.clone();
        mailbox.add_item(item);
        id
    }

    /// Put a calendar entry in the same conversation as `with_item`, the way
    /// Exchange files the event that an invitation creates.
    pub fn deliver_calendar_entry_for(&self, with_item: &str, subject: &str) -> String {
        let mut mailbox = self.inner.mailbox.lock().expect("mock mailbox");
        let conversation = mailbox
            .items
            .get(with_item)
            .and_then(|item| item.conversation_id.clone());
        let mut item = mailbox.new_item_record(
            "CalendarItem",
            "calendar",
            subject,
            "",
            "Text",
            None,
            "organizer@example.test",
            false,
            "2026-12-09T10:00:00Z",
        );
        item.from = None;
        item.conversation_id = conversation;
        item.start = Some("2026-12-10T09:00:00Z".to_owned());
        item.end = Some("2026-12-10T10:00:00Z".to_owned());
        let id = item.id.clone();
        mailbox.add_item(item);
        id
    }

    pub fn stream_heartbeat(&self, millis: u64) {
        self.inner
            .behavior
            .lock()
            .expect("mock behavior")
            .stream_heartbeat_ms = millis;
    }

    pub fn stream_timeout(&self, millis: u64) {
        self.inner
            .behavior
            .lock()
            .expect("mock behavior")
            .stream_timeout_ms = millis;
    }

    pub fn reject_subscribe(&self, code: &str) {
        self.inner
            .behavior
            .lock()
            .expect("mock behavior")
            .reject_subscribe = Some(code.to_owned());
    }

    pub fn drop_stream_after_events(&self, count: usize) {
        self.inner
            .behavior
            .lock()
            .expect("mock behavior")
            .drop_stream_after = Some(count);
    }

    pub fn subscriptions(&self) -> usize {
        self.inner
            .subscriptions
            .lock()
            .expect("mock subscriptions")
            .len()
    }

    pub fn item_count(&self, folder: &str) -> usize {
        self.inner
            .mailbox
            .lock()
            .expect("mock mailbox")
            .folder_items(folder)
            .len()
    }
}

pub struct MockServer {
    endpoint: Url,
    exchange: MockExchange,
    shutdown: Option<oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
}

impl MockServer {
    pub async fn start(config: MockConfig) -> std::io::Result<Self> {
        let listener = tokio::net::TcpListener::bind(&config.listen).await?;
        Self::serve(listener, MockExchange::new(config))
    }

    /// Serve a private mailbox snapshot on loopback. Writes affect memory only.
    pub async fn start_dump(config: MockConfig, root: &std::path::Path) -> std::io::Result<Self> {
        if !config
            .listen
            .parse::<SocketAddr>()
            .is_ok_and(|addr| addr.ip().is_loopback())
        {
            return Err(std::io::Error::other(
                "dump mode requires a numeric loopback listen address",
            ));
        }
        let listener = tokio::net::TcpListener::bind(&config.listen).await?;
        let mailbox = crate::dump::load(root)?;
        Self::serve(listener, MockExchange::with_mailbox(config.auth, mailbox))
    }

    fn serve(listener: tokio::net::TcpListener, exchange: MockExchange) -> std::io::Result<Self> {
        let address = listener.local_addr()?;
        let endpoint =
            Url::parse(&format!("http://{address}/EWS/Exchange.asmx")).expect("mock endpoint URL");
        let app = Router::new()
            .route("/EWS/Exchange.asmx", post(ews_handler))
            .route("/health", get(|| async { "ok" }))
            .with_state(exchange.inner.clone());
        let (shutdown_tx, shutdown_rx) = oneshot::channel();
        let task = tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await;
        });
        Ok(Self {
            endpoint,
            exchange,
            shutdown: Some(shutdown_tx),
            task,
        })
    }

    pub fn endpoint(&self) -> &Url {
        &self.endpoint
    }

    pub fn exchange(&self) -> &MockExchange {
        &self.exchange
    }

    pub async fn shutdown(mut self) {
        if let Some(sender) = self.shutdown.take() {
            let _ = sender.send(());
        }
        let _ = self.task.await;
    }
}

async fn ews_handler(
    State(inner): State<Arc<Inner>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Some(response) = authenticate(&inner, peer, &headers) {
        return response;
    }

    let text = match std::str::from_utf8(&body) {
        Ok(text) => text,
        Err(_) => return xml_error(StatusCode::BAD_REQUEST, "Fault", "request is not UTF-8"),
    };
    let document = match Document::parse(text) {
        Ok(document) => document,
        Err(error) => {
            return xml_error(
                StatusCode::BAD_REQUEST,
                "Fault",
                &format!("invalid XML: {error}"),
            );
        }
    };
    let Some(action) = operation_name(&document) else {
        return xml_error(StatusCode::BAD_REQUEST, "Fault", "missing SOAP body");
    };
    let is_write = is_write_operation(&action);

    inner.requests.fetch_add(1, Ordering::SeqCst);
    {
        let mut stats = inner.stats.lock().expect("mock stats");
        stats.requests += 1;
        if is_write {
            stats.write_attempts += 1;
        }
    }

    if is_write {
        let mut behavior = inner.behavior.lock().expect("mock behavior");
        if behavior.fail_next_writes > 0 {
            behavior.fail_next_writes -= 1;
            drop(behavior);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                [(header::CONTENT_TYPE, "text/plain")],
                "injected write failure".to_owned(),
            )
                .into_response();
        }
    }

    match action.as_str() {
        "Subscribe" => return subscribe_response(&inner, &document),
        "Unsubscribe" => return unsubscribe_response(&inner, &document),
        "GetStreamingEvents" => return streaming_response(&inner, &document),
        _ => {}
    }

    {
        let mut behavior = inner.behavior.lock().expect("mock behavior");
        if let Some(after) = behavior.expire_after
            && !behavior.expired_once
            && inner.requests.load(Ordering::SeqCst) >= after
        {
            behavior.expired_once = true;
            drop(behavior);
            return (
                StatusCode::from_u16(440).expect("440 is a valid status"),
                [(header::CONTENT_TYPE, "text/xml")],
                "<error>session expired</error>".to_owned(),
            )
                .into_response();
        }
    }

    if action == "SyncFolderItems" {
        let delay = {
            let mut behavior = inner.behavior.lock().expect("mock behavior");
            behavior.sync_items_started += 1;
            match &mut behavior.delay_sync_items {
                Some((remaining, millis)) if *remaining > 0 => {
                    *remaining -= 1;
                    Some(*millis)
                }
                _ => None,
            }
        };
        if let Some(millis) = delay {
            tokio::time::sleep(Duration::from_millis(millis)).await;
        }
    }

    if let Some(message) = schema_violation(&action, &document) {
        return schema_fault(&message);
    }
    if matches!(action.as_str(), "SyncFolderItems" | "GetItem" | "FindItem") {
        let mut behavior = inner.behavior.lock().expect("mock behavior");
        let asks = operation_element(&document).is_some_and(|request| {
            request
                .descendants()
                .any(|node| attr(node, "FieldURI") == Some("calendar:UID"))
        });
        if behavior.refuse_meeting_identity && asks {
            behavior.identity_refusals += 1;
            drop(behavior);
            return schema_fault("The property calendar:UID is not valid for this request.");
        }
    }
    let omit_send_id = inner
        .behavior
        .lock()
        .expect("mock behavior")
        .send_omits_item_id
        && is_sent_message(&action, &document);

    let strip_identity = inner
        .behavior
        .lock()
        .expect("mock behavior")
        .refuse_meeting_identity;

    let mut mailbox = inner.mailbox.lock().expect("mock mailbox");
    match dispatch(&action, &document, &mut mailbox) {
        Ok(_) if omit_send_id => xml_ok(&soap::envelope(&action, "<m:Items/>")),
        Ok(inner_xml) if strip_identity => xml_ok(&soap::envelope(
            &action,
            &without_meeting_identity(&inner_xml),
        )),
        Ok(inner_xml) => xml_ok(&soap::envelope(&action, &inner_xml)),
        Err(error) => xml_ok(&soap::error(&action, error.code, &error.message)),
    }
}

/// What a server without the meeting identity properties leaves out.
fn without_meeting_identity(xml: &str) -> String {
    let mut out = xml.to_owned();
    for tag in [
        "UID",
        "RecurrenceId",
        "CalendarItemType",
        "AppointmentSequenceNumber",
        "DateTimeStamp",
    ] {
        let (open, close) = (format!("<t:{tag}>"), format!("</t:{tag}>"));
        while let Some(start) = out.find(&open) {
            let Some(end) = out[start..].find(&close) else {
                break;
            };
            out.replace_range(start..start + end + close.len(), "");
        }
    }
    out
}

fn operation_element<'a, 'input>(document: &'a Document<'input>) -> Option<Node<'a, 'input>> {
    let body = document.descendants().find(|node| local(*node) == "Body")?;
    body.children().find(|node| node.is_element())
}

/// `CreateItem` of a message that is sent in the same call.
fn is_sent_message(action: &str, document: &Document<'_>) -> bool {
    if action != "CreateItem" {
        return false;
    }
    let Some(request) = operation_element(document) else {
        return false;
    };
    matches!(
        attr(request, "MessageDisposition"),
        Some("SendAndSaveCopy" | "SendOnly")
    ) && find_descendant(request, "Items")
        .and_then(|items| items.children().find(|node| node.is_element()))
        .is_some_and(|item| local(item) == "Message")
}

/// Requests Exchange refuses before running them. Real EWS validates the SOAP
/// body against its schema and answers HTTP 500 with a fault, not a response
/// message; nothing is applied.
fn schema_violation(action: &str, document: &Document<'_>) -> Option<String> {
    if action != "UpdateItem" {
        return None;
    }
    let request = operation_element(document)?;
    let value = attr(request, "ConflictResolution")?;
    (!matches!(value, "NeverOverwrite" | "AutoResolve" | "AlwaysOverwrite")).then(|| {
        format!(
            "The request failed schema validation: The '{value}' value is not valid for ConflictResolution."
        )
    })
}

fn schema_fault(message: &str) -> Response {
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><s:Fault><faultcode xmlns:a="http://schemas.microsoft.com/exchange/services/2006/types">a:ErrorSchemaValidation</faultcode><faultstring xml:lang="en-US">{0}</faultstring><detail><e:ResponseCode xmlns:e="http://schemas.microsoft.com/exchange/services/2006/errors">ErrorSchemaValidation</e:ResponseCode><e:Message xmlns:e="http://schemas.microsoft.com/exchange/services/2006/errors">{0}</e:Message></detail></s:Fault></s:Body></s:Envelope>"#,
        soap::escape(message)
    );
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(header::CONTENT_TYPE, "text/xml; charset=utf-8")],
        body,
    )
        .into_response()
}

fn subscribe_response(inner: &Inner, document: &Document<'_>) -> Response {
    let rejection = inner
        .behavior
        .lock()
        .expect("mock behavior")
        .reject_subscribe
        .clone();
    if let Some(code) = rejection {
        return xml_ok(&soap::error("Subscribe", &code, "subscription rejected"));
    }
    let folder = subscription_folder(document);
    let subscription_id = format!(
        "mock-sub-{}",
        inner.next_subscription.fetch_add(1, Ordering::SeqCst)
    );
    inner
        .subscriptions
        .lock()
        .expect("mock subscriptions")
        .insert(subscription_id.clone(), Subscription { folder });
    xml_ok(&soap::envelope(
        "Subscribe",
        &format!("<t:SubscriptionId>{subscription_id}</t:SubscriptionId>"),
    ))
}

fn unsubscribe_response(inner: &Inner, document: &Document<'_>) -> Response {
    if let Some(id) = subscription_id(document) {
        inner
            .subscriptions
            .lock()
            .expect("mock subscriptions")
            .remove(&id);
    }
    xml_ok(&soap::envelope("Unsubscribe", ""))
}

fn streaming_response(inner: &Inner, document: &Document<'_>) -> Response {
    let Some(id) = subscription_id(document) else {
        return xml_ok(&soap::error(
            "GetStreamingEvents",
            "ErrorInvalidSubscription",
            "missing subscription id",
        ));
    };
    let subscribed_folder = inner
        .subscriptions
        .lock()
        .expect("mock subscriptions")
        .get(&id)
        .map(|subscription| subscription.folder.clone());
    let Some(folder) = subscribed_folder else {
        return xml_ok(&soap::error(
            "GetStreamingEvents",
            "ErrorInvalidSubscription",
            "unknown subscription",
        ));
    };
    let (heartbeat_ms, timeout_ms, drop_after) = {
        let behavior = inner.behavior.lock().expect("mock behavior");
        (
            if behavior.stream_heartbeat_ms == 0 {
                1_000
            } else {
                behavior.stream_heartbeat_ms.max(100)
            },
            if behavior.stream_timeout_ms == 0 {
                60_000
            } else {
                behavior.stream_timeout_ms.max(500)
            },
            behavior.drop_stream_after,
        )
    };

    let (sender, receiver) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(16);
    let events = inner.events.subscribe();
    tokio::spawn(async move {
        let mut events = events;
        let mut ticker = tokio::time::interval_at(
            tokio::time::Instant::now() + std::time::Duration::from_millis(heartbeat_ms),
            std::time::Duration::from_millis(heartbeat_ms),
        );
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
        let mut delivered = 0usize;
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(deadline) => {
                    let _ = send_stream_document(
                        &sender,
                        &id,
                        "<m:ConnectionStatus>Closed</m:ConnectionStatus>",
                    ).await;
                    break;
                }
                _ = ticker.tick() => {
                    if !send_stream_document(&sender, &id, status_event()).await {
                        break;
                    }
                }
                event = events.recv() => match event {
                    Ok(event) if event.folder == folder => {
                        delivered += 1;
                        if !send_stream_document(&sender, &id, &mail_events(&event)).await {
                            break;
                        }
                        if drop_after.is_some_and(|limit| delivered >= limit) {
                            break;
                        }
                    }
                    _ => {}
                },
                _ = sender.closed() => break,
            }
        }
    });

    let body = Body::from_stream(stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|item| (item, receiver))
    }));
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/xml; charset=utf-8")
        .body(body)
        .expect("streaming response")
}

async fn send_stream_document(
    sender: &tokio::sync::mpsc::Sender<Result<Bytes, std::io::Error>>,
    subscription_id: &str,
    inner: &str,
) -> bool {
    let document = soap::envelope(
        "GetStreamingEvents",
        &format!(
            "<m:Notifications><t:Notification><t:SubscriptionId>{subscription_id}</t:SubscriptionId>{inner}</t:Notification></m:Notifications>"
        ),
    );
    sender.send(Ok(Bytes::from(document))).await.is_ok()
}

fn status_event() -> &'static str {
    "<t:StatusEvent><t:Watermark>0</t:Watermark></t:StatusEvent>"
}

fn mail_events(event: &MockStreamEvent) -> String {
    let item = format!(r#"<t:ItemId Id="{}"/>"#, event.item_id);
    let folder = format!(r#"<t:ParentFolderId Id="{}"/>"#, event.folder);
    format!(
        "<t:CreatedEvent>{item}{folder}</t:CreatedEvent>\
         <t:NewMailEvent>{item}{folder}</t:NewMailEvent>\
         <t:ModifiedEvent>{item}{folder}</t:ModifiedEvent>"
    )
}

fn subscription_folder(document: &Document<'_>) -> String {
    document
        .descendants()
        .find(|node| matches!(local(*node), "DistinguishedFolderId" | "FolderId"))
        .and_then(|node| node.attribute("Id"))
        .unwrap_or("inbox")
        .to_owned()
}

fn subscription_id(document: &Document<'_>) -> Option<String> {
    document
        .descendants()
        .find(|node| local(*node) == "SubscriptionId")
        .map(|node| node.text().unwrap_or_default().trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn authenticate(inner: &Inner, peer: SocketAddr, headers: &HeaderMap) -> Option<Response> {
    match &inner.auth {
        AuthMode::None => None,
        AuthMode::Basic { username, password } => {
            let value = headers
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .and_then(parse_basic);
            match value {
                Some((user, pass)) if user == *username && pass == *password => None,
                _ => {
                    inner.stats.lock().expect("mock stats").auth_failures += 1;
                    Some(
                        (
                            StatusCode::UNAUTHORIZED,
                            [(header::WWW_AUTHENTICATE, "Basic realm=\"mock-exchange\"")],
                            "authentication required",
                        )
                            .into_response(),
                    )
                }
            }
        }
        AuthMode::Ntlm { user, password } => {
            let header = headers
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok());
            let mut connections = inner.ntlm.lock().expect("ntlm connections");
            let connection = connections.entry(peer).or_default();

            if header.is_none() {
                if connection.authenticated {
                    return None;
                }
                return Some(ntlm_unauthorized(None, inner));
            }
            let Some((kind, token)) = header.and_then(ntlm::parse_header) else {
                return Some(ntlm_unauthorized(None, inner));
            };
            match kind {
                ntlm::Kind::Negotiate => {
                    // Match IIS: even an empty negotiation POST must be framed.
                    if !headers.contains_key(header::CONTENT_LENGTH) {
                        return Some(StatusCode::LENGTH_REQUIRED.into_response());
                    }
                    match connection.challenge(&token) {
                        Ok(challenge) => Some(ntlm_unauthorized(Some(&challenge), inner)),
                        Err(_) => Some(ntlm_unauthorized(None, inner)),
                    }
                }
                ntlm::Kind::Authenticate => {
                    if connection.authenticate(&token, user, password).is_ok() {
                        None
                    } else {
                        Some(ntlm_unauthorized(None, inner))
                    }
                }
            }
        }
    }
}

fn parse_basic(value: &str) -> Option<(String, String)> {
    let encoded = value.trim().strip_prefix("Basic ")?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    let text = String::from_utf8(decoded).ok()?;
    let (user, password) = text.split_once(':')?;
    Some((user.to_owned(), password.to_owned()))
}

fn ntlm_unauthorized(challenge: Option<&[u8]>, inner: &Inner) -> Response {
    inner.stats.lock().expect("mock stats").auth_failures += 1;
    let value = challenge
        .map(ntlm::challenge_header)
        .unwrap_or_else(|| "NTLM".to_owned());
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, value.as_str())],
        "authentication required",
    )
        .into_response()
}

fn operation_name(document: &Document<'_>) -> Option<String> {
    let body = document.descendants().find(|node| local(*node) == "Body")?;
    body.children()
        .find(|node| node.is_element())
        .map(|node| local(node).to_owned())
}

fn is_write_operation(action: &str) -> bool {
    matches!(
        action,
        "CreateItem"
            | "UpdateItem"
            | "SendItem"
            | "MoveItem"
            | "CopyItem"
            | "DeleteItem"
            | "CreateAttachment"
            | "CreateFolder"
            | "UpdateFolder"
            | "MoveFolder"
            | "SetUserOofSettings"
            | "UpdateInboxRules"
    )
}

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

fn dispatch(
    action: &str,
    document: &Document<'_>,
    mailbox: &mut Mailbox,
) -> Result<String, ModelError> {
    let body = document
        .descendants()
        .find(|node| local(*node) == "Body")
        .ok_or_else(|| ModelError::invalid("missing SOAP Body"))?;
    let request = body
        .children()
        .find(|node| node.is_element())
        .ok_or_else(|| ModelError::invalid("missing operation element"))?;

    match action {
        "GetFolder" => get_folder(request, mailbox),
        "FindFolder" => find_folder(request, mailbox),
        "FindItem" => find_item(request, mailbox),
        "GetItem" => get_item(request, mailbox),
        "GetAttachment" => get_attachment(request, mailbox),
        "ResolveNames" => resolve_names(request, mailbox),
        "SyncFolderHierarchy" => sync_folder_hierarchy(request, mailbox),
        "SyncFolderItems" => sync_folder_items(request, mailbox),
        "CreateItem" => create_item(request, mailbox),
        "UpdateItem" => update_item(request, mailbox),
        "SendItem" => send_item(request, mailbox),
        "MoveItem" => move_or_copy_item(request, mailbox, false),
        "CopyItem" => move_or_copy_item(request, mailbox, true),
        "DeleteItem" => delete_item(request, mailbox),
        "CreateAttachment" => create_attachment(request, mailbox),
        "CreateFolder" => create_folder(request, mailbox),
        "UpdateFolder" => update_folder(request, mailbox),
        "MoveFolder" => move_folder(request, mailbox),
        "GetUserOofSettings" => get_oof(mailbox),
        "SetUserOofSettings" => set_oof(request, mailbox),
        "GetInboxRules" => get_inbox_rules(mailbox),
        "UpdateInboxRules" => update_inbox_rules(request, mailbox),
        "GetUserConfiguration" => get_user_configuration(request, mailbox),
        "UpdateUserConfiguration" => update_user_configuration(request, mailbox),
        "GetRooms" => get_rooms(mailbox),
        "GetRoomLists" => get_room_lists(mailbox),
        other => Err(ModelError::invalid(format!(
            "unsupported operation {other}"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Reads
// ---------------------------------------------------------------------------

fn get_folder(request: Node<'_, '_>, mailbox: &Mailbox) -> Result<String, ModelError> {
    let folder_id = resolve_context_folder(request, mailbox, &["FolderIds"])?;
    let folder = mailbox
        .folders
        .get(&folder_id)
        .ok_or_else(|| ModelError::not_found("folder"))?;
    Ok(format!(
        "<m:Folders>{}</m:Folders>",
        soap::folder_xml(folder, mailbox)
    ))
}

fn find_folder(request: Node<'_, '_>, mailbox: &Mailbox) -> Result<String, ModelError> {
    let parent = resolve_context_folder(request, mailbox, &["ParentFolderIds"])?;
    let deep = attr(request, "Traversal") == Some("Deep");
    let descendants = deep.then(|| mailbox.folder_descendants(&parent));
    let folders: Vec<String> = mailbox
        .folders
        .values()
        .filter(|folder| {
            if let Some(descendants) = &descendants {
                descendants.contains(&folder.id)
            } else {
                folder.parent_id.as_deref() == Some(parent.as_str())
            }
        })
        .map(|folder| soap::folder_xml(folder, mailbox))
        .collect();
    Ok(format!(
        r#"<m:RootFolder TotalItemsInView="{}" IndexedPagingOffset="{}" IncludesLastItemInRange="true"><m:Folders>{}</m:Folders></m:RootFolder>"#,
        folders.len(),
        folders.len(),
        folders.join("")
    ))
}

fn find_item(request: Node<'_, '_>, mailbox: &Mailbox) -> Result<String, ModelError> {
    let folder = resolve_context_folder(request, mailbox, &["ParentFolderIds"])?;
    let (offset, page_max) = page(request);
    let calendar_view = calendar_view(request);
    let max = calendar_view
        .as_ref()
        .map(|view| view.max_entries as usize)
        .unwrap_or(page_max);
    let (base_shape, body_type) = shape(request);
    let restriction = restriction(request);

    let mut items: Vec<&ItemRecord> = mailbox
        .folder_items(&folder)
        .into_iter()
        .filter(|item| item_matches(item, restriction.as_ref()))
        .filter(|item| {
            calendar_view
                .as_ref()
                .is_none_or(|view| item.kind == "CalendarItem" && overlaps(item, view))
        })
        .collect();

    if calendar_view.is_some() {
        items.sort_by(|a, b| a.start.cmp(&b.start));
    } else if let Some((field, descending)) = sort_order(request) {
        match field.as_str() {
            "item:Subject" => items.sort_by(|a, b| a.subject.cmp(&b.subject)),
            _ => items.sort_by(|a, b| a.received_at.cmp(&b.received_at)),
        }
        if descending {
            items.reverse();
        }
    } else {
        items.sort_by(|a, b| b.received_at.cmp(&a.received_at));
    }

    let total = items.len();
    let page_items: Vec<String> = items
        .into_iter()
        .skip(if calendar_view.is_some() { 0 } else { offset })
        .take(max)
        .map(|item| soap::item_xml(mailbox, item, &base_shape, &body_type))
        .collect();
    let returned = page_items.len();
    let includes_last = offset.saturating_add(returned) >= total;
    Ok(format!(
        r#"<m:RootFolder TotalItemsInView="{total}" IndexedPagingOffset="{}" IncludesLastItemInRange="{includes_last}"><m:Items>{}</m:Items></m:RootFolder>"#,
        offset.saturating_add(returned),
        page_items.join("")
    ))
}

fn get_item(request: Node<'_, '_>, mailbox: &Mailbox) -> Result<String, ModelError> {
    let (base_shape, body_type) = shape(request);
    let ids = item_ids(request, "ItemIds");
    let mut items = Vec::new();
    for id in ids {
        if let Some(item) = mailbox.items.get(&id) {
            if item.deleted {
                return Err(ModelError::not_found("item"));
            }
            items.push(soap::item_xml(mailbox, item, &base_shape, &body_type));
        } else {
            return Err(ModelError::not_found("item"));
        }
    }
    Ok(format!("<m:Items>{}</m:Items>", items.join("")))
}

fn get_attachment(request: Node<'_, '_>, mailbox: &Mailbox) -> Result<String, ModelError> {
    let ids = node_ids(request, "AttachmentIds", "AttachmentId");
    if ids.is_empty() {
        return Err(ModelError::invalid("missing AttachmentIds"));
    }
    let mut attachments = Vec::new();
    for id in ids {
        let attachment = mailbox
            .attachments
            .get(&id)
            .ok_or_else(|| ModelError::not_found("attachment"))?;
        let bytes = attachment
            .content
            .read()
            .map_err(|_| ModelError::not_found("attachment content"))?;
        attachments.push(soap::attachment_xml(attachment, Some(&bytes)));
    }
    Ok(format!(
        "<m:Attachments>{}</m:Attachments>",
        attachments.join("")
    ))
}

fn resolve_names(request: Node<'_, '_>, mailbox: &Mailbox) -> Result<String, ModelError> {
    let query = child_text(request, "UnresolvedEntry").unwrap_or_default();
    let needle = query.to_lowercase();
    let mut results = Vec::new();
    for item in mailbox.items.values() {
        if item.kind != "Contact" && item.kind != "Message" {
            continue;
        }
        let matches = item.subject.to_lowercase().contains(&needle)
            || item.from.as_ref().is_some_and(|(name, address)| {
                name.as_deref()
                    .unwrap_or_default()
                    .to_lowercase()
                    .contains(&needle)
                    || address.to_lowercase().contains(&needle)
            })
            || item.to.iter().any(|(name, address)| {
                name.as_deref()
                    .unwrap_or_default()
                    .to_lowercase()
                    .contains(&needle)
                    || address.to_lowercase().contains(&needle)
            });
        if matches {
            let (name, address) = if item.kind == "Contact" {
                (
                    item.subject.clone(),
                    item.to
                        .first()
                        .map(|(_, address)| address.clone())
                        .unwrap_or_else(|| "contact@example.test".to_owned()),
                )
            } else {
                let (name, address) = item.from.clone().unwrap_or((
                    Some(item.subject.clone()),
                    "unknown@example.test".to_owned(),
                ));
                (name.unwrap_or_else(|| address.clone()), address)
            };
            results.push(format!(
                "<m:Resolution><t:Mailbox><t:Name>{}</t:Name><t:EmailAddress>{}</t:EmailAddress><t:RoutingType>SMTP</t:RoutingType></t:Mailbox></m:Resolution>",
                soap::escape(&name),
                soap::escape(&address)
            ));
        }
    }
    Ok(format!(
        r#"<m:ResolutionSet TotalItemsInView="{}" IncludesLastItemInRange="true">{}</m:ResolutionSet>"#,
        results.len(),
        results.join("")
    ))
}

fn sync_folder_items(request: Node<'_, '_>, mailbox: &Mailbox) -> Result<String, ModelError> {
    let folder = resolve_context_folder(request, mailbox, &["SyncFolderId"])?;
    let state = child_text(request, "SyncState");
    let start = match state.as_deref() {
        Some(state) => mailbox.parse_sync_state(&folder, state)?,
        None => 0,
    };
    let (base_shape, _) = shape(request);
    let max = child_text(request, "MaxChangesReturned")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(512)
        .clamp(1, 512);
    let mut changes = Vec::new();
    let mut next = mailbox.item_journal.len();
    for (index, entry) in mailbox.item_journal.iter().enumerate().skip(start) {
        if entry.folder != folder {
            continue;
        }
        if changes.len() == max {
            next = index;
            break;
        }
        match entry.kind {
            JournalKind::Create => {
                if let Some(item) = mailbox.items.get(&entry.item_id)
                    && !item.deleted
                    && item.folder == folder
                {
                    changes.push(format!(
                        "<t:Create>{}</t:Create>",
                        soap::sync_item_xml(mailbox, item, &base_shape)
                    ));
                }
            }
            JournalKind::Update => {
                if let Some(item) = mailbox.items.get(&entry.item_id)
                    && !item.deleted
                    && item.folder == folder
                {
                    changes.push(format!(
                        "<t:Update>{}</t:Update>",
                        soap::sync_item_xml(mailbox, item, &base_shape)
                    ));
                }
            }
            JournalKind::Delete => {
                changes.push(format!(
                    r#"<t:Delete><t:ItemId Id="{}"/></t:Delete>"#,
                    soap::escape(&entry.item_id)
                ));
            }
        }
    }
    let includes_last = next == mailbox.item_journal.len();
    let next = mailbox.sync_state(&folder, next);
    Ok(format!(
        r#"<m:SyncState>{}</m:SyncState><m:IncludesLastItemInRange>{includes_last}</m:IncludesLastItemInRange><m:Changes>{}</m:Changes>"#,
        soap::escape(&next),
        changes.join("")
    ))
}

fn sync_folder_hierarchy(request: Node<'_, '_>, mailbox: &Mailbox) -> Result<String, ModelError> {
    let state = child_text(request, "SyncState");
    let change = |folder: &crate::model::FolderRecord, change: &str| {
        format!(
            "<t:{change}>{}</t:{change}>",
            soap::folder_xml(folder, mailbox)
        )
    };
    let mut changes = Vec::new();
    if let Some(state) = state.as_deref() {
        let start = mailbox.parse_hierarchy_state(state)?;
        for entry in mailbox.folder_journal.iter().skip(start) {
            if let Some(folder) = mailbox.folders.get(&entry.folder_id) {
                let kind = match entry.kind {
                    JournalKind::Create => "Create",
                    JournalKind::Update => "Update",
                    JournalKind::Delete => "Delete",
                };
                changes.push(change(folder, kind));
            }
        }
    } else {
        // A first sync is a snapshot of every current folder, not just folders
        // created through CreateFolder. Distinguished folders are seeded
        // directly and have no journal entry of their own.
        for folder in mailbox.folders.values() {
            changes.push(change(folder, "Create"));
        }
    }
    let next = mailbox.hierarchy_state(mailbox.folder_journal.len());
    Ok(format!(
        r#"<m:SyncState>{}</m:SyncState><m:IncludesLastFolderInRange>true</m:IncludesLastFolderInRange><m:Changes>{}</m:Changes>"#,
        soap::escape(&next),
        changes.join("")
    ))
}

// ---------------------------------------------------------------------------
// Writes
// ---------------------------------------------------------------------------

fn create_item(request: Node<'_, '_>, mailbox: &mut Mailbox) -> Result<String, ModelError> {
    let disposition = attr(request, "MessageDisposition").unwrap_or("SaveOnly");
    let items = child(request, "Items")
        .or_else(|| find_descendant(request, "Items"))
        .ok_or_else(|| ModelError::invalid("missing Items"))?;
    let node = items
        .children()
        .find(|node| node.is_element())
        .ok_or_else(|| ModelError::invalid("missing item element"))?;

    // An answer to a meeting request is a response object, not a new item.
    if matches!(
        local(node),
        "AcceptItem" | "TentativelyAcceptItem" | "DeclineItem"
    ) {
        return answer_meeting(node, disposition, mailbox);
    }

    let item = match local(node) {
        "Message" => create_message_item(node, disposition, mailbox)?,
        "CalendarItem" => create_calendar_item(node, mailbox)?,
        "Contact" => create_contact_item(node, mailbox)?,
        "Task" => create_task_item(node, mailbox)?,
        "ReplyToItem" | "ReplyAllToItem" | "ForwardItem" => {
            create_reply_item(node, disposition, mailbox)?
        }
        other => return Err(ModelError::invalid(format!("unsupported item {other}"))),
    };

    Ok(format!(
        "<m:Items>{}</m:Items>",
        soap::item_xml(mailbox, &item, "IdOnly", "Text")
    ))
}

/// Record an answer to a meeting request, as Exchange does: the request moves
/// out of the Inbox into Deleted Items and the organizer's copy is updated.
/// The mock keeps the answer in a log a test can read.
fn answer_meeting(
    node: Node<'_, '_>,
    disposition: &str,
    mailbox: &mut Mailbox,
) -> Result<String, ModelError> {
    let reference = find_descendant(node, "ReferenceItemId")
        .ok_or_else(|| ModelError::invalid("a meeting answer needs a ReferenceItemId"))?;
    let request_id = attr(reference, "Id")
        .ok_or_else(|| ModelError::invalid("ReferenceItemId has no Id"))?
        .to_owned();
    let element = local(node).to_owned();
    let item = mailbox
        .items
        .get(&request_id)
        .ok_or_else(|| ModelError::not_found("item"))?;
    if !item.item_class.starts_with("IPM.Schedule.Meeting.Request") {
        return Err(ModelError::invalid("the item is not a meeting request"));
    }
    if item.meeting_out_of_date {
        return Err(ModelError::invalid("the meeting request is out of date"));
    }
    let answer = match element.as_str() {
        "AcceptItem" => "Accept",
        "TentativelyAcceptItem" => "Tentative",
        _ => "Decline",
    };
    mailbox.meeting_answers.push(crate::model::MeetingAnswer {
        request_id: request_id.clone(),
        element,
        change_key: attr(reference, "ChangeKey").map(str::to_owned),
        disposition: disposition.to_owned(),
    });
    if let Some(item) = mailbox.items.get_mut(&request_id) {
        item.meeting_response = Some(answer.to_owned());
    }
    // Exchange files the answered request in Deleted Items.
    let _ = mailbox.move_item(&request_id, "deleteditems");
    Ok("<m:Items/>".to_owned())
}

fn create_message_item(
    node: Node<'_, '_>,
    disposition: &str,
    mailbox: &mut Mailbox,
) -> Result<ItemRecord, ModelError> {
    let subject = child_text(node, "Subject").unwrap_or_default();
    let (body, body_type) = body(node);
    let send = matches!(disposition, "SendAndSaveCopy" | "SendOnly");
    let folder = if send { "sentitems" } else { "drafts" };
    let now = now();
    let mut item = mailbox.new_item_record(
        "Message",
        folder,
        &subject,
        &body,
        &body_type,
        Some("Me".to_owned()),
        "me@example.test",
        send,
        &now,
    );
    item.to = mailboxes(node, "ToRecipients");
    item.cc = mailboxes(node, "CcRecipients");
    item.bcc = mailboxes(node, "BccRecipients");
    item.categories = categories(node);
    if let Some(importance) = child_text(node, "Importance") {
        item.importance = importance;
    }
    if send {
        item.sent_at = Some(now);
    }
    let item = mailbox.create_item(item);
    Ok(item)
}

fn create_calendar_item(
    node: Node<'_, '_>,
    mailbox: &mut Mailbox,
) -> Result<ItemRecord, ModelError> {
    let subject = child_text(node, "Subject").unwrap_or_default();
    let (body, body_type) = body(node);
    let now = now();
    let mut item = mailbox.new_item_record(
        "CalendarItem",
        "calendar",
        &subject,
        &body,
        &body_type,
        Some("Me".to_owned()),
        "me@example.test",
        true,
        &now,
    );
    item.start = child_text(node, "Start");
    item.end = child_text(node, "End");
    item.is_all_day = child_text(node, "IsAllDayEvent")
        .and_then(|value| parse_bool(&value))
        .unwrap_or(false);
    item.location = child_text(node, "Location");
    item.required_attendees = mailboxes(node, "RequiredAttendees");
    item.optional_attendees = mailboxes(node, "OptionalAttendees");
    item.reminder_minutes =
        child_text(node, "ReminderMinutesBeforeStart").and_then(|value| value.parse().ok());
    Ok(mailbox.create_item(item))
}

fn create_contact_item(
    node: Node<'_, '_>,
    mailbox: &mut Mailbox,
) -> Result<ItemRecord, ModelError> {
    let display = child_text(node, "DisplayName")
        .or_else(|| child_text(node, "Subject"))
        .unwrap_or_default();
    let now = now();
    let mut item = mailbox.new_item_record(
        "Contact",
        "contacts",
        &display,
        "",
        "Text",
        Some("Me".to_owned()),
        "me@example.test",
        true,
        &now,
    );
    item.item_class = "IPM.Contact".to_owned();
    if let Some(address) = find_descendant(node, "EmailAddresses")
        .and_then(|emails| find_descendant(emails, "Entry"))
        .map(|entry| entry.text().unwrap_or_default().to_owned())
    {
        item.to.push((Some(display), address));
    }
    Ok(mailbox.create_item(item))
}

fn create_task_item(node: Node<'_, '_>, mailbox: &mut Mailbox) -> Result<ItemRecord, ModelError> {
    let subject = child_text(node, "Subject").unwrap_or_default();
    let (body, body_type) = body(node);
    let now = now();
    let mut item = mailbox.new_item_record(
        "Task",
        "tasks",
        &subject,
        &body,
        &body_type,
        Some("Me".to_owned()),
        "me@example.test",
        false,
        &now,
    );
    item.item_class = "IPM.Task".to_owned();
    Ok(mailbox.create_item(item))
}

fn create_reply_item(
    node: Node<'_, '_>,
    disposition: &str,
    mailbox: &mut Mailbox,
) -> Result<ItemRecord, ModelError> {
    let reference = find_descendant(node, "ReferenceItemId")
        .and_then(|id| attr(id, "Id"))
        .ok_or_else(|| ModelError::not_found("reference item"))?;
    let original = mailbox
        .items
        .get(reference)
        .ok_or_else(|| ModelError::not_found("reference item"))?
        .clone();
    let (body, body_type) = body(node);
    let prefix = match local(node) {
        "ForwardItem" => "Fwd: ",
        _ => "Re: ",
    };
    let send = matches!(disposition, "SendAndSaveCopy" | "SendOnly");
    let folder = if send { "sentitems" } else { "drafts" };
    let now = now();
    let mut item = mailbox.new_item_record(
        "Message",
        folder,
        &format!("{prefix}{}", original.subject),
        &body,
        &body_type,
        Some("Me".to_owned()),
        "me@example.test",
        send,
        &now,
    );
    item.to = mailboxes(node, "ToRecipients");
    item.cc = mailboxes(node, "CcRecipients");
    item.conversation_id = original.conversation_id.clone();
    if send {
        item.sent_at = Some(now);
    }
    Ok(mailbox.create_item(item))
}

fn update_item(request: Node<'_, '_>, mailbox: &mut Mailbox) -> Result<String, ModelError> {
    let item_change = find_descendant(request, "ItemChange")
        .ok_or_else(|| ModelError::invalid("missing ItemChange"))?;
    let id_node =
        child(item_change, "ItemId").ok_or_else(|| ModelError::invalid("missing ItemId"))?;
    let id = attr(id_node, "Id")
        .ok_or_else(|| ModelError::invalid("missing ItemId.Id"))?
        .to_owned();
    let change_key = attr(id_node, "ChangeKey").map(str::to_owned);

    let mut subject = None;
    let mut body_value = None;
    let mut body_type = None;
    let mut to = None;
    let mut cc = None;
    let mut bcc = None;
    let mut start = None;
    let mut end = None;
    let mut is_all_day = None;
    let mut location = None;
    let mut reminder_minutes = None;
    let mut required_attendees = None;
    let mut optional_attendees = None;
    let mut is_read = None;
    let mut categories_value = None;
    let mut importance = None;

    if let Some(updates) = find_descendant(item_change, "Updates") {
        for field in updates.descendants() {
            if !matches!(local(field), "SetItemField" | "DeleteItemField") {
                continue;
            }
            let Some(field_uri) =
                find_descendant(field, "FieldURI").and_then(|n| attr(n, "FieldURI"))
            else {
                continue;
            };
            if local(field) == "DeleteItemField" {
                match field_uri {
                    "message:ToRecipients" => to = Some(Vec::new()),
                    "message:CcRecipients" => cc = Some(Vec::new()),
                    "message:BccRecipients" => bcc = Some(Vec::new()),
                    _ => return Err(ModelError::invalid("unsupported DeleteItemField")),
                }
                continue;
            }
            match field_uri {
                "item:Subject" => {
                    subject = find_descendant(field, "Subject")
                        .and_then(|n| n.text())
                        .map(str::to_owned)
                }
                "item:Body" => {
                    if let Some(node) = find_descendant(field, "Body") {
                        body_value = Some(node.text().unwrap_or_default().to_owned());
                        body_type = Some(attr(node, "BodyType").unwrap_or("Text").to_owned());
                    }
                }
                "message:IsRead" => {
                    is_read = find_descendant(field, "IsRead")
                        .and_then(|n| n.text())
                        .and_then(parse_bool);
                }
                "message:ToRecipients" => {
                    to = Some(mailboxes(field, "ToRecipients"));
                }
                "message:CcRecipients" => {
                    cc = Some(mailboxes(field, "CcRecipients"));
                }
                "message:BccRecipients" => {
                    bcc = Some(mailboxes(field, "BccRecipients"));
                }
                "calendar:Start" => {
                    start = find_descendant(field, "Start")
                        .and_then(|n| n.text())
                        .map(str::to_owned);
                }
                "calendar:End" => {
                    end = find_descendant(field, "End")
                        .and_then(|n| n.text())
                        .map(str::to_owned);
                }
                "calendar:IsAllDayEvent" => {
                    is_all_day = find_descendant(field, "IsAllDayEvent")
                        .and_then(|n| n.text())
                        .and_then(parse_bool);
                }
                "calendar:Location" => {
                    location = find_descendant(field, "Location")
                        .and_then(|n| n.text())
                        .map(str::to_owned);
                }
                "calendar:ReminderMinutesBeforeStart" => {
                    reminder_minutes = find_descendant(field, "ReminderMinutesBeforeStart")
                        .and_then(|n| n.text())
                        .and_then(|value| value.parse().ok());
                }
                "calendar:RequiredAttendees" => {
                    required_attendees = Some(mailboxes(field, "RequiredAttendees"));
                }
                "calendar:OptionalAttendees" => {
                    optional_attendees = Some(mailboxes(field, "OptionalAttendees"));
                }
                "item:Categories" => {
                    categories_value = Some(
                        find_descendant(field, "Categories")
                            .map(|container| {
                                container
                                    .descendants()
                                    .filter(|n| local(*n) == "String")
                                    .filter_map(|n| n.text().map(str::to_owned))
                                    .collect()
                            })
                            .unwrap_or_default(),
                    );
                }
                "item:Importance" => {
                    importance = find_descendant(field, "Importance")
                        .and_then(|n| n.text())
                        .map(str::to_owned)
                }
                _ => {}
            }
        }
    }

    let item = mailbox.update_item(&id, change_key.as_deref(), move |item| {
        if let Some(subject) = subject {
            item.subject = subject;
        }
        if let Some(body) = body_value {
            item.body = body;
            item.body_type = body_type.clone().unwrap_or_else(|| "Text".to_owned());
            item.body_preview = None;
            item.unique_body = None;
            item.unique_body_type = None;
        }
        if let Some(is_read) = is_read {
            item.is_read = is_read;
        }
        if let Some(recipients) = to {
            item.to = recipients;
        }
        if let Some(recipients) = cc {
            item.cc = recipients;
        }
        if let Some(recipients) = bcc {
            item.bcc = recipients;
        }
        if let Some(start) = start {
            item.start = Some(start);
        }
        if let Some(end) = end {
            item.end = Some(end);
        }
        if let Some(is_all_day) = is_all_day {
            item.is_all_day = is_all_day;
        }
        if let Some(location) = location {
            item.location = Some(location);
        }
        if let Some(minutes) = reminder_minutes {
            item.reminder_minutes = Some(minutes);
        }
        if let Some(recipients) = required_attendees {
            item.required_attendees = recipients;
        }
        if let Some(recipients) = optional_attendees {
            item.optional_attendees = recipients;
        }
        if let Some(categories) = categories_value {
            item.categories = categories;
        }
        if let Some(importance) = importance {
            item.importance = importance;
        }
    })?;
    Ok(format!(
        "<m:Items>{}</m:Items>",
        soap::item_xml(mailbox, &item, "IdOnly", "Text")
    ))
}

fn send_item(request: Node<'_, '_>, mailbox: &mut Mailbox) -> Result<String, ModelError> {
    let id = item_ids(request, "ItemIds")
        .into_iter()
        .next()
        .ok_or_else(|| ModelError::invalid("missing ItemIds"))?;
    mailbox.move_item(&id, "sentitems")?;
    let now = now();
    mailbox.update_item(&id, None, |item| {
        item.sent_at = Some(now);
        item.is_read = true;
    })?;
    Ok(String::new())
}

fn move_or_copy_item(
    request: Node<'_, '_>,
    mailbox: &mut Mailbox,
    copy: bool,
) -> Result<String, ModelError> {
    let destination = resolve_context_folder(request, mailbox, &["ToFolderId"])?;
    let ids = item_ids(request, "ItemIds");
    let mut moved = Vec::new();
    for id in ids {
        let item = if copy {
            mailbox.copy_item(&id, &destination)?
        } else {
            mailbox.move_item(&id, &destination)?
        };
        moved.push(soap::item_xml(mailbox, &item, "IdOnly", "Text"));
    }
    Ok(format!("<m:Items>{}</m:Items>", moved.join("")))
}

fn delete_item(request: Node<'_, '_>, mailbox: &mut Mailbox) -> Result<String, ModelError> {
    let mode = attr(request, "DeleteType").unwrap_or("MoveToDeletedItems");
    for id in item_ids(request, "ItemIds") {
        mailbox.delete_item(&id, mode)?;
    }
    Ok(String::new())
}

fn create_attachment(request: Node<'_, '_>, mailbox: &mut Mailbox) -> Result<String, ModelError> {
    let parent = find_descendant(request, "ParentItemId")
        .and_then(|node| attr(node, "Id"))
        .ok_or_else(|| ModelError::invalid("missing ParentItemId"))?
        .to_owned();
    let attachment = find_descendant(request, "FileAttachment")
        .ok_or_else(|| ModelError::invalid("missing FileAttachment"))?;
    let name = child_text(attachment, "Name").unwrap_or_else(|| "attachment.bin".to_owned());
    let content_type = child_text(attachment, "ContentType")
        .unwrap_or_else(|| "application/octet-stream".to_owned());
    let content = child_text(attachment, "Content")
        .and_then(|text| base64::engine::general_purpose::STANDARD.decode(text).ok())
        .unwrap_or_default();
    let is_inline = child_text(attachment, "IsInline")
        .and_then(|value| parse_bool(&value))
        .unwrap_or(false);
    let attachment = mailbox.add_attachment(&parent, &name, &content_type, content, is_inline)?;
    Ok(format!(
        "<m:Attachments>{}</m:Attachments>",
        soap::attachment_xml(&attachment, None)
    ))
}

fn create_folder(request: Node<'_, '_>, mailbox: &mut Mailbox) -> Result<String, ModelError> {
    let parent = resolve_context_folder(request, mailbox, &["ParentFolderId"])?;
    let name = find_descendant(request, "DisplayName")
        .and_then(|node| node.text())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| ModelError::invalid("missing DisplayName"))?;
    let class = find_descendant(request, "FolderClass")
        .and_then(|node| node.text())
        .map(str::to_owned)
        .unwrap_or_else(|| "IPF.Note".to_owned());
    let folder = mailbox.create_folder_record(Some(&parent), &name, &class);
    Ok(format!(
        "<m:Folders>{}</m:Folders>",
        soap::folder_xml(&folder, mailbox)
    ))
}

fn update_folder(request: Node<'_, '_>, mailbox: &mut Mailbox) -> Result<String, ModelError> {
    let id = find_descendant(request, "FolderId")
        .and_then(|node| attr(node, "Id"))
        .ok_or_else(|| ModelError::invalid("missing FolderId"))?
        .to_owned();
    let name = find_descendant(request, "DisplayName")
        .and_then(|node| node.text())
        .ok_or_else(|| ModelError::invalid("missing DisplayName"))?
        .to_owned();
    let folder = {
        let folder = mailbox
            .folders
            .get_mut(&id)
            .ok_or_else(|| ModelError::not_found("folder"))?;
        folder.display_name = name;
        folder.clone()
    };
    mailbox
        .folder_journal
        .push(crate::model::FolderJournalEntry {
            folder_id: id,
            kind: JournalKind::Update,
        });
    Ok(format!(
        "<m:Folders>{}</m:Folders>",
        soap::folder_xml(&folder, mailbox)
    ))
}

fn move_folder(request: Node<'_, '_>, mailbox: &mut Mailbox) -> Result<String, ModelError> {
    let destination = resolve_context_folder(request, mailbox, &["ToFolderId"])?;
    let id = find_descendant(request, "FolderIds")
        .and_then(|container| find_descendant(container, "FolderId"))
        .and_then(|node| attr(node, "Id"))
        .ok_or_else(|| ModelError::invalid("missing FolderIds"))?
        .to_owned();
    let folder = {
        let folder = mailbox
            .folders
            .get_mut(&id)
            .ok_or_else(|| ModelError::not_found("folder"))?;
        folder.parent_id = Some(destination);
        folder.clone()
    };
    mailbox
        .folder_journal
        .push(crate::model::FolderJournalEntry {
            folder_id: id,
            kind: JournalKind::Update,
        });
    Ok(format!(
        "<m:Folders>{}</m:Folders>",
        soap::folder_xml(&folder, mailbox)
    ))
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

fn get_oof(mailbox: &Mailbox) -> Result<String, ModelError> {
    Ok(format!(
        "<m:UserOofSettings><t:OofState>{}</t:OofState><t:ExternalAudience>{}</t:ExternalAudience><t:InternalReply><t:Message>{}</t:Message></t:InternalReply><t:ExternalReply><t:Message>{}</t:Message></t:ExternalReply></m:UserOofSettings>",
        soap::escape(&mailbox.oof.state),
        soap::escape(&mailbox.oof.external_audience),
        soap::escape(&mailbox.oof.internal_reply),
        soap::escape(&mailbox.oof.external_reply)
    ))
}

fn set_oof(request: Node<'_, '_>, mailbox: &mut Mailbox) -> Result<String, ModelError> {
    let settings = find_descendant(request, "UserOofSettings")
        .ok_or_else(|| ModelError::invalid("missing UserOofSettings"))?;
    if let Some(state) = child_text(settings, "OofState") {
        mailbox.oof.state = state;
    }
    if let Some(audience) = child_text(settings, "ExternalAudience") {
        mailbox.oof.external_audience = audience;
    }
    if let Some(reply) = find_descendant(settings, "InternalReply")
        .and_then(|node| find_descendant(node, "Message"))
        .and_then(|node| node.text())
    {
        mailbox.oof.internal_reply = reply.to_owned();
    }
    if let Some(reply) = find_descendant(settings, "ExternalReply")
        .and_then(|node| find_descendant(node, "Message"))
        .and_then(|node| node.text())
    {
        mailbox.oof.external_reply = reply.to_owned();
    }
    Ok(String::new())
}

fn get_inbox_rules(mailbox: &Mailbox) -> Result<String, ModelError> {
    let rules: Vec<String> = mailbox
        .rules
        .iter()
        .map(|rule| {
            format!(
                r#"<t:Rule><t:RuleId Id="{}"/><t:DisplayName>{}</t:DisplayName><t:Priority>{}</t:Priority><t:IsEnabled>{}</t:IsEnabled><t:Conditions><t:FromAddresses><t:Address><t:Name>{}</t:Name></t:Address></t:FromAddresses></t:Conditions><t:Actions><t:MoveToFolder><t:FolderId Id="{}"/></t:MoveToFolder><t:MarkAsRead>{}</t:MarkAsRead></t:Actions></t:Rule>"#,
                soap::escape(&rule.id),
                soap::escape(&rule.display_name),
                rule.priority,
                rule.enabled,
                soap::escape(rule.from_contains.as_deref().unwrap_or_default()),
                soap::escape(rule.move_to_folder.as_deref().unwrap_or("inbox")),
                rule.mark_as_read
            )
        })
        .collect();
    Ok(format!("<m:InboxRules>{}</m:InboxRules>", rules.join("")))
}

fn update_inbox_rules(request: Node<'_, '_>, mailbox: &mut Mailbox) -> Result<String, ModelError> {
    let operations = find_descendant(request, "Operations")
        .ok_or_else(|| ModelError::invalid("missing Operations"))?;
    for operation in operations.children().filter(|node| node.is_element()) {
        match local(operation) {
            "CreateRuleOperation" => {
                let rule =
                    child(operation, "Rule").ok_or_else(|| ModelError::invalid("missing Rule"))?;
                let display_name =
                    child_text(rule, "DisplayName").unwrap_or_else(|| "Rule".to_owned());
                let priority = child_text(rule, "Priority")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(1);
                let enabled = child_text(rule, "IsEnabled")
                    .and_then(|value| parse_bool(&value))
                    .unwrap_or(true);
                let from_contains = find_descendant(rule, "FromAddresses")
                    .and_then(|container| find_descendant(container, "Name"))
                    .and_then(|node| node.text())
                    .map(str::to_owned);
                let move_to_folder = find_descendant(rule, "MoveToFolder")
                    .and_then(|container| find_descendant(container, "FolderId"))
                    .and_then(|node| attr(node, "Id"))
                    .map(str::to_owned);
                let mark_as_read = find_descendant(rule, "MarkAsRead")
                    .and_then(|node| node.text())
                    .and_then(parse_bool)
                    .unwrap_or(false);
                let id = mailbox.allocate_rule_id();
                mailbox.rules.push(crate::model::InboxRuleRecord {
                    id,
                    display_name,
                    priority,
                    enabled,
                    from_contains,
                    move_to_folder,
                    mark_as_read,
                });
            }
            "SetRuleOperation" => {
                if let Some(rule) = child(operation, "Rule")
                    && let Some(id) =
                        find_descendant(rule, "RuleId").and_then(|node| attr(node, "Id"))
                {
                    let enabled =
                        child_text(rule, "IsEnabled").and_then(|value| parse_bool(&value));
                    if let Some(rule) = mailbox.rules.iter_mut().find(|rule| rule.id == id)
                        && let Some(enabled) = enabled
                    {
                        rule.enabled = enabled;
                    }
                }
            }
            "DeleteRuleOperation" => {
                if let Some(id) =
                    find_descendant(operation, "RuleId").and_then(|node| attr(node, "Id"))
                {
                    mailbox.rules.retain(|rule| rule.id != id);
                }
            }
            _ => {}
        }
    }
    Ok(String::new())
}

fn category_list_xml(categories: &[CategoryRecord]) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><CategoryList xmlns="http://schemas.microsoft.com/exchange/2010/08/categories">"#,
    );
    for category in categories {
        xml.push_str(&format!(
            r#"<category name="{}" color="{}" guid="{}"/>"#,
            soap::escape(&category.name),
            category.color.min(24),
            soap::escape(&category.guid)
        ));
    }
    xml.push_str("</CategoryList>");
    xml
}

fn get_user_configuration(request: Node<'_, '_>, mailbox: &Mailbox) -> Result<String, ModelError> {
    let name = find_descendant(request, "UserConfigurationName")
        .and_then(|node| attr(node, "Name"))
        .unwrap_or("CategoryList");
    let xml_data = BASE64.encode(category_list_xml(&mailbox.categories).as_bytes());
    Ok(format!(
        r#"<m:UserConfiguration><m:UserConfigurationName Name="{}"><t:FolderId Id="calendar"/></m:UserConfigurationName><m:ItemId Id="catlist-1" ChangeKey="{}"/><m:ChangeKey>{}</m:ChangeKey><m:Dictionary/><m:XmlData>{}</m:XmlData></m:UserConfiguration>"#,
        soap::escape(name),
        soap::escape(&mailbox.category_change_key),
        soap::escape(&mailbox.category_change_key),
        soap::escape(&xml_data)
    ))
}

fn update_user_configuration(
    request: Node<'_, '_>,
    mailbox: &mut Mailbox,
) -> Result<String, ModelError> {
    let name = find_descendant(request, "UserConfigurationName")
        .and_then(|node| attr(node, "Name"))
        .unwrap_or("CategoryList");
    if name != "CategoryList" {
        return Err(ModelError::not_found("user configuration"));
    }
    let change_key = find_descendant(request, "ChangeKey")
        .and_then(|node| node.text())
        .map(str::trim)
        .filter(|key| !key.is_empty());
    let xml_data = find_descendant(request, "XmlData")
        .and_then(|node| node.text())
        .ok_or_else(|| ModelError::invalid("missing XmlData"))?;
    let bytes = BASE64
        .decode(xml_data.trim())
        .map_err(|_| ModelError::invalid("XmlData is not base64"))?;
    let text = String::from_utf8(bytes).map_err(|_| ModelError::invalid("XmlData is not UTF-8"))?;
    let document =
        Document::parse(&text).map_err(|_| ModelError::invalid("invalid CategoryList XML"))?;
    let mut categories = Vec::new();
    for node in document
        .descendants()
        .filter(|node| node.is_element() && local(*node) == "category")
    {
        let category_name = attr(node, "name")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| ModelError::invalid("category has no name"))?;
        let color = attr(node, "color")
            .and_then(|value| value.trim().parse::<u8>().ok())
            .filter(|value| *value <= 24)
            .unwrap_or(0);
        let guid = attr(node, "guid").unwrap_or_default().to_owned();
        categories.push(CategoryRecord {
            name: category_name.to_owned(),
            color,
            guid,
        });
    }
    let change_key = mailbox.update_category_list(categories, change_key)?;
    Ok(format!(
        "<m:ChangeKey>{}</m:ChangeKey>",
        soap::escape(&change_key)
    ))
}

fn get_rooms(mailbox: &Mailbox) -> Result<String, ModelError> {
    let rooms: Vec<String> = mailbox
        .rooms
        .iter()
        .map(|room| {
            format!(
                "<m:Room><t:Name>{}</t:Name><t:EmailAddress>{}</t:EmailAddress></m:Room>",
                soap::escape(&room.name),
                soap::escape(&room.address)
            )
        })
        .collect();
    Ok(format!("<m:Rooms>{}</m:Rooms>", rooms.join("")))
}

fn get_room_lists(mailbox: &Mailbox) -> Result<String, ModelError> {
    let lists: Vec<String> = mailbox
        .room_lists
        .iter()
        .map(|list| {
            format!(
                "<m:RoomList><t:Name>{}</t:Name><t:EmailAddress>{}</t:EmailAddress></m:RoomList>",
                soap::escape(&list.name),
                soap::escape(&list.address)
            )
        })
        .collect();
    Ok(format!("<m:RoomLists>{}</m:RoomLists>", lists.join("")))
}

// ---------------------------------------------------------------------------
// Request helpers
// ---------------------------------------------------------------------------

fn local<'a>(node: Node<'a, 'a>) -> &'a str {
    node.tag_name().name()
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|child| child.is_element() && local(*child) == name)
}

fn find_descendant<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    if node.is_element() && local(node) == name {
        return Some(node);
    }
    for child in node.children() {
        if let Some(found) = find_descendant(child, name) {
            return Some(found);
        }
    }
    None
}

fn child_text(node: Node<'_, '_>, name: &str) -> Option<String> {
    child(node, name)
        .and_then(|node| node.text())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn attr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attribute(name)
}

fn body(node: Node<'_, '_>) -> (String, String) {
    let Some(body) = find_descendant(node, "Body") else {
        return (String::new(), "Text".to_owned());
    };
    (
        body.text().unwrap_or_default().to_owned(),
        attr(body, "BodyType").unwrap_or("Text").to_owned(),
    )
}

fn categories(node: Node<'_, '_>) -> Vec<String> {
    find_descendant(node, "Categories")
        .map(|container| {
            container
                .descendants()
                .filter(|node| local(*node) == "String")
                .filter_map(|node| node.text().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn mailboxes(node: Node<'_, '_>, container: &str) -> Vec<(Option<String>, String)> {
    let Some(container) = find_descendant(node, container) else {
        return Vec::new();
    };
    container
        .descendants()
        .filter(|node| local(*node) == "Mailbox")
        .filter_map(|mailbox| {
            let address = find_descendant(mailbox, "EmailAddress")
                .and_then(|node| node.text())
                .map(str::to_owned)?;
            let name = find_descendant(mailbox, "Name")
                .and_then(|node| node.text())
                .map(str::to_owned);
            Some((name, address))
        })
        .collect()
}

fn item_ids(node: Node<'_, '_>, container: &str) -> Vec<String> {
    node_ids(node, container, "ItemId")
}

fn node_ids(node: Node<'_, '_>, container: &str, element: &str) -> Vec<String> {
    let Some(container) = find_descendant(node, container) else {
        return Vec::new();
    };
    container
        .descendants()
        .filter(|node| local(*node) == element)
        .filter_map(|node| attr(node, "Id").map(str::to_owned))
        .collect()
}

fn resolve_context_folder(
    request: Node<'_, '_>,
    mailbox: &Mailbox,
    containers: &[&str],
) -> Result<String, ModelError> {
    for container in containers {
        let Some(node) = find_descendant(request, container) else {
            continue;
        };
        let reference = folder_reference(node);
        if let Some((kind, id)) = reference {
            return mailbox
                .resolve_folder(kind, &id)
                .ok_or_else(|| ModelError::not_found("folder"));
        }
    }
    Err(ModelError::invalid("missing folder reference"))
}

fn folder_reference(node: Node<'_, '_>) -> Option<(&'static str, String)> {
    if let Some(folder) = find_descendant(node, "DistinguishedFolderId") {
        return attr(folder, "Id").map(|id| ("DistinguishedFolderId", id.to_owned()));
    }
    if let Some(folder) = find_descendant(node, "FolderId") {
        return attr(folder, "Id").map(|id| ("FolderId", id.to_owned()));
    }
    None
}

fn page(request: Node<'_, '_>) -> (usize, usize) {
    let view = find_descendant(request, "IndexedPageItemView")
        .or_else(|| find_descendant(request, "IndexedPageFolderView"));
    let Some(view) = view else {
        return (0, 50);
    };
    (
        attr(view, "Offset")
            .and_then(|value| value.parse().ok())
            .unwrap_or(0),
        attr(view, "MaxEntriesReturned")
            .and_then(|value| value.parse().ok())
            .unwrap_or(50),
    )
}

#[derive(Debug)]
struct CalendarViewRequest {
    start: OffsetDateTime,
    end: OffsetDateTime,
    max_entries: u32,
}

fn calendar_view(request: Node<'_, '_>) -> Option<CalendarViewRequest> {
    let view = find_descendant(request, "CalendarView")?;
    Some(CalendarViewRequest {
        start: OffsetDateTime::parse(attr(view, "StartDate")?, &Rfc3339).ok()?,
        end: OffsetDateTime::parse(attr(view, "EndDate")?, &Rfc3339).ok()?,
        max_entries: attr(view, "MaxEntriesReturned")
            .and_then(|value| value.parse().ok())
            .unwrap_or(50),
    })
}

fn overlaps(item: &ItemRecord, view: &CalendarViewRequest) -> bool {
    let Some(start) = item.start.as_deref() else {
        return false;
    };
    let end = item.end.as_deref().unwrap_or(start);
    let (Ok(start), Ok(end)) = (
        OffsetDateTime::parse(start, &Rfc3339),
        OffsetDateTime::parse(end, &Rfc3339),
    ) else {
        return false;
    };
    start < view.end && end > view.start
}

fn shape(request: Node<'_, '_>) -> (String, String) {
    let shape =
        find_descendant(request, "ItemShape").or_else(|| find_descendant(request, "FolderShape"));
    let Some(shape) = shape else {
        return ("Default".to_owned(), "Text".to_owned());
    };
    let base = find_descendant(shape, "BaseShape")
        .and_then(|node| node.text())
        .unwrap_or("Default")
        .to_owned();
    let body = find_descendant(shape, "BodyType")
        .and_then(|node| node.text())
        .unwrap_or("Text")
        .to_owned();
    (base, body)
}

#[derive(Debug)]
struct Rule {
    field: String,
    value: String,
    contains: bool,
}

fn restriction(request: Node<'_, '_>) -> Option<Rule> {
    let restriction = find_descendant(request, "Restriction")?;
    if let Some(contains) = find_descendant(restriction, "Contains") {
        return Some(Rule {
            field: find_descendant(contains, "FieldURI")
                .and_then(|node| attr(node, "FieldURI"))?
                .to_owned(),
            value: find_descendant(contains, "Constant")
                .and_then(|node| attr(node, "Value"))?
                .to_owned(),
            contains: true,
        });
    }
    let equal = find_descendant(restriction, "IsEqualTo")?;
    Some(Rule {
        field: find_descendant(equal, "FieldURI")
            .and_then(|node| attr(node, "FieldURI"))?
            .to_owned(),
        value: find_descendant(equal, "Constant")
            .and_then(|node| attr(node, "Value"))?
            .to_owned(),
        contains: false,
    })
}

fn item_matches(item: &ItemRecord, rule: Option<&Rule>) -> bool {
    let Some(rule) = rule else {
        return true;
    };
    let haystack = match rule.field.as_str() {
        "item:Subject" => item.subject.clone(),
        "message:From" => item
            .from
            .as_ref()
            .map(|(name, address)| format!("{} {}", name.as_deref().unwrap_or_default(), address))
            .unwrap_or_default(),
        "item:ItemClass" => item.item_class.clone(),
        "message:IsRead" => item.is_read.to_string(),
        "item:HasAttachments" => item.has_attachments.to_string(),
        _ => return false,
    };
    if rule.contains {
        haystack.to_lowercase().contains(&rule.value.to_lowercase())
    } else {
        haystack.eq_ignore_ascii_case(&rule.value)
    }
}

fn sort_order(request: Node<'_, '_>) -> Option<(String, bool)> {
    let order = find_descendant(request, "FieldOrder")?;
    let field = find_descendant(order, "FieldURI")
        .and_then(|node| attr(node, "FieldURI"))?
        .to_owned();
    Some((field, attr(order, "Order") == Some("Descending")))
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn now() -> String {
    "2026-12-09T12:00:00Z".to_owned()
}

// ---------------------------------------------------------------------------
// HTTP response helpers
// ---------------------------------------------------------------------------

fn xml_ok(body: &str) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/xml; charset=utf-8")],
        body.to_owned(),
    )
        .into_response()
}

fn xml_error(status: StatusCode, code: &str, message: &str) -> Response {
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><s:Fault><faultcode>{}</faultcode><faultstring>{}</faultstring></s:Fault></s:Body></s:Envelope>"#,
        soap::escape(code),
        soap::escape(message)
    );
    (
        status,
        [(header::CONTENT_TYPE, "text/xml; charset=utf-8")],
        body,
    )
        .into_response()
}
