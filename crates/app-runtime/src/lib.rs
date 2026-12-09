//! Application service boundary shared by native entry points.

use std::path::PathBuf;
use std::sync::Arc;

use agent_api::{
    AccountId, AgentEngine, ApprovalStore, AuditSink, ChatModel, Clock, ConversationStore,
    SystemClock,
};
use agent_service::{
    ActivityQuery, AgentSendContext, AgentSendRequest, AgentService, AgentServiceConfig,
    MemoryThreadDirectory, ThreadDirectory,
};
use mail_agent::{MemoryAudit, SqliteConversationStore};
use mail_agent_engine_native::NativeEngine;
use mail_agent_ews::EwsClient;
use mail_agent_llm::{OpenAiCompatConfig, OpenAiCompatModel};
use mail_agent_secrets::{KeyringStore, SecretStore};
use mail_agent_store::{MessageBody, SearchQuery, Store};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;

mod account;
pub mod agent_bridge;
pub mod agent_service;
mod attachments;
pub mod calendar;
pub mod composer;
pub mod mailbox_settings;
#[allow(dead_code)]
mod presentation;
pub use presentation::dangerous_attachment;
mod settings;
#[allow(dead_code)]
mod sync;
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
    SaveDraft {
        draft: composer::ComposerDraft,
    },
    SendMessage {
        draft: composer::ComposerDraft,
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
    },
    ToggleFlag {
        account_id: String,
        ids: Vec<String>,
        #[serde(default)]
        value: Option<bool>,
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
        folder_id: String,
        offset: Option<u32>,
        limit: Option<u32>,
        query: Option<String>,
        filter: Option<Value>,
        sort: Option<Value>,
        focused: Option<bool>,
    },
}

pub struct Runtime {
    core: mail_agent_core::Runtime<()>,
    mailbox: Arc<Mutex<Option<Mailbox>>>,
    agent: Mutex<Option<AgentRuntime>>,
    /// Serializes account replacement so a connect cannot race another connect.
    connect: Mutex<()>,
    /// Set once the saved session has been attempted. Bootstrap waits for it so
    /// the first answer already reflects a restored account.
    restored: tokio::sync::watch::Sender<bool>,
    secrets: Arc<dyn SecretStore>,
    preferences: Mutex<Value>,
    attachments: attachments::AttachmentCache,
    trusted_senders: Mutex<Vec<String>>,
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
    kind: AgentKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AgentKind {
    MockExchangeSafeFixture,
    LocalModel,
}

impl AgentKind {
    fn label(self) -> &'static str {
        match self {
            Self::MockExchangeSafeFixture => "mock-exchange-safe-fixture",
            Self::LocalModel => "local-model",
        }
    }
}

struct Mailbox {
    id: String,
    inbox_id: String,
    endpoint: String,
    email: String,
    display_name: String,
    sign_in_method: &'static str,
    client: EwsClient,
    store: Arc<Store>,
}

struct MailboxDraftSink(Arc<Mutex<Option<Mailbox>>>);

#[async_trait::async_trait]
impl agent_bridge::DraftSink for MailboxDraftSink {
    async fn save_draft(
        &self,
        account: &agent_api::AccountId,
        message: mail_agent_ews::NewMessage,
    ) -> Result<agent_bridge::SavedDraft, agent_bridge::DraftSinkError> {
        let mut mailbox = self.0.lock().await;
        let state = mailbox
            .as_mut()
            .filter(|state| state.id == account.as_str())
            .ok_or_else(|| agent_bridge::DraftSinkError::definite("Mailbox is not connected"))?;
        let saved = state
            .client
            .create_message(message, mail_agent_ews::SaveMode::SaveOnly)
            .await
            .map_err(|error| {
                if error.may_have_succeeded() {
                    agent_bridge::DraftSinkError::ambiguous("Check Drafts before trying again")
                } else {
                    agent_bridge::DraftSinkError::definite("Exchange rejected the draft")
                }
            })?;
        let _ = refresh(state).await;
        Ok(agent_bridge::SavedDraft {
            draft_id: saved.id.id,
            change_key: saved.change_key.map(|key| key.0),
        })
    }
}

/// Local-first reads fetch and sanitize a body only when the cache misses.
struct MailboxBodyFetcher {
    account_id: String,
    mailbox: Arc<Mutex<Option<Mailbox>>>,
}

#[async_trait::async_trait]
impl agent_bridge::MailBodyFetcher for MailboxBodyFetcher {
    async fn fetch_body(
        &self,
        item_id: &str,
    ) -> Result<Option<MessageBody>, mail_agent::ReadError> {
        let mut mailbox = self.mailbox.lock().await;
        let state = mailbox
            .as_mut()
            .filter(|state| state.id == self.account_id)
            .ok_or_else(|| mail_agent::ReadError::Failed("Mailbox is not connected".to_owned()))?;
        sync::SyncEngine::new(&mut state.client, &state.store)
            .ensure_body(item_id)
            .await
            .map_err(|_| {
                mail_agent::ReadError::Failed("The message body could not be loaded".to_owned())
            })
    }
}

fn build_mock_agent(
    account_id: &str,
    account_email: &str,
    mailbox: Arc<Mutex<Option<Mailbox>>>,
    store: Arc<Store>,
    agent_store: Arc<SqliteConversationStore>,
) -> Result<AgentRuntime, String> {
    build_agent(
        account_id,
        account_email,
        mailbox,
        store,
        agent_store,
        AgentService::fixture_model(),
        AgentKind::MockExchangeSafeFixture,
    )
}

fn build_agent(
    account_id: &str,
    account_email: &str,
    mailbox: Arc<Mutex<Option<Mailbox>>>,
    store: Arc<Store>,
    agent_store: Arc<SqliteConversationStore>,
    model: Arc<dyn ChatModel>,
    kind: AgentKind,
) -> Result<AgentRuntime, String> {
    let account = AccountId::parse(account_id)
        .ok_or_else(|| "Invalid assistant account identifier".to_owned())?;
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let audit: Arc<dyn AuditSink> = Arc::new(MemoryAudit::new(clock.clone()));
    let conversations: Arc<dyn ConversationStore> = agent_store.clone();
    let approvals: Arc<dyn ApprovalStore> = agent_store;
    let reads: Arc<dyn mail_agent::MailReadProvider> = Arc::new(
        agent_bridge::LocalMailReads::new(store).with_body_fetcher(Arc::new(MailboxBodyFetcher {
            account_id: account_id.to_owned(),
            mailbox: mailbox.clone(),
        })),
    );
    let draft_sink: Arc<dyn agent_bridge::DraftSink> = Arc::new(MailboxDraftSink(mailbox));
    let threads: Arc<dyn ThreadDirectory> = Arc::new(MemoryThreadDirectory::new());
    let engine: Arc<dyn AgentEngine> = Arc::new(NativeEngine::new());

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

    Ok(AgentRuntime {
        service: AgentService::new(config),
        kind,
    })
}

fn agent_unavailable() -> String {
    "The assistant is not configured for this mailbox. Start the app with a local model or connect Mock Exchange.".to_owned()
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
        Ok(Self {
            core: mail_agent_core::Runtime::new(path),
            mailbox: Arc::new(Mutex::new(None)),
            agent: Mutex::new(None),
            connect: Mutex::new(()),
            restored: tokio::sync::watch::channel(!has_saved_session).0,
            secrets,
            preferences: Mutex::new(settings::defaults()),
            attachments: attachments::AttachmentCache::new(),
            trusted_senders: Mutex::new(trusted_senders),
        })
    }

    pub fn data_dir(&self) -> &std::path::Path {
        self.core.data_dir()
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

    fn local_agent_for(
        &self,
        account_id: &str,
        email: &str,
        store: Arc<Store>,
        agent_store: Arc<SqliteConversationStore>,
    ) -> Result<Option<AgentRuntime>, String> {
        let model = std::env::var("MAIL_AGENT_LOCAL_MODEL").ok();
        let url = std::env::var("MAIL_AGENT_LOCAL_MODEL_URL").ok();
        let Some(model) = local_model_config(model.as_deref(), url.as_deref())? else {
            return Ok(None);
        };
        build_agent(
            account_id,
            email,
            self.mailbox.clone(),
            store,
            agent_store,
            Arc::new(model),
            AgentKind::LocalModel,
        )
        .map(Some)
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
        let mut mailbox = self.mailbox.lock().await;
        let state = mailbox
            .as_mut()
            .filter(|state| state.id == account_id)
            .ok_or("Mailbox is not connected")?;
        let attachment = state
            .client
            .get_attachment(&mail_agent_ews::AttachmentId::new(attachment_id))
            .await
            .map_err(|_| "The attachment could not be loaded")?;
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
            let mut mailbox = self.mailbox.lock().await;
            let state = mailbox
                .as_mut()
                .filter(|state| state.id == request.account_id())
                .ok_or("Mailbox is not connected")?;
            return request
                .execute(&mut state.client)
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
                let mut mailbox = self.mailbox.lock().await;
                let state = mailbox
                    .as_mut()
                    .filter(|state| state.id == account_id)
                    .ok_or("Mailbox is not connected")?;
                let mut calendar = calendar::CalendarService::discover(&mut state.client)
                    .await
                    .map_err(|error| error.to_string())?;
                let events = calendar
                    .list(&start, &end)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(json!({"events": events}))
            }
            Request::SaveCalendarEvent { account_id, event } => {
                let mut mailbox = self.mailbox.lock().await;
                let state = mailbox
                    .as_mut()
                    .filter(|state| state.id == account_id)
                    .ok_or("Mailbox is not connected")?;
                let mut calendar = calendar::CalendarService::discover(&mut state.client)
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
                let mut mailbox = self.mailbox.lock().await;
                let state = mailbox
                    .as_mut()
                    .filter(|state| state.id == account_id)
                    .ok_or("Mailbox is not connected")?;
                let mut calendar = calendar::CalendarService::discover(&mut state.client)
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
                let mut preferences = self.preferences.lock().await;
                settings::apply(&mut preferences, patch)?;
                Ok(json!({"settings": *preferences}))
            }
            Request::SaveDraft { draft } => {
                let mut mailbox = self.mailbox.lock().await;
                let state = mailbox
                    .as_mut()
                    .filter(|state| state.id == draft.account_id)
                    .ok_or("Mailbox is not connected")?;
                let saved = draft
                    .save(&mut state.client)
                    .await
                    .map_err(|error| error.to_string())?;
                let synced = refresh(state).await.is_ok();
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default();
                Ok(
                    json!({"draftId":saved.draft_id,"savedAt":presentation::iso8601_from_unix_millis(now.as_millis() as i64),"needsReconcile":!synced}),
                )
            }
            Request::SendMessage { draft } => {
                let mut mailbox = self.mailbox.lock().await;
                let state = mailbox
                    .as_mut()
                    .filter(|state| state.id == draft.account_id)
                    .ok_or("Mailbox is not connected")?;
                let sent = draft
                    .send(&mut state.client)
                    .await
                    .map_err(|error| error.to_string())?;
                let synced = refresh(state).await.is_ok();
                Ok(json!({"messageId":sent.message_id,"undoSeconds":0,"needsReconcile":!synced}))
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
                let mut mailbox = self.mailbox.lock().await;
                let state = mailbox
                    .as_mut()
                    .filter(|state| state.id == account_id)
                    .ok_or("Mailbox is not connected")?;
                let items = state
                    .store
                    .list_conversation_items(&conversation_id)
                    .map_err(|_| "Could not read the conversation")?;
                if items.is_empty() {
                    return Err("Conversation not found".to_owned());
                }
                let mut messages = Vec::new();
                for item in items {
                    let body = sync::SyncEngine::new(&mut state.client, &state.store)
                        .ensure_body(&item.id)
                        .await
                        .map_err(|_| "Could not load the message body")?;
                    let attachments = state
                        .store
                        .list_attachments(&item.id)
                        .map_err(|_| "Could not read attachments")?;
                    messages.push(presentation::message_from_store(
                        &item,
                        body.as_ref(),
                        &attachments,
                        &state.id,
                        Some(state.email.as_str()),
                    ));
                }
                // Read the rows again so the summary sees the recipients,
                // attachment flags and unique previews the fetch just wrote.
                let updated = state
                    .store
                    .list_conversation_items(&conversation_id)
                    .map_err(|_| "Could not read the conversation")?;
                let summary =
                    presentation::conversation_summary_from_store_items(&updated, &state.id)
                        .ok_or("Conversation not found")?;
                // Hide quoted history that already has its own card.
                presentation::dedupe_quoted(&mut messages);
                Ok(json!({"summary": summary, "messages": messages}))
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
            } => {
                const COLORS: [&str; 10] = [
                    "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "gray",
                    "brown",
                ];
                if add.len() > COLORS.len()
                    || remove.len() > COLORS.len()
                    || add
                        .iter()
                        .chain(&remove)
                        .any(|color| !COLORS.contains(&color.as_str()))
                {
                    return Err("Invalid message categories".into());
                }
                self.mutate(account_id, ids, Mutation::Categories { add, remove })
                    .await
            }
            // The EWS client does not model item:Flag yet (writes::ITEM_FLAG_SUPPORTED),
            // so say so instead of reporting an invalid command.
            Request::ToggleFlag { .. } => Err("Flagging messages is not supported yet".into()),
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
            Request::GetMessage {
                account_id,
                message_id,
            } => {
                let mut mailbox = self.mailbox.lock().await;
                let state = mailbox
                    .as_mut()
                    .filter(|state| state.id == account_id)
                    .ok_or("Mailbox is not connected")?;
                let item = state
                    .store
                    .get_item(&message_id)
                    .map_err(|_| "Could not read the local message")?
                    .ok_or("Message not found")?;
                let body = sync::SyncEngine::new(&mut state.client, &state.store)
                    .ensure_body(&message_id)
                    .await
                    .map_err(|_| "Could not load the message body")?;
                let attachments = state
                    .store
                    .list_attachments(&message_id)
                    .map_err(|_| "Could not read attachments")?;
                Ok(
                    json!({"message": presentation::message_from_store(&item, body.as_ref(), &attachments, &state.id, Some(state.email.as_str()))}),
                )
            }
            Request::SyncAction { action } if action == "now" || action == "resume" => {
                let mut mailbox = self.mailbox.lock().await;
                let state = mailbox.as_mut().ok_or("Mailbox is not connected")?;
                refresh(state).await?;
                Ok(json!({"sync":{"status":"idle","message":"Mailbox synchronized"}}))
            }
            Request::SyncAction { .. } => Err("Unsupported sync action".into()),
            Request::Search {
                account_id,
                query,
                limit,
                server,
            } => {
                if server == Some(true) {
                    return Err("Server search is not available".into());
                }
                let mailbox = self.mailbox.lock().await;
                let state = mailbox
                    .as_ref()
                    .filter(|state| state.id == account_id)
                    .ok_or("Mailbox is not connected")?;
                let (items, total) = list_items(
                    state,
                    SearchQuery {
                        text: query,
                        limit: limit.unwrap_or(50).clamp(1, 100),
                        ..SearchQuery::default()
                    },
                )?;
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
            } => {
                let mailbox = self.mailbox.lock().await;
                let state = mailbox
                    .as_ref()
                    .filter(|state| state.id == account_id)
                    .ok_or("Mailbox is not connected")?;
                let offset = offset.unwrap_or(0);
                let _ = (sort, focused);
                let (items, total) = list_items(
                    state,
                    SearchQuery {
                        text: query.unwrap_or_default(),
                        folder_id: Some(folder_id),
                        offset,
                        limit: limit.unwrap_or(50).clamp(1, 100),
                        unread_only: filter.as_ref().and_then(Value::as_str) == Some("unread"),
                        ..SearchQuery::default()
                    },
                )?;
                let has_more = u64::from(offset) + (items.len() as u64) < total;
                Ok(json!({"hasMore": has_more, "items": items, "total": total}))
            }
            Request::AgentThreads {} => {
                let agent = self.agent.lock().await;
                let runtime = agent.as_ref().ok_or_else(agent_unavailable)?;
                let response = runtime
                    .service
                    .threads()
                    .await
                    .map_err(|error| error.to_string())?;
                json_response(response)
            }
            Request::AgentThread { thread_id } => {
                let agent = self.agent.lock().await;
                let runtime = agent.as_ref().ok_or_else(agent_unavailable)?;
                let response = runtime
                    .service
                    .thread(&thread_id)
                    .await
                    .map_err(|error| error.to_string())?;
                json_response(response)
            }
            Request::AgentNewThread {} => {
                let agent = self.agent.lock().await;
                let runtime = agent.as_ref().ok_or_else(agent_unavailable)?;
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
                let agent = self.agent.lock().await;
                let runtime = agent.as_ref().ok_or_else(agent_unavailable)?;
                let response = runtime
                    .service
                    .send(AgentSendRequest {
                        thread_id,
                        text,
                        context,
                    })
                    .await
                    .map_err(|error| error.to_string())?;
                json_response(response)
            }
            Request::AgentStop { thread_id } => {
                let agent = self.agent.lock().await;
                let runtime = agent.as_ref().ok_or_else(agent_unavailable)?;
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
                let agent = self.agent.lock().await;
                let runtime = agent.as_ref().ok_or_else(agent_unavailable)?;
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
                        agent_mode = Some(runtime.kind.label());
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

                let (accounts, folders, calendars, connected) = {
                    let mailbox = self.mailbox.lock().await;
                    let state = mailbox
                        .as_ref()
                        .filter(|state| account_id.as_ref().is_none_or(|id| id == &state.id));
                    let mut accounts = Vec::new();
                    let mut folders = Vec::new();
                    let mut calendars = Vec::new();
                    let connected = state.is_some();
                    if let Some(state) = state {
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
                            let label = folder.display_name.to_ascii_lowercase().replace(' ', "");
                            let kind = if folder.id == state.inbox_id {
                                presentation::FolderKind::Inbox
                            } else {
                                presentation::FolderKind::from_distinguished_id(&folder.id)
                                    .or_else(|| {
                                        presentation::FolderKind::from_distinguished_id(&label)
                                    })
                                    .unwrap_or(presentation::FolderKind::Custom)
                            };
                            folders.push(presentation::folder_from_store(&folder, &state.id, kind));
                        }
                    }
                    (accounts, folders, calendars, connected)
                };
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
                Ok(json!({
                    "accounts": accounts,
                    "folders": folders,
                    "categories": [],
                    "calendars": calendars,
                    "settings": preferences,
                    "sync": {"status": "idle", "message": "Ready"},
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
                let mut state = Mailbox {
                    id: account_id.clone(),
                    inbox_id: inbox.id.as_str().to_owned(),
                    endpoint,
                    email: "demo@example.test".to_owned(),
                    display_name: "Mock Exchange".to_owned(),
                    sign_in_method: "basic",
                    client,
                    store: store.clone(),
                };
                refresh(&mut state).await?;
                let encrypted = state.store.cipher_version().ok().flatten().is_some();
                let version = state.client.server_version();
                let response = json!({"status": "ok", "inboxId": inbox.id.as_str(), "encrypted": encrypted, "serverVersion": version});
                let agent = build_mock_agent(
                    &account_id,
                    "demo@example.test",
                    self.mailbox.clone(),
                    store,
                    agent_store,
                )?;
                let mut agent_slot = self.agent.lock().await;
                *self.mailbox.lock().await = Some(state);
                *agent_slot = Some(agent);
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
        let agent = self.agent.lock().await;
        let runtime = agent.as_ref().ok_or_else(agent_unavailable)?;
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
        let agent = self.agent.lock().await;
        let runtime = agent.as_ref().ok_or_else(agent_unavailable)?;
        let response = runtime
            .service
            .approval_decide(request)
            .await
            .map_err(|error| error.to_string())?;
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
        let agent = self.agent.lock().await;
        let runtime = agent.as_ref().ok_or_else(agent_unavailable)?;
        if runtime.kind != AgentKind::MockExchangeSafeFixture {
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
        let mut mailbox = self.mailbox.lock().await;
        let state = mailbox.as_mut().ok_or("Mailbox is not connected")?;
        let contacts = state
            .client
            .resolve_names(query)
            .await
            .map_err(|_| "Could not search the directory")?;
        Ok(contacts
            .iter()
            .map(presentation::contact_from_ews)
            .collect())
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
        let mut mailbox = self.mailbox.lock().await;
        let state = mailbox
            .as_mut()
            .filter(|state| state.id == account_id)
            .ok_or("Mailbox is not connected")?;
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
                None => state
                    .store
                    .list_conversation_items(&id)
                    .map_err(|_| "Could not read the conversation")?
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
        let mut writer = writes::UserMailbox::new(&mut state.client);
        let report = match mutation {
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
        };
        let synced = refresh(state).await.is_ok();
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
        let mut state = Mailbox {
            id: account_id.clone(),
            inbox_id: inbox.id.as_str().to_owned(),
            endpoint: identity.endpoint.to_string(),
            email: email.clone(),
            display_name: identity.display_name,
            sign_in_method: "ntlm",
            client,
            store: store.clone(),
        };
        let sync = match refresh(&mut state).await {
            Ok(()) => json!({"status": "idle", "message": "Mailbox synchronized"}),
            Err(message) => json!({"status": "error", "message": message}),
        };
        let agent = self.local_agent_for(&account_id, &email, store, agent_store)?;
        let response = json!({
            "status": "ok",
            "accountId": &account_id,
            "inboxId": inbox.id.as_str(),
            "encrypted": encrypted,
            "serverVersion": version,
            "account": account_json,
            "sync": sync
        });

        SavedSession {
            endpoint: endpoint.to_owned(),
            username: username.to_owned(),
            domain: domain.map(str::to_owned),
            mailbox: mailbox.map(str::to_owned),
        }
        .save(self.data_dir())?;

        // Match AgentSend and the draft sink: claim the agent slot before the
        // mailbox so a new connection cannot leave an old agent attached.
        let mut agent_slot = self.agent.lock().await;
        *self.mailbox.lock().await = Some(state);
        *agent_slot = agent;
        Ok(response)
    }
}

async fn refresh(state: &mut Mailbox) -> Result<(), String> {
    let report = sync::SyncEngine::new(&mut state.client, &state.store)
        .sync_all()
        .await
        .map_err(|_| "Could not synchronize the mailbox")?;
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
                    .filter(|item| item.folder_id == hit.item.folder_id)
                    .collect();
                presentation::conversation_summary_from_store_items(&thread, account_id)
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

    #[tokio::test]
    async fn flagging_reports_that_it_is_unsupported_instead_of_an_invalid_command() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = Runtime::open_with_secrets(
            dir.path().into(),
            Arc::new(mail_agent_secrets::MemoryStore::default()),
        )
        .unwrap();
        let error = runtime
            .dispatch(json!({"op":"toggle_flag","accountId":"a","ids":["i"]}))
            .await
            .unwrap_err();
        assert_eq!(error, "Flagging messages is not supported yet");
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
            .find(|attachment| attachment["inline"] == true)
            .map(|attachment| attachment.clone());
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
        assert!(failed_send.is_err());
        assert_eq!(
            server.exchange().write_attempts(),
            writes_before_failure + 1
        );
        assert!(runtime.dispatch(json!({"op":"get_conversation","accountId":"other","conversationId":conversation_id})).await.is_err());
    }
}
