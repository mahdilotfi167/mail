//! Bridge between the app runtime and the engine-neutral agent crates.
//!
//! This module is the integration seam for Phase D3. It contains three
//! concrete adapters and the UI-contract mapping for approvals:
//!
//! 1. [`LocalMailReads`] implements
//!    [`MailReadProvider`](mail_agent::tools::MailReadProvider) over the
//!    account's local-first [`Store`]. Reads never go to Exchange. When a body
//!    is not cached, an optional [`MailBodyFetcher`] may load and persist it;
//!    without one the read fails with an explicit "not available locally"
//!    error instead of inventing body text.
//! 2. [`DraftWriteExecutor`] implements
//!    [`WriteExecutor`](mail_agent::tools::WriteExecutor) for exactly one
//!    write: creating a new plain-text draft with a consumed permit. It never
//!    sends, never edits an existing item and never retries. Every other write
//!    name is rejected with [`ToolStatus::UnsupportedTool`] and a message that
//!    says nothing changed. The actual EWS `CreateItem(SaveOnly)` lives behind
//!    [`DraftSink`], which the runtime implements around its mailbox client.
//! 3. [`DraftReviewSource`] prepares the approval sheet for the draft. A new
//!    draft has no existing resource to re-read, so its review has no change
//!    keys and [`ReviewSource::revalidate`] accepts it unchanged.
//!
//! [`pending_approvals_view`], [`decision_plan`], and
//! [`decision_result_view`] map the agent's durable
//! [`PendingApproval`] values to the desktop approval contract in
//! `apps/desktop/CONTRACT.md`, and a user decision back to the
//! [`ApprovalDecision`] that `AgentEngine::resume` expects.
//!
//! # Deliberately unsupported
//!
//! The assistant can create a draft only. Sending, editing a draft, replies,
//! forwards, attachments, calendar changes, moves, deletes, flags and
//! categories are **not** advertised as agent tools. A model that asks for one
//! anyway gets an explicit unsupported result, not a fabricated success. The
//! user-initiated write path in [`crate::writes`] remains separate and must not
//! be used for permits.
//!
//! # Wiring
//!
//! `lib.rs` declares this module and constructs the adapters:
//!
//! ```text
//! // one shared store per connected account
//! let reads = Arc::new(LocalMailReads::new(store.clone()));
//! let reviews = Arc::new(DraftReviewSource::new(Some(account_email)));
//! let writer = Arc::new(DraftWriteExecutor::new(account_id.clone(), draft_sink));
//! let gate = Arc::new(AuthorizationService::new(approvals, reviews, policy, classifier, audit, clock));
//! let tools = build_registry(scope, reads, Some(writer), gate.clone(), audit);
//! ```
//!
//! Required crate dependencies (owned by the lead, not added here):
//! `mail-agent`, `mail-agent-api`, `async-trait`, `tokio-util`.
//! [`LocalMailReads`] also needs the account's `Store` to be shared
//! (`Arc<Store>`) rather than moved into the mailbox mutex, so reads can run
//! while a run is in progress without holding the mailbox lock.

use std::collections::BTreeMap;
use std::sync::Arc;

use agent_api::{
    AccountId, ApprovalActor, ApprovalDecision, ApprovalId, ApprovalStore, AuditSink,
    ConsumedPermit, Egress, GateError, PendingApproval, PermitVerifier, Recipient, RefTable,
    Review, ReviewDraft, ReviewError, ReviewSource, RiskLevel, RunId, ThreadId, TimestampMs,
    ToolCall, ToolClass, ToolOutcome, ToolScope, ToolSpec, ToolStatus,
};
use async_trait::async_trait;
use mail_agent::ToolRegistry;
use mail_agent::tools::{
    AttachmentSummary, CalendarEventSummary, FolderSummary, MailBody, MailReadProvider,
    MailSummary, PersonSummary, ReadError, SearchHit, SearchResult, WriteExecutor,
};
use mail_agent_ews::{ItemBody, Mailbox, MessageResponseKind, NewMessage};
use mail_agent_store::{
    AttachmentRecord, FolderRecord, ItemRecord, MessageBody, SearchQuery, Store,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// The one assistant write tool this bridge enables.
pub const DRAFT_TOOL: &str = "save_draft";

/// Operation recorded in the review and checked against the permit.
pub const DRAFT_OPERATION: &str = "save_draft";
pub const EVENT_TOOL: &str = "create_event";
pub const EVENT_OPERATION: &str = "create_event";
pub const RULE_TOOL: &str = "create_inbox_rule";
pub const RULE_OPERATION: &str = "create_inbox_rule";

/// Upper bound on plain-text body characters returned to the model.
const MAX_BODY_CHARS: usize = 64 * 1024;
/// Most recent items returned by a conversation read.
const MAX_CONVERSATION_READ: usize = 20;
/// Total plain-text characters returned for one conversation read (A0.2).
const MAX_CONVERSATION_CHARS: usize = 12_000;
/// Guards a single assistant draft.
const MAX_RECIPIENTS: usize = 50;
const MAX_SUBJECT_CHARS: usize = 998;
const MAX_DRAFT_BODY_CHARS: usize = 1024 * 1024;
/// Approval sheets warn above this many affected items.
const BULK_ITEMS: u32 = 20;

// ---------------------------------------------------------------------------
// Local-first reads
// ---------------------------------------------------------------------------

/// Loads a body that is missing from the local store and persists it.
///
/// The runtime can implement this with `sync::SyncEngine::ensure_body`. It is
/// optional: without it, a read of an uncached body fails explicitly instead
/// of pretending the body is empty.
#[async_trait]
pub trait MailBodyFetcher: Send + Sync {
    async fn fetch_body(&self, item_id: &str) -> Result<Option<MessageBody>, ReadError>;
}

/// Loads live calendar events and directory people for the new read tools.
#[async_trait]
pub trait MailContextFetcher: Send + Sync {
    async fn list_calendar_events(
        &self,
        start: &str,
        end: &str,
    ) -> Result<Vec<CalendarEventSummary>, ReadError>;
    async fn find_people(&self, query: &str, limit: u32) -> Result<Vec<PersonSummary>, ReadError>;
}

/// [`MailReadProvider`] over one account's local encrypted store.
///
/// The store is shared by `Arc` so agent reads do not hold the mailbox
/// connection mutex for the whole run. All methods are bounded and sanitize
/// model-facing text. Errors are user-safe and never include SQLite details.
pub struct LocalMailReads {
    store: Arc<Store>,
    body_fetcher: Option<Arc<dyn MailBodyFetcher>>,
    context_fetcher: Option<Arc<dyn MailContextFetcher>>,
}

impl LocalMailReads {
    pub fn new(store: Arc<Store>) -> Self {
        Self {
            store,
            body_fetcher: None,
            context_fetcher: None,
        }
    }

    /// Allow on-demand body loading for items whose headers are cached.
    pub fn with_body_fetcher(mut self, fetcher: Arc<dyn MailBodyFetcher>) -> Self {
        self.body_fetcher = Some(fetcher);
        self
    }

    /// Allow live calendar and directory reads for the agent's new tools.
    pub fn with_context_fetcher(mut self, fetcher: Arc<dyn MailContextFetcher>) -> Self {
        self.context_fetcher = Some(fetcher);
        self
    }

    fn read_failed() -> ReadError {
        ReadError::Failed("the local mailbox could not be read".to_owned())
    }

    /// Resolve a folder id, a folder display name, or the Inbox default.
    ///
    /// The tool argument may be an id returned by `list_folders`, a name the
    /// model recognised, or absent. An unknown folder is an explicit error, not
    /// an empty page: returning "no messages" for the wrong folder would be a
    /// false claim about the mailbox.
    fn resolve_folder(&self, label: Option<&str>) -> Result<String, ReadError> {
        let wanted = label.map(str::trim).filter(|value| !value.is_empty());
        let folders = self.store.list_folders().map_err(|_| Self::read_failed())?;
        match wanted {
            Some(wanted) => {
                if let Some(folder) = folders.iter().find(|folder| folder.id == wanted) {
                    return Ok(folder.id.clone());
                }
                if let Some(folder) = folders
                    .iter()
                    .find(|folder| folder.display_name.eq_ignore_ascii_case(wanted))
                {
                    return Ok(folder.id.clone());
                }
                Err(ReadError::Failed(
                    "the requested folder is not available locally yet".to_owned(),
                ))
            }
            None => folders
                .iter()
                .find(|folder| folder.display_name.eq_ignore_ascii_case("inbox"))
                .map(|folder| folder.id.clone())
                .ok_or_else(|| {
                    ReadError::Failed("the Inbox folder is not available locally yet".to_owned())
                }),
        }
    }

    async fn body_for(&self, item_id: &str) -> Result<MessageBody, ReadError> {
        if let Some(body) = self
            .store
            .get_body(item_id)
            .map_err(|_| Self::read_failed())?
        {
            return Ok(body);
        }
        if let Some(fetcher) = &self.body_fetcher
            && let Some(body) = fetcher.fetch_body(item_id).await?
        {
            return Ok(body);
        }
        Err(ReadError::Failed(
            "the message body is not available locally yet; synchronize the mailbox and try \
             again"
                .to_owned(),
        ))
    }

    fn mail_body(
        &self,
        item: &ItemRecord,
        body: &MessageBody,
        attachments: &[AttachmentRecord],
        unique_only: bool,
        limit: usize,
    ) -> MailBody {
        let source = if unique_only {
            unique_body_text(body)
        } else {
            body_text(body)
        };
        let (body_text, body_truncated) = truncate_chars(source, limit.min(MAX_BODY_CHARS));
        MailBody {
            id: item.id.clone(),
            conversation_id: item.conversation_id.clone(),
            subject: mail_agent_sanitize::sanitize_text_for_model(&item.subject),
            from: sender_label(item),
            to: item
                .to
                .iter()
                .map(participant_address)
                .filter(|value| !value.is_empty())
                .collect(),
            cc: item
                .cc
                .iter()
                .map(participant_address)
                .filter(|value| !value.is_empty())
                .collect(),
            received_at_ms: item.received_at.or(item.sent_at),
            folder: Some(item.folder_id.clone()),
            body_text,
            body_truncated,
            attachments: attachments.iter().map(attachment_summary).collect(),
            change_key: item.change_key.clone(),
        }
    }
}

#[async_trait]
impl MailReadProvider for LocalMailReads {
    async fn list_folders(&self, offset: u32, limit: u32) -> Result<Vec<FolderSummary>, ReadError> {
        let folders = self.store.list_folders().map_err(|_| Self::read_failed())?;
        Ok(folders
            .iter()
            .skip(offset as usize)
            .take(limit as usize)
            .map(folder_summary)
            .collect())
    }

    async fn list_messages(
        &self,
        folder: Option<&str>,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<MailSummary>, ReadError> {
        let folder_id = self.resolve_folder(folder)?;
        let items = self
            .store
            .list_items_in_folder(&folder_id, limit, offset)
            .map_err(|_| Self::read_failed())?;
        Ok(items.iter().map(message_summary).collect())
    }

    async fn search_mail(&self, query: &str, limit: u32) -> Result<SearchResult, ReadError> {
        if query.chars().count() > 1024 {
            return Err(ReadError::Failed("the search query is too long".to_owned()));
        }
        let result = self
            .store
            .search(&SearchQuery {
                text: query.to_owned(),
                limit: limit.clamp(1, 20),
                ..SearchQuery::default()
            })
            .map_err(|_| Self::read_failed())?;

        // Group ranked item hits into conversation hits, preserving rank order.
        let mut hits: Vec<SearchHit> = Vec::new();
        let mut positions: BTreeMap<String, usize> = BTreeMap::new();
        for hit in &result.hits {
            let key = hit
                .item
                .conversation_id
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| hit.item.id.clone());
            if let Some(position) = positions.get(&key).copied() {
                hits[position].item_ids.push(hit.item.id.clone());
                continue;
            }
            positions.insert(key, hits.len());
            hits.push(SearchHit {
                conversation_id: hit.item.conversation_id.clone(),
                subject: mail_agent_sanitize::sanitize_text_for_model(&hit.item.subject),
                from: sender_label(&hit.item),
                received_at_ms: hit.item.received_at.or(hit.item.sent_at),
                item_ids: vec![hit.item.id.clone()],
                snippet: mail_agent_sanitize::sanitize_text_for_model(
                    hit.item.preview.as_deref().unwrap_or_default(),
                ),
            });
        }

        let total = u32::try_from(result.total).unwrap_or(u32::MAX);
        Ok(SearchResult {
            has_more: result.total > result.hits.len() as u64,
            total,
            hits,
        })
    }

    async fn read_message(&self, id: &str) -> Result<Option<MailBody>, ReadError> {
        let item = self
            .store
            .get_item(id)
            .map_err(|_| Self::read_failed())?
            .ok_or(ReadError::NotFound)?;
        let body = self.body_for(&item.id).await?;
        let attachments = self
            .store
            .list_attachments(&item.id)
            .map_err(|_| Self::read_failed())?;
        Ok(Some(self.mail_body(
            &item,
            &body,
            &attachments,
            false,
            MAX_BODY_CHARS,
        )))
    }

    async fn read_conversation(&self, id: &str) -> Result<Vec<MailBody>, ReadError> {
        let items = crate::mail_items_only(
            &self.store,
            self.store
                .list_conversation_items(id)
                .map_err(|_| Self::read_failed())?,
        );
        let start = items.len().saturating_sub(MAX_CONVERSATION_READ);
        let slice = &items[start..];
        let mut messages = Vec::with_capacity(slice.len());
        let mut remaining_chars = MAX_CONVERSATION_CHARS;
        let mut remaining_messages = slice.len().max(1);
        for item in slice {
            let body = self.body_for(&item.id).await?;
            let attachments = self
                .store
                .list_attachments(&item.id)
                .map_err(|_| Self::read_failed())?;
            let limit = (remaining_chars / remaining_messages.max(1)).max(400);
            let message = self.mail_body(item, &body, &attachments, true, limit);
            let used = message.body_text.chars().count();
            remaining_chars = remaining_chars.saturating_sub(used);
            remaining_messages = remaining_messages.saturating_sub(1);
            messages.push(message);
        }
        Ok(messages)
    }

    async fn list_calendar_events(
        &self,
        start: &str,
        end: &str,
    ) -> Result<Vec<CalendarEventSummary>, ReadError> {
        match &self.context_fetcher {
            Some(fetcher) => fetcher.list_calendar_events(start, end).await,
            None => Err(ReadError::Unsupported),
        }
    }

    async fn find_people(&self, query: &str, limit: u32) -> Result<Vec<PersonSummary>, ReadError> {
        match &self.context_fetcher {
            Some(fetcher) => fetcher.find_people(query, limit).await,
            None => Err(ReadError::Unsupported),
        }
    }
}

/// Unique text of a message for model context (quoted history excluded).
fn unique_body_text(body: &MessageBody) -> String {
    if let Some(unique) = body
        .unique_text
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return mail_agent_sanitize::sanitize_text_for_model(unique);
    }
    body_text(body)
}

fn folder_summary(folder: &FolderRecord) -> FolderSummary {
    FolderSummary {
        id: folder.id.clone(),
        name: mail_agent_sanitize::sanitize_text(&folder.display_name),
        parent_id: folder.parent_id.clone(),
        unread_count: count(folder.unread_count),
        total_count: count(folder.total_count),
    }
}

fn message_summary(item: &ItemRecord) -> MailSummary {
    MailSummary {
        id: item.id.clone(),
        conversation_id: item.conversation_id.clone(),
        subject: mail_agent_sanitize::sanitize_text_for_model(&item.subject),
        from: sender_label(item),
        to: item
            .to
            .iter()
            .map(participant_address)
            .filter(|value| !value.is_empty())
            .collect(),
        received_at_ms: item.received_at.or(item.sent_at),
        folder: Some(item.folder_id.clone()),
        snippet: mail_agent_sanitize::sanitize_text_for_model(
            item.preview.as_deref().unwrap_or_default(),
        ),
        unread: !item.is_read,
        has_attachments: item.has_attachments,
    }
}

fn attachment_summary(record: &AttachmentRecord) -> AttachmentSummary {
    AttachmentSummary {
        id: record.id.clone(),
        name: mail_agent_sanitize::sanitize_text(&record.name),
        content_type: record
            .content_type
            .clone()
            .unwrap_or_else(|| "application/octet-stream".to_owned()),
        size: size(record.size_bytes),
    }
}

fn sender_label(item: &ItemRecord) -> String {
    let Some(sender) = &item.sender else {
        return "Unknown sender".to_owned();
    };
    let name = sender
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match (name, sender.address.trim()) {
        (Some(name), _) => mail_agent_sanitize::sanitize_text_for_model(name),
        (None, address) if !address.is_empty() => {
            mail_agent_sanitize::sanitize_text_for_model(address)
        }
        _ => "Unknown sender".to_owned(),
    }
}

fn participant_address(participant: &mail_agent_store::Participant) -> String {
    let address = participant.address.trim();
    if !address.is_empty() {
        return mail_agent_sanitize::sanitize_text_for_model(address);
    }
    participant
        .name
        .as_deref()
        .map(mail_agent_sanitize::sanitize_text_for_model)
        .unwrap_or_default()
}

fn body_text(body: &MessageBody) -> String {
    if let Some(text) = body
        .text
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return mail_agent_sanitize::sanitize_text_for_model(text);
    }
    body.html
        .as_deref()
        .map(mail_agent_sanitize::html_to_text)
        .map(|text| mail_agent_sanitize::sanitize_text_for_model(&text))
        .unwrap_or_default()
}

fn truncate_chars(value: String, limit: usize) -> (String, bool) {
    if value.chars().count() <= limit {
        return (value, false);
    }
    let mut truncated = String::with_capacity(limit);
    for character in value.chars().take(limit) {
        truncated.push(character);
    }
    (truncated, true)
}

fn count(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

fn size(value: Option<i64>) -> u64 {
    value
        .filter(|value| *value > 0)
        .and_then(|value| u64::try_from(value).ok())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Draft-only, permit-gated writes
// ---------------------------------------------------------------------------

/// The EWS side of one draft save, implemented by the runtime.
///
/// The implementation runs ``CreateItem(SaveOnly)`` for the account whose
/// mailbox it holds and must never call `SendItem` or `SendAndSaveCopy`. It is
/// reached only after [`DraftWriteExecutor`] checked the consumed permit.
#[async_trait]
pub trait DraftSink: Send + Sync {
    async fn save_draft(
        &self,
        account: &AccountId,
        message: NewMessage,
    ) -> Result<SavedDraft, DraftSinkError>;

    /// Save a reply/reply-all/forward draft threaded to an existing message.
    /// Implementations use the native `ReplyToItem`/`ReplyAllToItem`/`ForwardItem`
    /// path with `SaveOnly`; nothing is sent.
    async fn save_response_draft(
        &self,
        _account: &AccountId,
        _source_id: &str,
        _kind: MessageResponseKind,
        _message: NewMessage,
    ) -> Result<SavedDraft, DraftSinkError> {
        Err(DraftSinkError::definite(
            "Reply and forward drafts are not supported by this mailbox",
        ))
    }
}

/// A new calendar event for the agent's approved `create_event` write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEvent {
    pub title: String,
    pub start: String,
    pub end: String,
    pub location: Option<String>,
    pub notes: Option<String>,
    pub attendees: Vec<String>,
    pub all_day: bool,
}

/// An event Exchange confirmed it stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedEvent {
    pub event_id: String,
    pub calendar_id: String,
}

/// The runtime side of the approved `create_event` write.
#[async_trait]
pub trait EventSink: Send + Sync {
    async fn create_event(
        &self,
        account: &AccountId,
        event: NewEvent,
    ) -> Result<CreatedEvent, DraftSinkError>;
}

/// A validated rule plan resolved from stored data, never model text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RulePlan {
    pub from_name: Option<String>,
    pub from_address: String,
    pub move_to_folder_id: Option<String>,
    pub move_to_folder_name: Option<String>,
    pub mark_as_read: bool,
    pub name: String,
    pub priority: i32,
    pub earlier_messages: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicate_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedRule {
    pub id: String,
    pub name: String,
}

/// Arguments for `create_inbox_rule`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuleArgs {
    pub from_ref: String,
    #[serde(default)]
    pub move_to_folder_id: Option<String>,
    #[serde(default)]
    pub mark_as_read: bool,
    #[serde(default)]
    pub name: Option<String>,
}

impl RuleArgs {
    pub fn parse(arguments: &Value) -> Result<Self, String> {
        let args: Self = serde_json::from_value(arguments.clone())
            .map_err(|_| "the rule arguments are not valid".to_owned())?;
        args.validate()?;
        Ok(args)
    }

    pub fn validate(&self) -> Result<(), String> {
        let from_ref = self.from_ref.trim();
        let Some(rest) = from_ref.strip_prefix('m') else {
            return Err("fromRef must be an email ref like m1".into());
        };
        if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
            return Err("fromRef must be an email ref like m1".into());
        }
        if self
            .move_to_folder_id
            .as_deref()
            .unwrap_or_default()
            .trim()
            .is_empty()
            && !self.mark_as_read
        {
            return Err("choose a folder to move to or mark as read".into());
        }
        if let Some(id) = &self.move_to_folder_id
            && (id.trim().is_empty()
                || id.chars().count() > 4096
                || id.chars().any(char::is_control))
        {
            return Err("the destination folder is not valid".into());
        }
        if let Some(name) = &self.name {
            let trimmed = name.trim();
            if trimmed.chars().count() > 80 || trimmed.chars().any(char::is_control) {
                return Err("the rule name must be plain text of at most 80 characters".into());
            }
        }
        Ok(())
    }
}

/// Runtime side of `create_inbox_rule`: resolves the sender from the stored
/// message behind `fromRef`, checks folders and duplicates, and writes the rule.
#[async_trait]
pub trait RuleBackend: Send + Sync {
    async fn plan_rule(
        &self,
        account: &AccountId,
        thread: &ThreadId,
        args: &RuleArgs,
    ) -> Result<RulePlan, DraftSinkError>;

    async fn create_rule(
        &self,
        account: &AccountId,
        plan: &RulePlan,
    ) -> Result<CreatedRule, DraftSinkError>;
}

/// A draft Exchange confirmed it stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedDraft {
    pub draft_id: String,
    pub change_key: Option<String>,
}

/// A draft-save failure, already translated for the model/UI.
///
/// `may_have_succeeded` must be set when EWS may have applied the write before
/// the error was seen (transport, timeout, ambiguous 5xx). The executor tells
/// the model to check Drafts instead of retrying automatically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftSinkError {
    pub message: String,
    pub may_have_succeeded: bool,
}

impl DraftSinkError {
    pub fn definite(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            may_have_succeeded: false,
        }
    }

    pub fn ambiguous(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            may_have_succeeded: true,
        }
    }
}

/// Result of [`DraftWriteExecutor::execute`] for the one enabled write.
pub struct DraftWriteExecutor {
    account: AccountId,
    sink: Arc<dyn DraftSink>,
    event_sink: Option<Arc<dyn EventSink>>,
    rule_backend: Option<Arc<dyn RuleBackend>>,
}

impl DraftWriteExecutor {
    pub fn new(account: AccountId, sink: Arc<dyn DraftSink>) -> Self {
        Self {
            account,
            sink,
            event_sink: None,
            rule_backend: None,
        }
    }

    pub fn with_event_sink(mut self, sink: Arc<dyn EventSink>) -> Self {
        self.event_sink = Some(sink);
        self
    }

    pub fn with_rule_backend(mut self, backend: Arc<dyn RuleBackend>) -> Self {
        self.rule_backend = Some(backend);
        self
    }

    fn denied(call: &ToolCall, account: AccountId, reason: &str) -> ToolOutcome {
        ToolOutcome::denied(
            call,
            account,
            format!("{reason}; nothing was saved or sent"),
        )
    }
}

/// The assistant write tools. Every one still requires the approval window.
pub fn draft_write_specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: DRAFT_TOOL.to_owned(),
            description:
                "Create a plain-text draft in Drafts, or a reply/reply-all/forward draft threaded to an existing message. The draft is not sent. Requires the user's approval."
                    .to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "to": { "type": "array", "items": { "type": "string" } },
                    "cc": { "type": "array", "items": { "type": "string" } },
                    "bcc": { "type": "array", "items": { "type": "string" } },
                    "subject": { "type": "string" },
                    "body": { "type": "string" },
                    "replyTo": { "type": "string" },
                    "mode": { "type": "string", "enum": ["new", "reply", "reply-all", "forward"] }
                },
                "required": ["body"],
                "additionalProperties": false
            }),
            class: ToolClass::Write,
            egress: Egress::None,
            untrusted_output: false,
        },
        ToolSpec {
            name: EVENT_TOOL.to_owned(),
            description:
                "Create a calendar event. Attendees receive an invitation. Requires the user's approval."
                    .to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "start": { "type": "string" },
                    "end": { "type": "string" },
                    "location": { "type": "string" },
                    "notes": { "type": "string" },
                    "attendees": { "type": "array", "items": { "type": "string" } },
                    "allDay": { "type": "boolean" }
                },
                "required": ["title", "start", "end"],
                "additionalProperties": false
            }),
            class: ToolClass::Write,
            egress: Egress::None,
            untrusted_output: false,
        },
        ToolSpec {
            name: RULE_TOOL.to_owned(),
            description:
                "Create an Outlook inbox rule that moves mail from one exact sender (taken from a stored message ref) to a folder and/or marks it read. Always asks for approval."
                    .to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "fromRef": { "type": "string" },
                    "moveToFolderId": { "type": "string" },
                    "markAsRead": { "type": "boolean" },
                    "name": { "type": "string" }
                },
                "required": ["fromRef"],
                "additionalProperties": false
            }),
            class: ToolClass::Write,
            egress: Egress::None,
            untrusted_output: false,
        },
    ]
}

/// An explicit refusal for any assistant write this build does not support.
///
/// Use this instead of a fabricated success when a caller asks for send, edit,
/// reply, forward, attachment, calendar, move, delete, flag or category work.
pub fn unsupported_agent_write(call: &ToolCall, account: AccountId) -> ToolOutcome {
    ToolOutcome::error(
        call,
        account,
        ToolStatus::UnsupportedTool,
        "This assistant action is not available. Only saving a new draft is enabled; nothing was \
         changed.",
        false,
    )
}

#[async_trait]
impl WriteExecutor for DraftWriteExecutor {
    fn specs(&self) -> Vec<ToolSpec> {
        draft_write_specs()
    }

    async fn execute(
        &self,
        call: &ToolCall,
        permit: &ConsumedPermit,
        cancel: CancellationToken,
    ) -> ToolOutcome {
        let account = self.account.clone();
        if !matches!(call.name.as_str(), DRAFT_TOOL | EVENT_TOOL | RULE_TOOL) {
            return unsupported_agent_write(call, account);
        }
        if cancel.is_cancelled() {
            return ToolOutcome::error(
                call,
                account,
                ToolStatus::Cancelled,
                "the run was cancelled; nothing was saved, created or sent",
                false,
            );
        }
        let claims = permit.claims();
        let expected_operation = match call.name.as_str() {
            DRAFT_TOOL => DRAFT_OPERATION,
            EVENT_TOOL => EVENT_OPERATION,
            _ => RULE_OPERATION,
        };
        if claims.account != self.account
            || claims.tool != call.name
            || claims.operation != expected_operation
        {
            return Self::denied(call, account, "the approval does not match this write");
        }
        if call.name == EVENT_TOOL {
            let Some(sink) = &self.event_sink else {
                return unsupported_agent_write(call, account);
            };
            let event = match EventArgs::parse(&call.arguments) {
                Ok(event) => event,
                Err(reason) => {
                    return ToolOutcome::error(
                        call,
                        account,
                        ToolStatus::InvalidArguments,
                        reason,
                        false,
                    );
                }
            };
            return match sink.create_event(&self.account, event.into_event()).await {
                Ok(created) => {
                    let structured = json!({
                        "status": "event_created",
                        "eventId": created.event_id,
                        "calendarId": created.calendar_id,
                        "sent": false,
                    });
                    let mut outcome = ToolOutcome::ok(
                        call,
                        account,
                        "The calendar event was created.",
                        Some(structured),
                        false,
                    );
                    outcome.display = Some("Created a calendar event".to_owned());
                    outcome
                }
                Err(error) if error.may_have_succeeded => ToolOutcome::error(
                    call,
                    account,
                    ToolStatus::Error,
                    format!(
                        "{}. Check your calendar before trying again.",
                        error.message
                    ),
                    false,
                ),
                Err(error) => {
                    ToolOutcome::error(call, account, ToolStatus::Error, error.message, false)
                }
            };
        }
        if call.name == RULE_TOOL {
            let Some(backend) = &self.rule_backend else {
                return unsupported_agent_write(call, account);
            };
            let args = match RuleArgs::parse(&call.arguments) {
                Ok(args) => args,
                Err(reason) => {
                    return ToolOutcome::error(
                        call,
                        account,
                        ToolStatus::InvalidArguments,
                        reason,
                        false,
                    );
                }
            };
            let plan = match backend
                .plan_rule(&self.account, &claims.thread, &args)
                .await
            {
                Ok(plan) => plan,
                Err(error) => {
                    return ToolOutcome::error(
                        call,
                        account,
                        ToolStatus::Error,
                        error.message,
                        false,
                    );
                }
            };
            return match backend.create_rule(&self.account, &plan).await {
                Ok(created) => {
                    let structured = json!({
                        "status": "rule_created",
                        "ruleId": created.id,
                        "ruleName": created.name,
                        "fromAddress": plan.from_address,
                        "moveToFolderId": plan.move_to_folder_id,
                        "markAsRead": plan.mark_as_read,
                        "sent": false,
                    });
                    let mut outcome = ToolOutcome::ok(
                        call,
                        account,
                        "The inbox rule was created. It applies to new mail only.",
                        Some(structured),
                        false,
                    );
                    outcome.display = Some("Created an inbox rule".to_owned());
                    outcome
                }
                Err(error) if error.may_have_succeeded => ToolOutcome::error(
                    call,
                    account,
                    ToolStatus::Error,
                    format!(
                        "{}. Check your rules before trying again; the rule may already exist.",
                        error.message
                    ),
                    false,
                ),
                Err(error) => {
                    ToolOutcome::error(call, account, ToolStatus::Error, error.message, false)
                }
            };
        }

        let draft = match DraftArgs::parse(&call.arguments) {
            Ok(draft) => draft,
            Err(reason) => {
                return ToolOutcome::error(
                    call,
                    account,
                    ToolStatus::InvalidArguments,
                    reason,
                    false,
                );
            }
        };
        let response_mode = match draft.response_mode() {
            Ok(mode) => mode,
            Err(reason) => {
                return ToolOutcome::error(
                    call,
                    account,
                    ToolStatus::InvalidArguments,
                    reason,
                    false,
                );
            }
        };
        let message = match draft.to_message() {
            Ok(message) => message,
            Err(reason) => {
                return ToolOutcome::error(
                    call,
                    account,
                    ToolStatus::InvalidArguments,
                    reason,
                    false,
                );
            }
        };
        let saved = match response_mode {
            Some(kind) => {
                let source = draft.reply_to.as_deref().unwrap_or_default();
                self.sink
                    .save_response_draft(&self.account, source, kind, message)
                    .await
            }
            None => self.sink.save_draft(&self.account, message).await,
        };

        match saved {
            Ok(saved) => {
                let structured = json!({
                    "status": "draft_saved",
                    "draftId": saved.draft_id,
                    "subject": draft.subject.trim(),
                    "sent": false,
                });
                let mut outcome = ToolOutcome::ok(
                    call,
                    account,
                    "The draft was saved in Drafts. It was not sent.",
                    Some(structured),
                    false,
                );
                outcome.display = Some("Saved a draft (not sent)".to_owned());
                outcome
            }
            Err(error) if error.may_have_succeeded => ToolOutcome::error(
                call,
                account,
                ToolStatus::Error,
                format!(
                    "{}. Check the Drafts folder before trying again; the draft may already exist.",
                    error.message
                ),
                false,
            ),
            Err(error) => ToolOutcome::error(
                call,
                account,
                ToolStatus::Error,
                format!("{}. Nothing was sent.", error.message),
                false,
            ),
        }
    }
}

/// The approval review for an assistant draft.
///
/// It never uses model prose as the operation summary. The reviewed subject,
/// body and recipients are the draft's own data, stored in the typed fields and
/// metadata the approval sheet already renders.
pub struct DraftReviewSource {
    account_email: Option<String>,
}

impl DraftReviewSource {
    pub fn new(account_email: Option<String>) -> Self {
        Self { account_email }
    }

    fn is_external(&self, address: &str) -> bool {
        let Some(account) = self.account_domain() else {
            return false;
        };
        match mail_domain(address) {
            Some(recipient) => !recipient.eq_ignore_ascii_case(account),
            None => false,
        }
    }

    fn account_domain(&self) -> Option<&str> {
        mail_domain(self.account_email.as_deref()?)
    }
}

#[async_trait]
impl ReviewSource for DraftReviewSource {
    async fn prepare(
        &self,
        call: &ToolCall,
        _scope: &ToolScope,
    ) -> Result<ReviewDraft, ReviewError> {
        if call.name != DRAFT_TOOL {
            return Err(ReviewError::Unsupported);
        }
        let draft = DraftArgs::parse(&call.arguments).map_err(ReviewError::Failed)?;
        let RecipientGroups { to, cc, bcc } = draft.groups().map_err(ReviewError::Failed)?;

        let mut recipients = Vec::with_capacity(to.len() + cc.len() + bcc.len());
        for parsed in to.into_iter().chain(cc).chain(bcc) {
            let external = self.is_external(&parsed.address);
            recipients.push(Recipient {
                address: parsed.address,
                display_name: parsed.name,
                external,
            });
        }
        let external_recipients = recipients
            .iter()
            .filter(|recipient| recipient.external)
            .map(|recipient| recipient.address.clone())
            .collect::<Vec<_>>();

        let response_mode = draft.response_mode().map_err(ReviewError::Failed)?;
        let mut metadata = BTreeMap::new();
        metadata.insert("subject".to_owned(), draft.subject.trim().to_owned());
        metadata.insert("body".to_owned(), draft.body.clone());
        metadata.insert(
            "kind".to_owned(),
            match response_mode {
                None => "new_draft".to_owned(),
                Some(MessageResponseKind::Reply) => "reply_draft".to_owned(),
                Some(MessageResponseKind::ReplyAll) => "reply_all_draft".to_owned(),
                Some(MessageResponseKind::Forward) => "forward_draft".to_owned(),
            },
        );
        if let Some(source) = &draft.reply_to {
            metadata.insert("replyTo".to_owned(), source.clone());
        }

        Ok(ReviewDraft {
            operation: DRAFT_OPERATION.to_owned(),
            title: match response_mode {
                None => "Save draft",
                Some(MessageResponseKind::Reply) => "Save reply draft",
                Some(MessageResponseKind::ReplyAll) => "Save reply-all draft",
                Some(MessageResponseKind::Forward) => "Save forward draft",
            }
            .to_owned(),
            summary: "Saves a draft in Drafts. Nothing is sent.".to_owned(),
            // A new draft has no existing revision to bind the approval to.
            change_keys: Vec::new(),
            recipients,
            external_recipients,
            item_count: 1,
            diff: None,
            warnings: Vec::new(),
            risk: if self.is_external_any(&draft) {
                RiskLevel::Medium
            } else {
                RiskLevel::Low
            },
            metadata,
        })
    }

    async fn revalidate(&self, _review: &Review) -> Result<(), ReviewError> {
        // No existing item or change key is being edited, so there is nothing
        // that can go stale between review and permit issue.
        Ok(())
    }
}

impl DraftReviewSource {
    fn is_external_any(&self, draft: &DraftArgs) -> bool {
        draft
            .to
            .iter()
            .chain(draft.cc.iter())
            .chain(draft.bcc.iter())
            .filter_map(|raw| parse_recipient(raw))
            .any(|recipient| self.is_external(&recipient.address))
    }
}

/// Arguments for the one agent write.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DraftArgs {
    #[serde(default)]
    to: Vec<String>,
    #[serde(default)]
    cc: Vec<String>,
    #[serde(default)]
    bcc: Vec<String>,
    #[serde(default)]
    subject: String,
    body: String,
    #[serde(default)]
    reply_to: Option<String>,
    #[serde(default)]
    mode: Option<String>,
}

impl DraftArgs {
    fn parse(arguments: &Value) -> Result<Self, String> {
        let draft: Self = serde_json::from_value(arguments.clone())
            .map_err(|_| "the draft arguments are not valid".to_owned())?;
        draft.validate()?;
        Ok(draft)
    }

    fn response_mode(&self) -> Result<Option<MessageResponseKind>, String> {
        let has_reply_to = self
            .reply_to
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty());
        if let Some(reply_to) = &self.reply_to
            && (!has_reply_to
                || reply_to.chars().count() > 4096
                || reply_to.chars().any(char::is_control))
        {
            return Err("the reply target is not valid".to_owned());
        }
        match self
            .mode
            .as_deref()
            .unwrap_or(if has_reply_to { "reply" } else { "new" })
        {
            "new" | "" if !has_reply_to => Ok(None),
            "new" | "" => Err("replyTo needs a reply mode".to_owned()),
            "reply" if has_reply_to => Ok(Some(MessageResponseKind::Reply)),
            "reply-all" if has_reply_to => Ok(Some(MessageResponseKind::ReplyAll)),
            "forward" if has_reply_to => Ok(Some(MessageResponseKind::Forward)),
            "reply" | "reply-all" | "forward" => {
                Err("replyTo is required for this mode".to_owned())
            }
            _ => Err("the draft mode is not valid".to_owned()),
        }
    }

    fn validate(&self) -> Result<(), String> {
        self.groups()?;
        let response = self.response_mode()?;
        let total = self.to.len() + self.cc.len() + self.bcc.len();
        if total > MAX_RECIPIENTS {
            return Err("the draft has too many recipients".to_owned());
        }
        if response.is_none() {
            if total == 0 {
                return Err("add at least one recipient".to_owned());
            }
            if self.subject.trim().is_empty() {
                return Err("the draft subject is empty".to_owned());
            }
        } else if response == Some(MessageResponseKind::Forward) && total == 0 {
            return Err("add at least one recipient".to_owned());
        }
        if self.subject.chars().count() > MAX_SUBJECT_CHARS {
            return Err("the draft subject is too long".to_owned());
        }
        if self.body.chars().count() > MAX_DRAFT_BODY_CHARS {
            return Err("the draft body is too long".to_owned());
        }
        Ok(())
    }

    fn groups(&self) -> Result<RecipientGroups, String> {
        Ok(RecipientGroups {
            to: parse_group(&self.to, "to")?,
            cc: parse_group(&self.cc, "cc")?,
            bcc: parse_group(&self.bcc, "bcc")?,
        })
    }

    fn to_message(&self) -> Result<NewMessage, String> {
        let RecipientGroups { to, cc, bcc } = self.groups()?;
        let mut message = NewMessage::new(
            self.subject.trim().to_owned(),
            ItemBody::text(self.body.clone()),
        );
        message.to = to.iter().map(parsed_mailbox).collect();
        message.cc = cc.iter().map(parsed_mailbox).collect();
        message.bcc = bcc.iter().map(parsed_mailbox).collect();
        Ok(message)
    }
}

#[derive(Debug, Clone)]
struct ParsedRecipient {
    name: Option<String>,
    address: String,
}

#[derive(Debug, Clone)]
struct RecipientGroups {
    to: Vec<ParsedRecipient>,
    cc: Vec<ParsedRecipient>,
    bcc: Vec<ParsedRecipient>,
}

fn parse_group(values: &[String], field: &str) -> Result<Vec<ParsedRecipient>, String> {
    let mut parsed = Vec::with_capacity(values.len());
    for raw in values {
        parsed.push(
            parse_recipient(raw)
                .ok_or_else(|| format!("a `{field}` recipient address is not valid"))?,
        );
    }
    Ok(parsed)
}

/// Parse `name <address>` or a bare address.
fn parse_recipient(raw: &str) -> Option<ParsedRecipient> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let (name, address) = if let Some((name, rest)) = raw.split_once('<') {
        let address = rest.strip_suffix('>')?.trim();
        let name = name.trim().trim_matches('"').trim();
        ((!name.is_empty()).then(|| name.to_owned()), address)
    } else {
        (None, raw)
    };
    if !valid_email(address) {
        return None;
    }
    Some(ParsedRecipient {
        name,
        address: address.to_owned(),
    })
}

fn parsed_mailbox(recipient: &ParsedRecipient) -> Mailbox {
    match &recipient.name {
        Some(name) => Mailbox::named(name.clone(), recipient.address.clone()),
        None => Mailbox::new(recipient.address.clone()),
    }
}

fn valid_email(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    !local.is_empty() && !domain.is_empty() && !domain.contains('@')
}

fn mail_domain(address: &str) -> Option<&str> {
    let (_, domain) = address.rsplit_once('@')?;
    let domain = domain.trim();
    (!domain.is_empty()).then_some(domain)
}

// ---------------------------------------------------------------------------
// Approval UI contract and resume decisions
// ---------------------------------------------------------------------------

/// Arguments for the approved `create_event` write.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EventArgs {
    title: String,
    start: String,
    end: String,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    attendees: Vec<String>,
    #[serde(default)]
    all_day: bool,
}

impl EventArgs {
    fn parse(arguments: &Value) -> Result<Self, String> {
        let event: Self = serde_json::from_value(arguments.clone())
            .map_err(|_| "the event arguments are not valid".to_owned())?;
        event.validate()?;
        Ok(event)
    }

    fn validate(&self) -> Result<(), String> {
        let title = self.title.trim();
        if title.is_empty() || title.chars().count() > 255 {
            return Err("the event title is empty or too long".to_owned());
        }
        for (label, value) in [("start", &self.start), ("end", &self.end)] {
            if value.trim().is_empty() || value.chars().count() > 64 || !value.contains('T') {
                return Err(format!("the event {label} must be an ISO 8601 date-time"));
            }
        }
        if self.end < self.start {
            return Err("the event end must not be before its start".to_owned());
        }
        if self.attendees.len() > MAX_RECIPIENTS {
            return Err("the event has too many attendees".to_owned());
        }
        for attendee in &self.attendees {
            if parse_recipient(attendee).is_none() {
                return Err("an attendee address is not valid".to_owned());
            }
        }
        if self
            .location
            .as_deref()
            .is_some_and(|value| value.chars().count() > 1_024)
        {
            return Err("the location is too long".to_owned());
        }
        if self
            .notes
            .as_deref()
            .is_some_and(|value| value.chars().count() > 100_000)
        {
            return Err("the notes are too long".to_owned());
        }
        Ok(())
    }

    fn into_event(self) -> NewEvent {
        NewEvent {
            title: self.title.trim().to_owned(),
            start: self.start.trim().to_owned(),
            end: self.end.trim().to_owned(),
            location: self
                .location
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty()),
            notes: self.notes,
            attendees: self.attendees,
            all_day: self.all_day,
        }
    }
}

/// Review source for `create_event`.
pub struct EventReviewSource {
    account_email: Option<String>,
}

impl EventReviewSource {
    pub fn new(account_email: Option<String>) -> Self {
        Self { account_email }
    }
}

#[async_trait]
impl ReviewSource for EventReviewSource {
    async fn prepare(
        &self,
        call: &ToolCall,
        _scope: &ToolScope,
    ) -> Result<ReviewDraft, ReviewError> {
        if call.name != EVENT_TOOL {
            return Err(ReviewError::Unsupported);
        }
        let event = EventArgs::parse(&call.arguments).map_err(ReviewError::Failed)?;
        let account_domain = self
            .account_email
            .as_deref()
            .and_then(mail_domain)
            .map(str::to_ascii_lowercase);
        let mut recipients = Vec::new();
        for raw in &event.attendees {
            let Some(parsed) = parse_recipient(raw) else {
                continue;
            };
            let external = match (&account_domain, mail_domain(&parsed.address)) {
                (Some(account), Some(domain)) => !domain.eq_ignore_ascii_case(account),
                _ => false,
            };
            recipients.push(Recipient {
                address: parsed.address,
                display_name: parsed.name,
                external,
            });
        }
        let external_recipients: Vec<String> = recipients
            .iter()
            .filter(|recipient| recipient.external)
            .map(|recipient| recipient.address.clone())
            .collect();
        let mut warnings = Vec::new();
        if !recipients.is_empty() {
            warnings.push("Attendees will receive an invitation.".to_owned());
        }
        let mut metadata = BTreeMap::new();
        metadata.insert("title".to_owned(), event.title.trim().to_owned());
        metadata.insert("start".to_owned(), event.start.clone());
        metadata.insert("end".to_owned(), event.end.clone());
        if let Some(location) = &event.location {
            metadata.insert("location".to_owned(), location.clone());
        }
        if let Some(notes) = &event.notes {
            metadata.insert("notes".to_owned(), notes.clone());
        }
        metadata.insert("attendees".to_owned(), event.attendees.join(", "));
        metadata.insert("allDay".to_owned(), event.all_day.to_string());
        Ok(ReviewDraft {
            operation: EVENT_OPERATION.to_owned(),
            title: "Create calendar event".to_owned(),
            summary: "Creates an event on your calendar. Nothing is sent from the assistant."
                .to_owned(),
            change_keys: Vec::new(),
            recipients,
            external_recipients,
            item_count: 1,
            diff: None,
            warnings,
            risk: if event.attendees.is_empty() {
                RiskLevel::Low
            } else {
                RiskLevel::Medium
            },
            metadata,
        })
    }
}

/// Review source for `create_inbox_rule`. All facts come from the backend's
/// re-resolution of the stored message and folders, never model text.
pub struct RuleReviewSource {
    backend: Arc<dyn RuleBackend>,
}

impl RuleReviewSource {
    pub fn new(backend: Arc<dyn RuleBackend>) -> Self {
        Self { backend }
    }
}

#[async_trait]
impl ReviewSource for RuleReviewSource {
    async fn prepare(
        &self,
        call: &ToolCall,
        scope: &ToolScope,
    ) -> Result<ReviewDraft, ReviewError> {
        if call.name != RULE_TOOL {
            return Err(ReviewError::Unsupported);
        }
        let args = RuleArgs::parse(&call.arguments).map_err(ReviewError::Failed)?;
        let plan = self
            .backend
            .plan_rule(&scope.account, &scope.thread, &args)
            .await
            .map_err(|error| ReviewError::Failed(error.message))?;
        let from = match &plan.from_name {
            Some(name) if !name.trim().is_empty() => {
                format!("{} <{}>", name.trim(), plan.from_address)
            }
            _ => plan.from_address.clone(),
        };
        let mut summary = format!("When mail arrives from {from}");
        if let Some(folder) = &plan.move_to_folder_name {
            summary.push_str(&format!(" · Move it to {folder}"));
        }
        if plan.mark_as_read {
            summary.push_str(" · Mark it as read");
        }
        let mut warnings = Vec::new();
        if plan.move_to_folder_id.is_some() {
            warnings.push("You won't see this sender's mail in your Inbox.".to_owned());
        }
        if let Some(duplicate) = &plan.duplicate_name {
            warnings.push(format!(
                "A rule for this sender already exists: {duplicate}."
            ));
        }
        let mut metadata = BTreeMap::new();
        metadata.insert("fromAddress".to_owned(), plan.from_address.clone());
        if let Some(name) = &plan.from_name {
            metadata.insert("fromName".to_owned(), name.clone());
        }
        if let Some(folder) = &plan.move_to_folder_id {
            metadata.insert("moveToFolderId".to_owned(), folder.clone());
        }
        if let Some(folder) = &plan.move_to_folder_name {
            metadata.insert("moveToFolderName".to_owned(), folder.clone());
        }
        metadata.insert("markAsRead".to_owned(), plan.mark_as_read.to_string());
        metadata.insert("ruleName".to_owned(), plan.name.clone());
        metadata.insert("priority".to_owned(), plan.priority.to_string());
        metadata.insert(
            "earlierMessages".to_owned(),
            plan.earlier_messages.to_string(),
        );
        let earlier_note = format!(
            "Applies to new mail only. {} earlier messages from this sender stay as they are.",
            plan.earlier_messages
        );
        metadata.insert("earlierNote".to_owned(), earlier_note);
        Ok(ReviewDraft {
            operation: RULE_OPERATION.to_owned(),
            title: "Create an inbox rule".to_owned(),
            summary,
            change_keys: Vec::new(),
            recipients: Vec::new(),
            external_recipients: Vec::new(),
            item_count: 1,
            diff: None,
            warnings,
            risk: if plan.move_to_folder_id.is_some() {
                RiskLevel::Medium
            } else {
                RiskLevel::Low
            },
            metadata,
        })
    }
}

/// Dispatches review preparation by tool name.
#[derive(Default)]
pub struct ReviewRegistry {
    sources: BTreeMap<String, Arc<dyn ReviewSource>>,
}

impl ReviewRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, tool: impl Into<String>, source: Arc<dyn ReviewSource>) -> Self {
        self.sources.insert(tool.into(), source);
        self
    }
}

#[async_trait]
impl ReviewSource for ReviewRegistry {
    async fn prepare(
        &self,
        call: &ToolCall,
        scope: &ToolScope,
    ) -> Result<ReviewDraft, ReviewError> {
        self.sources
            .get(&call.name)
            .ok_or(ReviewError::Unsupported)?
            .prepare(call, scope)
            .await
    }

    async fn revalidate(&self, review: &Review) -> Result<(), ReviewError> {
        self.sources
            .get(&review.tool)
            .ok_or(ReviewError::Unsupported)?
            .revalidate(review)
            .await
    }
}

/// Build the tool registry with local reads and, when ready, draft writes.
///
/// Keeping this helper here makes the wiring explicit: the same permit verifier
/// is used by the gate and by the tool host.
pub fn build_registry(
    scope: ToolScope,
    reads: Arc<dyn MailReadProvider>,
    writer: Option<Arc<dyn WriteExecutor>>,
    permits: Arc<dyn PermitVerifier>,
    audit: Arc<dyn AuditSink>,
) -> ToolRegistry {
    build_registry_with_refs(scope, reads, writer, permits, audit, RefTable::default())
}

pub fn build_registry_with_refs(
    scope: ToolScope,
    reads: Arc<dyn MailReadProvider>,
    writer: Option<Arc<dyn WriteExecutor>>,
    permits: Arc<dyn PermitVerifier>,
    audit: Arc<dyn AuditSink>,
    refs: RefTable,
) -> ToolRegistry {
    let registry = ToolRegistry::new(scope, reads, permits, audit).with_ref_table(refs);
    match writer {
        Some(writer) => registry.with_writer(writer),
        None => registry,
    }
}

/// A contact as the approval window renders it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiContact {
    pub name: String,
    pub email: String,
}

/// One recipient row in the approval sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiApprovalRecipient {
    pub contact: UiContact,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_recipient: Option<bool>,
}

/// The warning kinds the desktop approval sheet understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UiWarningKind {
    External,
    NewRecipient,
    CrossThread,
    Bulk,
    Invitation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiApprovalWarning {
    pub kind: UiWarningKind,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiRisk {
    Normal,
    Warning,
}

/// The approval sheet object from `apps/desktop/CONTRACT.md`.
///
/// Optional fields that the native side cannot honestly fill for a draft
/// (attachments, affected items, response text) are omitted. Unknown optional
/// fields are not invented.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiApproval {
    pub id: String,
    pub op: String,
    pub action_title: String,
    pub source: String,
    pub requested_at: String,
    pub expires_at: String,
    pub risk: UiRisk,
    pub warnings: Vec<UiApprovalWarning>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipients: Option<Vec<UiApprovalRecipient>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_key: Option<String>,
}

/// `approval_list` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingApprovalsView {
    pub approvals: Vec<UiApproval>,
    pub approval: Option<UiApproval>,
    pub index: usize,
    pub pending_count: usize,
}

/// Map durable approvals to the desktop approval-window payload.
pub fn pending_approvals_view(pending: &[PendingApproval]) -> PendingApprovalsView {
    let approvals = pending.iter().map(approval_view).collect::<Vec<_>>();
    let approval = approvals.first().cloned();
    let pending_count = approvals.len();
    PendingApprovalsView {
        approvals,
        approval,
        index: 0,
        pending_count,
    }
}

/// Map one pending approval to the approval-sheet shape.
pub fn approval_view(pending: &PendingApproval) -> UiApproval {
    let review = &pending.review;
    let mut warnings = Vec::new();
    if !review.external_recipients.is_empty() {
        warnings.push(UiApprovalWarning {
            kind: UiWarningKind::External,
            text: format!(
                "This draft goes to {} address(es) outside your organization.",
                review.external_recipients.len()
            ),
        });
    }
    if review.item_count > BULK_ITEMS {
        warnings.push(UiApprovalWarning {
            kind: UiWarningKind::Bulk,
            text: format!("This action affects {} items.", review.item_count),
        });
    }

    let mut explanation = review.summary.trim().to_owned();
    for warning in &review.warnings {
        if !explanation.is_empty() {
            explanation.push('\n');
        }
        explanation.push_str(warning);
    }

    let recipients = (!review.recipients.is_empty()).then(|| {
        review
            .recipients
            .iter()
            .map(|recipient| UiApprovalRecipient {
                contact: UiContact {
                    name: recipient
                        .display_name
                        .clone()
                        .filter(|name| !name.trim().is_empty())
                        .unwrap_or_else(|| recipient.address.clone()),
                    email: recipient.address.clone(),
                },
                external: Some(recipient.external),
                new_recipient: None,
            })
            .collect()
    });
    let subject = review
        .metadata
        .get("subject")
        .cloned()
        .filter(|value| !value.is_empty());
    let body = review
        .metadata
        .get("body")
        .cloned()
        .filter(|value| !value.is_empty());
    let body_label = body.as_ref().map(|_| "Written by the assistant".to_owned());

    UiApproval {
        id: review.approval_id.to_string(),
        op: review.operation.clone(),
        action_title: if review.title.trim().is_empty() {
            review.tool.clone()
        } else {
            review.title.clone()
        },
        source: review
            .metadata
            .get("source")
            .cloned()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "Assistant chat".to_owned()),
        requested_at: iso8601_from_unix_millis(review.prepared_at_ms),
        expires_at: iso8601_from_unix_millis(review.expires_at_ms),
        risk: if review.risk == RiskLevel::High {
            UiRisk::Warning
        } else {
            UiRisk::Normal
        },
        warnings,
        recipients,
        subject,
        body,
        body_label,
        target: review.metadata.get("target").cloned(),
        explanation: (!explanation.trim().is_empty()).then_some(explanation),
        change_key: review
            .change_keys
            .first()
            .map(|version| version.change_key.clone()),
    }
}

/// The decision string the approval window sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiDecision {
    Approve,
    Deny,
}

/// `approval_decide` request from the approval window.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApprovalDecisionRequest {
    pub approval_id: String,
    pub decision: UiDecision,
}

/// Terminal status the approval window understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiDecisionStatus {
    Approved,
    Denied,
    Expired,
    Stale,
}

/// What the command layer needs to resume the paused run.
///
/// `status` means the decision was accepted for [`AgentEngine::resume`], not
/// that the draft was already written. The run's event stream reports the
/// actual tool result after the gate redeems the permit.
#[derive(Debug, Clone)]
pub struct ApprovalDecisionPlan {
    pub status: UiDecisionStatus,
    pub approval: UiApproval,
    pub run: RunId,
    pub thread: ThreadId,
    pub decision: ApprovalDecision,
}

/// Load a pending approval and turn the window's answer into a resume plan.
///
/// The actor is always [`ApprovalActor::TrustedWindow`]. The command layer must
/// expose `approval_decide` only to the trusted approval window; the agent
/// service rejects any other actor. This function never redeems the permit and
/// never claims the write happened.
pub async fn decision_plan(
    store: &dyn ApprovalStore,
    request: &ApprovalDecisionRequest,
    actor_label: &str,
    now_ms: TimestampMs,
) -> Result<ApprovalDecisionPlan, GateError> {
    if request.approval_id.trim().is_empty() {
        return Err(GateError::NotFound);
    }
    let id = ApprovalId::parse(request.approval_id.clone());
    let pending = store.get_pending(&id).await?.ok_or(GateError::NotFound)?;
    if pending.state.is_resolved() {
        return Err(GateError::AlreadyResolved);
    }
    Ok(decision_plan_for(
        pending,
        request.decision,
        actor_label,
        now_ms,
    ))
}

/// Build a resume plan from an already loaded approval.
pub fn decision_plan_for(
    pending: PendingApproval,
    decision: UiDecision,
    actor_label: &str,
    now_ms: TimestampMs,
) -> ApprovalDecisionPlan {
    let expired = pending.is_expired(now_ms);
    let status = if expired {
        UiDecisionStatus::Expired
    } else {
        match decision {
            UiDecision::Approve => UiDecisionStatus::Approved,
            UiDecision::Deny => UiDecisionStatus::Denied,
        }
    };
    let actor = ApprovalActor::TrustedWindow {
        label: actor_label.to_owned(),
    };
    let answer = match decision {
        UiDecision::Approve => ApprovalDecision::approve(&pending.review, actor, now_ms),
        UiDecision::Deny => ApprovalDecision::deny(
            &pending.review,
            actor,
            "the user denied the draft in the approval window",
            now_ms,
        ),
    };
    ApprovalDecisionPlan {
        status,
        approval: approval_view(&pending),
        run: pending.run,
        thread: pending.thread,
        decision: answer,
    }
}

/// `approval_decide` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalDecisionResultView {
    pub status: UiDecisionStatus,
    pub approval: Option<UiApproval>,
    pub next: PendingApprovalsView,
}

/// Build the response after the chosen approval left the pending list.
pub fn decision_result_view(
    status: UiDecisionStatus,
    decided: Option<&PendingApproval>,
    remaining: &[PendingApproval],
) -> ApprovalDecisionResultView {
    ApprovalDecisionResultView {
        status,
        approval: decided.map(approval_view),
        next: pending_approvals_view(remaining),
    }
}

/// Map a gate/resume failure to a safe approval-window status.
///
/// Unknown failures map to `stale`: the safe user action is to ask the
/// assistant for a fresh review, never to retry the old decision.
pub fn decision_status_from_gate_error(error: &GateError) -> UiDecisionStatus {
    match error {
        GateError::Expired => UiDecisionStatus::Expired,
        GateError::Denied(_) | GateError::PolicyDenied(_) => UiDecisionStatus::Denied,
        GateError::NotFound
        | GateError::AlreadyResolved
        | GateError::StaleChangeKey
        | GateError::InputMismatch
        | GateError::UntrustedActor
        | GateError::Store(_) => UiDecisionStatus::Stale,
    }
}

/// Convert UNIX milliseconds to the contract's UTC ISO 8601 form.
pub fn iso8601_from_unix_millis(millis: i64) -> String {
    let seconds = millis.div_euclid(1_000);
    let milliseconds = millis.rem_euclid(1_000);
    let days = seconds.div_euclid(86_400);
    let seconds_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milliseconds:03}Z")
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let days = days_since_epoch + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    (
        year + i64::from(month <= 2),
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use agent_api::{PermitClaims, PermitId, ToolCallId};
    use mail_agent_store::{Participant, StoreKey};

    use agent_api::{ApprovalState, Decision};

    use super::*;

    fn account() -> AccountId {
        AccountId::parse("acct-a").expect("account id")
    }

    fn thread() -> ThreadId {
        ThreadId::parse("thread-a")
    }

    fn seeded_store() -> Arc<Store> {
        let store = Store::open_in_memory(&StoreKey::from_passphrase("test-key")).unwrap();
        store
            .upsert_folder(&FolderRecord {
                id: "inbox-id".to_owned(),
                display_name: "Inbox".to_owned(),
                unread_count: 1,
                total_count: 1,
                ..FolderRecord::default()
            })
            .unwrap();
        store
            .upsert_item(&ItemRecord {
                id: "m1".to_owned(),
                folder_id: "inbox-id".to_owned(),
                conversation_id: Some("c1".to_owned()),
                subject: "Hello".to_owned(),
                sender: Some(Participant {
                    name: Some("Sara".to_owned()),
                    address: "sara@example.com".to_owned(),
                }),
                to: vec![Participant {
                    name: None,
                    address: "me@example.com".to_owned(),
                }],
                received_at: Some(1_700_000_000_000),
                preview: Some("A preview".to_owned()),
                ..ItemRecord::default()
            })
            .unwrap();
        store
            .put_body(&MessageBody {
                item_id: "m1".to_owned(),
                text: Some("The body".to_owned()),
                fetched_at: 0,
                ..MessageBody::default()
            })
            .unwrap();
        Arc::new(store)
    }

    #[tokio::test]
    async fn reads_folders_messages_and_bodies_from_the_local_store() {
        let reads = LocalMailReads::new(seeded_store());
        let folders = reads.list_folders(0, 50).await.unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].name, "Inbox");

        let messages = reads.list_messages(Some("Inbox"), 0, 50).await.unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].subject, "Hello");
        assert_eq!(messages[0].from, "Sara");

        let body = reads.read_message("m1").await.unwrap().unwrap();
        assert_eq!(body.body_text, "The body");
        assert_eq!(body.change_key, None);

        let conversation = reads.read_conversation("c1").await.unwrap();
        assert_eq!(conversation.len(), 1);
    }

    #[tokio::test]
    async fn missing_body_is_an_explicit_error_not_empty_text() {
        let store = seeded_store();
        store
            .put_body(&MessageBody {
                item_id: "m1".to_owned(),
                html: None,
                text: None,
                ..MessageBody::default()
            })
            .unwrap();
        // Remove the row by writing an empty body is not enough; use a fresh item.
        store
            .upsert_item(&ItemRecord {
                id: "m2".to_owned(),
                folder_id: "inbox-id".to_owned(),
                subject: "No body".to_owned(),
                ..ItemRecord::default()
            })
            .unwrap();
        let reads = LocalMailReads::new(store);
        let error = reads.read_message("m2").await.unwrap_err();
        assert!(
            matches!(error, ReadError::Failed(message) if message.contains("not available locally"))
        );
    }

    #[tokio::test]
    async fn unknown_folder_is_an_explicit_error() {
        let reads = LocalMailReads::new(seeded_store());
        let error = reads
            .list_messages(Some("Archive"), 0, 20)
            .await
            .unwrap_err();
        assert!(matches!(error, ReadError::Failed(_)));
    }

    struct RecordingSink {
        calls: Mutex<Vec<NewMessage>>,
    }

    impl RecordingSink {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                calls: Mutex::new(Vec::new()),
            })
        }
    }

    #[async_trait]
    impl DraftSink for RecordingSink {
        async fn save_draft(
            &self,
            _account: &AccountId,
            message: NewMessage,
        ) -> Result<SavedDraft, DraftSinkError> {
            self.calls.lock().unwrap().push(message);
            Ok(SavedDraft {
                draft_id: "draft-1".to_owned(),
                change_key: Some("ck-1".to_owned()),
            })
        }
    }

    fn permit(account: &str, tool: &str, operation: &str) -> ConsumedPermit {
        ConsumedPermit::from_verified(
            PermitClaims {
                id: PermitId::new(),
                approval_id: ApprovalId::new(),
                account: AccountId::parse(account).unwrap(),
                thread: thread(),
                tool: tool.to_owned(),
                operation: operation.to_owned(),
                input_hash: "hash".to_owned(),
                change_keys: Vec::new(),
                issued_at_ms: 0,
                expires_at_ms: 1_000,
            },
            1,
        )
    }

    fn draft_call() -> ToolCall {
        ToolCall::new(
            ToolCallId::new(),
            DRAFT_TOOL,
            json!({
                "to": ["Sara <sara@example.com>"],
                "cc": [],
                "bcc": [],
                "subject": "Hello",
                "body": "Body"
            }),
        )
    }

    #[tokio::test]
    async fn draft_write_saves_once_with_a_matching_permit() {
        let sink = RecordingSink::new();
        let executor = DraftWriteExecutor::new(account(), sink.clone());
        let outcome = executor
            .execute(
                &draft_call(),
                &permit("acct-a", DRAFT_TOOL, DRAFT_OPERATION),
                CancellationToken::new(),
            )
            .await;
        assert_eq!(outcome.status, ToolStatus::Ok);
        assert_eq!(outcome.structured.as_ref().unwrap()["sent"], false);
        let calls = sink.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].subject, "Hello");
        assert_eq!(calls[0].to[0].address.as_deref(), Some("sara@example.com"));
    }

    #[tokio::test]
    async fn mismatched_permit_is_denied_and_writes_nothing() {
        let sink = RecordingSink::new();
        let executor = DraftWriteExecutor::new(account(), sink.clone());
        let outcome = executor
            .execute(
                &draft_call(),
                &permit("acct-b", DRAFT_TOOL, DRAFT_OPERATION),
                CancellationToken::new(),
            )
            .await;
        assert_eq!(outcome.status, ToolStatus::Denied);
        assert!(sink.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn non_draft_write_is_explicitly_unsupported() {
        let sink = RecordingSink::new();
        let executor = DraftWriteExecutor::new(account(), sink.clone());
        let call = ToolCall::new(
            ToolCallId::new(),
            "send_message",
            json!({ "subject": "Hello" }),
        );
        let outcome = executor
            .execute(
                &call,
                &permit("acct-a", "send_message", "send_message"),
                CancellationToken::new(),
            )
            .await;
        assert_eq!(outcome.status, ToolStatus::UnsupportedTool);
        assert!(sink.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn cancelled_run_writes_nothing() {
        let sink = RecordingSink::new();
        let executor = DraftWriteExecutor::new(account(), sink.clone());
        let cancel = CancellationToken::new();
        cancel.cancel();
        let outcome = executor
            .execute(
                &draft_call(),
                &permit("acct-a", DRAFT_TOOL, DRAFT_OPERATION),
                cancel,
            )
            .await;
        assert_eq!(outcome.status, ToolStatus::Cancelled);
        assert!(sink.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn review_shows_recipients_and_metadata_without_model_prose() {
        let source = DraftReviewSource::new(Some("me@example.com".to_owned()));
        let scope = ToolScope::new(account(), thread());
        let review = source.prepare(&draft_call(), &scope).await.unwrap();
        assert_eq!(review.operation, DRAFT_OPERATION);
        assert_eq!(review.recipients.len(), 1);
        assert_eq!(review.recipients[0].address, "sara@example.com");
        assert_eq!(
            review.metadata.get("subject").map(String::as_str),
            Some("Hello")
        );
        assert_eq!(review.risk, RiskLevel::Low);
    }

    #[tokio::test]
    async fn review_marks_external_recipients() {
        let source = DraftReviewSource::new(Some("me@example.com".to_owned()));
        let scope = ToolScope::new(account(), thread());
        let call = ToolCall::new(
            ToolCallId::new(),
            DRAFT_TOOL,
            json!({
                "to": ["other@elsewhere.test"],
                "subject": "Hello",
                "body": "Body"
            }),
        );
        let review = source.prepare(&call, &scope).await.unwrap();
        assert_eq!(review.external_recipients, vec!["other@elsewhere.test"]);
        assert_eq!(review.risk, RiskLevel::Medium);
    }

    fn pending(review: Review) -> PendingApproval {
        let id = review.approval_id.clone();
        PendingApproval {
            id,
            thread: review.thread.clone(),
            run: RunId::new(),
            call: draft_call(),
            input_hash: review.input_hash.clone(),
            review,
            state: ApprovalState::Pending,
            requested_at_ms: 0,
            expires_at_ms: 60_000,
        }
    }

    fn draft_review() -> Review {
        Review {
            approval_id: ApprovalId::new(),
            account: account(),
            thread: thread(),
            call_id: ToolCallId::new(),
            tool: DRAFT_TOOL.to_owned(),
            operation: DRAFT_OPERATION.to_owned(),
            input_hash: "hash".to_owned(),
            title: "Save draft".to_owned(),
            summary: "Saves a new draft in Drafts. Nothing is sent.".to_owned(),
            change_keys: Vec::new(),
            recipients: vec![Recipient {
                address: "sara@example.com".to_owned(),
                display_name: Some("Sara".to_owned()),
                external: false,
            }],
            external_recipients: Vec::new(),
            item_count: 1,
            diff: None,
            warnings: Vec::new(),
            risk: RiskLevel::Low,
            prepared_at_ms: 0,
            expires_at_ms: 60_000,
            metadata: BTreeMap::from([
                ("subject".to_owned(), "Hello".to_owned()),
                ("body".to_owned(), "Body".to_owned()),
            ]),
        }
    }

    #[test]
    fn approval_view_matches_the_ui_contract() {
        let view = approval_view(&pending(draft_review()));
        assert_eq!(view.op, DRAFT_OPERATION);
        assert_eq!(view.action_title, "Save draft");
        assert_eq!(view.subject.as_deref(), Some("Hello"));
        assert_eq!(view.body_label.as_deref(), Some("Written by the assistant"));
        assert_eq!(view.recipients.as_ref().unwrap()[0].contact.name, "Sara");
        let value = serde_json::to_value(&view).unwrap();
        assert_eq!(value["requestedAt"], "1970-01-01T00:00:00.000Z");
        assert!(value.get("requested_at").is_none());
        assert!(value.get("attachments").is_none());
    }

    #[test]
    fn decision_plan_uses_a_trusted_window_and_marks_expiry() {
        let live = decision_plan_for(pending(draft_review()), UiDecision::Approve, "approval", 1);
        assert_eq!(live.status, UiDecisionStatus::Approved);
        assert!(matches!(
            live.decision.actor,
            ApprovalActor::TrustedWindow { .. }
        ));
        assert_eq!(live.decision.decision, Decision::Approve);

        let expired = decision_plan_for(
            pending(draft_review()),
            UiDecision::Approve,
            "approval",
            60_000,
        );
        assert_eq!(expired.status, UiDecisionStatus::Expired);
    }

    #[test]
    fn decision_result_serializes_camel_case() {
        let view = decision_result_view(UiDecisionStatus::Denied, None, &[]);
        let value = serde_json::to_value(&view).unwrap();
        assert_eq!(value["status"], "denied");
        assert_eq!(value["approval"], Value::Null);
        assert_eq!(value["next"]["pendingCount"], 0);
    }

    #[test]
    fn unknown_gate_failures_are_reported_as_stale() {
        assert_eq!(
            decision_status_from_gate_error(&GateError::StaleChangeKey),
            UiDecisionStatus::Stale
        );
        assert_eq!(
            decision_status_from_gate_error(&GateError::Expired),
            UiDecisionStatus::Expired
        );
        assert_eq!(
            decision_status_from_gate_error(&GateError::Denied("no".to_owned())),
            UiDecisionStatus::Denied
        );
    }

    #[test]
    fn write_specs_are_all_approval_gated() {
        let specs = draft_write_specs();
        assert_eq!(specs.len(), 3);
        assert_eq!(specs[0].name, DRAFT_TOOL);
        assert_eq!(specs[1].name, EVENT_TOOL);
        assert_eq!(specs[2].name, RULE_TOOL);
        for spec in specs {
            assert_eq!(spec.class, ToolClass::Write);
            assert_eq!(spec.egress, Egress::None);
        }
    }
}
