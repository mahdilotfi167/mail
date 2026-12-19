//! Application service boundary shared by native entry points.

use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use agent_api::{
    AccountId, AgentEngine, ApprovalStore, AuditSink, ChatModel, Clock, ConversationStore,
    SystemClock,
};
use agent_service::{
    ActivityQuery, AgentSendContext, AgentSendRequest, AgentService, AgentServiceConfig,
    ThreadDirectory,
};
use mail_agent::{MemoryAudit, SqliteConversationStore};
use mail_agent_engine_native::NativeEngine;
use mail_agent_ews::EwsClient;
use mail_agent_llm::{OpenAiCompatConfig, OpenAiCompatModel, RedactingModel, RedactionStats};
use mail_agent_secrets::{KeyringStore, SecretStore};
use mail_agent_store::{CURRENT_BODY_VERSION, MessageBody, SearchQuery, Store};
use scheduler::{SyncConfig, SyncCoordinator, SyncRequest};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;

mod account;
pub mod agent_bridge;
mod agent_context;
pub mod agent_service;
mod attachments;
pub mod calendar;
pub mod categories;
pub mod composer;
mod folders;
pub mod mailbox_settings;
#[allow(dead_code)]
mod presentation;
pub use presentation::dangerous_attachment;
mod providers;
pub mod scheduler;
mod settings;
mod stream;
#[allow(dead_code)]
mod sync;
mod synclog;
pub mod triage_service;
#[allow(dead_code)]
mod writes;

#[derive(Deserialize)]
#[serde(
    tag = "op",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Request {
    ListCalendarEvents {
        account_id: String,
        start: String,
        end: String,
    },
    SaveCalendarEvent {
        account_id: String,
        event: calendar::CalendarEventInput,
    },
    DeleteCalendarEvent {
        account_id: String,
        event_id: String,
    },
    Ping {},
    UpdateSettings {
        patch: Value,
    },
    ProviderList {},
    ProviderSave {
        profile: providers::ProviderSaveRequest,
    },
    ProviderRemove {
        kind: providers::ProviderKind,
    },
    ProviderModels {
        kind: providers::ProviderKind,
        #[serde(default)]
        base_url: Option<String>,
        #[serde(default)]
        preset: Option<String>,
        #[serde(default)]
        api_key: Option<String>,
    },
    ProviderTest {
        kind: providers::ProviderKind,
    },
    ProviderSelect {
        #[serde(default)]
        kind: Option<providers::ProviderKind>,
    },
    ProviderAuthStart {
        kind: providers::ProviderKind,
        #[serde(default)]
        device: bool,
    },
    ProviderAuthStatus {
        kind: providers::ProviderKind,
    },
    ProviderAuthOpen {
        kind: providers::ProviderKind,
    },
    ProviderAuthCancel {
        kind: providers::ProviderKind,
    },
    RespondToMeeting {
        account_id: String,
        message_id: String,
        /// `accepted`, `tentative` or `declined`.
        response: presentation::MeetingResponse,
    },
    SaveDraft {
        draft: composer::ComposerDraft,
    },
    SendMessage {
        draft: composer::ComposerDraft,
    },
    AcknowledgeComposerSend {
        account_id: String,
        receipt: String,
    },
    ResolveRecipients {
        query: String,
    },
    ListPeople {
        query: Option<String>,
    },
    SearchPeople {
        query: Option<String>,
    },
    MarkRead {
        account_id: String,
        ids: Vec<String>,
    },
    MarkUnread {
        account_id: String,
        ids: Vec<String>,
    },
    CategorizeMessages {
        account_id: String,
        ids: Vec<String>,
        #[serde(default)]
        add: Vec<String>,
        #[serde(default)]
        remove: Vec<String>,
        #[serde(default)]
        source: Option<String>,
    },
    ToggleFlag {
        account_id: String,
        ids: Vec<String>,
        value: bool,
    },
    ArchiveMessages {
        account_id: String,
        ids: Vec<String>,
    },
    DeleteMessages {
        account_id: String,
        ids: Vec<String>,
    },
    MoveMessages {
        account_id: String,
        ids: Vec<String>,
        folder_id: String,
    },
    CreateFolder {
        account_id: String,
        parent_folder_id: Option<String>,
        name: String,
    },
    RenameFolder {
        account_id: String,
        folder_id: String,
        expected_name: String,
        name: String,
    },
    DeleteFolder {
        account_id: String,
        folder_id: String,
        /// Exact folder name shown in the confirmation; never a lookup key.
        confirmed_name: String,
        confirmed_parent_id: Option<String>,
        confirmed: bool,
    },
    GetMessage {
        account_id: String,
        message_id: String,
    },
    GetConversation {
        account_id: String,
        conversation_id: String,
    },
    SyncAction {
        action: String,
        /// Only used by `folder`: the folder the user just opened.
        #[serde(default)]
        folder_id: Option<String>,
    },
    ConnectMock {
        endpoint: String,
    },
    #[serde(rename = "discover_account", alias = "discover_exchange")]
    DiscoverExchange {
        email: String,
    },
    ConnectExchange {
        endpoint: String,
        username: String,
        #[serde(default)]
        domain: Option<String>,
        #[serde(default)]
        mailbox: Option<String>,
    },
    AgentThreads {},
    AgentThread {
        thread_id: String,
    },
    AgentNewThread {},
    AgentSend {
        #[serde(default)]
        thread_id: Option<String>,
        text: String,
        #[serde(default)]
        context: Option<AgentSendContext>,
    },
    AgentStop {
        thread_id: String,
    },
    AgentFixtureDraft {
        #[serde(default)]
        thread_id: Option<String>,
    },
    ActivityList {
        #[serde(default)]
        source: Option<String>,
        #[serde(default)]
        decision: Option<String>,
    },
    Bootstrap {
        #[serde(rename = "accountId")]
        account_id: Option<String>,
    },
    Search {
        account_id: String,
        query: String,
        limit: Option<u32>,
        server: Option<bool>,
    },
    ListConversations {
        account_id: String,
        #[serde(default)]
        folder_id: Option<String>,
        offset: Option<u32>,
        limit: Option<u32>,
        query: Option<String>,
        filter: Option<Value>,
        sort: Option<Value>,
        focused: Option<Value>,
        #[serde(default)]
        smart_view: Option<String>,
        #[serde(default)]
        category: Option<String>,
    },
    ListCategories {
        account_id: String,
    },
    SaveCategory {
        account_id: String,
        name: String,
        color: String,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        ai_enabled: Option<bool>,
    },
    DeleteCategory {
        account_id: String,
        name: String,
    },
    TriageStatus {},
    TriageSetModel {
        #[serde(default)]
        provider: Option<String>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        context_window: Option<u32>,
        #[serde(default)]
        consent_host: Option<String>,
    },
    TriageRun {
        account_id: String,
        conversation_id: String,
        #[serde(default)]
        force_summary: Option<bool>,
    },
    TriageSetView {
        conversation_id: String,
        view: Option<String>,
    },
    TriageMarkDone {
        conversation_id: String,
        done: bool,
    },
    TriageCategory {
        conversation_id: String,
        name: String,
        decision: String,
    },
    TriageBackfillEstimate {
        days: u32,
    },
    TriageBackfill {
        days: u32,
    },
    TriageClear {
        account_id: String,
    },
    ResolveRefs {
        account_id: String,
        refs: Vec<ResolveRefItem>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResolveRefItem {
    kind: String,
    id: String,
}

pub struct Runtime {
    core: mail_agent_core::Runtime<()>,
    mailbox: Arc<Mutex<Option<Arc<Mailbox>>>>,
    /// One coordinator per connected account. Replaced atomically on connect.
    sync: Mutex<Option<SyncRuntime>>,
    triage: Arc<triage_service::TriageShared>,
    triage_worker: Mutex<Option<TriageWorker>>,
    categories_cache: Mutex<Option<categories::CategoriesSnapshot>>,
    agent_streaming: Arc<AtomicUsize>,
    /// The runtime is shared so a long turn never holds this lock.
    agent: Mutex<Option<Arc<AgentRuntime>>>,
    live: Arc<agent_service::LiveRelay>,
    /// Serializes account replacement so a connect cannot race another connect.
    connect: Mutex<()>,
    /// Set once the saved session has been attempted. Bootstrap waits for it so
    /// the first answer already reflects a restored account.
    restored: tokio::sync::watch::Sender<bool>,
    secrets: Arc<dyn SecretStore>,
    providers: Arc<Mutex<providers::ModelRegistry>>,
    provider_auth: providers::ProviderAuth,
    hide_secrets: Arc<AtomicBool>,
    redaction_stats: Arc<RedactionStats>,
    preferences: Arc<Mutex<Value>>,
    /// True while any app window has focus. The scheduler uses it for cadence.
    app_active: Arc<std::sync::atomic::AtomicBool>,
    /// UNIX milliseconds when this process opened its runtime. Notifications
    /// never fire for mail older than this.
    app_started_at_ms: i64,
    attachments: attachments::AttachmentCache,
    trusted_senders: Mutex<Vec<String>>,
}

struct SyncRuntime {
    coordinator: SyncCoordinator,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

struct TriageWorker {
    account_id: String,
    cancel: tokio_util::sync::CancellationToken,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for SyncRuntime {
    fn drop(&mut self) {
        self.coordinator.shutdown();
        for task in &self.tasks {
            task.abort();
        }
    }
}

/// The non-secret details needed to reconnect the last production account at
/// launch. The password is never stored here; it stays in the OS keychain.
#[derive(Serialize, Deserialize, Clone)]
struct SavedSession {
    endpoint: String,
    username: String,
    domain: Option<String>,
    mailbox: Option<String>,
}

impl SavedSession {
    fn path(data_dir: &std::path::Path) -> PathBuf {
        data_dir.join("session.json")
    }

    fn load(data_dir: &std::path::Path) -> Option<Self> {
        let raw = std::fs::read(Self::path(data_dir)).ok()?;
        serde_json::from_slice(&raw).ok()
    }

    fn save(&self, data_dir: &std::path::Path) -> Result<(), String> {
        let raw = serde_json::to_vec(self).map_err(|_| "Could not save the session".to_owned())?;
        std::fs::write(Self::path(data_dir), raw)
            .map_err(|_| "Could not save the session".to_owned())
    }
}

fn trusted_senders_path(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("trusted-image-senders.json")
}

fn load_trusted_senders(data_dir: &std::path::Path) -> Vec<String> {
    std::fs::read(trusted_senders_path(data_dir))
        .ok()
        .and_then(|raw| serde_json::from_slice::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
}

struct AgentRuntime {
    service: AgentService,
    kind: std::sync::Mutex<AgentKind>,
}

impl AgentRuntime {
    fn kind(&self) -> AgentKind {
        match self.kind.lock() {
            Ok(kind) => *kind,
            Err(poisoned) => *poisoned.into_inner(),
        }
    }

    fn set_kind(&self, kind: AgentKind) {
        match self.kind.lock() {
            Ok(mut slot) => *slot = kind,
            Err(poisoned) => *poisoned.into_inner() = kind,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AgentKind {
    MockExchangeSafeFixture,
    LocalModel,
    Provider,
}

impl AgentKind {
    fn label(self) -> &'static str {
        match self {
            Self::MockExchangeSafeFixture => "mock-exchange-safe-fixture",
            Self::LocalModel => "local-model",
            Self::Provider => "provider",
        }
    }
}

pub(crate) struct Mailbox {
    id: String,
    inbox_id: String,
    endpoint: String,
    email: String,
    display_name: String,
    sign_in_method: &'static str,
    /// Only network calls take this lock. Store reads never wait for a sync.
    client: Mutex<EwsClient>,
    store: Arc<Store>,
    agent_store: Arc<SqliteConversationStore>,
}

impl Mailbox {
    fn account_id(&self) -> &str {
        &self.id
    }

    /// Second client for the streaming worker. NTLM is connection-bound, so
    /// the worker must not share the request client.
    async fn fork_client(&self) -> Result<EwsClient, String> {
        let client = self.client.lock().await;
        client
            .fork()
            .map_err(|_| "Could not start the Exchange streaming client".to_owned())
    }

    /// Return a cached body without touching the network. A miss takes the
    /// client lock only for the one `GetItem` that has to fetch it, then runs
    /// the CPU sanitizer on its own 4 MiB-stack thread with no lock held.
    async fn ensure_body(&self, item_id: &str) -> Result<Option<MessageBody>, sync::SyncError> {
        if let Some(body) = self.store.get_body(item_id)?
            && body.version >= CURRENT_BODY_VERSION
        {
            return Ok(Some(body));
        }
        self.refetch_body(item_id).await
    }

    /// Mark an invitation as replaced when a later request or cancellation for
    /// the same meeting occurrence is already stored. The server flag
    /// (`IsOutOfDate`) is not always set on the older message, so this reads the
    /// mailbox itself. A message with no reliable meeting identity is left as
    /// it is; nothing is matched by subject.
    fn flag_superseded_meeting(&self, message: &mut presentation::MailMessage) {
        let Some(card) = message.meeting.as_mut() else {
            return;
        };
        if card.kind != Some(presentation::MeetingKind::Request) || card.out_of_date == Some(true) {
            return;
        }
        if let Ok(Some(_)) = self.store.meeting_replacement(&message.id) {
            card.out_of_date = Some(true);
        }
    }

    /// Read the message from Exchange now, whatever is cached, and store it.
    ///
    /// Used where the cached copy can be stale in a way that matters, such as
    /// before answering a meeting invitation.
    async fn refetch_body(&self, item_id: &str) -> Result<Option<MessageBody>, sync::SyncError> {
        // A delta sync may change the message while the body is sanitized. The
        // conditional commit rejects that write; one retry picks up the new
        // revision without ever exposing stale content as current.
        for _ in 0..2 {
            let item = {
                let mut client = self.client.lock().await;
                sync::SyncEngine::new(&mut client, &self.store)
                    .fetch_item_details(item_id)
                    .await?
            };
            let Some(item) = item else {
                return Ok(None);
            };
            let existing = self.store.get_item(item_id)?;
            let Some(prepared) =
                sync::prepare_details_off_thread(item_id.to_owned(), item, existing)
                    .await
                    .map_err(|_| sync::SyncError::Sanitizer)?
            else {
                return Ok(None);
            };
            if sync::commit_details(&self.store, &prepared)? {
                return Ok(Some(prepared.body));
            }
        }
        Err(sync::SyncError::StaleDetails)
    }
}

struct MailboxDraftSink {
    mailbox: Arc<Mutex<Option<Arc<Mailbox>>>>,
    sync: Option<SyncCoordinator>,
}

#[async_trait::async_trait]
impl agent_bridge::DraftSink for MailboxDraftSink {
    async fn save_draft(
        &self,
        account: &agent_api::AccountId,
        message: mail_agent_ews::NewMessage,
    ) -> Result<agent_bridge::SavedDraft, agent_bridge::DraftSinkError> {
        let state = self
            .mailbox
            .lock()
            .await
            .clone()
            .filter(|state| state.id == account.as_str())
            .ok_or_else(|| agent_bridge::DraftSinkError::definite("Mailbox is not connected"))?;
        let saved = {
            let mut client = state.client.lock().await;
            client
                .create_message(message, mail_agent_ews::SaveMode::SaveOnly)
                .await
                .map_err(|error| {
                    if error.may_have_succeeded() {
                        agent_bridge::DraftSinkError::ambiguous("Check Drafts before trying again")
                    } else {
                        agent_bridge::DraftSinkError::definite("Exchange rejected the draft")
                    }
                })?
        };
        if let Some(sync) = &self.sync {
            // The approval must not return before the new draft is visible in
            // the local store. This mirrors the post-write sync used by
            // `Runtime::mutate`; the sync is read-only, so it never adds a
            // second Exchange write or sends the draft.
            let _ = sync.request(SyncRequest::All).await;
        }
        Ok(agent_bridge::SavedDraft {
            draft_id: saved.id.id,
            change_key: saved.change_key.map(|key| key.0),
        })
    }

    async fn save_response_draft(
        &self,
        account: &agent_api::AccountId,
        source_id: &str,
        kind: mail_agent_ews::MessageResponseKind,
        mut message: mail_agent_ews::NewMessage,
    ) -> Result<agent_bridge::SavedDraft, agent_bridge::DraftSinkError> {
        let state = self
            .mailbox
            .lock()
            .await
            .clone()
            .filter(|state| state.id == account.as_str())
            .ok_or_else(|| agent_bridge::DraftSinkError::definite("Mailbox is not connected"))?;
        let saved = {
            let mut client = state.client.lock().await;
            let source = client
                .get_compose_message(&mail_agent_ews::ItemId::new(source_id))
                .await
                .map_err(|_| {
                    agent_bridge::DraftSinkError::definite(
                        "The original message could not be loaded",
                    )
                })?;
            crate::composer::validate_response_source(&source, kind).map_err(|_| {
                agent_bridge::DraftSinkError::definite(
                    "This message cannot be replied to or forwarded",
                )
            })?;
            if message.subject.trim().is_empty()
                && let Some(subject) = source.item.subject.as_deref()
            {
                let trimmed = subject.trim();
                let prefix = match kind {
                    mail_agent_ews::MessageResponseKind::Forward => "FW: ",
                    _ => "RE: ",
                };
                let has_prefix = trimmed
                    .to_ascii_lowercase()
                    .starts_with(&prefix.to_ascii_lowercase());
                message.subject = if has_prefix {
                    trimmed.to_owned()
                } else {
                    format!("{prefix}{trimmed}")
                };
            }
            match kind {
                mail_agent_ews::MessageResponseKind::Reply => {
                    if message.to.is_empty()
                        && let Some(from) = source.item.from.clone()
                    {
                        message.to.push(from);
                    }
                }
                mail_agent_ews::MessageResponseKind::ReplyAll => {
                    if message.to.is_empty() {
                        let own = state.email.trim().to_ascii_lowercase();
                        let mut seen = std::collections::HashSet::new();
                        for mailbox in source
                            .item
                            .from
                            .iter()
                            .chain(source.item.to.iter())
                            .chain(source.item.cc.iter())
                        {
                            let address = mailbox.address.as_deref().unwrap_or_default();
                            if address.is_empty()
                                || address.eq_ignore_ascii_case(&own)
                                || !seen.insert(address.to_ascii_lowercase())
                            {
                                continue;
                            }
                            message.to.push(mailbox.clone());
                        }
                    }
                }
                mail_agent_ews::MessageResponseKind::Forward => {
                    if message.to.is_empty() && message.cc.is_empty() {
                        return Err(agent_bridge::DraftSinkError::definite(
                            "Add at least one recipient to forward this message",
                        ));
                    }
                }
            }
            client
                .save_message_response(&source.item.id, kind, &message)
                .await
                .map_err(|error| {
                    if error.may_have_succeeded() {
                        agent_bridge::DraftSinkError::ambiguous("Check Drafts before trying again")
                    } else {
                        agent_bridge::DraftSinkError::definite("Exchange rejected the draft")
                    }
                })?
        };
        if let Some(sync) = &self.sync {
            let _ = sync.request(SyncRequest::All).await;
        }
        Ok(agent_bridge::SavedDraft {
            draft_id: saved.id,
            change_key: saved.change_key.map(|key| key.0),
        })
    }
}

/// Local-first reads fetch and sanitize a body only when the cache misses.
struct MailboxBodyFetcher {
    account_id: String,
    mailbox: Arc<Mutex<Option<Arc<Mailbox>>>>,
}

#[async_trait::async_trait]
impl agent_bridge::MailBodyFetcher for MailboxBodyFetcher {
    async fn fetch_body(
        &self,
        item_id: &str,
    ) -> Result<Option<MessageBody>, mail_agent::ReadError> {
        let state = self
            .mailbox
            .lock()
            .await
            .clone()
            .filter(|state| state.id == self.account_id)
            .ok_or_else(|| mail_agent::ReadError::Failed("Mailbox is not connected".to_owned()))?;
        state.ensure_body(item_id).await.map_err(|_| {
            mail_agent::ReadError::Failed("The message body could not be loaded".to_owned())
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn build_mock_agent(
    account_id: &str,
    account_email: &str,
    mailbox: Arc<Mutex<Option<Arc<Mailbox>>>>,
    sync: Option<SyncCoordinator>,
    store: Arc<Store>,
    agent_store: Arc<SqliteConversationStore>,
    hide_secrets: Arc<AtomicBool>,
    redaction_stats: Arc<RedactionStats>,
    live: Arc<agent_service::LiveRelay>,
) -> Result<Arc<AgentRuntime>, String> {
    build_agent(
        account_id,
        account_email,
        mailbox,
        sync,
        store,
        agent_store,
        AgentService::fixture_model(),
        AgentKind::MockExchangeSafeFixture,
        hide_secrets,
        redaction_stats,
        live,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_agent(
    account_id: &str,
    account_email: &str,
    mailbox: Arc<Mutex<Option<Arc<Mailbox>>>>,
    sync: Option<SyncCoordinator>,
    store: Arc<Store>,
    agent_store: Arc<SqliteConversationStore>,
    model: Arc<dyn ChatModel>,
    kind: AgentKind,
    hide_secrets: Arc<AtomicBool>,
    redaction_stats: Arc<RedactionStats>,
    live: Arc<agent_service::LiveRelay>,
) -> Result<Arc<AgentRuntime>, String> {
    let account = AccountId::parse(account_id)
        .ok_or_else(|| "Invalid assistant account identifier".to_owned())?;
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let audit: Arc<dyn AuditSink> = Arc::new(MemoryAudit::new(clock.clone()));
    let conversations: Arc<dyn ConversationStore> = agent_store.clone();
    let approvals: Arc<dyn ApprovalStore> = agent_store.clone();
    let reads: Arc<dyn mail_agent::MailReadProvider> = Arc::new(
        agent_bridge::LocalMailReads::new(store)
            .with_body_fetcher(Arc::new(MailboxBodyFetcher {
                account_id: account_id.to_owned(),
                mailbox: mailbox.clone(),
            }))
            .with_context_fetcher(Arc::new(agent_context::RuntimeContextFetcher {
                mailbox: mailbox.clone(),
                account_id: account_id.to_owned(),
            })),
    );
    let draft_sink: Arc<dyn agent_bridge::DraftSink> = Arc::new(MailboxDraftSink {
        mailbox: mailbox.clone(),
        sync,
    });
    let event_sink: Arc<dyn agent_bridge::EventSink> = Arc::new(agent_context::RuntimeEventSink {
        mailbox: mailbox.clone(),
        account_id: account_id.to_owned(),
    });
    let rule_backend: Arc<dyn agent_bridge::RuleBackend> =
        Arc::new(agent_context::RuntimeRuleBackend {
            mailbox: mailbox.clone(),
            account_id: account_id.to_owned(),
            account_email: account_email.to_owned(),
            agent_store: agent_store.clone(),
        });
    let context_resolver: Arc<dyn agent_service::ContextResolver> =
        Arc::new(agent_context::RuntimeContextResolver {
            mailbox: mailbox.clone(),
            account_id: account_id.to_owned(),
            account_email: account_email.to_owned(),
        });
    let threads: Arc<dyn ThreadDirectory> = Arc::new(SqliteThreadDirectory { store: agent_store });
    let engine: Arc<dyn AgentEngine> = Arc::new(NativeEngine::new());

    // Hide secrets at the one choke point every model call passes through.
    // Provider models arrive wrapped; wrapping again is idempotent and lets the
    // shared switch and counter reach the fixture and local override too.
    let model: Arc<dyn ChatModel> = Arc::new(
        RedactingModel::new(model)
            .with_enabled_flag(hide_secrets)
            .with_stats(redaction_stats.clone()),
    );

    let mut config = AgentServiceConfig::new(
        engine,
        model,
        conversations,
        approvals,
        reads,
        draft_sink,
        threads,
        account,
        audit,
        clock,
    );
    config.account_email = Some(account_email.to_owned());
    config.approval_actor_label = "desktop-approval-window".to_owned();
    config.redaction_stats = Some(redaction_stats);
    config.live = Some(live);
    config.context_resolver = Some(context_resolver);
    config.event_sink = Some(event_sink);
    config.rule_backend = Some(rule_backend);

    Ok(Arc::new(AgentRuntime {
        service: AgentService::new(config),
        kind: std::sync::Mutex::new(kind),
    }))
}

struct SqliteThreadDirectory {
    store: Arc<SqliteConversationStore>,
}

#[async_trait::async_trait]
impl ThreadDirectory for SqliteThreadDirectory {
    async fn list(&self) -> Result<Vec<agent_service::ThreadRecord>, agent_api::StoreError> {
        Ok(self
            .store
            .list_thread_records()
            .map_err(|_| agent_api::StoreError::Other("thread index unavailable".to_owned()))?
            .into_iter()
            .map(|(id, created_at_ms)| agent_service::ThreadRecord {
                id: agent_api::ThreadId::parse(id),
                created_at_ms,
            })
            .collect())
    }

    async fn get(
        &self,
        thread: &agent_api::ThreadId,
    ) -> Result<Option<agent_service::ThreadRecord>, agent_api::StoreError> {
        Ok(self
            .store
            .get_thread_record(thread.as_str())
            .map_err(|_| agent_api::StoreError::Other("thread index unavailable".to_owned()))?
            .map(|created_at_ms| agent_service::ThreadRecord {
                id: thread.clone(),
                created_at_ms,
            }))
    }

    async fn register(
        &self,
        record: agent_service::ThreadRecord,
    ) -> Result<(), agent_api::StoreError> {
        self.store
            .register_thread_record(record.id.as_str(), record.created_at_ms)
            .map_err(|_| agent_api::StoreError::Other("thread index unavailable".to_owned()))
    }
}

fn agent_unavailable() -> String {
    "The assistant is not configured for this mailbox. Start the app with a local model or connect Mock Exchange.".to_owned()
}

fn provider_env_override() -> bool {
    std::env::var("MAIL_AGENT_LOCAL_MODEL").is_ok()
}

fn local_model_config(
    model: Option<&str>,
    base_url: Option<&str>,
) -> Result<Option<OpenAiCompatModel>, String> {
    let Some(model) = model else {
        return Ok(None);
    };
    let model = model.trim();
    if model.is_empty() || model.len() > 200 || model.chars().any(char::is_control) {
        return Err("The local assistant model ID is invalid".into());
    }
    let mut config =
        OpenAiCompatConfig::local(base_url.unwrap_or("http://127.0.0.1:11434/v1"), model);
    config.include_usage = false;
    OpenAiCompatModel::new(config)
        .map(Some)
        .map_err(|_| "Use a valid loopback URL for the local assistant model".into())
}

fn json_response<T: Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|_| "Could not serialize the assistant response".to_owned())
}

fn reserve_composer_write(
    store: &mail_agent_store::Store,
    draft: &composer::ComposerDraft,
) -> Result<String, composer::SendOutcome> {
    match store.reserve_composer_write(&draft.write_target()) {
        Ok(Some(receipt)) => Ok(receipt),
        Ok(None) => Err(composer::SendOutcome::Blocked {
            error: composer::UNRESOLVED_WRITE.into(),
        }),
        Err(_) => Err(composer::SendOutcome::Blocked {
            error:
                "The app could not check for a previous write. No new request was sent to Exchange."
                    .into(),
        }),
    }
}

enum Mutation {
    Read(bool),
    Categories {
        add: Vec<String>,
        remove: Vec<String>,
    },
    Archive,
    Delete,
    Move(String),
}

impl Runtime {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        Self::open_with_secrets(path, Arc::new(KeyringStore::default()))
    }

    pub fn open_with_secrets(path: PathBuf, secrets: Arc<dyn SecretStore>) -> Result<Self, String> {
        std::fs::create_dir_all(&path).map_err(|error| {
            format!(
                "Could not initialize application directory ({})",
                error.kind()
            )
        })?;
        let has_saved_session = SavedSession::path(&path).exists();
        let trusted_senders = load_trusted_senders(&path);
        let preferences_value = settings::load(&path);
        let hide_secrets = Arc::new(AtomicBool::new(
            preferences_value
                .get("hideSecrets")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        ));
        let redaction_stats = Arc::new(RedactionStats::new());
        let providers_value = providers::ModelRegistry::open(
            &path,
            secrets.clone(),
            hide_secrets.clone(),
            redaction_stats.clone(),
        )?;
        let provider_auth =
            providers::ProviderAuth::new(secrets.clone(), providers_value.codex_sessions());
        let providers = Arc::new(Mutex::new(providers_value));
        let preferences = Arc::new(Mutex::new(preferences_value));
        let mailbox = Arc::new(Mutex::new(None));
        let agent_streaming = Arc::new(AtomicUsize::new(0));
        let (triage_events, _) = tokio::sync::broadcast::channel(64);
        let triage = Arc::new(triage_service::TriageShared {
            mailbox: mailbox.clone(),
            preferences: preferences.clone(),
            providers: providers.clone(),
            events: triage_events,
            agent_streaming: agent_streaming.clone(),
            calling: AtomicBool::new(false),
            wake: tokio::sync::Notify::new(),
            cancel: Mutex::new(tokio_util::sync::CancellationToken::new()),
            last_error: Mutex::new(None),
            auth_error: Mutex::new(None),
            state: Mutex::new(Default::default()),
        });
        Ok(Self {
            core: mail_agent_core::Runtime::new(path),
            mailbox,
            sync: Mutex::new(None),
            triage,
            triage_worker: Mutex::new(None),
            categories_cache: Mutex::new(None),
            agent_streaming,
            agent: Mutex::new(None),
            live: Arc::new(agent_service::LiveRelay::default()),
            connect: Mutex::new(()),
            restored: tokio::sync::watch::channel(!has_saved_session).0,
            secrets,
            providers,
            provider_auth,
            hide_secrets,
            redaction_stats,
            preferences,
            app_active: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            app_started_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis() as i64)
                .unwrap_or(0),
            attachments: attachments::AttachmentCache::new(),
            trusted_senders: Mutex::new(trusted_senders),
        })
    }

    /// The current assistant, cloned out so a long turn does not hold the lock.
    async fn agent_runtime(&self) -> Result<Arc<AgentRuntime>, String> {
        self.agent
            .lock()
            .await
            .clone()
            .ok_or_else(agent_unavailable)
    }

    /// Where live assistant steps go while a turn runs. The shell sets it once.
    pub fn set_live_sink(&self, sink: Arc<dyn agent_service::LiveSink>) {
        self.live.set(sink);
    }

    pub fn data_dir(&self) -> &std::path::Path {
        self.core.data_dir()
    }

    /// Subscribe the shell to sync events for the current account. A new
    /// receiver is created per call; events are not replayed.
    pub async fn subscribe_sync(
        &self,
    ) -> Option<tokio::sync::broadcast::Receiver<scheduler::SyncEvent>> {
        self.sync_coordinator()
            .await
            .map(|coordinator| coordinator.subscribe())
    }

    /// Subscribe to triage events (`mailagent://triage` payloads). No mail text.
    pub fn subscribe_triage(
        &self,
    ) -> tokio::sync::broadcast::Receiver<triage_service::TriageEventPayload> {
        self.triage.events.subscribe()
    }

    /// Public status snapshot for the shell's `mailagent://sync` payload.
    pub async fn sync_state(&self) -> Option<scheduler::SyncState> {
        self.sync_snapshot().await
    }

    pub fn is_app_active(&self) -> bool {
        self.app_active.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// UNIX milliseconds when this process started. Notifications use it to
    /// ignore mail that was already waiting in the mailbox.
    pub fn app_started_at_ms(&self) -> i64 {
        self.app_started_at_ms
    }

    /// Non-secret settings for the native notification center.
    pub async fn preferences_snapshot(&self) -> Value {
        self.preferences.lock().await.clone()
    }

    /// Clone the current mailbox only when it belongs to `account_id`.
    async fn mailbox_for(&self, account_id: &str) -> Result<Arc<Mailbox>, String> {
        self.mailbox
            .lock()
            .await
            .clone()
            .filter(|state| state.id == account_id)
            .ok_or_else(|| "Mailbox is not connected".to_owned())
    }

    async fn sync_coordinator(&self) -> Option<SyncCoordinator> {
        self.sync
            .lock()
            .await
            .as_ref()
            .map(|runtime| runtime.coordinator.clone())
    }

    async fn sync_snapshot(&self) -> Option<scheduler::SyncState> {
        self.sync
            .lock()
            .await
            .as_ref()
            .map(|runtime| runtime.coordinator.snapshot())
    }

    /// Ask the coordinator for one sync and wait for its result.
    async fn request_sync(&self, scope: SyncRequest) -> Result<scheduler::SyncReport, String> {
        let sync = self
            .sync_coordinator()
            .await
            .ok_or_else(|| "Mailbox is not connected".to_owned())?;
        sync.request(scope).await.map_err(|failure| failure.message)
    }

    async fn persist_sync_paused(&self, paused: bool) -> Result<(), String> {
        let mut preferences = self.preferences.lock().await;
        preferences["syncPaused"] = json!(paused);
        settings::save(self.data_dir(), &preferences);
        Ok(())
    }

    async fn ensure_triage_worker(&self, account_id: &str) {
        let mut slot = self.triage_worker.lock().await;
        if let Some(worker) = slot.as_ref()
            && worker.account_id == account_id
            && !worker.handle.is_finished()
        {
            self.triage.wake.notify_waiters();
            return;
        }
        if let Some(previous) = slot.take() {
            previous.cancel.cancel();
            previous.handle.abort();
        }
        let cancel = tokio_util::sync::CancellationToken::new();
        let handle = triage_service::spawn_worker(
            self.triage.clone(),
            account_id.to_owned(),
            cancel.clone(),
        );
        *slot = Some(TriageWorker {
            account_id: account_id.to_owned(),
            cancel,
            handle,
        });
    }

    async fn spawn_sync(
        &self,
        mailbox: Arc<Mailbox>,
    ) -> (SyncCoordinator, Vec<tokio::task::JoinHandle<()>>) {
        let preferences = self.preferences.lock().await.clone();
        let paused = preferences
            .get("syncPaused")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let config = SyncConfig::from_preferences(&preferences);
        let stream_mailbox = mailbox.clone();
        let account_id = mailbox.id.clone();
        let (coordinator, mut tasks) =
            SyncCoordinator::spawn(mailbox, config, paused, self.app_active.clone());
        tasks.push(tokio::spawn(crate::stream::run(
            stream_mailbox,
            coordinator.clone(),
        )));
        let triage = self.triage.clone();
        let account_id = Some(account_id);
        let mut sync_events = coordinator.subscribe();
        tasks.push(tokio::spawn(async move {
            loop {
                match sync_events.recv().await {
                    Ok(scheduler::SyncEvent::Finished { new_items, .. }) => {
                        if let Some(account_id) = account_id.as_deref() {
                            triage_service::on_sync_finished(triage.clone(), account_id, new_items)
                                .await;
                        }
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }));
        (coordinator, tasks)
    }

    async fn replace_sync(
        &self,
        coordinator: SyncCoordinator,
        tasks: Vec<tokio::task::JoinHandle<()>>,
    ) {
        let mut slot = self.sync.lock().await;
        if let Some(previous) = slot.take() {
            previous.coordinator.shutdown();
            for task in &previous.tasks {
                task.abort();
            }
        }
        *slot = Some(SyncRuntime { coordinator, tasks });
    }

    /// Forward window focus from the shell. The scheduler owns the debounce and
    /// the polling cadence; the shell only reports the boolean.
    pub fn set_app_active(&self, active: bool) {
        self.app_active
            .store(active, std::sync::atomic::Ordering::SeqCst);
        if let Ok(slot) = self.sync.try_lock()
            && let Some(runtime) = slot.as_ref()
        {
            runtime.coordinator.set_app_active(active);
        }
    }

    /// Reconnect the last production account, if one was saved.
    ///
    /// Returns `Ok(false)` when there is no saved session or the keychain no
    /// longer has its password. Any failure leaves the app on onboarding.
    async fn wait_for_restore(&self) {
        let mut ready = self.restored.subscribe();
        // Only waits while a restore is pending; returns at once when none was
        // requested because the sender then never flips the value.
        let _ = ready.wait_for(|done| *done).await;
    }

    pub async fn restore_session(&self) -> Result<bool, String> {
        let outcome = self.restore_saved_session().await;
        self.restored.send_replace(true);
        outcome
    }

    async fn restore_saved_session(&self) -> Result<bool, String> {
        let Some(saved) = SavedSession::load(self.data_dir()) else {
            return Ok(false);
        };
        match self
            .connect_exchange(
                &saved.endpoint,
                &saved.username,
                saved.domain.as_deref(),
                saved.mailbox.as_deref(),
            )
            .await
        {
            Ok(_) => Ok(true),
            Err(_) => Ok(false),
        }
    }

    async fn local_agent_for(
        &self,
        account_id: &str,
        email: &str,
        sync: Option<SyncCoordinator>,
        store: Arc<Store>,
        agent_store: Arc<SqliteConversationStore>,
    ) -> Result<Option<Arc<AgentRuntime>>, String> {
        // A developer override always wins, including over a saved provider.
        let override_model = std::env::var("MAIL_AGENT_LOCAL_MODEL").ok();
        let model = if override_model.is_some() {
            let url = std::env::var("MAIL_AGENT_LOCAL_MODEL_URL").ok();
            let Some(model) = local_model_config(override_model.as_deref(), url.as_deref())? else {
                return Ok(None);
            };
            (Arc::new(model) as Arc<dyn ChatModel>, AgentKind::LocalModel)
        } else {
            let selected = self.providers.lock().await.selected_model_or_none();
            let Some(model) = selected else {
                return Ok(None);
            };
            (model, AgentKind::Provider)
        };
        build_agent(
            account_id,
            email,
            self.mailbox.clone(),
            sync,
            store,
            agent_store,
            model.0,
            model.1,
            self.hide_secrets.clone(),
            self.redaction_stats.clone(),
            self.live.clone(),
        )
        .map(Some)
    }

    async fn agent_for_mock(
        &self,
        account_id: &str,
        sync: Option<SyncCoordinator>,
        store: Arc<Store>,
        agent_store: Arc<SqliteConversationStore>,
    ) -> Result<Arc<AgentRuntime>, String> {
        if let Some(agent) = self
            .local_agent_for(
                account_id,
                "demo@example.test",
                sync.clone(),
                store.clone(),
                agent_store.clone(),
            )
            .await?
        {
            return Ok(agent);
        }
        build_mock_agent(
            account_id,
            "demo@example.test",
            self.mailbox.clone(),
            sync,
            store,
            agent_store,
            self.hide_secrets.clone(),
            self.redaction_stats.clone(),
            self.live.clone(),
        )
    }

    /// Called with the connection lock so a mailbox cannot change underneath
    /// the provider switch. No mailbox connection or network call is needed.
    async fn apply_provider_model(&self, model: Option<Arc<dyn ChatModel>>) -> Result<(), String> {
        let mailbox = self.mailbox.lock().await.clone();
        let Some(mailbox) = mailbox else {
            return Ok(());
        };
        let sync = self.sync_coordinator().await;
        let mut agent = self.agent.lock().await;
        if let Some(model) = model {
            if let Some(runtime) = agent.as_ref() {
                runtime
                    .service
                    .set_model(model)
                    .map_err(|error| error.to_string())?;
                runtime.set_kind(AgentKind::Provider);
            } else {
                *agent = Some(build_agent(
                    &mailbox.id,
                    &mailbox.email,
                    self.mailbox.clone(),
                    sync,
                    mailbox.store.clone(),
                    mailbox.agent_store.clone(),
                    model,
                    AgentKind::Provider,
                    self.hide_secrets.clone(),
                    self.redaction_stats.clone(),
                    self.live.clone(),
                )?);
            }
        } else if mailbox.id.starts_with("mock-") {
            *agent = Some(build_mock_agent(
                &mailbox.id,
                &mailbox.email,
                self.mailbox.clone(),
                sync,
                mailbox.store.clone(),
                mailbox.agent_store.clone(),
                self.hide_secrets.clone(),
                self.redaction_stats.clone(),
                self.live.clone(),
            )?);
        } else {
            *agent = None;
        }
        Ok(())
    }

    /// Raw bytes for one attachment, cached in memory for repeat opens.
    pub async fn attachment_bytes(
        &self,
        account_id: &str,
        attachment_id: &str,
    ) -> Result<Vec<u8>, String> {
        let attachment_id = attachment_id.trim();
        if attachment_id.is_empty() || attachment_id.len() > 2048 {
            return Err("Invalid attachment identifier".into());
        }
        let key = format!("{account_id}:{attachment_id}");
        if let Some(bytes) = self.attachments.get(&key) {
            return Ok(bytes);
        }
        let state = self
            .mailbox
            .lock()
            .await
            .clone()
            .filter(|state| state.id == account_id)
            .ok_or("Mailbox is not connected")?;
        let attachment = {
            let mut client = state.client.lock().await;
            client
                .get_attachment(&mail_agent_ews::AttachmentId::new(attachment_id))
                .await
                .map_err(|_| "The attachment could not be loaded")?
        };
        let bytes = attachment.content.ok_or("The attachment has no content")?;
        self.attachments.put(key, bytes.clone());
        Ok(bytes)
    }

    /// Fetches remote images through the native proxy.
    pub async fn load_remote_images(&self, urls: Vec<String>) -> Result<Value, String> {
        let images = attachments::fetch_remote_images(&urls).await?;
        serde_json::to_value(images).map_err(|_| "Could not serialize the images".to_owned())
    }

    /// Persists "Always show from this sender".
    pub async fn set_trusted_image_sender(&self, email: &str, trusted: bool) -> Result<(), String> {
        let email = email.trim().to_ascii_lowercase();
        if email.is_empty()
            || email.len() > 320
            || !email.contains('@')
            || email.chars().any(char::is_control)
        {
            return Err("Invalid sender address".into());
        }
        {
            let mut senders = self.trusted_senders.lock().await;
            senders.retain(|sender| sender != &email);
            if trusted {
                senders.push(email);
                senders.sort();
            }
        }
        self.save_trusted_senders()
    }

    /// The current trusted image senders, for bootstrap.
    pub fn trusted_image_senders(&self) -> Vec<String> {
        self.trusted_senders
            .try_lock()
            .map(|senders| senders.clone())
            .unwrap_or_default()
    }

    fn save_trusted_senders(&self) -> Result<(), String> {
        let senders = self.trusted_image_senders();
        let raw = serde_json::to_vec(&senders)
            .map_err(|_| "Could not save trusted senders".to_owned())?;
        std::fs::write(trusted_senders_path(self.data_dir()), raw)
            .map_err(|_| "Could not save trusted senders".to_owned())
    }

    pub async fn dispatch(&self, request: Value) -> Result<Value, String> {
        self.dispatch_inner(request).await
    }

    async fn dispatch_inner(&self, request: Value) -> Result<Value, String> {
        if matches!(
            request.get("op").and_then(Value::as_str),
            Some(
                "get_auto_reply"
                    | "set_auto_reply"
                    | "list_inbox_rules"
                    | "create_inbox_rule"
                    | "set_inbox_rule_enabled"
                    | "delete_inbox_rule"
            )
        ) {
            let request: mailbox_settings::MailboxSettingsRequest =
                serde_json::from_value(request).map_err(|_| "Invalid mailbox settings command")?;
            let state = self
                .mailbox
                .lock()
                .await
                .clone()
                .filter(|state| state.id == request.account_id())
                .ok_or("Mailbox is not connected")?;
            let mut client = state.client.lock().await;
            return request
                .execute(&mut client)
                .await
                .map_err(|error| error.to_string());
        }
        let request = serde_json::from_value(request)
            .map_err(|_| "Unsupported or invalid mailbox command".to_owned())?;
        match request {
            Request::ListCalendarEvents {
                account_id,
                start,
                end,
            } => {
                let state = self.mailbox_for(&account_id).await?;
                let mut client = state.client.lock().await;
                let mut calendar = calendar::CalendarService::discover(&mut client)
                    .await
                    .map_err(|error| error.to_string())?;
                let events = calendar
                    .list(&start, &end)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(json!({"events": events}))
            }
            Request::SaveCalendarEvent { account_id, event } => {
                let state = self.mailbox_for(&account_id).await?;
                let mut client = state.client.lock().await;
                let mut calendar = calendar::CalendarService::discover(&mut client)
                    .await
                    .map_err(|error| error.to_string())?;
                let event = calendar
                    .save(&event)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(json!({"event": event}))
            }
            Request::DeleteCalendarEvent {
                account_id,
                event_id,
            } => {
                let state = self.mailbox_for(&account_id).await?;
                let mut client = state.client.lock().await;
                let mut calendar = calendar::CalendarService::discover(&mut client)
                    .await
                    .map_err(|error| error.to_string())?;
                calendar
                    .delete(&event_id)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(json!({"deleted": true}))
            }
            Request::Ping {} => Ok(json!({ "status": "ok" })),
            Request::UpdateSettings { patch } => {
                let (settings, paused_changed, paused) = {
                    let mut preferences = self.preferences.lock().await;
                    let was_paused = preferences
                        .get("syncPaused")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    settings::apply(&mut preferences, patch)?;
                    let paused = preferences
                        .get("syncPaused")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    settings::save(self.data_dir(), &preferences);
                    (preferences.clone(), was_paused != paused, paused)
                };
                self.hide_secrets.store(
                    settings
                        .get("hideSecrets")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                    Ordering::Relaxed,
                );
                if paused_changed && let Some(sync) = self.sync_coordinator().await {
                    if paused {
                        let _ = sync.pause().await;
                    } else {
                        let _ = sync.resume().await;
                    }
                }
                let triage_paused = settings
                    .get("triagePaused")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if triage_paused {
                    self.triage.cancel_running().await;
                } else {
                    self.triage.wake.notify_waiters();
                }
                if let Some(state) = self.mailbox.lock().await.clone() {
                    self.ensure_triage_worker(&state.id).await;
                }
                Ok(json!({"settings": settings}))
            }
            Request::ProviderList {} => {
                let list = self.providers.lock().await.list();
                json_response(list)
            }
            Request::ProviderSave { profile } => {
                let _connect = self.connect.lock().await;
                let kind = profile.kind;
                let registry = self.providers.lock().await;
                let mut list = registry.save(profile)?;
                // A saved provider becomes the active one. The developer
                // override keeps its model and leaves the selection alone.
                let model = if provider_env_override() {
                    None
                } else {
                    let (selected, model) = registry.select(Some(kind))?;
                    list = selected;
                    Some(model)
                };
                drop(registry);
                if let Some(model) = model {
                    self.apply_provider_model(model).await?;
                }
                self.triage.clear_auth_error().await;
                self.triage.wake.notify_waiters();
                json_response(list)
            }
            Request::ProviderRemove { kind } => {
                let _connect = self.connect.lock().await;
                self.provider_auth.cancel(kind).await?;
                let registry = self.providers.lock().await;
                let was_selected = registry.selected() == Some(kind);
                if kind == providers::ProviderKind::Codex {
                    registry
                        .codex_sessions()
                        .disconnect()
                        .await
                        .map_err(|error| error.message)?;
                }
                let list = registry.remove(kind)?;
                drop(registry);
                if was_selected && !provider_env_override() {
                    self.apply_provider_model(None).await?;
                }
                self.triage.cancel_running().await;
                self.triage.wake.notify_waiters();
                json_response(list)
            }
            Request::ProviderModels {
                kind,
                base_url,
                preset,
                api_key,
            } => {
                let result = if kind == providers::ProviderKind::Codex {
                    let model = { self.providers.lock().await.codex_model(true)? };
                    model.list_models().await
                } else {
                    let draft = providers::CatalogDraft {
                        base_url,
                        preset,
                        api_key,
                    };
                    let model = { self.providers.lock().await.catalog_model(kind, draft)? };
                    model.list_models().await
                };
                match result {
                    Ok(models) => Ok(json!({"models": models})),
                    Err(error) => Ok(json!({
                        "models": [],
                        "error": providers::error_view(&error)
                    })),
                }
            }
            Request::ProviderTest { kind } => {
                let result = if kind == providers::ProviderKind::Codex {
                    let model = { self.providers.lock().await.codex_model(false)? };
                    model.test_connection().await
                } else {
                    let model = { self.providers.lock().await.compat_model(kind)? };
                    model.test_connection().await
                };
                match result {
                    Ok(_) => Ok(json!({
                        "ok": true,
                        "message": "Connection works. The model called the test tool. You're ready to chat."
                    })),
                    Err(error) => Ok(json!({
                        "ok": false,
                        "error": providers::error_view(&error)
                    })),
                }
            }
            Request::ProviderSelect { kind } => {
                if provider_env_override() {
                    return Err(
                        "The MAIL_AGENT_LOCAL_MODEL developer override is active. Remove it to use a provider."
                            .into(),
                    );
                }
                let _connect = self.connect.lock().await;
                let (list, model) = {
                    let registry = self.providers.lock().await;
                    registry.select(kind)?
                };
                self.apply_provider_model(model).await?;
                json_response(list)
            }
            Request::ProviderAuthStart { kind, device } => {
                let _connect = self.connect.lock().await;
                let view = self.provider_auth.start(kind, device).await?;
                json_response(view)
            }
            Request::ProviderAuthStatus { kind } | Request::ProviderAuthOpen { kind } => {
                let view = self.provider_auth.status(kind).await?;
                json_response(view)
            }
            Request::ProviderAuthCancel { kind } => {
                let view = self.provider_auth.cancel(kind).await?;
                json_response(view)
            }
            Request::SaveDraft { draft } => {
                if let Err(error) = draft.validate_for_save() {
                    return json_response(composer::SendOutcome::rejected(error));
                }
                let state = match self.mailbox_for(&draft.account_id).await {
                    Ok(state) => state,
                    Err(error) => return json_response(composer::SendOutcome::rejected(error)),
                };
                let saved = {
                    let mut client = state.client.lock().await;
                    let receipt = match reserve_composer_write(&state.store, &draft) {
                        Ok(receipt) => receipt,
                        Err(outcome) => return json_response(outcome),
                    };
                    let saved = draft.save(&mut client).await;
                    if !saved
                        .as_ref()
                        .is_err_and(|error| error.may_have_succeeded())
                    {
                        let _ = state.store.release_composer_write(&receipt);
                    }
                    match saved {
                        Ok(saved) => saved,
                        Err(error) => {
                            return json_response(composer::SendOutcome::from_draft_error(error));
                        }
                    }
                };
                let synced = self.request_sync(SyncRequest::All).await.is_ok();
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default();
                Ok(
                    json!({"status":"confirmed","draftId":saved.draft_id,"savedAt":presentation::iso8601_from_unix_millis(now.as_millis() as i64),"needsReconcile":!synced}),
                )
            }
            Request::SendMessage { draft } => {
                if let Err(error) = draft.validate_for_send() {
                    return json_response(composer::SendOutcome::rejected(error));
                }
                let state = match self.mailbox_for(&draft.account_id).await {
                    Ok(state) => state,
                    Err(error) => return json_response(composer::SendOutcome::rejected(error)),
                };
                if let Err(error) = draft.validate_sender(&state.email) {
                    return json_response(composer::SendOutcome::rejected(error));
                }
                let (sent, receipt) = {
                    let mut client = state.client.lock().await;
                    let receipt = if draft.reply_to.is_none() {
                        match reserve_composer_write(&state.store, &draft) {
                            Ok(receipt) => Some(receipt),
                            Err(outcome) => return json_response(outcome),
                        }
                    } else {
                        // Keep W1's original staging and recovery policy.
                        None
                    };
                    match draft.send(&mut client).await {
                        Ok(sent) => {
                            if let Some(receipt) = &receipt {
                                let _ = state.store.confirm_composer_send(receipt);
                            }
                            (sent, receipt)
                        }
                        Err(error) => {
                            let outcome = composer::SendOutcome::from_draft_error(error);
                            if let (composer::SendOutcome::Rejected { .. }, Some(receipt)) =
                                (&outcome, &receipt)
                            {
                                let _ = state.store.release_composer_write(receipt);
                            }
                            return json_response(outcome);
                        }
                    }
                };
                let synced = match sent_folder_id(&state.store) {
                    Some(sent_id) => self
                        .request_sync(SyncRequest::Folder(sent_id))
                        .await
                        .is_ok(),
                    None => self.request_sync(SyncRequest::All).await.is_ok(),
                };
                // Exchange confirms a send without an item id, so the id is
                // optional. A confirmed send never becomes a failure just
                // because the following read-only sync cannot reconcile it.
                json_response(composer::SendOutcome::Confirmed {
                    message_id: sent.message_id,
                    undo_seconds: 0,
                    needs_reconcile: !synced,
                    receipt,
                })
            }
            Request::AcknowledgeComposerSend {
                account_id,
                receipt,
            } => {
                let state = self.mailbox_for(&account_id).await?;
                let acknowledged = state
                    .store
                    .acknowledge_composer_send(&receipt)
                    .map_err(|_| "Could not record send confirmation")?;
                Ok(json!({"acknowledged":acknowledged}))
            }
            Request::ResolveRecipients { query } => {
                Ok(json!({"contacts": self.resolve_people(&query).await?}))
            }
            Request::ListPeople { query } | Request::SearchPeople { query } => Ok(
                json!({"people": self.resolve_people(query.as_deref().unwrap_or_default()).await?}),
            ),
            Request::GetConversation {
                account_id,
                conversation_id,
            } => {
                let state = self.mailbox_for(&account_id).await?;
                let items = mail_items_only(
                    &state.store,
                    state
                        .store
                        .list_conversation_items(&conversation_id)
                        .map_err(|_| "Could not read the conversation")?,
                );
                if items.is_empty() {
                    return Err("Conversation not found".to_owned());
                }
                let mut messages = Vec::new();
                for item in items {
                    let body = state
                        .ensure_body(&item.id)
                        .await
                        .map_err(|_| "Could not load the message body")?;
                    let attachments = state
                        .store
                        .list_attachments(&item.id)
                        .map_err(|_| "Could not read attachments")?;
                    let mut message = presentation::message_from_store(
                        &item,
                        body.as_ref(),
                        &attachments,
                        state.account_id(),
                        Some(state.email.as_str()),
                    );
                    state.flag_superseded_meeting(&mut message);
                    messages.push(message);
                }
                // Read the rows again so the summary sees the recipients,
                // attachment flags, follow-up flags and unique previews the fetch just wrote.
                let updated = mail_items_only(
                    &state.store,
                    state
                        .store
                        .list_conversation_items(&conversation_id)
                        .map_err(|_| "Could not read the conversation")?,
                );
                let mut summary = presentation::conversation_summary_from_store_items(
                    &updated,
                    state.account_id(),
                )
                .ok_or("Conversation not found")?;
                let flags: std::collections::HashMap<_, _> = updated
                    .iter()
                    .map(|item| (item.id.as_str(), item.flagged == Some(true)))
                    .collect();
                for message in &mut messages {
                    if let Some(&flagged) = flags.get(message.id.as_str()) {
                        message.flagged = flagged;
                    }
                }
                // Hide quoted history that already has its own card.
                presentation::dedupe_quoted(&mut messages);
                let snapshot = self.categories_snapshot(&state).await;
                for message in &mut messages {
                    categories::enrich_message(message, &snapshot.colors);
                }
                categories::enrich_summary(&mut summary, &snapshot.colors);
                let preferences = self.preferences.lock().await.clone();
                if state
                    .store
                    .get_triage_result(&conversation_id)
                    .ok()
                    .flatten()
                    .is_none()
                {
                    self.maybe_enqueue_on_open(&state, &preferences, &conversation_id)
                        .await;
                }
                if let Some(record) = state
                    .store
                    .get_triage_result(&conversation_id)
                    .ok()
                    .flatten()
                {
                    let row_summary = preferences
                        .get("triageRowSummary")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    triage_service::apply_triage_to_summary(&mut summary, &record, row_summary);
                }
                let triage = triage_service::triage_result_view(
                    &self.triage,
                    &state,
                    &preferences,
                    &conversation_id,
                    &snapshot.colors,
                )
                .await;
                Ok(json!({"summary": summary, "messages": messages, "triage": triage}))
            }
            Request::MarkRead { account_id, ids } => {
                self.mutate(account_id, ids, Mutation::Read(true)).await
            }
            Request::MarkUnread { account_id, ids } => {
                self.mutate(account_id, ids, Mutation::Read(false)).await
            }
            Request::CategorizeMessages {
                account_id,
                ids,
                add,
                remove,
                source,
            } => {
                let _ = source;
                if add.len() > 50 || remove.len() > 50 {
                    return Err("Too many categories".into());
                }
                let add = triage_service::normalize_category_names(&add)?;
                let remove = triage_service::normalize_category_names(&remove)?;
                self.mutate(account_id, ids, Mutation::Categories { add, remove })
                    .await
            }
            Request::ToggleFlag {
                account_id,
                ids,
                value,
            } => self.set_message_flag(&account_id, &ids, value).await,
            Request::ArchiveMessages { account_id, ids } => {
                self.mutate(account_id, ids, Mutation::Archive).await
            }
            Request::DeleteMessages { account_id, ids } => {
                self.mutate(account_id, ids, Mutation::Delete).await
            }
            Request::MoveMessages {
                account_id,
                ids,
                folder_id,
            } => {
                self.mutate(account_id, ids, Mutation::Move(folder_id))
                    .await
            }
            Request::CreateFolder {
                account_id,
                parent_folder_id,
                name,
            } => {
                self.write_folder(
                    &account_id,
                    folders::FolderWrite::Create {
                        parent_folder_id,
                        name,
                    },
                )
                .await
            }
            Request::RenameFolder {
                account_id,
                folder_id,
                expected_name,
                name,
            } => {
                self.write_folder(
                    &account_id,
                    folders::FolderWrite::Rename {
                        folder_id,
                        expected_name,
                        name,
                    },
                )
                .await
            }
            Request::DeleteFolder {
                account_id,
                folder_id,
                confirmed_name,
                confirmed_parent_id,
                confirmed,
            } => {
                if !confirmed {
                    return Err(folders::CONFIRMATION_REQUIRED.into());
                }
                self.write_folder(
                    &account_id,
                    folders::FolderWrite::Delete {
                        folder_id,
                        confirmed_name,
                        confirmed_parent_id,
                    },
                )
                .await
            }
            Request::RespondToMeeting {
                account_id,
                message_id,
                response,
            } => {
                let answer = match response {
                    presentation::MeetingResponse::Accepted => {
                        mail_agent_ews::MeetingResponse::Accept
                    }
                    presentation::MeetingResponse::Tentative => {
                        mail_agent_ews::MeetingResponse::Tentative
                    }
                    presentation::MeetingResponse::Declined => {
                        mail_agent_ews::MeetingResponse::Decline
                    }
                    presentation::MeetingResponse::NeedsAction => {
                        return Err("Choose Accept, Tentative or Decline".into());
                    }
                };
                let state = self.mailbox_for(&account_id).await?;
                if state
                    .store
                    .get_item(&message_id)
                    .map_err(|_| "Could not read the local message")?
                    .is_none()
                {
                    return Err("Message not found".into());
                }
                // Only a current invitation can be answered. The organizer's
                // update may be in the mailbox but not yet in the store, so
                // pull the Inbox first; a failure here is not fatal because the
                // checks below still decide.
                let _ = self.request_sync(SyncRequest::Inbox).await;
                // The stored copy can predate an update from the organizer, so
                // ask the server for the invitation as it is now before
                // anything is sent. A failed read sends nothing.
                let mut refreshed = state.refetch_body(&message_id).await;
                if matches!(refreshed, Err(sync::SyncError::StaleDetails)) {
                    // The server's copy is newer than the stored row: the
                    // invitation changed since the last sync. Sync once so the
                    // row catches up, then read it again.
                    let _ = self.request_sync(SyncRequest::All).await;
                    refreshed = state.refetch_body(&message_id).await;
                }
                let body =
                    refreshed.map_err(|_| "Could not confirm the invitation is still current")?;
                let item = state
                    .store
                    .get_item(&message_id)
                    .map_err(|_| "Could not read the local message")?
                    .ok_or("Message not found")?;
                let from = item
                    .sender
                    .as_ref()
                    .map(presentation::contact_from_store)
                    .unwrap_or_else(presentation::unknown_contact);
                let meeting = presentation::meeting_from_store(&item, body.as_ref(), &from)
                    .ok_or("This message is not a meeting invitation")?;
                if meeting.kind != Some(presentation::MeetingKind::Request) {
                    return Err("Only a meeting invitation can be answered".into());
                }
                if meeting.out_of_date == Some(true) {
                    return Err("This invitation was replaced by a newer one".into());
                }
                // The server may not mark the older request out of date. A
                // later request or cancellation for the same meeting occurrence
                // in this mailbox means this one must not be answered. If that
                // cannot be read, nothing is sent.
                if state
                    .store
                    .meeting_replacement(&message_id)
                    .map_err(|_| "Could not confirm the invitation is still current")?
                    .is_some()
                {
                    return Err("This invitation was replaced by a newer one".into());
                }
                let change_key = state
                    .store
                    .get_item_change_key(&message_id)
                    .map_err(|_| "Could not read the message revision")?;
                let id = match change_key {
                    Some(key) => mail_agent_ews::ItemId::with_change_key(message_id.clone(), key),
                    None => mail_agent_ews::ItemId::new(message_id.clone()),
                };
                {
                    let mut client = state.client.lock().await;
                    writes::UserMailbox::new(&mut client)
                        .respond_to_meeting(&id, answer)
                        .await
                        .map_err(|error| {
                            // A write is never retried: it may have reached the
                            // organizer. Say so, and keep server text out.
                            synclog::line(format_args!(
                                "meeting response failed: {}",
                                synclog::mail_error(&error)
                            ));
                            "The response could not be sent. Check your mailbox before trying again"
                                .to_owned()
                        })?;
                }
                // The answer is on its way to the organizer. Pull the changes
                // so the invitation and the calendar reflect it, then reload
                // the message so the card shows what was sent.
                let _ = self.request_sync(SyncRequest::All).await;
                let item = state
                    .store
                    .get_item(&message_id)
                    .map_err(|_| "Could not read the local message")?
                    .unwrap_or(item);
                let body = state.ensure_body(&message_id).await.ok().flatten().or(body);
                let attachments = state
                    .store
                    .list_attachments(&message_id)
                    .unwrap_or_default();
                let mut message = presentation::message_from_store(
                    &item,
                    body.as_ref(),
                    &attachments,
                    state.account_id(),
                    Some(state.email.as_str()),
                );
                // Exchange moves the invitation out of the Inbox once it is
                // answered, so it may be gone locally; the card still has to
                // show what the user chose.
                if let Some(card) = message.meeting.as_mut()
                    && card.kind == Some(presentation::MeetingKind::Request)
                {
                    card.my_response = response;
                }
                Ok(json!({"message": message}))
            }
            Request::GetMessage {
                account_id,
                message_id,
            } => {
                let state = self.mailbox_for(&account_id).await?;
                let item = state
                    .store
                    .get_item(&message_id)
                    .map_err(|_| "Could not read the local message")?
                    .ok_or("Message not found")?;
                let body = state
                    .ensure_body(&message_id)
                    .await
                    .map_err(|_| "Could not load the message body")?;
                let attachments = state
                    .store
                    .list_attachments(&message_id)
                    .map_err(|_| "Could not read attachments")?;
                let refreshed = state.store.get_item(&message_id).ok().flatten();
                let mut item = item;
                if let Some(refreshed) = refreshed {
                    item.flagged = refreshed.flagged;
                }
                let mut message = presentation::message_from_store(
                    &item,
                    body.as_ref(),
                    &attachments,
                    state.account_id(),
                    Some(state.email.as_str()),
                );
                state.flag_superseded_meeting(&mut message);
                let snapshot = self.categories_snapshot(&state).await;
                categories::enrich_message(&mut message, &snapshot.colors);
                Ok(json!({"message": message}))
            }
            Request::SyncAction { action, folder_id } => match action.as_str() {
                "folder" => {
                    // Opening a folder, or coming back to the window, pulls
                    // that folder's changes. The coordinator merges duplicates,
                    // so a burst of calls costs one sync.
                    let folder_id = folder_id.ok_or("Choose a folder to refresh")?;
                    let sync = self
                        .sync_coordinator()
                        .await
                        .ok_or("Mailbox is not connected")?;
                    let request = {
                        let state = self.mailbox.lock().await.clone();
                        match state {
                            Some(state) if folder_id == state.inbox_id => SyncRequest::Inbox,
                            Some(state)
                                if state.store.get_folder(&folder_id).ok().flatten().is_some() =>
                            {
                                SyncRequest::Folder(folder_id)
                            }
                            _ => return Err("Folder not found".into()),
                        }
                    };
                    sync.request(request)
                        .await
                        .map_err(|failure| failure.message)?;
                    Ok(
                        json!({"sync":{"status":sync.status().as_str(),"message":"Folder synchronized"}}),
                    )
                }
                "now" => {
                    let sync = self
                        .sync_coordinator()
                        .await
                        .ok_or("Mailbox is not connected")?;
                    sync.sync_now().await.map_err(|failure| failure.message)?;
                    Ok(
                        json!({"sync":{"status":sync.status().as_str(),"message":"Mailbox synchronized"}}),
                    )
                }
                "pause" => {
                    let sync = self
                        .sync_coordinator()
                        .await
                        .ok_or("Mailbox is not connected")?;
                    sync.pause().await.map_err(|failure| failure.message)?;
                    self.persist_sync_paused(true).await?;
                    Ok(json!({"sync":{"status":"paused","message":"Background sync paused"}}))
                }
                "resume" => {
                    let sync = self
                        .sync_coordinator()
                        .await
                        .ok_or("Mailbox is not connected")?;
                    sync.resume().await.map_err(|failure| failure.message)?;
                    self.persist_sync_paused(false).await?;
                    Ok(
                        json!({"sync":{"status":sync.status().as_str(),"message":"Background sync resumed"}}),
                    )
                }
                _ => Err("Unsupported sync action".into()),
            },
            Request::Search {
                account_id,
                query,
                limit,
                server,
            } => {
                if server == Some(true) {
                    return Err("Server search is not available".into());
                }
                let state = self.mailbox_for(&account_id).await?;
                let (text, category) = split_category_query(&query);
                let (mut items, total) = list_items(
                    &state,
                    SearchQuery {
                        text,
                        category,
                        limit: limit.unwrap_or(50).clamp(1, 100),
                        ..SearchQuery::default()
                    },
                )?;
                self.enrich_summaries(&state, &mut items).await;
                Ok(json!({"items":items,"total":total,"serverSearched":false}))
            }
            Request::ListConversations {
                account_id,
                folder_id,
                offset,
                limit,
                query,
                filter,
                sort,
                focused,
                smart_view,
                category,
            } => {
                let state = self.mailbox_for(&account_id).await?;
                let offset = offset.unwrap_or(0);
                let requested_folder = folder_id.clone().unwrap_or_default();
                let _ = sort;
                let cross_folder = smart_view.is_some() || category.is_some();
                let focused = match focused {
                    None | Some(Value::Null) => None,
                    Some(Value::Bool(value)) => Some(value),
                    Some(Value::String(value)) if value == "focused" => Some(true),
                    Some(Value::String(value)) if value == "other" => Some(false),
                    Some(_) => return Err("Invalid focused filter".into()),
                };
                let smart_view = match smart_view.as_deref() {
                    Some(value) => Some(
                        mail_agent_intel::TriageView::parse(value)
                            .map(|view| view.as_str().to_owned())
                            .ok_or("Invalid smart view")?,
                    ),
                    None => None,
                };
                let category = category
                    .map(|name| mail_agent_intel::category_name_key(&name))
                    .filter(|key| !key.is_empty());
                let exclude_folders = if cross_folder {
                    triage_service::excluded_mail_folder_ids(&state.store)
                } else {
                    Vec::new()
                };
                let (mut items, total) = list_items(
                    &state,
                    SearchQuery {
                        text: query.unwrap_or_default(),
                        folder_id: if cross_folder {
                            None
                        } else {
                            Some(requested_folder.clone())
                        },
                        cross_folder,
                        exclude_folders,
                        category,
                        triage_view: smart_view,
                        focused,
                        offset,
                        limit: limit.unwrap_or(50).clamp(1, 100),
                        unread_only: filter.as_ref().and_then(Value::as_str) == Some("unread"),
                        flagged_only: filter
                            .as_ref()
                            .and_then(|filter| filter.get("flagged"))
                            .and_then(Value::as_bool)
                            == Some(true),
                        ..SearchQuery::default()
                    },
                )?;
                self.enrich_summaries(&state, &mut items).await;
                let has_more = u64::from(offset) + (items.len() as u64) < total;
                if synclog::enabled() {
                    synclog::line(format_args!(
                        "list: folder {} inbox={} offset={} returned={} total={}",
                        synclog::tag(&requested_folder),
                        requested_folder == state.inbox_id,
                        offset,
                        items.len(),
                        total
                    ));
                }
                Ok(json!({"hasMore": has_more, "items": items, "total": total}))
            }
            Request::AgentThreads {} => {
                let runtime = self.agent_runtime().await?;
                let response = runtime
                    .service
                    .threads()
                    .await
                    .map_err(|error| error.to_string())?;
                json_response(response)
            }
            Request::AgentThread { thread_id } => {
                let runtime = self.agent_runtime().await?;
                let response = runtime
                    .service
                    .thread(&thread_id)
                    .await
                    .map_err(|error| error.to_string())?;
                json_response(response)
            }
            Request::AgentNewThread {} => {
                let runtime = self.agent_runtime().await?;
                let response = runtime
                    .service
                    .new_thread()
                    .await
                    .map_err(|error| error.to_string())?;
                json_response(response)
            }
            Request::AgentSend {
                thread_id,
                text,
                context,
            } => {
                let runtime = self.agent_runtime().await?;
                self.agent_streaming.fetch_add(1, Ordering::SeqCst);
                let result = runtime
                    .service
                    .send(AgentSendRequest {
                        thread_id,
                        text,
                        context,
                    })
                    .await;
                self.agent_streaming.fetch_sub(1, Ordering::SeqCst);
                let response = result.map_err(|error| error.to_string())?;
                json_response(response)
            }
            Request::AgentStop { thread_id } => {
                let runtime = self.agent_runtime().await?;
                let response = runtime
                    .service
                    .stop(&thread_id)
                    .await
                    .map_err(|error| error.to_string())?;
                json_response(response)
            }
            Request::AgentFixtureDraft { thread_id } => {
                self.start_fixture_draft_demo(thread_id).await
            }
            Request::ActivityList { source, decision } => {
                let runtime = self.agent_runtime().await?;
                let response = runtime
                    .service
                    .activity(ActivityQuery { source, decision })
                    .await
                    .map_err(|error| error.to_string())?;
                json_response(response)
            }
            Request::Bootstrap { account_id } => {
                self.wait_for_restore().await;
                let mut agent_threads = Vec::new();
                let mut agent_approval = Value::Null;
                let mut agent_mode: Option<&'static str> = None;
                {
                    let agent = self.agent.lock().await;
                    if let Some(runtime) = agent.as_ref() {
                        agent_mode = Some(runtime.kind().label());
                        let threads = runtime
                            .service
                            .threads()
                            .await
                            .map_err(|error| error.to_string())?;
                        let pending = runtime
                            .service
                            .approval_list()
                            .await
                            .map_err(|error| error.to_string())?;
                        agent_approval =
                            serde_json::to_value(pending.approval).unwrap_or(Value::Null);
                        agent_threads = threads.threads;
                    }
                }
                let active_thread = agent_threads.first().cloned();

                let state = self
                    .mailbox
                    .lock()
                    .await
                    .clone()
                    .filter(|state| account_id.as_ref().is_none_or(|id| id == &state.id));
                let mut accounts = Vec::new();
                let mut folders = Vec::new();
                let mut calendars = Vec::new();
                let connected = state.is_some();
                if let Some(state) = state.as_ref() {
                    accounts.push(json!({
                        "id": state.id,
                        "displayName": state.display_name,
                        "email": state.email,
                        "color": "blue",
                        "server": state.endpoint,
                        "signInMethod": state.sign_in_method,
                        "status": "ok",
                        "unread": 0
                    }));
                    for folder in state
                        .store
                        .list_folders()
                        .map_err(|_| "Could not load folders")?
                    {
                        if folder.folder_class.as_deref() == Some("IPF.Appointment") {
                            calendars.push(presentation::calendar_from_store_folder(
                                &folder,
                                presentation::CategoryColor::Blue,
                            ));
                            continue;
                        }
                        // Contacts, tasks, notes and the hidden recipient cache
                        // are not mail. They have no messages to list, so they
                        // do not belong in the folder tree.
                        if !sync::is_mail_folder(folder.folder_class.as_deref()) {
                            continue;
                        }
                        let label = folder.display_name.to_ascii_lowercase().replace(' ', "");
                        let kind = if folder.id == state.inbox_id {
                            presentation::FolderKind::Inbox
                        } else {
                            presentation::FolderKind::from_distinguished_id(&folder.id)
                                .or_else(|| presentation::FolderKind::from_distinguished_id(&label))
                                .unwrap_or(presentation::FolderKind::Custom)
                        };
                        folders.push(presentation::folder_from_store(&folder, &state.id, kind));
                    }
                }
                let preferences = self.preferences.lock().await.clone();
                let mut banners = Vec::new();
                if agent_mode == Some(AgentKind::MockExchangeSafeFixture.label()) {
                    banners.push(json!({
                        "id": "agent-fixture",
                        "kind": "provider",
                        "message": "The assistant is using the safe Mock Exchange fixture; it does not use a real model."
                    }));
                } else if agent_mode == Some(AgentKind::LocalModel.label()) {
                    banners.push(json!({
                        "id": "agent-local",
                        "kind": "provider",
                        "message": "The assistant is using an explicitly configured model on this computer. Only enable this for a model server you trust."
                    }));
                }
                let sync = self
                    .sync_snapshot()
                    .await
                    .map(|state| {
                        json!({
                            "status": state.status.as_str(),
                            "lastSyncedAt": state.last_synced_at,
                            "lastError": state.last_error,
                            "paused": state.paused,
                            "stream": state.stream
                        })
                    })
                    .unwrap_or_else(|| json!({"status": "idle", "message": "Ready"}));
                let (categories_json, smart_view_counts, triage_status_value) = if let Some(state) =
                    state.as_ref()
                {
                    let snapshot = self.refresh_categories_snapshot(state).await;
                    let mut counts = serde_json::Map::new();
                    for label in [
                        "needs-reply",
                        "waiting-reply",
                        "needs-action",
                        "fyi",
                        "newsletter",
                        "notification",
                        "done",
                    ] {
                        counts.insert(label.to_owned(), json!(0));
                    }
                    for (view, count) in state.store.triage_view_counts().unwrap_or_default() {
                        counts.insert(view, json!(count));
                    }
                    let status = triage_service::triage_status(&self.triage, &state.store).await;
                    (
                        serde_json::to_value(snapshot.categories).unwrap_or_else(|_| json!([])),
                        Value::Object(counts),
                        serde_json::to_value(status).unwrap_or(Value::Null),
                    )
                } else {
                    (json!([]), json!({}), Value::Null)
                };
                if let Some(error) = self.triage.auth_error.lock().await.clone() {
                    banners.push(json!({
                        "id": "triage-provider",
                        "kind": "provider",
                        "message": error
                    }));
                }
                Ok(json!({
                    "accounts": accounts,
                    "folders": folders,
                    "categories": categories_json,
                    "smartViewCounts": smart_view_counts,
                    "triageStatus": triage_status_value,
                    "calendars": calendars,
                    "settings": preferences,
                    "sync": sync,
                    "onboarding": {"complete": connected, "step": 1},
                    "agent": {
                        "threads": agent_threads,
                        "activeThread": active_thread,
                        "approval": agent_approval,
                        "mode": agent_mode
                    },
                    "tasks": [],
                    "banners": banners,
                    "trustedImageSenders": self.trusted_image_senders()
                }))
            }
            Request::ListCategories { account_id } => {
                let state = self.mailbox_for(&account_id).await?;
                let snapshot = self.refresh_categories_snapshot(&state).await;
                json_response(categories::CategoriesResponse {
                    categories: snapshot.categories,
                    uncatalogued: snapshot.uncatalogued,
                    source: snapshot.source,
                })
            }
            Request::SaveCategory {
                account_id,
                name,
                color,
                description,
                ai_enabled,
            } => {
                let state = self.mailbox_for(&account_id).await?;
                let category = categories::save_category(
                    &state,
                    &name,
                    &color,
                    description.as_deref(),
                    ai_enabled,
                )
                .await?;
                let _ = self.refresh_categories_snapshot(&state).await;
                Ok(json!({"category": category}))
            }
            Request::DeleteCategory { account_id, name } => {
                let state = self.mailbox_for(&account_id).await?;
                let deleted = categories::delete_category(&state, &name).await?;
                let _ = self.refresh_categories_snapshot(&state).await;
                Ok(json!({"deleted": deleted}))
            }
            Request::TriageStatus {} => {
                let state = self.connected_mailbox().await?;
                let status = triage_service::triage_status(&self.triage, &state.store).await;
                json_response(status)
            }
            Request::TriageSetModel {
                provider,
                model,
                context_window,
                consent_host,
            } => {
                self.triage_set_model_op(provider, model, context_window, consent_host)
                    .await
            }
            Request::TriageRun {
                account_id,
                conversation_id,
                force_summary,
            } => {
                let state = self.mailbox_for(&account_id).await?;
                let preferences = self.preferences.lock().await.clone();
                let Some(config) = triage_service::parse_triage_model(&preferences) else {
                    return Err("triage_off".into());
                };
                if triage_service::model_availability(&self.triage, &config)
                    .await
                    .is_err()
                {
                    return Err("triage_unavailable".into());
                }
                let exists = !mail_items_only(
                    &state.store,
                    state
                        .store
                        .list_conversation_items(&conversation_id)
                        .unwrap_or_default(),
                )
                .is_empty()
                    || state
                        .store
                        .get_item(&conversation_id)
                        .ok()
                        .flatten()
                        .is_some();
                if !exists {
                    return Err("Conversation not found".into());
                }
                let now = mail_agent_store::now_millis();
                state
                    .store
                    .enqueue_triage(&mail_agent_store::TriageQueueEntry {
                        conversation_id,
                        reason: "user".to_owned(),
                        enqueued_at: now,
                        not_before: now,
                        attempts: 0,
                        force_summary: force_summary.unwrap_or(false),
                    })
                    .map_err(|_| "Could not queue triage")?;
                self.ensure_triage_worker(&state.id).await;
                self.triage.wake.notify_waiters();
                Ok(json!({"queued": true}))
            }
            Request::TriageSetView {
                conversation_id,
                view,
            } => {
                let state = self.connected_mailbox().await?;
                let record = state
                    .store
                    .get_triage_result(&conversation_id)
                    .ok()
                    .flatten()
                    .ok_or("No triage result for this conversation")?;
                if let Some(view) = &view
                    && mail_agent_intel::TriageView::parse(view).is_none()
                {
                    return Err("Unknown smart view".into());
                }
                let now = mail_agent_store::now_millis();
                if let Some(view) = &view
                    && record.effective_view() != view
                {
                    let (domain, subject) = conversation_hint(&state.store, &conversation_id);
                    let _ =
                        state
                            .store
                            .insert_triage_feedback(&mail_agent_store::NewTriageFeedback {
                                conversation_id: conversation_id.clone(),
                                kind: "view".to_owned(),
                                from_value: Some(record.view.clone()),
                                to_value: Some(view.clone()),
                                sender_domain: domain,
                                subject_hint: subject,
                                at: now,
                            });
                }
                let _ = state
                    .store
                    .set_triage_user_view(&conversation_id, view.as_deref(), now);
                let preferences = self.preferences.lock().await.clone();
                let snapshot = self.categories_snapshot(&state).await;
                let triage = triage_service::triage_result_view(
                    &self.triage,
                    &state,
                    &preferences,
                    &conversation_id,
                    &snapshot.colors,
                )
                .await;
                Ok(json!({"triage": triage}))
            }
            Request::TriageMarkDone {
                conversation_id,
                done,
            } => {
                let state = self.connected_mailbox().await?;
                let now = mail_agent_store::now_millis();
                let updated = state
                    .store
                    .set_triage_done(&conversation_id, done, now)
                    .map_err(|_| "Could not update the triage result")?;
                if updated.is_none() {
                    return Err("No triage result for this conversation".into());
                }
                let preferences = self.preferences.lock().await.clone();
                let snapshot = self.categories_snapshot(&state).await;
                let triage = triage_service::triage_result_view(
                    &self.triage,
                    &state,
                    &preferences,
                    &conversation_id,
                    &snapshot.colors,
                )
                .await;
                Ok(json!({"triage": triage}))
            }
            Request::TriageCategory {
                conversation_id,
                name,
                decision,
            } => {
                let state = self.connected_mailbox().await?;
                let mut record = state
                    .store
                    .get_triage_result(&conversation_id)
                    .ok()
                    .flatten()
                    .ok_or("No triage result for this conversation")?;
                let name = mail_agent_intel::validate_category_name(&name)?;
                let key = mail_agent_intel::category_name_key(&name);
                let now = mail_agent_store::now_millis();
                let (domain, subject) = conversation_hint(&state.store, &conversation_id);
                let mut updated = None;
                match decision.as_str() {
                    "accept" => {
                        let result = self
                            .mutate(
                                state.id.clone(),
                                vec![conversation_id.clone()],
                                Mutation::Categories {
                                    add: vec![name.clone()],
                                    remove: Vec::new(),
                                },
                            )
                            .await?;
                        updated = result.get("updated").and_then(Value::as_u64);
                        let _ = state.store.insert_triage_feedback(
                            &mail_agent_store::NewTriageFeedback {
                                conversation_id: conversation_id.clone(),
                                kind: "category_accept".to_owned(),
                                from_value: None,
                                to_value: Some(name.clone()),
                                sender_domain: domain,
                                subject_hint: subject,
                                at: now,
                            },
                        );
                        if let Some(category) = record.categories.iter_mut().find(|category| {
                            mail_agent_intel::category_name_key(&category.name) == key
                        }) {
                            category.state = "applied".to_owned();
                        } else {
                            record
                                .categories
                                .push(mail_agent_store::TriageCategoryEntry {
                                    name: name.clone(),
                                    state: "applied".to_owned(),
                                });
                        }
                    }
                    "dismiss" => {
                        let _ = state.store.insert_triage_feedback(
                            &mail_agent_store::NewTriageFeedback {
                                conversation_id: conversation_id.clone(),
                                kind: "category_dismiss".to_owned(),
                                from_value: Some(name.clone()),
                                to_value: Some("dismissed".to_owned()),
                                sender_domain: domain,
                                subject_hint: subject,
                                at: now,
                            },
                        );
                        if let Some(category) = record.categories.iter_mut().find(|category| {
                            mail_agent_intel::category_name_key(&category.name) == key
                        }) {
                            category.state = "dismissed".to_owned();
                        }
                    }
                    _ => return Err("Unsupported triage category decision".into()),
                }
                record.updated_at = now;
                let _ = state.store.put_triage_result(&record);
                let preferences = self.preferences.lock().await.clone();
                let snapshot = self.categories_snapshot(&state).await;
                let triage = triage_service::triage_result_view(
                    &self.triage,
                    &state,
                    &preferences,
                    &conversation_id,
                    &snapshot.colors,
                )
                .await;
                let mut response = json!({"triage": triage});
                if let Some(updated) = updated {
                    response["updated"] = json!(updated);
                }
                Ok(response)
            }
            Request::TriageBackfillEstimate { days } => {
                if days != 3 && days != 14 {
                    return Err("Choose 3 or 14 days".into());
                }
                let state = self.connected_mailbox().await?;
                let excluded = triage_service::excluded_mail_folder_ids(&state.store);
                let since = mail_agent_store::now_millis() - i64::from(days) * 86_400_000;
                let count = state
                    .store
                    .conversations_since(since, &excluded)
                    .map(|rows| rows.len())
                    .unwrap_or(0);
                Ok(json!({"conversations": count}))
            }
            Request::TriageBackfill { days } => {
                if days != 3 && days != 14 {
                    return Err("Choose 3 or 14 days".into());
                }
                let state = self.connected_mailbox().await?;
                let preferences = self.preferences.lock().await.clone();
                let Some(config) = triage_service::parse_triage_model(&preferences) else {
                    return Err("triage_off".into());
                };
                if triage_service::model_availability(&self.triage, &config)
                    .await
                    .is_err()
                {
                    return Err("triage_unavailable".into());
                }
                let excluded = triage_service::excluded_mail_folder_ids(&state.store);
                let since = mail_agent_store::now_millis() - i64::from(days) * 86_400_000;
                let rows = state
                    .store
                    .conversations_since(since, &excluded)
                    .unwrap_or_default();
                let now = mail_agent_store::now_millis();
                let mut queued = 0u64;
                for (conversation, newest) in &rows {
                    state
                        .store
                        .enqueue_triage(&mail_agent_store::TriageQueueEntry {
                            conversation_id: conversation.clone(),
                            reason: "backfill".to_owned(),
                            enqueued_at: *newest,
                            not_before: now,
                            attempts: 0,
                            force_summary: false,
                        })
                        .ok();
                    queued += 1;
                }
                self.ensure_triage_worker(&state.id).await;
                self.triage.wake.notify_waiters();
                Ok(json!({"queued": queued.min(200)}))
            }
            Request::TriageClear { account_id } => {
                let state = self.mailbox_for(&account_id).await?;
                self.triage.cancel_running().await;
                let cleared = state
                    .store
                    .clear_triage_results()
                    .map_err(|_| "Could not clear triage results")?;
                self.triage.wake.notify_waiters();
                Ok(json!({"cleared": cleared}))
            }
            Request::ResolveRefs { account_id, refs } => {
                let state = self.mailbox_for(&account_id).await?;
                self.resolve_refs_op(&state, refs).await
            }
            Request::ConnectMock { endpoint } => {
                let _connect = self.connect.lock().await;
                let (mut client, account_id) = account::open_mock_client(&endpoint)?;
                let inbox = client
                    .get_folder(mail_agent_ews::FolderRef::distinguished("inbox"))
                    .await
                    .map_err(|_| "Could not read the Mock Exchange inbox")?;
                let db_path = self.data_dir().join(format!("{account_id}.sqlite"));
                let (store, key) =
                    account::open_stores(&db_path, self.secrets.as_ref(), &account_id)?;
                let store = Arc::new(store);
                let agent_store = Arc::new(
                    SqliteConversationStore::open(&db_path, &key)
                        .map_err(|_| "Could not open the assistant store".to_owned())?,
                );
                let state = Mailbox {
                    id: account_id.clone(),
                    inbox_id: inbox.id.as_str().to_owned(),
                    endpoint,
                    email: "demo@example.test".to_owned(),
                    display_name: "Mock Exchange".to_owned(),
                    sign_in_method: "basic",
                    client: Mutex::new(client),
                    store: store.clone(),
                    agent_store: agent_store.clone(),
                };
                refresh(&state).await?;
                let encrypted = state.store.cipher_version().ok().flatten().is_some();
                let version = {
                    let client = state.client.lock().await;
                    client.server_version().map(str::to_owned)
                };
                let response = json!({"status": "ok", "inboxId": inbox.id.as_str(), "encrypted": encrypted, "serverVersion": version});
                let state = Arc::new(state);
                let (sync, tasks) = self.spawn_sync(state.clone()).await;
                sync.record_synced();
                let agent = match self
                    .agent_for_mock(&account_id, Some(sync.clone()), store, agent_store)
                    .await
                {
                    Ok(agent) => agent,
                    Err(error) => {
                        for task in &tasks {
                            task.abort();
                        }
                        return Err(error);
                    }
                };
                self.replace_sync(sync, tasks).await;
                let mut agent_slot = self.agent.lock().await;
                *self.mailbox.lock().await = Some(state);
                *self.categories_cache.lock().await = None;
                *agent_slot = Some(agent);
                drop(agent_slot);
                self.ensure_triage_worker(&account_id).await;
                Ok(response)
            }
            Request::DiscoverExchange { email } => match account::discover_exchange(&email) {
                Ok(suggestion) => Ok(json!({
                    "ok": true,
                    "server": &suggestion.endpoint,
                    "endpoint": &suggestion.endpoint,
                    "signInMethod": "ntlm",
                    "username": &suggestion.username,
                    "mailbox": &suggestion.mailbox,
                    "domain": Value::Null,
                    "suggested": true,
                    "autodiscover": false,
                    "note": "Suggested standard EWS URL; confirm or edit it before signing in."
                })),
                Err(message) => Ok(json!({"ok": false, "error": message})),
            },
            Request::ConnectExchange {
                endpoint,
                username,
                domain,
                mailbox,
            } => {
                self.connect_exchange(&endpoint, &username, domain.as_deref(), mailbox.as_deref())
                    .await
            }
        }
    }

    /// Read the approval window's queue.
    ///
    /// This is a dedicated trusted-window method, deliberately **not** a
    /// `mail_command` request. The main window never dispatches approvals.
    pub async fn approval_list(&self) -> Result<Value, String> {
        let runtime = self.agent_runtime().await?;
        let response = runtime
            .service
            .approval_list()
            .await
            .map_err(|error| error.to_string())?;
        json_response(response)
    }

    /// Decide one approval from the trusted desktop approval window.
    ///
    /// This is a dedicated method so the main window's `mail_command` surface
    /// cannot reach it. Capability wiring must expose it only to the approval
    /// window.
    pub async fn approval_decide(
        &self,
        approval_id: String,
        decision: String,
    ) -> Result<Value, String> {
        let decision = match decision.as_str() {
            "approve" => agent_bridge::UiDecision::Approve,
            "deny" => agent_bridge::UiDecision::Deny,
            _ => return Err("Unsupported approval decision".to_owned()),
        };
        let request = agent_bridge::ApprovalDecisionRequest {
            approval_id,
            decision,
        };
        let runtime = self.agent_runtime().await?;
        self.agent_streaming.fetch_add(1, Ordering::SeqCst);
        let result = runtime.service.approval_decide(request).await;
        self.agent_streaming.fetch_sub(1, Ordering::SeqCst);
        let response = result.map_err(|error| error.to_string())?;
        json_response(response)
    }

    /// Start the explicit Mock Exchange synthetic draft demo.
    ///
    /// Fixture-only: it prepares one synthetic `save_draft` request and yields
    /// to the trusted approval window. It never sends and never decides the
    /// approval. The desktop can expose this only in mock/fixture mode.
    pub async fn start_fixture_draft_demo(
        &self,
        thread_id: Option<String>,
    ) -> Result<Value, String> {
        let runtime = self.agent_runtime().await?;
        if runtime.kind() != AgentKind::MockExchangeSafeFixture {
            return Err(agent_unavailable());
        }
        let response = runtime
            .service
            .send_fixture_draft(thread_id)
            .await
            .map_err(|error| error.to_string())?;
        json_response(response)
    }

    async fn resolve_people(&self, query: &str) -> Result<Vec<presentation::Contact>, String> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        if query.len() > 320 {
            return Err("Recipient query is too long".into());
        }
        let state = self
            .mailbox
            .lock()
            .await
            .clone()
            .ok_or("Mailbox is not connected")?;
        let contacts = {
            let mut client = state.client.lock().await;
            client
                .resolve_names(query)
                .await
                .map_err(|_| "Could not search the directory")?
        };
        Ok(contacts
            .iter()
            .map(presentation::contact_from_ews)
            .collect())
    }

    async fn set_message_flag(
        &self,
        account_id: &str,
        ids: &[String],
        value: bool,
    ) -> Result<Value, String> {
        let [id] = ids else {
            return Err("Select exactly one message to change its flag".into());
        };
        let state = self.mailbox_for(account_id).await?;
        // Never translate a conversation ID, even if it has exactly one member.
        let item = flag_target(&state.store, id)?;
        let result = {
            let mut client = state.client.lock().await;
            writes::UserMailbox::new(&mut client)
                .set_message_flag(&mail_agent_ews::ItemId::new(id), value)
                .await
        };
        // Read-only reconciliation, including after ambiguity; it never
        // upgrades an unconfirmed response to a successful write.
        let mut synced = false;
        if result.is_ok()
            || result
                .as_ref()
                .is_err_and(|failure| failure.may_have_succeeded)
        {
            synced = self
                .request_sync(SyncRequest::Folder(item.folder_id))
                .await
                .is_ok_and(|report| report.failure.is_none())
                && state.store.get_item(id).ok().flatten().is_some_and(|item| {
                    // A matching old cache bit isn't evidence the new revision
                    // has reached the local store.
                    let revision = result
                        .as_ref()
                        .ok()
                        .and_then(|id| id.as_ref())
                        .and_then(|id| id.change_key.as_ref());
                    item.flagged == Some(value)
                        && revision
                            .is_none_or(|key| item.change_key.as_deref() == Some(key.as_str()))
                });
        }
        let updated = result.map_err(|failure| failure.message)?;
        Ok(json!({"updated": usize::from(updated.is_some()), "needsReconcile": !synced}))
    }

    async fn mutate(
        &self,
        account_id: String,
        ids: Vec<String>,
        mutation: Mutation,
    ) -> Result<Value, String> {
        if ids.is_empty() || ids.len() > 50 {
            return Err("Select between one and 50 messages".into());
        }
        let state = self.mailbox_for(&account_id).await?;
        let mut seen = std::collections::HashSet::new();
        let mut targets = Vec::new();
        for id in ids {
            // The UI addresses a row by its conversation id; a message id is
            // accepted too. A conversation expands to all of its messages.
            let item_ids = match state
                .store
                .get_item_change_key(&id)
                .map_err(|_| "Could not read the message revision")?
            {
                Some(_) => vec![id],
                None => mail_items_only(
                    &state.store,
                    state
                        .store
                        .list_conversation_items(&id)
                        .map_err(|_| "Could not read the conversation")?,
                )
                .into_iter()
                .map(|item| item.id)
                .collect(),
            };
            for item_id in item_ids {
                if seen.insert(item_id.clone()) {
                    let key = state
                        .store
                        .get_item_change_key(&item_id)
                        .map_err(|_| "Could not read the message revision")?
                        .ok_or("Message revision is missing; sync and try again")?;
                    targets.push(writes::MailItemRef::message(
                        mail_agent_ews::ItemId::with_change_key(item_id, key),
                    ));
                }
            }
        }
        if targets.is_empty() {
            return Err("Message revision is missing; sync and try again".into());
        }
        let destination = if let Mutation::Move(id) = &mutation {
            state
                .store
                .get_folder(id)
                .map_err(|_| "Could not read the destination folder")?
                .ok_or("Destination folder not found")?;
            Some(mail_agent_ews::FolderId::new(id))
        } else {
            None
        };
        let report = {
            let mut client = state.client.lock().await;
            let mut writer = writes::UserMailbox::new(&mut client);
            match mutation {
                Mutation::Read(true) => writer.mark_read(&targets).await,
                Mutation::Read(false) => writer.mark_unread(&targets).await,
                Mutation::Categories { add, remove } => {
                    writer.categorize(&targets, &add, &remove).await
                }
                Mutation::Archive => writer.archive(&targets).await,
                Mutation::Delete => writer.delete_messages(&targets).await,
                Mutation::Move(_) => {
                    writer
                        .move_to_folder(
                            &targets,
                            mail_agent_ews::FolderRef::id(
                                destination.as_ref().ok_or("Destination folder not found")?,
                            ),
                        )
                        .await
                }
            }
        };
        let synced = self.request_sync(SyncRequest::All).await.is_ok();
        if report.updated == 0 && report.has_failures() {
            return Err(if report.needs_reconcile {
                "Exchange may have applied the change; check the mailbox before retrying"
            } else {
                "Exchange rejected the change; synchronize the mailbox and check the message"
            }
            .into());
        }
        Ok(
            json!({"updated":report.updated,"needsReconcile":!synced || report.needs_reconcile,"partial":report.has_failures()}),
        )
    }
}

impl Runtime {
    /// Connect one production Exchange mailbox with NTLM.
    ///
    /// The password comes from the OS keychain scoped to the computed account
    /// identity; it is never accepted from IPC. A `GetFolder(Inbox)` read must
    /// succeed before the account is activated.
    async fn connect_exchange(
        &self,
        endpoint: &str,
        username: &str,
        domain: Option<&str>,
        mailbox: Option<&str>,
    ) -> Result<Value, String> {
        let identity = account::exchange_identity(endpoint, username, domain, mailbox)?;
        let _connect = self.connect.lock().await;
        let password =
            account::load_exchange_password(self.secrets.as_ref(), &identity.account_id)?;
        let mut client = account::open_exchange_client(&identity, password.as_str())?;
        drop(password);

        // Minimal authenticated read before activation. This is the same
        // GetFolder operation used by the live NTLM probe.
        let inbox = client
            .get_folder(mail_agent_ews::FolderRef::distinguished("inbox"))
            .await
            .map_err(account::sign_in_error)?;

        let db_path = self
            .data_dir()
            .join(format!("{}.sqlite", identity.account_id));
        let (store, key) =
            account::open_stores(&db_path, self.secrets.as_ref(), &identity.account_id)?;
        let store = Arc::new(store);
        let agent_store = Arc::new(
            SqliteConversationStore::open(&db_path, &key)
                .map_err(|_| "Could not open the assistant store".to_owned())?,
        );
        let encrypted = store.cipher_version().ok().flatten().is_some();
        let version = client.server_version().map(str::to_owned);
        let account_json = json!({
            "id": &identity.account_id,
            "displayName": &identity.display_name,
            "email": &identity.mailbox,
            "color": "blue",
            "server": identity.endpoint.as_str(),
            "signInMethod": "ntlm",
            "status": "ok",
            "unread": 0
        });
        let account_id = identity.account_id.clone();
        let email = identity.mailbox.clone();
        let state = Mailbox {
            id: account_id.clone(),
            inbox_id: inbox.id.as_str().to_owned(),
            endpoint: identity.endpoint.to_string(),
            email: email.clone(),
            display_name: identity.display_name,
            sign_in_method: "ntlm",
            client: Mutex::new(client),
            store: store.clone(),
            agent_store: agent_store.clone(),
        };
        let (sync, initial_synced) = match refresh(&state).await {
            Ok(()) => (
                json!({"status": "idle", "message": "Mailbox synchronized"}),
                true,
            ),
            Err(message) => (json!({"status": "error", "message": message}), false),
        };

        let state = Arc::new(state);
        let (coordinator, tasks) = self.spawn_sync(state.clone()).await;
        if initial_synced {
            coordinator.record_synced();
        }
        let agent = match self
            .local_agent_for(
                &account_id,
                &email,
                Some(coordinator.clone()),
                store,
                agent_store,
            )
            .await
        {
            Ok(agent) => agent,
            Err(error) => {
                for task in &tasks {
                    task.abort();
                }
                return Err(error);
            }
        };
        SavedSession {
            endpoint: endpoint.to_owned(),
            username: username.to_owned(),
            domain: domain.map(str::to_owned),
            mailbox: mailbox.map(str::to_owned),
        }
        .save(self.data_dir())
        .inspect_err(|_| {
            for task in &tasks {
                task.abort();
            }
        })?;
        let response = json!({
            "status": "ok",
            "accountId": &account_id,
            "inboxId": inbox.id.as_str(),
            "encrypted": encrypted,
            "serverVersion": version,
            "account": account_json,
            "sync": sync
        });

        self.replace_sync(coordinator, tasks).await;
        // Match AgentSend and the draft sink: claim the agent slot before the
        // mailbox so a new connection cannot leave an old agent attached.
        let mut agent_slot = self.agent.lock().await;
        *self.mailbox.lock().await = Some(state);
        *self.categories_cache.lock().await = None;
        *agent_slot = agent;
        drop(agent_slot);
        self.ensure_triage_worker(&account_id).await;
        Ok(response)
    }
}

fn sent_folder_id(store: &Store) -> Option<String> {
    store
        .list_folders()
        .unwrap_or_default()
        .into_iter()
        .find(|folder| {
            folder.id.eq_ignore_ascii_case("sentitems")
                || folder.display_name.eq_ignore_ascii_case("sent items")
                || folder.display_name.eq_ignore_ascii_case("sent")
        })
        .map(|folder| folder.id)
}

impl Runtime {
    async fn connected_mailbox(&self) -> Result<Arc<Mailbox>, String> {
        self.mailbox
            .lock()
            .await
            .clone()
            .ok_or_else(|| "Mailbox is not connected".to_owned())
    }

    async fn enrich_summaries(
        &self,
        state: &Mailbox,
        items: &mut [presentation::ConversationSummary],
    ) {
        if items.is_empty() {
            return;
        }
        let snapshot = self.categories_snapshot(state).await;
        let preferences = self.preferences.lock().await.clone();
        let row_summary = preferences
            .get("triageRowSummary")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        for summary in items.iter_mut() {
            categories::enrich_summary(summary, &snapshot.colors);
            if let Ok(Some(record)) = state.store.get_triage_result(&summary.id) {
                triage_service::apply_triage_to_summary(summary, &record, row_summary);
            }
        }
    }

    async fn categories_snapshot(&self, mailbox: &Mailbox) -> categories::CategoriesSnapshot {
        if let Some(cached) = self.categories_cache.lock().await.clone() {
            return cached;
        }
        let snapshot = categories::build_snapshot(&mailbox.store, None);
        *self.categories_cache.lock().await = Some(snapshot.clone());
        snapshot
    }

    async fn refresh_categories_snapshot(
        &self,
        mailbox: &Mailbox,
    ) -> categories::CategoriesSnapshot {
        let snapshot = categories::load_snapshot(mailbox).await;
        *self.categories_cache.lock().await = Some(snapshot.clone());
        snapshot
    }

    async fn maybe_enqueue_on_open(
        &self,
        state: &Mailbox,
        preferences: &Value,
        conversation_id: &str,
    ) {
        let Some(config) = triage_service::parse_triage_model(preferences) else {
            return;
        };
        if preferences
            .get("triagePaused")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return;
        }
        if triage_service::model_availability(&self.triage, &config)
            .await
            .is_err()
        {
            return;
        }
        let now = mail_agent_store::now_millis();
        let items = state
            .store
            .list_conversation_items(conversation_id)
            .unwrap_or_default();
        let newest = items
            .iter()
            .filter(|item| !item.is_draft)
            .filter_map(|item| item.received_at.or(item.sent_at))
            .max();
        let max_age_ms = preferences
            .get("triageMaxAgeDays")
            .and_then(Value::as_u64)
            .unwrap_or(3) as i64
            * 86_400_000;
        if newest.is_some_and(|time| now.saturating_sub(time) > max_age_ms) {
            return;
        }
        let queued = state
            .store
            .peek_triage_queue()
            .unwrap_or_default()
            .iter()
            .any(|entry| entry.conversation_id == conversation_id);
        if queued {
            self.triage.wake.notify_waiters();
            return;
        }
        let _ = state
            .store
            .enqueue_triage(&mail_agent_store::TriageQueueEntry {
                conversation_id: conversation_id.to_owned(),
                reason: "user".to_owned(),
                enqueued_at: now,
                not_before: now,
                attempts: 0,
                force_summary: false,
            });
        self.ensure_triage_worker(&state.id).await;
        self.triage.wake.notify_waiters();
    }

    async fn standalone_triage_status(&self, preferences: &Value) -> Value {
        let now = mail_agent_store::now_millis();
        let day = triage_service::local_day(now);
        let cap = preferences
            .get("triageDailyCap")
            .and_then(Value::as_u64)
            .unwrap_or(300);
        let paused = preferences
            .get("triagePaused")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let today = json!({
            "calls": 0, "failures": 0, "inputTokens": 0, "outputTokens": 0, "cap": cap
        });
        let _ = day;
        let Some(config) = triage_service::parse_triage_model(preferences) else {
            return json!({
                "state": "off",
                "paused": paused,
                "queued": 0,
                "running": self.triage.calling.load(Ordering::Relaxed),
                "today": today
            });
        };
        let (host, local) = triage_service::model_host_info(&self.triage, &config)
            .await
            .unwrap_or((None, false));
        let model = json!({
            "provider": config.provider,
            "model": config.model,
            "host": host,
            "local": local,
        });
        match triage_service::model_availability(&self.triage, &config).await {
            Ok(()) => json!({
                "state": "on",
                "model": model,
                "paused": paused,
                "queued": 0,
                "running": self.triage.calling.load(Ordering::Relaxed),
                "today": today
            }),
            Err(reason) => json!({
                "state": "unavailable",
                "model": model,
                "unavailableReason": reason,
                "paused": paused,
                "queued": 0,
                "running": self.triage.calling.load(Ordering::Relaxed),
                "today": today
            }),
        }
    }

    async fn triage_set_model_op(
        &self,
        provider: Option<String>,
        model: Option<String>,
        context_window: Option<u32>,
        consent_host: Option<String>,
    ) -> Result<Value, String> {
        let mailbox = self.mailbox.lock().await.clone();
        if provider.is_none() {
            {
                let mut preferences = self.preferences.lock().await;
                preferences["triageModel"] = Value::Null;
                triage_service::parse_triage_model(&preferences);
                settings::save(self.data_dir(), &preferences);
            }
            if let Some(state) = mailbox.as_ref() {
                let _ = state.store.clear_triage_queue();
            }
            self.triage.cancel_running().await;
            self.triage.clear_auth_error().await;
            *self.triage.last_error.lock().await = None;
            self.triage.wake.notify_waiters();
            let preferences = self.preferences.lock().await.clone();
            let status = match mailbox.as_ref() {
                Some(state) => serde_json::to_value(
                    triage_service::triage_status(&self.triage, &state.store).await,
                )
                .unwrap_or(Value::Null),
                None => self.standalone_triage_status(&preferences).await,
            };
            return Ok(json!({"status": status}));
        }
        let provider = provider.unwrap().trim().to_owned();
        let kind = triage_service::parse_provider_kind(&provider)
            .ok_or("Choose a configured provider.")?;
        let model = model.unwrap_or_default().trim().to_owned();
        if model.is_empty() {
            return Err("Choose a model for triage.".into());
        }
        let (computed_host, local) = {
            let registry = self.providers.lock().await;
            if !registry.has_profile(kind) {
                return Err("Set up this provider first.".into());
            }
            let view = registry.provider_view(kind);
            if !view.configured {
                return Err("Set up this provider first.".into());
            }
            if matches!(
                view.status,
                providers::ProviderStatus::NotConfigured
                    | providers::ProviderStatus::SignedOut
                    | providers::ProviderStatus::Error
            ) {
                return Err("Finish signing in to this provider first.".into());
            }
            registry.build_model_with(kind, &model, context_window)?;
            let host = view.host.clone().unwrap_or_else(|| "local".to_owned());
            (host, view.local)
        };
        let existing_preferences = self.preferences.lock().await.clone();
        let existing_consent = triage_service::parse_triage_model(&existing_preferences)
            .and_then(|config| config.consent_host);
        let supplied = consent_host.as_deref().map(str::trim).unwrap_or_default();
        let supplied_matches = if local {
            matches!(supplied, "local" | "this computer" | "This computer")
        } else {
            supplied.eq_ignore_ascii_case(&computed_host)
        };
        let stored_matches = existing_consent
            .as_deref()
            .is_some_and(|host| host.eq_ignore_ascii_case(&computed_host));
        if !supplied_matches && !stored_matches {
            return Err("Consent is required to turn on triage for this host.".into());
        }
        {
            let mut preferences = self.preferences.lock().await;
            let mut object = serde_json::Map::new();
            object.insert(
                "provider".to_owned(),
                json!(triage_service::provider_kind_name(kind)),
            );
            object.insert("model".to_owned(), json!(model));
            if let Some(context_window) = context_window {
                object.insert("contextWindow".to_owned(), json!(context_window));
            }
            object.insert("consentHost".to_owned(), json!(computed_host));
            preferences["triageModel"] = Value::Object(object);
            settings::save(self.data_dir(), &preferences);
        }
        self.triage.cancel_running().await;
        self.triage.clear_auth_error().await;
        *self.triage.last_error.lock().await = None;
        if let Some(state) = mailbox.as_ref() {
            self.ensure_triage_worker(&state.id).await;
        }
        self.triage.wake.notify_waiters();
        let preferences = self.preferences.lock().await.clone();
        let status = match mailbox.as_ref() {
            Some(state) => serde_json::to_value(
                triage_service::triage_status(&self.triage, &state.store).await,
            )
            .unwrap_or(Value::Null),
            None => self.standalone_triage_status(&preferences).await,
        };
        Ok(json!({"status": status}))
    }

    async fn resolve_refs_op(
        &self,
        state: &Mailbox,
        refs: Vec<ResolveRefItem>,
    ) -> Result<Value, String> {
        let mut items = Vec::new();
        for item in refs {
            match item.kind.as_str() {
                "conversation" | "message" | "mail" => {
                    let direct = state.store.get_item(&item.id).ok().flatten();
                    let found = if let Some(direct) = direct {
                        vec![direct]
                    } else {
                        mail_items_only(
                            &state.store,
                            state
                                .store
                                .list_conversation_items(&item.id)
                                .unwrap_or_default(),
                        )
                    };
                    if let Some(newest) = found
                        .iter()
                        .max_by_key(|entry| entry.received_at.or(entry.sent_at).unwrap_or(i64::MIN))
                    {
                        let conversation = newest
                            .conversation_id
                            .clone()
                            .filter(|value| !value.trim().is_empty())
                            .unwrap_or_else(|| newest.id.clone());
                        items.push(json!({
                            "kind": item.kind,
                            "id": item.id,
                            "exists": true,
                            "folderId": newest.folder_id,
                            "conversationId": conversation,
                            "label": newest.subject,
                        }));
                    } else {
                        items.push(json!({
                            "kind": item.kind,
                            "id": item.id,
                            "exists": false,
                            "label": ""
                        }));
                    }
                }
                "person" => {
                    let email = item.id.trim();
                    items.push(json!({
                        "kind": item.kind,
                        "id": item.id,
                        "exists": !email.is_empty() && email.contains('@'),
                        "label": email
                    }));
                }
                "event" | "draft" | "attachment" => {
                    if let Some(found) = state.store.get_item(&item.id).ok().flatten() {
                        let conversation = found
                            .conversation_id
                            .clone()
                            .filter(|value| !value.trim().is_empty())
                            .unwrap_or_else(|| found.id.clone());
                        items.push(json!({
                            "kind": item.kind,
                            "id": item.id,
                            "exists": true,
                            "folderId": found.folder_id,
                            "conversationId": conversation,
                            "label": found.subject,
                        }));
                    } else {
                        items.push(json!({
                            "kind": item.kind,
                            "id": item.id,
                            "exists": false,
                            "label": ""
                        }));
                    }
                }
                _ => items.push(json!({
                    "kind": item.kind,
                    "id": item.id,
                    "exists": false,
                    "label": ""
                })),
            }
        }
        Ok(json!({"items": items}))
    }
}

fn split_category_query(query: &str) -> (String, Option<String>) {
    let mut text = String::new();
    let mut category = None;
    let mut chars = query.chars().peekable();
    while let Some(character) = chars.next() {
        if character.is_whitespace() {
            continue;
        }
        let mut token = String::new();
        let prefix = if character == '-' {
            token.push(character);
            chars.next().unwrap_or_default()
        } else {
            character
        };
        token.push(prefix);
        while let Some(&next) = chars.peek() {
            if next.is_whitespace() {
                break;
            }
            token.push(chars.next().unwrap());
        }
        if let Some(rest) = token
            .strip_prefix("category:")
            .or_else(|| token.strip_prefix("-category:"))
        {
            let mut value = rest.to_owned();
            if value.starts_with('"') {
                value.remove(0);
                // Support a quoted value with spaces.
                while !value.ends_with('"') {
                    match chars.next() {
                        Some(' ') => value.push(' '),
                        Some(next) => value.push(next),
                        None => break,
                    }
                }
                if value.ends_with('"') {
                    value.pop();
                }
            }
            if token.starts_with("-category:") {
                // Keep negated category as text for now.
                text.push_str(&token);
                text.push(' ');
            } else if !value.trim().is_empty() {
                category = Some(value.trim().to_owned());
            }
        } else {
            text.push_str(&token);
            text.push(' ');
        }
    }
    (text.trim().to_owned(), category)
}

fn conversation_hint(store: &Store, conversation_id: &str) -> (Option<String>, Option<String>) {
    let items = store
        .list_conversation_items(conversation_id)
        .unwrap_or_default();
    let newest = items
        .iter()
        .filter(|item| !item.is_draft)
        .max_by_key(|item| item.received_at.or(item.sent_at).unwrap_or(i64::MIN));
    let domain = newest
        .and_then(|item| item.sender.as_ref())
        .and_then(|sender| sender.address.split_once('@').map(|(_, domain)| domain))
        .map(|domain| domain.trim().to_ascii_lowercase())
        .filter(|domain| !domain.is_empty());
    let subject = newest
        .map(|item| item.subject.chars().take(60).collect::<String>())
        .filter(|subject| !subject.trim().is_empty());
    (domain, subject)
}

async fn refresh(state: &Mailbox) -> Result<(), String> {
    let mut client = state.client.lock().await;
    let mut new_item_folders = vec![state.inbox_id.clone()];
    if let Some(sent_id) = sent_folder_id(&state.store) {
        new_item_folders.push(sent_id);
    }
    let report = sync::SyncEngine::new(&mut client, &state.store)
        .with_new_mail_filter(state.inbox_id.as_str(), state.email.as_str())
        .with_new_item_folders(new_item_folders)
        .sync_all()
        .await
        .map_err(|error| {
            synclog::line(format_args!(
                "connect: first sync failed: {}",
                sync::describe(&error)
            ));
            "Could not synchronize the mailbox"
        })?;
    for (folder, error) in report.failures() {
        synclog::line(format_args!(
            "connect: folder {} failed: {}",
            synclog::tag(folder),
            sync::describe(error)
        ));
    }
    if report.failures().next().is_some() {
        return Err("One or more folders could not synchronize".into());
    }
    Ok(())
}

fn list_items(
    state: &Mailbox,
    query: SearchQuery,
) -> Result<(Vec<presentation::ConversationSummary>, u64), String> {
    list_items_from_store(&state.store, &state.id, query)
}

/// Keep the items that sit in a mail folder. A meeting's calendar entry shares
/// its conversation id with the invitation, but it is not a message and has no
/// sender. Items in a folder the store does not know are kept, not guessed away.
pub(crate) fn mail_items_only(
    store: &Store,
    items: Vec<mail_agent_store::ItemRecord>,
) -> Vec<mail_agent_store::ItemRecord> {
    let mut mail_folder: std::collections::HashMap<String, bool> = std::collections::HashMap::new();
    items
        .into_iter()
        .filter(|item| {
            *mail_folder
                .entry(item.folder_id.clone())
                .or_insert_with(|| {
                    store
                        .get_folder(&item.folder_id)
                        .ok()
                        .flatten()
                        .is_none_or(|folder| sync::is_mail_folder(folder.folder_class.as_deref()))
                })
        })
        .collect()
}

fn flag_target(store: &Store, id: &str) -> Result<mail_agent_store::ItemRecord, String> {
    let item = store
        .get_item(id)
        .map_err(|_| "Could not read the local message")?
        .ok_or("Message not found; open the individual message to flag it")?;
    let folder = store
        .get_folder(&item.folder_id)
        .map_err(|_| "Could not read the message folder")?
        .ok_or("Message folder not found; sync and try again")?;
    if !sync::is_mail_folder(folder.folder_class.as_deref()) {
        return Err("Only mail messages can be flagged".into());
    }
    Ok(item)
}

fn list_items_from_store(
    store: &Store,
    account_id: &str,
    query: SearchQuery,
) -> Result<(Vec<presentation::ConversationSummary>, u64), String> {
    if query.text.len() > 1024 {
        return Err("Search query is too long".into());
    }
    let grouped = query.text.trim().is_empty();
    let query = SearchQuery {
        group_by_conversation: grouped,
        ..query
    };
    let response = store
        .search(&query)
        .map_err(|_| "Could not search the local mailbox")?;
    // Rows are keyed by conversation id in the UI, so every id must appear once.
    let mut seen = std::collections::HashSet::new();
    let mut items = Vec::new();
    for hit in &response.hits {
        let summary = match hit
            .item
            .conversation_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .filter(|_| grouped)
        {
            Some(conversation) => {
                let thread: Vec<_> = store
                    .list_conversation_items(conversation)
                    .map_err(|_| "Could not read the conversation")?
                    .into_iter()
                    .filter(|item| query.cross_folder || item.folder_id == hit.item.folder_id)
                    .collect();
                let mut summary =
                    presentation::conversation_summary_from_store_items(&thread, account_id)
                        .unwrap_or_else(|| {
                            presentation::conversation_summary_from_store_item(
                                &hit.item, account_id,
                            )
                        });
                let flagged_id = if query.cross_folder {
                    thread
                        .iter()
                        .filter(|item| item.flagged == Some(true))
                        .max_by_key(|item| item.received_at.or(item.sent_at).unwrap_or(i64::MIN))
                        .map(|item| item.id.clone())
                } else {
                    store
                        .latest_flagged_item_id(&hit.item.folder_id, conversation)
                        .map_err(|_| "Could not read conversation flags")?
                };
                summary.flagged = flagged_id.is_some();
                summary.flag_target_id = Some(flagged_id.unwrap_or_else(|| hit.item.id.clone()));
                Some(summary)
            }
            None => None,
        }
        .unwrap_or_else(|| {
            presentation::conversation_summary_from_store_item(&hit.item, account_id)
        });
        if seen.insert(summary.id.clone()) {
            items.push(summary);
        }
    }
    Ok((items, response.total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_assistant_requires_opt_in_and_refuses_remote_urls() {
        assert!(
            local_model_config(None, Some("https://example.test/v1"))
                .unwrap()
                .is_none()
        );
        assert!(local_model_config(Some("  "), None).is_err());
        assert!(local_model_config(Some("synthetic"), Some("https://example.test/v1")).is_err());
        assert!(local_model_config(Some("synthetic"), Some("http://localhost:11434/v1")).is_err());
        let model = local_model_config(Some("synthetic"), None)
            .unwrap()
            .unwrap();
        assert_eq!(model.info().id, "synthetic");
    }

    #[test]
    fn command_parser_rejects_unknown_operations_and_fields() {
        assert!(serde_json::from_value::<Request>(json!({"op": "ping"})).is_ok());
        for request in [
            json!("ping"),
            json!({"op": "unknown"}),
            json!({"op": "ping", "account": "other-account"}),
        ] {
            assert!(serde_json::from_value::<Request>(request).is_err());
        }
    }

    #[test]
    fn connect_exchange_parser_accepts_metadata_only() {
        assert!(
            serde_json::from_value::<Request>(json!({
                "op": "connect_exchange",
                "endpoint": "https://mail.example.test/EWS/Exchange.asmx",
                "username": "CORP\\alice",
                "mailbox": "alice@example.test"
            }))
            .is_ok()
        );
        assert!(
            serde_json::from_value::<Request>(json!({
                "op": "connect_exchange",
                "endpoint": "https://mail.example.test/EWS/Exchange.asmx",
                "username": "CORP\\alice",
                "mailbox": "alice@example.test",
                "password": "secret"
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<Request>(json!({
                "op": "discover_exchange",
                "email": "alice@example.test"
            }))
            .is_ok()
        );
    }

    #[tokio::test]
    async fn mock_exchange_assistant_is_an_explicit_safe_fixture() {
        use mock_exchange::{AuthMode, MockConfig, MockServer};

        let server = MockServer::start(MockConfig {
            auth: AuthMode::None,
            ..MockConfig::default()
        })
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::open_with_secrets(
            dir.path().into(),
            Arc::new(mail_agent_secrets::MemoryStore::default()),
        )
        .unwrap();
        runtime
            .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
            .await
            .unwrap();

        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        assert_eq!(bootstrap["agent"]["mode"], "mock-exchange-safe-fixture");
        assert!(
            bootstrap["banners"]
                .as_array()
                .unwrap()
                .iter()
                .any(|banner| banner["id"] == "agent-fixture")
        );

        let created = runtime
            .dispatch(json!({"op":"agent_new_thread"}))
            .await
            .unwrap();
        let thread_id = created["thread"]["id"].as_str().unwrap().to_owned();
        assert_eq!(created["thread"]["title"], "New chat");

        let sent = runtime
            .dispatch(json!({
                "op": "agent_send",
                "threadId": thread_id,
                "text": "Hello assistant"
            }))
            .await
            .unwrap();
        assert_eq!(sent["thread"]["id"], thread_id);
        let messages = sent["thread"]["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], "user");
        assert_eq!(messages[1]["role"], "assistant");
        assert!(messages[1]["parts"].as_array().unwrap().iter().any(|part| {
            part["type"] == "text"
                && part["text"]
                    .as_str()
                    .is_some_and(|text| text.contains("fixture"))
        }));
        assert!(sent.get("pendingApproval").is_none());

        let threads = runtime
            .dispatch(json!({"op":"agent_threads"}))
            .await
            .unwrap();
        assert_eq!(threads["threads"].as_array().unwrap().len(), 1);
        let thread = runtime
            .dispatch(json!({"op":"agent_thread", "threadId": thread_id}))
            .await
            .unwrap();
        assert_eq!(thread["thread"]["messages"].as_array().unwrap().len(), 2);
        assert!(
            runtime
                .dispatch(json!({"op":"activity_list"}))
                .await
                .unwrap()["entries"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            runtime
                .dispatch(json!({"op":"agent_stop", "threadId": thread_id}))
                .await
                .unwrap()["stopped"],
            false
        );

        let approvals = runtime.approval_list().await.unwrap();
        assert_eq!(approvals["pendingCount"], 0);
        let stale = runtime
            .approval_decide("missing".into(), "approve".into())
            .await
            .unwrap();
        assert_eq!(stale["status"], "stale");

        // Approval commands are dedicated methods; the main command surface
        // must not accept them.
        assert!(
            runtime
                .dispatch(json!({"op":"approval_list"}))
                .await
                .is_err()
        );
        assert!(
            runtime
                .dispatch(json!({"op":"approval_decide", "approvalId":"x", "decision":"approve"}))
                .await
                .is_err()
        );

        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        assert_eq!(bootstrap["agent"]["threads"].as_array().unwrap().len(), 1);
        assert_eq!(bootstrap["agent"]["mode"], "mock-exchange-safe-fixture");
    }

    #[test]
    fn list_items_returns_unique_conversation_ids_and_aggregates_threads() {
        use mail_agent_store::{ItemRecord, Store, StoreKey};

        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(
            Store::open(
                dir.path().join("mail.db"),
                &StoreKey::from_passphrase("test-key-not-secret"),
            )
            .unwrap(),
        );
        let message = |id: &str, received: i64, read: bool| ItemRecord {
            id: id.to_owned(),
            folder_id: "inbox".to_owned(),
            conversation_id: Some("thread-a".to_owned()),
            subject: "Re: plan".to_owned(),
            received_at: Some(received),
            is_read: read,
            ..ItemRecord::default()
        };
        store
            .upsert_items(&[
                message("m1", 100, true),
                message("m2", 300, false),
                message("m3", 200, false),
                ItemRecord {
                    id: "m4".to_owned(),
                    folder_id: "inbox".to_owned(),
                    conversation_id: Some("thread-b".to_owned()),
                    received_at: Some(250),
                    ..ItemRecord::default()
                },
            ])
            .unwrap();

        let (items, total) = list_items_from_store(
            &store,
            "acc",
            SearchQuery {
                folder_id: Some("inbox".to_owned()),
                ..SearchQuery::default()
            },
        )
        .unwrap();

        let ids: Vec<_> = items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["thread-a", "thread-b"],
            "one row per conversation"
        );
        assert_eq!(total, 2);
        assert_eq!(items[0].message_count, 3);
        assert_eq!(items[0].unread_count, 2);
    }

    async fn list_inbox(runtime: &Runtime, account_id: &str, inbox_id: &str) -> Value {
        runtime
            .dispatch(json!({
                "op":"list_conversations","accountId":account_id,"folderId":inbox_id,"limit":100
            }))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn sync_now_picks_up_mail_delivered_after_connect() {
        use mock_exchange::{AuthMode, MockConfig, MockServer};

        let server = MockServer::start(MockConfig {
            auth: AuthMode::None,
            ..MockConfig::default()
        })
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::open_with_secrets(
            dir.path().into(),
            Arc::new(mail_agent_secrets::MemoryStore::default()),
        )
        .unwrap();
        let connected = runtime
            .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
            .await
            .unwrap();
        let inbox_id = connected["inboxId"].as_str().unwrap().to_owned();
        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap().to_owned();
        let before = list_inbox(&runtime, &account_id, &inbox_id).await;
        let before_total = before["total"].as_u64().unwrap();

        server
            .exchange()
            .deliver_message("inbox", "Arrived after connect", "2026-12-09T10:00:00Z");

        // Nothing changes until a sync is requested.
        assert_eq!(
            list_inbox(&runtime, &account_id, &inbox_id).await["total"],
            before_total
        );

        let synced = runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        assert_eq!(synced["sync"]["status"], "idle");

        let after = list_inbox(&runtime, &account_id, &inbox_id).await;
        assert_eq!(after["total"], before_total + 1);
        assert_eq!(
            after["items"][0]["subject"], "Arrived after connect",
            "the new message is the newest row"
        );
        assert_eq!(after["items"][0]["unreadCount"], 1);

        // A second sync with nothing new keeps the list unchanged.
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        assert_eq!(
            list_inbox(&runtime, &account_id, &inbox_id).await["total"],
            before_total + 1
        );
    }

    #[test]
    fn flag_command_needs_an_explicit_value_and_resolves_only_exact_mail_ids() {
        use mail_agent_store::{FolderRecord, ItemRecord, StoreKey};
        for value in [true, false] {
            assert!(
                matches!(serde_json::from_value::<Request>(json!({"op":"toggle_flag","accountId":"a","ids":["i"],"value":value})).unwrap(), Request::ToggleFlag { value: parsed, .. } if parsed == value)
            );
        }
        assert!(
            serde_json::from_value::<Request>(
                json!({"op":"toggle_flag","accountId":"a","ids":["i"]})
            )
            .is_err()
        );
        let store =
            Store::open_in_memory(&StoreKey::from_passphrase("synthetic-flag-contract")).unwrap();
        for (folder, class) in [("inbox", "IPF.Note"), ("calendar", "IPF.Appointment")] {
            store
                .upsert_folder(&FolderRecord {
                    id: folder.into(),
                    folder_class: Some(class.into()),
                    ..Default::default()
                })
                .unwrap();
        }
        for (id, folder) in [("m1", "inbox"), ("m2", "calendar")] {
            store
                .upsert_item(&ItemRecord {
                    id: id.into(),
                    folder_id: folder.into(),
                    conversation_id: Some("thread".into()),
                    ..Default::default()
                })
                .unwrap();
        }
        assert_eq!(flag_target(&store, "m1").unwrap().id, "m1");
        assert!(flag_target(&store, "thread").is_err());
        assert!(flag_target(&store, "m2").is_err());
    }

    #[tokio::test]
    async fn meeting_invitations_reach_the_inbox_through_sync() {
        use mock_exchange::{AuthMode, MockConfig, MockServer};

        let server = MockServer::start(MockConfig {
            auth: AuthMode::None,
            ..MockConfig::default()
        })
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::open_with_secrets(
            dir.path().into(),
            Arc::new(mail_agent_secrets::MemoryStore::default()),
        )
        .unwrap();
        let connected = runtime
            .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
            .await
            .unwrap();
        let inbox_id = connected["inboxId"].as_str().unwrap().to_owned();
        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap().to_owned();
        let before_total = list_inbox(&runtime, &account_id, &inbox_id).await["total"]
            .as_u64()
            .unwrap();

        server
            .exchange()
            .deliver_message("inbox", "Ordinary mail", "2026-12-09T09:00:00Z");
        server.exchange().deliver_meeting_request(
            "inbox",
            "Invitation: sprint review",
            "2026-12-09T10:00:00Z",
        );
        server
            .exchange()
            .deliver_message("inbox", "Mail after the invite", "2026-12-09T11:00:00Z");

        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        let after = list_inbox(&runtime, &account_id, &inbox_id).await;
        assert_eq!(
            after["total"],
            before_total + 3,
            "no delivered item may be missing"
        );
        let subjects: Vec<&str> = after["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["subject"].as_str())
            .collect();
        assert_eq!(
            &subjects[..3],
            [
                "Mail after the invite",
                "Invitation: sprint review",
                "Ordinary mail"
            ],
            "the invitation sits between the mail around it, by date"
        );
    }

    #[tokio::test]
    async fn a_meeting_invitation_shows_its_sender_and_opens() {
        use mock_exchange::{AuthMode, MockConfig, MockServer};

        let server = MockServer::start(MockConfig {
            auth: AuthMode::None,
            ..MockConfig::default()
        })
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::open_with_secrets(
            dir.path().into(),
            Arc::new(mail_agent_secrets::MemoryStore::default()),
        )
        .unwrap();
        let connected = runtime
            .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
            .await
            .unwrap();
        let inbox_id = connected["inboxId"].as_str().unwrap().to_owned();
        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap().to_owned();

        server.exchange().deliver_meeting_request(
            "inbox",
            "Invitation: sprint review",
            "2026-12-09T10:00:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        let list = list_inbox(&runtime, &account_id, &inbox_id).await;
        let row = &list["items"][0];
        assert_eq!(row["subject"], "Invitation: sprint review");
        assert_eq!(
            row["participants"][0]["email"], "organizer@example.test",
            "the list must name the organizer, not show an unknown sender"
        );

        let conversation = row["id"].as_str().unwrap();
        let opened = runtime
            .dispatch(json!({"op":"get_conversation","accountId":account_id,"conversationId":conversation}))
            .await
            .expect("the invitation must open");
        assert_eq!(
            opened["messages"][0]["from"]["email"],
            "organizer@example.test"
        );
    }

    #[tokio::test]
    async fn a_meetings_calendar_entry_is_not_a_message_in_its_thread() {
        use mock_exchange::{AuthMode, MockConfig, MockServer};

        let server = MockServer::start(MockConfig {
            auth: AuthMode::None,
            ..MockConfig::default()
        })
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::open_with_secrets(
            dir.path().into(),
            Arc::new(mail_agent_secrets::MemoryStore::default()),
        )
        .unwrap();
        let connected = runtime
            .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
            .await
            .unwrap();
        let inbox_id = connected["inboxId"].as_str().unwrap().to_owned();
        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap().to_owned();

        let invite = server.exchange().deliver_meeting_request(
            "inbox",
            "Invitation: sprint review",
            "2026-12-09T10:00:00Z",
        );
        server
            .exchange()
            .deliver_calendar_entry_for(&invite, "Invitation: sprint review");
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        let list = list_inbox(&runtime, &account_id, &inbox_id).await;
        let row = &list["items"][0];
        assert_eq!(row["subject"], "Invitation: sprint review");
        assert_eq!(row["messageCount"], 1, "the list counts mail only");

        // A mailbox synced by an older build still holds the calendar entry
        // that was stored next to the invitation. The reader must hide it.
        let conversation = row["id"].as_str().unwrap();
        {
            let state = runtime.mailbox_for(&account_id).await.unwrap();
            let calendar = state
                .store
                .list_folders()
                .unwrap()
                .into_iter()
                .find(|folder| folder.display_name == "Calendar")
                .expect("calendar folder");
            let mut stray = state.store.get_item(&invite).unwrap().unwrap();
            stray.id = "stray-calendar-entry".to_owned();
            stray.folder_id = calendar.id;
            stray.sender = None;
            state.store.upsert_item(&stray).unwrap();
            assert_eq!(
                state
                    .store
                    .list_conversation_items(conversation)
                    .unwrap()
                    .len(),
                2,
                "the store really holds both rows"
            );
        }
        let opened = runtime
            .dispatch(json!({"op":"get_conversation","accountId":account_id,"conversationId":conversation}))
            .await
            .unwrap();
        let messages = opened["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 1, "the calendar entry is not a message");
        assert_eq!(messages[0]["from"]["email"], "organizer@example.test");
        assert_eq!(opened["summary"]["messageCount"], 1);

        // The calendar folder still appears as a calendar, not as a mail folder.
        let after = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        assert!(
            after["calendars"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["name"] == "Calendar")
        );
        assert!(
            !after["folders"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["name"] == "Calendar")
        );
        for name in ["Contacts", "Tasks"] {
            assert!(
                !after["folders"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|f| f["name"] == name),
                "{name} is not a mail folder"
            );
        }
        assert!(
            after["folders"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["name"] == "Inbox")
        );
    }

    async fn connected_meeting_mailbox() -> (
        mock_exchange::MockServer,
        tempfile::TempDir,
        Runtime,
        String,
        String,
    ) {
        use mock_exchange::{AuthMode, MockConfig, MockServer};
        let server = MockServer::start(MockConfig {
            auth: AuthMode::None,
            ..MockConfig::default()
        })
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::open_with_secrets(
            dir.path().into(),
            Arc::new(mail_agent_secrets::MemoryStore::default()),
        )
        .unwrap();
        let connected = runtime
            .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
            .await
            .unwrap();
        let inbox_id = connected["inboxId"].as_str().unwrap().to_owned();
        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap().to_owned();
        (server, dir, runtime, account_id, inbox_id)
    }

    async fn open_message(runtime: &Runtime, account_id: &str, id: &str) -> Value {
        runtime
            .dispatch(json!({"op":"get_message","accountId":account_id,"messageId":id}))
            .await
            .unwrap()["message"]
            .clone()
    }

    #[tokio::test]
    async fn opening_a_folder_pulls_its_changes_without_a_full_sync() {
        let (server, _dir, runtime, account_id, inbox) = connected_meeting_mailbox().await;
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        let sent_id = bootstrap["folders"]
            .as_array()
            .unwrap()
            .iter()
            .find(|folder| folder["kind"] == "sent")
            .expect("sent folder")["id"]
            .as_str()
            .unwrap()
            .to_owned();
        async fn count(runtime: &Runtime, account_id: &str, folder: &str) -> u64 {
            runtime
                .dispatch(json!({"op":"list_conversations","accountId":account_id,"folderId":folder,"query":"Accepted: Sprint review"}))
                .await
                .unwrap()["total"]
                .as_u64()
                .unwrap()
        }

        // The server files the copy of an answer in Sent Items after the last sync.
        server.exchange().deliver_message(
            "sentitems",
            "Accepted: Sprint review",
            "2026-12-09T11:00:00Z",
        );
        assert_eq!(
            count(&runtime, &account_id, &sent_id).await,
            0,
            "not synced yet"
        );

        runtime
            .dispatch(json!({"op":"sync_action","action":"folder","folderId":sent_id}))
            .await
            .unwrap();
        assert_eq!(
            count(&runtime, &account_id, &sent_id).await,
            1,
            "opening Sent pulls it"
        );

        // The Inbox alias goes through the cheaper Inbox sync.
        runtime
            .dispatch(json!({"op":"sync_action","action":"folder","folderId":inbox}))
            .await
            .unwrap();

        let unknown = runtime
            .dispatch(json!({"op":"sync_action","action":"folder","folderId":"no-such-folder"}))
            .await;
        assert!(unknown.is_err(), "an unknown folder is refused");
        let missing = runtime
            .dispatch(json!({"op":"sync_action","action":"folder"}))
            .await;
        assert!(missing.is_err(), "a folder action needs a folder");
    }

    #[tokio::test]
    async fn an_invitation_opens_as_a_meeting_card_with_its_details() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let id = server.exchange().deliver_meeting_request(
            "inbox",
            "Sprint review",
            "2026-12-09T10:00:00Z",
        );
        server.exchange().tune_meeting(
            &id,
            true,
            2,
            false,
            Some("<p>Join: https://teams.microsoft.com/l/meetup-join/abc123.</p>"),
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        let message = open_message(&runtime, &account_id, &id).await;
        let meeting = &message["meeting"];
        assert!(
            meeting.is_object(),
            "an invitation must carry a meeting: {message}"
        );
        assert_eq!(meeting["kind"], "request");
        assert_eq!(meeting["title"], "Sprint review");
        assert_eq!(meeting["start"], "2026-12-17T09:00:00Z");
        assert_eq!(meeting["end"], "2026-12-17T10:30:00Z");
        assert_eq!(meeting["timeZone"], "(UTC+03:30) Tehran");
        assert_eq!(meeting["location"], "Room 4");
        assert_eq!(meeting["organizer"]["email"], "organizer@example.test");
        assert_eq!(meeting["myResponse"], "needs-action");
        assert_eq!(meeting["conflictCount"], 2);
        assert_eq!(
            meeting["onlineUrl"],
            "https://teams.microsoft.com/l/meetup-join/abc123"
        );
        let invitees = meeting["invitees"].as_array().unwrap();
        assert_eq!(invitees.len(), 3, "two required and one optional");
        assert_eq!(invitees[2]["optional"], true);
        assert_eq!(meeting["attendees"].as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn a_reply_and_a_cancellation_say_what_they_are() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let accepted = server.exchange().deliver_meeting_message(
            "inbox",
            "IPM.Schedule.Meeting.Resp.Pos",
            "Accepted: Sprint review",
            "2026-12-09T11:00:00Z",
        );
        let tentative = server.exchange().deliver_meeting_message(
            "inbox",
            "IPM.Schedule.Meeting.Resp.Tent",
            "Tentative: Sprint review",
            "2026-12-09T11:30:00Z",
        );
        let cancelled = server.exchange().deliver_meeting_message(
            "inbox",
            "IPM.Schedule.Meeting.Canceled",
            "Canceled: Sprint review",
            "2026-12-09T12:00:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        let reply = open_message(&runtime, &account_id, &accepted).await["meeting"].clone();
        assert_eq!(reply["kind"], "response");
        assert_eq!(reply["replier"]["response"], "accepted");
        assert_eq!(
            reply["replier"]["contact"]["email"],
            "organizer@example.test"
        );
        assert_eq!(
            reply["myResponse"], "needs-action",
            "someone else's answer is not mine"
        );

        let tent = open_message(&runtime, &account_id, &tentative).await["meeting"].clone();
        assert_eq!(tent["replier"]["response"], "tentative");

        let gone = open_message(&runtime, &account_id, &cancelled).await["meeting"].clone();
        assert_eq!(gone["kind"], "cancellation");
        assert!(gone["replier"].is_null());
        assert_eq!(
            gone["start"], "2026-12-17T09:00:00Z",
            "a cancellation still says which meeting"
        );
    }

    #[tokio::test]
    async fn ordinary_mail_has_no_meeting_card() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let id = server
            .exchange()
            .deliver_message("inbox", "Lunch?", "2026-12-09T10:00:00Z");
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        let message = open_message(&runtime, &account_id, &id).await;
        assert!(message["meeting"].is_null(), "{message}");
    }

    #[tokio::test]
    async fn accepting_an_invitation_sends_the_right_request_and_the_card_shows_it() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let id = server.exchange().deliver_meeting_request(
            "inbox",
            "Sprint review",
            "2026-12-09T10:00:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        assert!(server.exchange().meeting_answers().is_empty());

        let answered = runtime
            .dispatch(json!({"op":"respond_to_meeting","accountId":account_id,"messageId":id,"response":"accepted"}))
            .await
            .expect("the answer is accepted");
        let sent = server.exchange().meeting_answers();
        assert_eq!(sent.len(), 1, "exactly one answer reaches the server");
        assert_eq!(sent[0].request_id, id);
        assert_eq!(sent[0].element, "AcceptItem");
        assert_eq!(sent[0].disposition, "SendAndSaveCopy");
        assert!(
            sent[0].change_key.is_some(),
            "the revision the user saw is sent"
        );
        assert_eq!(answered["message"]["meeting"]["myResponse"], "accepted");
    }

    #[tokio::test]
    async fn tentative_and_decline_use_their_own_requests() {
        for (response, element) in [
            ("tentative", "TentativelyAcceptItem"),
            ("declined", "DeclineItem"),
        ] {
            let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
            let id = server.exchange().deliver_meeting_request(
                "inbox",
                "Standup",
                "2026-12-09T10:00:00Z",
            );
            runtime
                .dispatch(json!({"op":"sync_action","action":"now"}))
                .await
                .unwrap();
            runtime
                .dispatch(json!({"op":"respond_to_meeting","accountId":account_id,"messageId":id,"response":response}))
                .await
                .unwrap();
            assert_eq!(server.exchange().meeting_answers()[0].element, element);
        }
    }

    #[tokio::test]
    async fn only_a_current_invitation_can_be_answered() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let reply = server.exchange().deliver_meeting_message(
            "inbox",
            "IPM.Schedule.Meeting.Resp.Pos",
            "Accepted: x",
            "2026-12-09T11:00:00Z",
        );
        let cancelled = server.exchange().deliver_meeting_message(
            "inbox",
            "IPM.Schedule.Meeting.Canceled",
            "Canceled: x",
            "2026-12-09T12:00:00Z",
        );
        let stale = server.exchange().deliver_meeting_request(
            "inbox",
            "Old version",
            "2026-12-09T13:00:00Z",
        );
        server.exchange().tune_meeting(&stale, false, 0, true, None);
        let mail = server
            .exchange()
            .deliver_message("inbox", "Plain mail", "2026-12-09T14:00:00Z");
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        for (id, why) in [
            (reply, "a reply"),
            (cancelled, "a cancellation"),
            (stale, "an outdated invitation"),
            (mail, "plain mail"),
        ] {
            let result = runtime
                .dispatch(json!({"op":"respond_to_meeting","accountId":account_id,"messageId":id,"response":"accepted"}))
                .await;
            assert!(result.is_err(), "{why} must not be answerable");
        }
        let nothing = runtime
            .dispatch(json!({"op":"respond_to_meeting","accountId":account_id,"messageId":"missing","response":"accepted"}))
            .await;
        assert!(nothing.is_err());
        assert!(
            server.exchange().meeting_answers().is_empty(),
            "nothing was sent for any of them"
        );
    }

    /// M4: an invitation that was already opened (so its card is cached) must
    /// show "Updated invitation exists" once the organizer's update has synced.
    #[tokio::test]
    async fn an_opened_invitation_is_refreshed_when_a_newer_one_replaces_it() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let id = server.exchange().deliver_meeting_request(
            "inbox",
            "Sprint review",
            "2026-12-09T10:00:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        let before = open_message(&runtime, &account_id, &id).await["meeting"].clone();
        assert_eq!(before["kind"], "request");
        assert!(before["outOfDate"].is_null(), "current at first: {before}");

        server.exchange().supersede_meeting(&id);
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        let after = open_message(&runtime, &account_id, &id).await["meeting"].clone();
        assert_eq!(
            after["outOfDate"], true,
            "the card must not stay on the cached copy"
        );
        let conversation = runtime
            .dispatch(json!({"op":"get_message","accountId":account_id,"messageId":id}))
            .await
            .unwrap();
        assert_eq!(conversation["message"]["meeting"]["outOfDate"], true);
    }

    /// M6: the app has not synced the update yet, so its stored copy still
    /// looks current. Answering must check the server first and send nothing.
    #[tokio::test]
    async fn a_stale_invitation_is_refused_even_before_the_update_has_synced() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let id = server.exchange().deliver_meeting_request(
            "inbox",
            "Sprint review",
            "2026-12-09T10:00:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        assert!(open_message(&runtime, &account_id, &id).await["meeting"]["outOfDate"].is_null());

        server.exchange().supersede_meeting(&id);
        let writes = server.exchange().write_attempts();
        let error = runtime
            .dispatch(json!({"op":"respond_to_meeting","accountId":account_id,"messageId":id,"response":"accepted"}))
            .await
            .unwrap_err();

        assert!(error.contains("replaced by a newer one"), "{error}");
        assert!(
            server.exchange().meeting_answers().is_empty(),
            "nothing was sent"
        );
        assert_eq!(
            server.exchange().write_attempts(),
            writes,
            "no write of any kind"
        );
        let card = open_message(&runtime, &account_id, &id).await["meeting"].clone();
        assert_eq!(card["outOfDate"], true, "and the card now says so");
    }

    /// Deliver a request for the meeting `uid`, optionally for one occurrence,
    /// at the organizer's revision `sequence`. The server never marks the older
    /// request out of date, as in the live runs.
    #[allow(clippy::too_many_arguments)]
    fn deliver_versioned_request(
        server: &mock_exchange::MockServer,
        subject: &str,
        received: &str,
        uid: &str,
        occurrence: Option<&str>,
        sequence: i64,
        start: &str,
        end: &str,
    ) -> String {
        let id = server
            .exchange()
            .deliver_meeting_request("inbox", subject, received);
        server
            .exchange()
            .set_meeting_identity(&id, uid, occurrence, sequence, received);
        server.exchange().set_meeting_time(&id, start, end);
        id
    }

    async fn answer(runtime: &Runtime, account_id: &str, id: &str) -> Result<Value, String> {
        runtime
            .dispatch(json!({"op":"respond_to_meeting","accountId":account_id,"messageId":id,"response":"accepted"}))
            .await
    }

    /// M4/M6 as seen live: an accepted request, then a time-only update that is
    /// a new message, and the server does not flag the old one out of date.
    #[tokio::test]
    async fn a_time_update_replaces_the_older_request_even_when_the_server_does_not_flag_it() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let old = deliver_versioned_request(
            &server,
            "Weekly sync",
            "2026-12-09T10:00:00Z",
            "uid-1",
            None,
            0,
            "2026-12-17T03:00:00Z",
            "2026-12-17T03:30:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        assert!(
            open_message(&runtime, &account_id, &old).await["meeting"]["outOfDate"].is_null(),
            "alone, it is current"
        );

        let update = deliver_versioned_request(
            &server,
            "Weekly sync",
            "2026-12-09T10:05:00Z",
            "uid-1",
            None,
            1,
            "2026-12-17T04:00:00Z",
            "2026-12-17T04:30:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        // A second full sync and a fresh read change nothing.
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        let old_card = open_message(&runtime, &account_id, &old).await["meeting"].clone();
        assert_eq!(
            old_card["outOfDate"], true,
            "the older request hides its controls: {old_card}"
        );
        assert_eq!(
            old_card["start"], "2026-12-17T03:00:00Z",
            "and still shows its own time"
        );
        let new_card = open_message(&runtime, &account_id, &update).await["meeting"].clone();
        assert!(
            new_card["outOfDate"].is_null(),
            "the newest request stays answerable: {new_card}"
        );
        assert_eq!(new_card["start"], "2026-12-17T04:00:00Z");
        assert_eq!(
            new_card["identityKey"], old_card["identityKey"],
            "same meeting"
        );

        let writes = server.exchange().write_attempts();
        let error = answer(&runtime, &account_id, &old).await.unwrap_err();
        assert!(error.contains("replaced by a newer one"), "{error}");
        assert!(
            server.exchange().meeting_answers().is_empty(),
            "nothing was sent for the old one"
        );
        assert_eq!(
            server.exchange().write_attempts(),
            writes,
            "no write of any kind"
        );

        answer(&runtime, &account_id, &update)
            .await
            .expect("the update can be answered");
        // Retrying the old one after the new one was answered still sends nothing.
        assert!(answer(&runtime, &account_id, &old).await.is_err());
        let sent = server.exchange().meeting_answers();
        assert_eq!(sent.len(), 1, "exactly one response reaches the organizer");
        assert_eq!(sent[0].request_id, update);
    }

    /// The update is in the mailbox but the app has not synced it yet: the
    /// answer path pulls the Inbox before it decides.
    #[tokio::test]
    async fn an_answer_to_the_old_request_is_refused_before_the_update_has_synced() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let old = deliver_versioned_request(
            &server,
            "Weekly sync",
            "2026-12-09T10:00:00Z",
            "uid-1",
            None,
            0,
            "2026-12-17T03:00:00Z",
            "2026-12-17T03:30:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        open_message(&runtime, &account_id, &old).await;
        deliver_versioned_request(
            &server,
            "Weekly sync",
            "2026-12-09T10:05:00Z",
            "uid-1",
            None,
            1,
            "2026-12-17T04:00:00Z",
            "2026-12-17T04:30:00Z",
        );

        let writes = server.exchange().write_attempts();
        let error = answer(&runtime, &account_id, &old).await.unwrap_err();
        assert!(error.contains("replaced by a newer one"), "{error}");
        assert_eq!(server.exchange().write_attempts(), writes);
        assert!(server.exchange().meeting_answers().is_empty());
    }

    /// An earlier version arriving after the later one must not replace it.
    #[tokio::test]
    async fn the_organizers_revision_order_wins_over_arrival_order() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let newer = deliver_versioned_request(
            &server,
            "Weekly sync",
            "2026-12-09T10:00:00Z",
            "uid-1",
            None,
            3,
            "2026-12-17T04:00:00Z",
            "2026-12-17T04:30:00Z",
        );
        let late_older = deliver_versioned_request(
            &server,
            "Weekly sync",
            "2026-12-09T10:10:00Z",
            "uid-1",
            None,
            2,
            "2026-12-17T03:00:00Z",
            "2026-12-17T03:30:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        assert!(
            open_message(&runtime, &account_id, &newer).await["meeting"]["outOfDate"].is_null()
        );
        assert_eq!(
            open_message(&runtime, &account_id, &late_older).await["meeting"]["outOfDate"],
            true
        );
    }

    /// Occurrences of one series are different meetings for this purpose: an
    /// update to Monday's occurrence says nothing about Tuesday's.
    #[tokio::test]
    async fn an_update_to_one_occurrence_leaves_the_other_occurrences_answerable() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let monday = deliver_versioned_request(
            &server,
            "Standup",
            "2026-12-09T10:00:00Z",
            "series-1",
            Some("2026-12-14T09:00:00Z"),
            0,
            "2026-12-14T09:00:00Z",
            "2026-12-14T09:15:00Z",
        );
        let tuesday = deliver_versioned_request(
            &server,
            "Standup",
            "2026-12-09T10:01:00Z",
            "series-1",
            Some("2026-12-15T09:00:00Z"),
            0,
            "2026-12-15T09:00:00Z",
            "2026-12-15T09:15:00Z",
        );
        let monday_update = deliver_versioned_request(
            &server,
            "Standup",
            "2026-12-09T10:20:00Z",
            "series-1",
            Some("2026-12-14T09:00:00Z"),
            1,
            "2026-12-14T10:00:00Z",
            "2026-12-14T10:15:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        assert_eq!(
            open_message(&runtime, &account_id, &monday).await["meeting"]["outOfDate"],
            true,
            "only the updated occurrence's old request is replaced"
        );
        assert!(
            open_message(&runtime, &account_id, &tuesday).await["meeting"]["outOfDate"].is_null(),
            "another occurrence is unaffected"
        );
        assert!(
            open_message(&runtime, &account_id, &monday_update).await["meeting"]["outOfDate"]
                .is_null()
        );

        answer(&runtime, &account_id, &tuesday)
            .await
            .expect("Tuesday is still answerable");
        assert!(answer(&runtime, &account_id, &monday).await.is_err());
        let sent = server.exchange().meeting_answers();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].request_id, tuesday);
    }

    /// Different meetings never replace each other, even with the same subject
    /// and organizer, and a message the server gave no identity for is never
    /// guessed at from its subject.
    #[tokio::test]
    async fn unrelated_meetings_and_messages_without_identity_are_never_matched() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let first = deliver_versioned_request(
            &server,
            "Budget",
            "2026-12-09T10:00:00Z",
            "uid-a",
            None,
            0,
            "2026-12-17T03:00:00Z",
            "2026-12-17T03:30:00Z",
        );
        let second = deliver_versioned_request(
            &server,
            "Budget",
            "2026-12-09T10:30:00Z",
            "uid-b",
            None,
            5,
            "2026-12-17T03:00:00Z",
            "2026-12-17T03:30:00Z",
        );
        // No identity at all: same subject, same organizer, later arrival.
        let anon_old =
            server
                .exchange()
                .deliver_meeting_request("inbox", "Offsite", "2026-12-09T11:00:00Z");
        let anon_new =
            server
                .exchange()
                .deliver_meeting_request("inbox", "Offsite", "2026-12-09T11:30:00Z");
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        for id in [&first, &second, &anon_old, &anon_new] {
            let card = open_message(&runtime, &account_id, id).await["meeting"].clone();
            assert!(card["outOfDate"].is_null(), "{id}: {card}");
        }
        assert!(
            open_message(&runtime, &account_id, &anon_old).await["meeting"]["identityKey"]
                .is_null()
        );
        answer(&runtime, &account_id, &first)
            .await
            .expect("the first meeting is answerable");
        answer(&runtime, &account_id, &anon_old)
            .await
            .expect("a message without identity is not guessed at");
        assert_eq!(server.exchange().meeting_answers().len(), 2);
    }

    /// A cancellation of the same meeting also makes the older request
    /// unanswerable, and the cancellation itself offers nothing.
    #[tokio::test]
    async fn a_later_cancellation_of_the_same_meeting_replaces_the_older_request() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let request = deliver_versioned_request(
            &server,
            "Sprint review",
            "2026-12-09T10:00:00Z",
            "uid-1",
            None,
            0,
            "2026-12-17T03:00:00Z",
            "2026-12-17T03:30:00Z",
        );
        let cancel = server.exchange().deliver_meeting_message(
            "inbox",
            "IPM.Schedule.Meeting.Canceled",
            "Canceled: Sprint review",
            "2026-12-09T12:00:00Z",
        );
        server
            .exchange()
            .set_meeting_identity(&cancel, "uid-1", None, 1, "2026-12-09T12:00:00Z");
        let other = deliver_versioned_request(
            &server,
            "Sprint review",
            "2026-12-09T13:00:00Z",
            "uid-2",
            None,
            0,
            "2026-12-18T03:00:00Z",
            "2026-12-18T03:30:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        assert_eq!(
            open_message(&runtime, &account_id, &request).await["meeting"]["outOfDate"],
            true
        );
        let card = open_message(&runtime, &account_id, &cancel).await["meeting"].clone();
        assert_eq!(card["kind"], "cancellation");
        assert!(
            card["outOfDate"].is_null(),
            "a cancellation is not a replaced invitation"
        );
        assert!(
            open_message(&runtime, &account_id, &other).await["meeting"]["outOfDate"].is_null(),
            "another meeting keeps its controls"
        );
        assert!(answer(&runtime, &account_id, &request).await.is_err());
        assert!(server.exchange().meeting_answers().is_empty());
    }

    /// A server that refuses the identity properties still syncs and shows mail.
    /// Nothing is guessed: the old request keeps whatever the server said, and
    /// the answer path still checks the server's own flag.
    #[tokio::test]
    async fn a_server_that_refuses_the_identity_properties_still_syncs_without_guessing() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        server.exchange().refuse_meeting_identity(true);
        let old = deliver_versioned_request(
            &server,
            "Weekly sync",
            "2026-12-09T10:00:00Z",
            "uid-1",
            None,
            0,
            "2026-12-17T03:00:00Z",
            "2026-12-17T03:30:00Z",
        );
        let update = deliver_versioned_request(
            &server,
            "Weekly sync",
            "2026-12-09T10:05:00Z",
            "uid-1",
            None,
            1,
            "2026-12-17T04:00:00Z",
            "2026-12-17T04:30:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .expect("sync still works");
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        let old_card = open_message(&runtime, &account_id, &old).await["meeting"].clone();
        assert_eq!(old_card["kind"], "request");
        assert!(
            old_card["identityKey"].is_null(),
            "no identity was offered, so none is invented"
        );
        assert!(
            old_card["outOfDate"].is_null(),
            "and the old request is not guessed to be replaced"
        );
        assert!(
            open_message(&runtime, &account_id, &update).await["meeting"]["outOfDate"].is_null()
        );
        assert!(server.exchange().identity_refusals() >= 1);
        let refusals = server.exchange().identity_refusals();
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        assert_eq!(
            server.exchange().identity_refusals(),
            refusals,
            "the client stops asking once refused"
        );

        // The server's own flag still protects the answer.
        server.exchange().supersede_meeting(&old);
        let error = answer(&runtime, &account_id, &old).await.unwrap_err();
        assert!(error.contains("replaced by a newer one"), "{error}");
        assert!(server.exchange().meeting_answers().is_empty());
    }

    /// Two copies of one version (the same sequence and stamp) leave exactly one
    /// answerable invitation, so one response can ever be sent for the pair.
    #[tokio::test]
    async fn two_copies_of_one_version_leave_exactly_one_answerable() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let first = deliver_versioned_request(
            &server,
            "Weekly sync",
            "2026-12-09T10:00:00Z",
            "uid-1",
            None,
            1,
            "2026-12-17T04:00:00Z",
            "2026-12-17T04:30:00Z",
        );
        let second = deliver_versioned_request(
            &server,
            "Weekly sync",
            "2026-12-09T10:00:05Z",
            "uid-1",
            None,
            1,
            "2026-12-17T04:00:00Z",
            "2026-12-17T04:30:00Z",
        );
        server
            .exchange()
            .set_meeting_identity(&second, "uid-1", None, 1, "2026-12-09T10:00:00Z");
        server
            .exchange()
            .set_meeting_identity(&first, "uid-1", None, 1, "2026-12-09T10:00:00Z");
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();

        assert_eq!(
            open_message(&runtime, &account_id, &first).await["meeting"]["outOfDate"],
            true
        );
        assert!(
            open_message(&runtime, &account_id, &second).await["meeting"]["outOfDate"].is_null()
        );
        assert!(answer(&runtime, &account_id, &first).await.is_err());
        answer(&runtime, &account_id, &second).await.unwrap();
        assert_eq!(server.exchange().meeting_answers().len(), 1);
    }

    #[tokio::test]
    async fn needs_action_is_not_an_answer() {
        let (server, _dir, runtime, account_id, _inbox) = connected_meeting_mailbox().await;
        let id = server.exchange().deliver_meeting_request(
            "inbox",
            "Sprint review",
            "2026-12-09T10:00:00Z",
        );
        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        let result = runtime
            .dispatch(json!({"op":"respond_to_meeting","accountId":account_id,"messageId":id,"response":"needs-action"}))
            .await;
        assert!(result.is_err());
        assert!(server.exchange().meeting_answers().is_empty());
    }

    #[tokio::test]
    async fn sync_now_fails_cleanly_when_not_connected() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::open_with_secrets(
            dir.path().into(),
            Arc::new(mail_agent_secrets::MemoryStore::default()),
        )
        .unwrap();
        let error = runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap_err();
        assert_eq!(error, "Mailbox is not connected");
    }

    #[tokio::test]
    async fn connects_to_mock_and_opens_encrypted_store() {
        use mock_exchange::{AuthMode, MockConfig, MockServer};

        let server = MockServer::start(MockConfig {
            auth: AuthMode::None,
            ..MockConfig::default()
        })
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::open_with_secrets(
            dir.path().into(),
            Arc::new(mail_agent_secrets::MemoryStore::default()),
        )
        .unwrap();
        let result = runtime
            .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
            .await
            .unwrap();
        assert_eq!(result["status"], "ok");
        assert_eq!(result["encrypted"], true);
        assert!(result["inboxId"].as_str().is_some_and(|id| !id.is_empty()));
        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap();
        let inbox_id = result["inboxId"].as_str().unwrap();
        let inbox_folder = bootstrap["folders"]
            .as_array()
            .unwrap()
            .iter()
            .find(|folder| folder["id"] == inbox_id)
            .expect("inbox folder");
        assert_eq!(inbox_folder["kind"], "inbox");
        let page = runtime
            .dispatch(json!({"op":"list_conversations","accountId":account_id,"folderId":inbox_id}))
            .await
            .unwrap();
        let conversation_id = page["items"][0]["id"].as_str().unwrap();
        let conversation = runtime
            .dispatch(json!({"op":"get_conversation","accountId":account_id,"conversationId":conversation_id}))
            .await
            .unwrap();
        assert!(
            conversation["messages"]
                .as_array()
                .is_some_and(|messages| !messages.is_empty())
        );
        let first_message = &conversation["messages"][0];
        assert!(first_message["content"].is_object());
        assert!(
            first_message["to"]
                .as_array()
                .is_some_and(|to| !to.is_empty()),
            "detail fetch must persist To/Cc recipients"
        );
        let inline_attachment = conversation["messages"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|message| {
                message["attachments"]
                    .as_array()
                    .unwrap_or(&Vec::new())
                    .clone()
            })
            .find(|attachment| attachment["inline"] == true);
        assert!(
            inline_attachment.is_some(),
            "inline attachment must be presented"
        );
        let inline_id = inline_attachment.unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let bytes = runtime
            .attachment_bytes(account_id, &inline_id)
            .await
            .unwrap();
        assert!(
            bytes.starts_with(b"\x89PNG"),
            "attachment bytes must come from GetAttachment"
        );
        let message_id = conversation["messages"][0]["id"].as_str().unwrap();
        let updated = runtime
            .dispatch(json!({"op":"mark_unread","accountId":account_id,"ids":[message_id]}))
            .await
            .unwrap();
        assert_eq!(updated["updated"], 1);
        let after = runtime
            .dispatch(json!({"op":"get_message","accountId":account_id,"messageId":message_id}))
            .await
            .unwrap();
        assert_eq!(after["message"]["unread"], true);
        // List rows are addressed by conversation id; actions must accept it.
        let by_conversation = runtime
            .dispatch(json!({"op":"mark_read","accountId":account_id,"ids":[conversation_id]}))
            .await
            .unwrap();
        assert!(by_conversation["updated"].as_u64().unwrap() >= 1);
        let draft = json!({
            "accountId": account_id,
            "to": [{"email": "recipient@example.test", "name": "Test Recipient"}],
            "cc": [], "bcc": [], "subject": "Synthetic smoke message",
            "body": "This message never leaves the mock.", "attachments": []
        });
        let saved = runtime
            .dispatch(json!({"op":"save_draft","draft":draft.clone()}))
            .await
            .unwrap();
        assert!(saved["draftId"].as_str().is_some_and(|id| !id.is_empty()));
        let sent = runtime
            .dispatch(json!({"op":"send_message","draft":draft}))
            .await
            .unwrap();
        assert!(sent["messageId"].as_str().is_some_and(|id| !id.is_empty()));
        for (folder_kind, expected_id) in
            [("drafts", &saved["draftId"]), ("sent", &sent["messageId"])]
        {
            let folder_id = bootstrap["folders"]
                .as_array()
                .unwrap()
                .iter()
                .find(|folder| folder["kind"] == folder_kind)
                .expect("standard folder exists")["id"]
                .as_str()
                .unwrap();
            let page = runtime
                .dispatch(json!({"op":"list_conversations","accountId":account_id,"folderId":folder_id,"query":"Synthetic smoke message"}))
                .await
                .unwrap();
            assert_eq!(
                page["total"], 1,
                "message {expected_id} should be indexed in {folder_kind}"
            );
        }
        let writes_before_failure = server.exchange().write_attempts();
        server.exchange().fail_next_writes(1);
        let failed_send = runtime
            .dispatch(json!({"op":"send_message","draft":{
                "accountId":account_id,
                "to":[{"email":"recipient@example.test","name":"Test Recipient"}],
                "cc":[],"bcc":[],"subject":"Do not retry","body":"Synthetic test","attachments":[]
            }}))
            .await;
        assert_eq!(failed_send.unwrap()["status"], "unknown");
        assert_eq!(
            server.exchange().write_attempts(),
            writes_before_failure + 1
        );
        assert!(runtime.dispatch(json!({"op":"get_conversation","accountId":"other","conversationId":conversation_id})).await.is_err());
    }

    fn ui_contract_draft(name: &str, account_id: &str) -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/ui-contract")
            .join(name);
        let mut draft: Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        draft["accountId"] = json!(account_id);
        draft
    }

    #[tokio::test]
    async fn ui_send_requests_reach_the_runtime_with_precise_outcomes() {
        let (server, _dir, runtime, account_id, _inbox_id) = connected_mock().await;

        for name in ["send-plain.json", "send-cc-bcc.json"] {
            let draft = ui_contract_draft(name, &account_id);
            let subject = draft["subject"].as_str().unwrap().to_owned();
            let before = server.exchange().write_attempts();
            let sent = runtime
                .dispatch(json!({"op":"send_message","draft":draft.clone()}))
                .await
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(sent["messageId"].as_str().is_some_and(|id| !id.is_empty()));
            assert_eq!(server.exchange().write_attempts(), before + 1, "{name}");
            // The autosave path takes the same draft shape.
            runtime
                .dispatch(json!({"op":"save_draft","draft":draft}))
                .await
                .unwrap_or_else(|error| panic!("{name} save: {error}"));
            let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
            let sent_folder = bootstrap["folders"]
                .as_array()
                .unwrap()
                .iter()
                .find(|folder| folder["kind"] == "sent")
                .expect("sent folder")["id"]
                .as_str()
                .unwrap()
                .to_owned();
            let page = runtime
                .dispatch(json!({"op":"list_conversations","accountId":account_id,"folderId":sent_folder,"query":subject}))
                .await
                .unwrap();
            assert_eq!(page["total"], 1, "{name} must appear once in Sent Items");
        }

        // Shapes the server cannot send yet reach the composer validation and
        // fail with their own message, never the generic command error, and
        // without a write.
        let before = server.exchange().write_attempts();
        let error = runtime
            .dispatch(json!({"op":"send_message","draft":ui_contract_draft("send-with-attachment.json", &account_id)}))
            .await.unwrap();
        assert_eq!(error["status"], "rejected");
        assert!(
            error["error"]
                .as_str()
                .unwrap()
                .contains("Attachments aren't supported")
        );
        let invalid_target = runtime
            .dispatch(json!({"op":"send_message","draft":ui_contract_draft("reply-ui-shape.json", &account_id)}))
            .await.unwrap();
        assert!(
            invalid_target["error"]
                .as_str()
                .unwrap()
                .contains("This item could not be verified")
        );
        assert_eq!(invalid_target["status"], "rejected");
        assert_eq!(server.exchange().write_attempts(), before);
    }

    /// W7: Exchange answers a send with success and no item id. The runtime must
    /// report a delivered message (never "The server couldn't complete this
    /// change."), send it exactly once, and show it in Sent Items after sync.
    #[tokio::test]
    async fn a_send_confirmed_without_an_item_id_is_reported_as_delivered_once() {
        let (server, _dir, runtime, account_id, _inbox_id) = connected_mock().await;
        server.exchange().send_omits_item_id(true);
        let draft = ui_contract_draft("send-plain.json", &account_id);
        let subject = draft["subject"].as_str().unwrap().to_owned();
        let before = server.exchange().write_attempts();
        let sent_before = server.exchange().item_count("sentitems");

        let sent = runtime
            .dispatch(json!({"op":"send_message","draft":draft}))
            .await
            .expect("a confirmed send must not surface as an error");

        assert_eq!(sent["needsReconcile"], false);
        assert_eq!(sent["status"], "confirmed");
        assert!(sent["messageId"].is_null());
        assert_eq!(sent["undoSeconds"], 0);
        assert_eq!(server.exchange().write_attempts(), before + 1, "one write");
        assert_eq!(
            server.exchange().item_count("sentitems"),
            sent_before + 1,
            "delivered once"
        );
        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        let sent_folder = bootstrap["folders"]
            .as_array()
            .unwrap()
            .iter()
            .find(|folder| folder["kind"] == "sent")
            .expect("sent folder")["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let page = runtime
            .dispatch(json!({"op":"list_conversations","accountId":account_id,"folderId":sent_folder,"query":subject}))
            .await
            .unwrap();
        assert_eq!(page["total"], 1, "the sent copy syncs in once");
    }

    /// W5: the composer autosaves, then sends with the saved draft's id. The
    /// message leaves Drafts and appears once in Sent Items; a send that fails
    /// is not repeated and leaves the draft where it was.
    #[tokio::test]
    async fn sending_an_autosaved_draft_moves_it_to_sent_once() {
        let (server, _dir, runtime, account_id, _inbox_id) = connected_mock().await;
        let mut draft = ui_contract_draft("send-plain.json", &account_id);
        let drafts_before = server.exchange().item_count("drafts");
        let sent_before = server.exchange().item_count("sentitems");

        let saved = runtime
            .dispatch(json!({"op":"save_draft","draft":draft.clone()}))
            .await
            .unwrap();
        let draft_id = saved["draftId"].as_str().unwrap().to_owned();
        assert_eq!(server.exchange().item_count("drafts"), drafts_before + 1);

        // A later autosave of the same composer updates that draft in place.
        draft["id"] = json!(draft_id.clone());
        draft["body"] = json!("edited before sending");
        runtime
            .dispatch(json!({"op":"save_draft","draft":draft.clone()}))
            .await
            .unwrap();
        assert_eq!(
            server.exchange().item_count("drafts"),
            drafts_before + 1,
            "no second draft"
        );

        // An ambiguous failure on the send step is reported and not retried.
        let writes = server.exchange().write_attempts();
        server.exchange().fail_next_writes(2);
        let failed = runtime
            .dispatch(json!({"op":"send_message","draft":draft.clone()}))
            .await;
        assert_eq!(failed.unwrap()["status"], "unknown");
        assert!(
            server.exchange().write_attempts() <= writes + 1,
            "the failed write was attempted once and not repeated"
        );
        assert_eq!(
            server.exchange().item_count("sentitems"),
            sent_before,
            "nothing was sent"
        );
        assert_eq!(
            server.exchange().item_count("drafts"),
            drafts_before + 1,
            "the draft is kept"
        );

        server.exchange().fail_next_writes(0);
        let after_failure = server.exchange().write_attempts();
        let blocked = runtime
            .dispatch(json!({"op":"send_message","draft":draft.clone()}))
            .await
            .unwrap();
        assert_eq!(blocked["status"], "blocked");
        assert_eq!(server.exchange().write_attempts(), after_failure);

        // A separate synthetic draft remains sendable without clearing the guard.
        draft.as_object_mut().unwrap().remove("id");
        draft["subject"] = json!("A separate message to save then send");
        let saved = runtime
            .dispatch(json!({"op":"save_draft","draft":draft.clone()}))
            .await
            .unwrap();
        draft["id"] = saved["draftId"].clone();
        let sent = runtime
            .dispatch(json!({"op":"send_message","draft":draft}))
            .await
            .expect("the separate message can be sent");
        assert_eq!(sent["status"], "confirmed");
        assert_eq!(sent["needsReconcile"], false);
        assert_eq!(server.exchange().item_count("sentitems"), sent_before + 1);
        assert_eq!(
            server.exchange().item_count("drafts"),
            drafts_before + 1,
            "only the unresolved draft stays"
        );
    }

    /// W2/W3: the item-change request must carry only values the EWS schema
    /// allows. The mock refuses an invalid `ConflictResolution` with a 500
    /// fault, which the app reports as "Exchange may have applied the change".
    #[tokio::test]
    async fn read_state_and_categories_changes_are_accepted_by_a_schema_checking_server() {
        let (server, _dir, runtime, account_id, inbox_id) = connected_mock().await;
        let page = list_inbox(&runtime, &account_id, &inbox_id).await;
        let item = page["items"][0].clone();
        let conversation_id = item["id"].as_str().unwrap().to_owned();
        let was_unread = item["unreadCount"].as_u64().unwrap_or(0) > 0;

        let op = if was_unread {
            "mark_read"
        } else {
            "mark_unread"
        };
        let writes = server.exchange().write_attempts();
        let result = runtime
            .dispatch(json!({"op":op,"accountId":account_id,"ids":[conversation_id]}))
            .await
            .unwrap_or_else(|error| panic!("{op}: {error}"));
        assert!(result["updated"].as_u64().unwrap() >= 1);
        assert!(server.exchange().write_attempts() > writes);
        let page = list_inbox(&runtime, &account_id, &inbox_id).await;
        let now_unread = page["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|candidate| candidate["id"] == conversation_id.as_str())
            .map(|candidate| candidate["unreadCount"].as_u64().unwrap_or(0) > 0);
        assert_eq!(
            now_unread,
            Some(!was_unread),
            "the change reaches the server and syncs back"
        );

        runtime
            .dispatch(json!({"op":"categorize_messages","accountId":account_id,"ids":[conversation_id],"add":["red"],"remove":[]}))
            .await
            .expect("add a category");
        let conversation = runtime
            .dispatch(json!({"op":"get_conversation","accountId":account_id,"conversationId":conversation_id}))
            .await
            .unwrap();
        assert!(
            conversation["summary"]["categories"]
                .as_array()
                .unwrap()
                .iter()
                .any(|color| color == "red"),
            "the category is stored and shown: {conversation}"
        );
        runtime
            .dispatch(json!({"op":"categorize_messages","accountId":account_id,"ids":[conversation_id],"add":[],"remove":["red"]}))
            .await
            .expect("remove a category");
        let conversation = runtime
            .dispatch(json!({"op":"get_conversation","accountId":account_id,"conversationId":conversation_id}))
            .await
            .unwrap();
        assert!(
            !conversation["summary"]["categories"]
                .as_array()
                .unwrap()
                .iter()
                .any(|color| color == "red")
        );
    }

    async fn connected_mock() -> (
        mock_exchange::MockServer,
        tempfile::TempDir,
        Runtime,
        String,
        String,
    ) {
        let server = mock_exchange::MockServer::start(mock_exchange::MockConfig {
            auth: mock_exchange::AuthMode::None,
            ..mock_exchange::MockConfig::default()
        })
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::open_with_secrets(
            dir.path().into(),
            Arc::new(mail_agent_secrets::MemoryStore::default()),
        )
        .unwrap();
        let connected = runtime
            .dispatch(json!({"op":"connect_mock", "endpoint": server.endpoint().as_str()}))
            .await
            .unwrap();
        let inbox_id = connected["inboxId"].as_str().unwrap().to_owned();
        let bootstrap = runtime.dispatch(json!({"op":"bootstrap"})).await.unwrap();
        let account_id = bootstrap["accounts"][0]["id"].as_str().unwrap().to_owned();
        (server, dir, runtime, account_id, inbox_id)
    }

    async fn wait_for_sync_items(server: &mock_exchange::MockServer, after: u64) {
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while server.exchange().sync_items_started() <= after {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("a SyncFolderItems request should reach the mock");
    }

    #[tokio::test]
    async fn reads_return_while_a_sync_is_blocked_on_the_mock() {
        let (server, _dir, runtime, account_id, inbox_id) = connected_mock().await;
        let before = server.exchange().sync_items_started();
        server.exchange().delay_sync_items(1, 1_000);

        let syncing = runtime.dispatch(json!({"op":"sync_action","action":"now"}));
        let reading = async {
            wait_for_sync_items(&server, before).await;
            tokio::time::timeout(
                std::time::Duration::from_millis(300),
                list_inbox(&runtime, &account_id, &inbox_id),
            )
            .await
            .expect("a store read must not wait for the sync's client lock")
        };
        let (sync_result, read_result) = tokio::join!(syncing, reading);
        sync_result.unwrap();
        let page = read_result;
        assert!(page["items"].as_array().is_some());
        assert!(
            page["total"].as_u64().is_some(),
            "the read must return a complete store page"
        );
    }

    #[tokio::test]
    async fn two_inbox_requests_while_one_runs_add_one_sync() {
        let (server, _dir, runtime, _account_id, _inbox_id) = connected_mock().await;
        let coordinator = runtime.sync_coordinator().await.expect("coordinator");
        let before = server.exchange().sync_items_started();
        server.exchange().delay_sync_items(1, 300);

        let first = tokio::spawn({
            let coordinator = coordinator.clone();
            async move { coordinator.request(SyncRequest::Inbox).await }
        });
        wait_for_sync_items(&server, before).await;

        let (second, third) = tokio::join!(
            coordinator.request(SyncRequest::Inbox),
            coordinator.request(SyncRequest::Inbox)
        );
        second.expect("second request");
        third.expect("third request");
        first.await.unwrap().expect("first request");

        assert_eq!(
            server.exchange().sync_items_started() - before,
            2,
            "the duplicate Inbox requests share one extra run"
        );
    }

    #[tokio::test]
    async fn pause_stops_background_sync_but_sync_now_still_runs() {
        let (server, _dir, runtime, _account_id, _inbox_id) = connected_mock().await;
        let coordinator = runtime.sync_coordinator().await.expect("coordinator");

        runtime
            .dispatch(json!({"op":"sync_action","action":"pause"}))
            .await
            .unwrap();
        assert!(coordinator.is_paused());

        let before = server.exchange().sync_items_started();
        coordinator.try_request(SyncRequest::Inbox);
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        assert_eq!(
            server.exchange().sync_items_started(),
            before,
            "background work must not run while paused"
        );

        runtime
            .dispatch(json!({"op":"sync_action","action":"now"}))
            .await
            .unwrap();
        assert!(server.exchange().sync_items_started() > before);

        let resumed_at = server.exchange().sync_items_started();
        runtime
            .dispatch(json!({"op":"sync_action","action":"resume"}))
            .await
            .unwrap();
        assert!(!coordinator.is_paused());
        wait_for_sync_items(&server, resumed_at).await;
    }
}
