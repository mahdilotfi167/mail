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
use mail_agent_secrets::{KeyringStore, SecretStore};
use mail_agent_store::{MessageBody, SearchQuery, Store};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;

mod account;
pub mod agent_bridge;
pub mod agent_service;
pub mod calendar;
pub mod composer;
pub mod mailbox_settings;
#[allow(dead_code)]
mod presentation;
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
    secrets: Arc<dyn SecretStore>,
    preferences: Mutex<Value>,
}

struct AgentRuntime {
    service: AgentService,
    kind: AgentKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AgentKind {
    MockExchangeSafeFixture,
}

impl AgentKind {
    fn label(self) -> &'static str {
        match self {
            Self::MockExchangeSafeFixture => "mock-exchange-safe-fixture",
        }
    }
}

struct Mailbox {
    id: String,
    endpoint: String,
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
    let account = AccountId::parse(account_id)
        .ok_or_else(|| "Invalid Mock Exchange account identifier".to_owned())?;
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
    let model: Arc<dyn ChatModel> = AgentService::fixture_model();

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
        kind: AgentKind::MockExchangeSafeFixture,
    })
}

fn agent_unavailable() -> String {
    "The assistant is available only for the Mock Exchange safe fixture. Connect Mock Exchange \
     first."
        .to_owned()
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
        Ok(Self {
            core: mail_agent_core::Runtime::new(path),
            mailbox: Arc::new(Mutex::new(None)),
            agent: Mutex::new(None),
            secrets,
            preferences: Mutex::new(settings::defaults()),
        })
    }

    pub fn data_dir(&self) -> &std::path::Path {
        self.core.data_dir()
    }

    pub async fn dispatch(&self, request: Value) -> Result<Value, String> {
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
                let summary =
                    presentation::conversation_summary_from_store_items(&items, &state.id)
                        .ok_or("Conversation not found")?;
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
                        Some("demo@example.test"),
                    ));
                }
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
                    json!({"message": presentation::message_from_store(&item, body.as_ref(), &attachments, &state.id, Some("demo@example.test"))}),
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
                        accounts.push(json!({"id": state.id, "displayName": "Mock Exchange", "email": "demo@example.test", "color": "blue", "server": state.endpoint, "signInMethod": "basic", "status": "ok", "unread": 0}));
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
                            let kind = presentation::FolderKind::from_distinguished_id(&folder.id)
                                .or_else(|| presentation::FolderKind::from_distinguished_id(&label))
                                .unwrap_or(presentation::FolderKind::Custom);
                            folders.push(presentation::folder_from_store(&folder, &state.id, kind));
                        }
                    }
                    (accounts, folders, calendars, connected)
                };
                let preferences = self.preferences.lock().await.clone();
                let mut banners = Vec::new();
                if let Some(mode) = agent_mode {
                    banners.push(json!({
                        "id": "agent-fixture",
                        "kind": "provider",
                        "message": format!("The assistant is using the safe Mock Exchange fixture ({mode}); it does not use a real model.")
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
                    "banners": banners
                }))
            }
            Request::ConnectMock { endpoint } => {
                let (response, agent) = {
                    let mut mailbox = self.mailbox.lock().await;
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
                        endpoint,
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
                    *mailbox = Some(state);
                    (response, agent)
                };
                *self.agent.lock().await = Some(agent);
                Ok(response)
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
            if seen.insert(id.clone()) {
                let key = state
                    .store
                    .get_item_change_key(&id)
                    .map_err(|_| "Could not read the message revision")?
                    .ok_or("Message revision is missing; sync and try again")?;
                targets.push(writes::MailItemRef::message(
                    mail_agent_ews::ItemId::with_change_key(id, key),
                ));
            }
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
    if query.text.len() > 1024 {
        return Err("Search query is too long".into());
    }
    let response = state
        .store
        .search(&query)
        .map_err(|_| "Could not search the local mailbox")?;
    let items = response
        .hits
        .iter()
        .map(|hit| presentation::conversation_summary_from_store_item(&hit.item, &state.id))
        .collect();
    Ok((items, response.total))
}

#[cfg(test)]
mod tests {
    use super::*;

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
