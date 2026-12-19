//! Background triage: persisted queue worker, sync arrival hook, caps, consent
//! state, events and status.
//!
//! The worker owns no network client of its own: it borrows the connected
//! mailbox and provider registry, builds the thread with the shared
//! `mail-agent-intel` assembler, makes one tool-free `ChatModel` call and
//! validates the closed output before writing anything.

use std::collections::{HashMap, VecDeque};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};

use agent_api::{
    ChatMessage, ChatModel, ChatRequest, LlmError, LlmErrorKind, ModelEvent, Part, Role, ToolChoice,
};
use futures::StreamExt;
use mail_agent_intel::{
    AssembleOptions, CategoryHint, PROMPT_VERSION, PreviousCorrection, PromptInput,
    RecentCorrection, SummaryState, ThreadFacts, ThreadItem, TriageActionKind, TriageView,
    ValidationContext, ValidationError, action_prompt, assemble_with, build_user_prompt,
    category_name_key, corrective_message, extract_first_json_object, fingerprint, output_schema,
    system_prompt, validate_output,
};
use mail_agent_store::{
    NewMailRef, NewTriageFeedback, Store, TriageActionEntry, TriageCategoryEntry, TriageQueueEntry,
    TriageResultRecord, TriageUsageRecord, now_millis,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Mutex, Notify, broadcast};
use tokio_util::sync::CancellationToken;

use crate::categories;
use crate::presentation::TriageLabel;
use crate::providers::{self, ProviderKind};
use crate::{Mailbox, mail_items_only};

/// Payload of `mailagent://triage` (no mail text).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageEventPayload {
    pub changed_conversations: Vec<String>,
    pub status: Value,
}

/// The persisted triage model setting (`triageModel` in settings.json).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageModelConfig {
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consent_host: Option<String>,
}

pub fn parse_triage_model(preferences: &Value) -> Option<TriageModelConfig> {
    let value = preferences.get("triageModel")?;
    if value.is_null() {
        return None;
    }
    let config: TriageModelConfig = serde_json::from_value(value.clone()).ok()?;
    if config.provider.trim().is_empty() || config.model.trim().is_empty() {
        return None;
    }
    Some(config)
}

pub fn parse_provider_kind(value: &str) -> Option<ProviderKind> {
    serde_json::from_value::<ProviderKind>(Value::String(value.trim().to_owned())).ok()
}

pub fn provider_kind_name(kind: ProviderKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageModelView {
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    pub local: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageToday {
    pub calls: u64,
    pub failures: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_micros: Option<u64>,
    pub cap: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriageStatus {
    /// `off`, `on` or `unavailable`.
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<TriageModelView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
    pub paused: bool,
    pub queued: u64,
    pub running: bool,
    pub today: TriageToday,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap_reached_until: Option<String>,
}

#[derive(Default)]
pub(crate) struct WorkerState {
    hourly_calls: VecDeque<i64>,
    sender_calls: HashMap<String, VecDeque<i64>>,
    auto_apply_items: VecDeque<i64>,
}

/// State shared between the runtime and the background worker.
pub struct TriageShared {
    pub(crate) mailbox: Arc<Mutex<Option<Arc<Mailbox>>>>,
    pub preferences: Arc<Mutex<Value>>,
    pub providers: Arc<Mutex<providers::ModelRegistry>>,
    pub events: broadcast::Sender<TriageEventPayload>,
    pub agent_streaming: Arc<AtomicUsize>,
    pub calling: AtomicBool,
    pub wake: Notify,
    pub cancel: Mutex<CancellationToken>,
    pub last_error: Mutex<Option<String>>,
    pub auth_error: Mutex<Option<String>>,
    pub(crate) state: Mutex<WorkerState>,
}

impl TriageShared {
    pub(crate) async fn mailbox_for(&self, account_id: &str) -> Option<Arc<Mailbox>> {
        self.mailbox
            .lock()
            .await
            .clone()
            .filter(|mailbox| mailbox.id == account_id)
    }

    pub async fn cancel_running(&self) {
        self.cancel.lock().await.cancel();
    }

    pub async fn reset_cancel(&self) -> CancellationToken {
        let mut slot = self.cancel.lock().await;
        *slot = CancellationToken::new();
        slot.clone()
    }

    /// A token for one model call. A cancelled token is replaced, so pausing or
    /// switching models cancels the current call without stopping the worker.
    pub async fn fresh_call_token(&self) -> CancellationToken {
        let mut slot = self.cancel.lock().await;
        if slot.is_cancelled() {
            *slot = CancellationToken::new();
        }
        slot.clone()
    }

    pub async fn clear_auth_error(&self) {
        *self.auth_error.lock().await = None;
    }
}

/// Spawn the one worker for an account. Returns when the token is cancelled.
pub fn spawn_worker(
    shared: Arc<TriageShared>,
    account_id: String,
    cancel: CancellationToken,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut streaming_seen: Option<Instant> = None;
        loop {
            tokio::select! {
                _ = cancel.cancelled() => break,
                _ = shared.wake.notified() => {}
                _ = tokio::time::sleep(Duration::from_millis(500)) => {}
            }
            if cancel.is_cancelled() {
                break;
            }
            if shared.auth_error.lock().await.is_some() {
                continue;
            }
            if shared.agent_streaming.load(Ordering::Relaxed) > 0 {
                streaming_seen = Some(Instant::now());
                continue;
            }
            if let Some(seen) = streaming_seen {
                if seen.elapsed() < Duration::from_secs(3) {
                    continue;
                }
                streaming_seen = None;
            }
            // Process due entries until one is throttled/capped or the queue is
            // empty. Each iteration re-reads settings so a change applies at once.
            loop {
                if cancel.is_cancelled() {
                    break;
                }
                let Some(mailbox) = shared.mailbox_for(&account_id).await else {
                    break;
                };
                let preferences = shared.preferences.lock().await.clone();
                let Some(config) = parse_triage_model(&preferences) else {
                    break;
                };
                if preferences
                    .get("triagePaused")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    break;
                }
                let availability = check_availability(&shared, &config).await;
                let Ok(available) = availability else {
                    break;
                };
                let now = now_millis();
                let day = local_day(now);
                let cap = preferences
                    .get("triageDailyCap")
                    .and_then(Value::as_u64)
                    .unwrap_or(300);
                let usage = mailbox
                    .store
                    .triage_usage_for_day(&day)
                    .unwrap_or_else(|_| TriageUsageRecord {
                        day: day.clone(),
                        ..TriageUsageRecord::default()
                    });
                if usage.calls >= cap as i64 {
                    break;
                }
                {
                    let mut state = shared.state.lock().await;
                    prune_hourly(&mut state.hourly_calls, now);
                    if state.hourly_calls.len() >= 60 {
                        break;
                    }
                }
                let Some(entry) = mailbox.store.next_due_triage(now).ok().flatten() else {
                    break;
                };
                let call_cancel = shared.fresh_call_token().await;
                match process_entry(
                    &shared,
                    &mailbox,
                    &preferences,
                    &config,
                    &available,
                    &entry,
                    &call_cancel,
                )
                .await
                {
                    EntryOutcome::Done | EntryOutcome::Skipped => continue,
                    EntryOutcome::Deferred | EntryOutcome::Throttled => continue,
                    EntryOutcome::AuthStopped => break,
                    EntryOutcome::Unavailable => break,
                    EntryOutcome::Cancelled => break,
                }
            }
        }
    })
}

struct AvailableModel {
    model: Arc<dyn ChatModel>,
    local: bool,
}

async fn check_availability(
    shared: &Arc<TriageShared>,
    config: &TriageModelConfig,
) -> Result<AvailableModel, &'static str> {
    let Some(kind) = parse_provider_kind(&config.provider) else {
        return Err("provider-removed");
    };
    let registry = shared.providers.lock().await;
    if !registry.has_profile(kind) {
        return Err("provider-removed");
    }
    let view = registry.provider_view(kind);
    if !view.configured {
        return Err("provider-removed");
    }
    match view.status {
        providers::ProviderStatus::NotConfigured | providers::ProviderStatus::SignedOut => {
            return Err("signed-out");
        }
        providers::ProviderStatus::Error => return Err("signed-out"),
        _ => {}
    }
    match registry.build_model_with(kind, &config.model, config.context_window) {
        Ok(model) => Ok(AvailableModel {
            model,
            local: view.local,
        }),
        Err(message) => {
            let lower = message.to_lowercase();
            if lower.contains("key")
                || lower.contains("sign")
                || lower.contains("save the provider")
            {
                Err("signed-out")
            } else if lower.contains("model") {
                Err("model-missing")
            } else {
                Err("provider-removed")
            }
        }
    }
}

/// Whether the configured triage model is available right now.
pub async fn model_availability(
    shared: &Arc<TriageShared>,
    config: &TriageModelConfig,
) -> Result<(), &'static str> {
    check_availability(shared, config).await.map(|_| ())
}

/// Host and locality for a configured provider/model.
pub async fn model_host_info(
    shared: &Arc<TriageShared>,
    config: &TriageModelConfig,
) -> Option<(Option<String>, bool)> {
    let kind = parse_provider_kind(&config.provider)?;
    let registry = shared.providers.lock().await;
    let view = registry.provider_view(kind);
    Some((view.host, view.local))
}

/// Compute the current status for settings and events.
pub async fn triage_status(shared: &Arc<TriageShared>, store: &Store) -> TriageStatus {
    let preferences = shared.preferences.lock().await.clone();
    let now = now_millis();
    let day = local_day(now);
    let usage = store
        .triage_usage_for_day(&day)
        .unwrap_or_else(|_| TriageUsageRecord {
            day: day.clone(),
            ..TriageUsageRecord::default()
        });
    let cap = preferences
        .get("triageDailyCap")
        .and_then(Value::as_u64)
        .unwrap_or(300);
    let queued = store.triage_queue_len().unwrap_or(0).max(0) as u64;
    let user_paused = preferences
        .get("triagePaused")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let hourly_count = {
        let mut state = shared.state.lock().await;
        prune_hourly(&mut state.hourly_calls, now);
        state.hourly_calls.len()
    };
    let hourly_full = hourly_count >= 60;
    let daily_full = usage.calls >= cap as i64;
    let cap_reached_until = if daily_full {
        Some(mail_agent_intel::thread::iso8601_from_millis(
            next_midnight(now),
        ))
    } else if hourly_full {
        Some(mail_agent_intel::thread::iso8601_from_millis(next_hour(
            now,
        )))
    } else {
        None
    };
    let today = TriageToday {
        calls: usage.calls.max(0) as u64,
        failures: usage.failures.max(0) as u64,
        input_tokens: usage.input_tokens.max(0) as u64,
        output_tokens: usage.output_tokens.max(0) as u64,
        cost_micros: (usage.cost_micros > 0).then_some(usage.cost_micros as u64),
        cap,
    };
    let last_error = shared.last_error.lock().await.clone().or(shared
        .auth_error
        .lock()
        .await
        .clone());
    let running = shared.calling.load(Ordering::Relaxed);

    let Some(config) = parse_triage_model(&preferences) else {
        return TriageStatus {
            state: "off".to_owned(),
            model: None,
            unavailable_reason: None,
            paused: user_paused,
            queued,
            running,
            today,
            last_error,
            cap_reached_until,
        };
    };
    let model_view = TriageModelView {
        provider: config.provider.clone(),
        model: config.model.clone(),
        host: {
            let registry = shared.providers.lock().await;
            parse_provider_kind(&config.provider)
                .map(|kind| registry.provider_view(kind))
                .and_then(|view| view.host)
        },
        local: {
            let registry = shared.providers.lock().await;
            parse_provider_kind(&config.provider)
                .map(|kind| registry.provider_view(kind))
                .map(|view| view.local)
                .unwrap_or(false)
        },
    };
    match check_availability(shared, &config).await {
        Ok(_) => TriageStatus {
            state: "on".to_owned(),
            model: Some(model_view),
            unavailable_reason: None,
            paused: user_paused || daily_full || hourly_full,
            queued,
            running,
            today,
            last_error,
            cap_reached_until,
        },
        Err(reason) => TriageStatus {
            state: "unavailable".to_owned(),
            model: Some(model_view),
            unavailable_reason: Some(reason.to_owned()),
            paused: user_paused,
            queued,
            running,
            today,
            last_error,
            cap_reached_until,
        },
    }
}

/// Enqueue genuinely new Inbox/Sent messages reported by a completed sync.
pub async fn on_sync_finished(shared: Arc<TriageShared>, account_id: &str, items: Vec<NewMailRef>) {
    if items.is_empty() {
        return;
    }
    let Some(mailbox) = shared.mailbox_for(account_id).await else {
        return;
    };
    let preferences = shared.preferences.lock().await.clone();
    let Some(config) = parse_triage_model(&preferences) else {
        return;
    };
    if check_availability(&shared, &config).await.is_err() {
        return;
    }
    if preferences
        .get("triagePaused")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return;
    }
    let now = now_millis();
    let max_age_days = preferences
        .get("triageMaxAgeDays")
        .and_then(Value::as_u64)
        .unwrap_or(3);
    let max_age_ms = (max_age_days as i64).saturating_mul(86_400_000);
    let mut changed = false;
    for item in items {
        if item.received_at_ms > 0 && now.saturating_sub(item.received_at_ms) > max_age_ms {
            continue;
        }
        let conversation = if item.conversation_id.trim().is_empty() {
            item.item_id
        } else {
            item.conversation_id
        };
        // A newer message clears the user's label override and Done mark (D13).
        let _ = mailbox.store.set_triage_user_view(&conversation, None, now);
        let _ = mailbox.store.set_triage_done(&conversation, false, now);
        let _ = mailbox.store.enqueue_triage(&TriageQueueEntry {
            conversation_id: conversation,
            reason: "arrival".to_owned(),
            enqueued_at: now,
            not_before: now + 10_000,
            attempts: 0,
            force_summary: false,
        });
        changed = true;
    }
    if changed {
        shared.wake.notify_waiters();
    }
}

/// Folder ids excluded from cross-folder lists and backfill (Deleted, Junk,
/// Drafts).
pub fn excluded_mail_folder_ids(store: &Store) -> Vec<String> {
    store
        .list_folders()
        .unwrap_or_default()
        .into_iter()
        .filter(|folder| {
            let id = folder.id.to_ascii_lowercase();
            let name = folder.display_name.to_ascii_lowercase();
            id.contains("deleted")
                || id.contains("junk")
                || id.contains("draft")
                || name.contains("deleted")
                || name.contains("junk")
                || name.contains("draft")
        })
        .map(|folder| folder.id)
        .collect()
}

/// Map folder ids to model-facing labels (Inbox, Sent, Archive, ...).
pub fn folder_labels(store: &Store, inbox_id: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for folder in store.list_folders().unwrap_or_default() {
        let label = if folder.id == inbox_id {
            "Inbox".to_owned()
        } else {
            match crate::presentation::FolderKind::from_distinguished_id(&folder.id)
                .or_else(|| {
                    crate::presentation::FolderKind::from_distinguished_id(
                        &folder.display_name.to_ascii_lowercase().replace(' ', ""),
                    )
                })
                .unwrap_or(crate::presentation::FolderKind::Custom)
            {
                crate::presentation::FolderKind::Sent => "Sent".to_owned(),
                crate::presentation::FolderKind::Inbox => "Inbox".to_owned(),
                crate::presentation::FolderKind::Drafts => "Drafts".to_owned(),
                crate::presentation::FolderKind::Deleted => "Deleted Items".to_owned(),
                crate::presentation::FolderKind::Junk => "Junk".to_owned(),
                crate::presentation::FolderKind::Archive => "Archive".to_owned(),
                crate::presentation::FolderKind::Outbox => "Outbox".to_owned(),
                crate::presentation::FolderKind::Custom => folder.display_name.clone(),
            }
        };
        map.insert(folder.id, label);
    }
    map
}

enum EntryOutcome {
    Done,
    Skipped,
    Deferred,
    Throttled,
    AuthStopped,
    Unavailable,
    Cancelled,
}

#[allow(clippy::too_many_arguments)]
async fn process_entry(
    shared: &Arc<TriageShared>,
    mailbox: &Arc<Mailbox>,
    preferences: &Value,
    config: &TriageModelConfig,
    available: &AvailableModel,
    entry: &TriageQueueEntry,
    cancel: &CancellationToken,
) -> EntryOutcome {
    let store = &mailbox.store;
    let now = now_millis();

    let mut raw_items = store
        .list_conversation_items(&entry.conversation_id)
        .unwrap_or_default();
    if raw_items.is_empty()
        && let Ok(Some(item)) = store.get_item(&entry.conversation_id)
    {
        raw_items.push(item);
    }
    let items = mail_items_only(store, raw_items);
    let labels = folder_labels(store, &mailbox.inbox_id);

    // Sender throttle: at most 10 conversations per sender per hour.
    let newest_sender = items
        .iter()
        .filter(|item| !item.is_draft)
        .max_by_key(|item| item.received_at.or(item.sent_at).unwrap_or(i64::MIN))
        .and_then(|item| item.sender.as_ref())
        .map(|sender| sender.address.trim().to_ascii_lowercase())
        .filter(|address| !address.is_empty());
    if let Some(sender) = &newest_sender {
        let throttled = {
            let mut state = shared.state.lock().await;
            if let Some(calls) = state.sender_calls.get_mut(sender) {
                while calls.front().is_some_and(|at| now - *at >= 3_600_000) {
                    calls.pop_front();
                }
                if calls.len() >= 10 {
                    true
                } else {
                    calls.push_back(now);
                    false
                }
            } else {
                let mut calls = VecDeque::new();
                calls.push_back(now);
                state.sender_calls.insert(sender.clone(), calls);
                false
            }
        };
        if throttled {
            let _ = store.defer_triage(&entry.conversation_id, next_hour(now), entry.attempts);
            return EntryOutcome::Throttled;
        }
    }

    // Only non-draft mail in counted folders participates.
    let counted_ids: Vec<String> = items
        .iter()
        .filter(|item| !item.is_draft)
        .filter(|item| {
            let label = labels
                .get(&item.folder_id)
                .cloned()
                .unwrap_or_default()
                .to_ascii_lowercase();
            !(label.contains("draft") || label.contains("deleted") || label.contains("junk"))
        })
        .map(|item| item.id.clone())
        .collect();
    if counted_ids.is_empty() {
        let _ = store.delete_triage_queue(&entry.conversation_id);
        return EntryOutcome::Skipped;
    }

    // Ensure bodies (offline or unavailable bodies keep headers and a note).
    let mut bodies: HashMap<String, mail_agent_store::MessageBody> = HashMap::new();
    for item in &items {
        if item.is_draft {
            continue;
        }
        if let Ok(Some(body)) = mailbox.ensure_body(&item.id).await {
            bodies.insert(item.id.clone(), body);
        }
    }
    let attachment_map: HashMap<String, Vec<mail_agent_store::AttachmentRecord>> = items
        .iter()
        .map(|item| {
            (
                item.id.clone(),
                store.list_attachments(&item.id).unwrap_or_default(),
            )
        })
        .collect();

    let existing = store
        .get_triage_result(&entry.conversation_id)
        .ok()
        .flatten();
    let context_window = config
        .context_window
        .unwrap_or_else(|| available.model.info().context_window)
        .max(1024);
    let budget_tokens = std::cmp::min(6000, (context_window as usize) / 2).max(256);
    let previous_summary = existing
        .as_ref()
        .filter(|result| !result.summary.trim().is_empty())
        .map(|result| result.summary.as_str());
    let previous_covered = existing
        .as_ref()
        .filter(|result| !result.summary.trim().is_empty())
        .map(|result| result.covered_through);

    let entries: Vec<ThreadItem<'_>> = items
        .iter()
        .map(|item| ThreadItem {
            item,
            body: bodies.get(&item.id),
            folder_label: labels.get(&item.folder_id).map(String::as_str),
            attachments: attachment_map.get(&item.id).map(Vec::as_slice),
        })
        .collect();
    let mut options = AssembleOptions::new(budget_tokens, &mailbox.email);
    options.forced_summary = entry.force_summary;
    options.previous_summary = previous_summary;
    options.previous_covered_through_ms = previous_covered;
    let assembled = assemble_with(&entries, &options);

    // Output language.
    let language_pref = preferences
        .get("triageSummaryLanguage")
        .and_then(Value::as_str)
        .unwrap_or("ui");
    let interface_language = preferences
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("en");
    let language_code = if language_pref == "thread" {
        if assembled.facts.language == "fa" {
            "fa"
        } else {
            "en"
        }
    } else if interface_language == "fa" {
        "fa"
    } else {
        "en"
    };
    let language_label = if language_code == "fa" {
        "Persian"
    } else {
        "English"
    };

    let fingerprint = fingerprint(PROMPT_VERSION, &counted_ids, language_pref);
    if existing.as_ref().is_some_and(|result| {
        result.fingerprint == fingerprint && result.status == "ready" && !entry.force_summary
    }) {
        // Nothing changed since the stored result; drop the duplicate entry.
        let _ = store.delete_triage_queue(&entry.conversation_id);
        return EntryOutcome::Done;
    }

    let snapshot = categories::load_snapshot(mailbox).await;
    let offered: Vec<CategoryHint> = snapshot.hints.clone();
    let feedback = store
        .triage_feedback_for_conversation(&entry.conversation_id)
        .unwrap_or_default();
    let dismissed: Vec<String> = feedback
        .iter()
        .filter(|item| item.kind == "category_dismiss" || item.kind == "category_remove")
        .filter_map(|item| item.from_value.clone().or_else(|| item.to_value.clone()))
        .collect();
    let mut applied: Vec<String> = existing
        .as_ref()
        .map(|result| {
            result
                .categories
                .iter()
                .filter(|category| category.state == "applied")
                .map(|category| category.name.clone())
                .collect()
        })
        .unwrap_or_default();
    for item in &items {
        applied.extend(item.categories.iter().cloned());
    }
    let previous_correction = feedback
        .iter()
        .rev()
        .find(|item| item.kind == "view")
        .map(|item| PreviousCorrection {
            from_value: item.from_value.clone(),
            to_value: item.to_value.clone(),
        });
    let recent: Vec<RecentCorrection> = store
        .recent_triage_feedback(8)
        .unwrap_or_default()
        .into_iter()
        .filter(|item| item.conversation_id != entry.conversation_id)
        .take(6)
        .map(|item| RecentCorrection {
            kind: item.kind,
            from_value: item.from_value,
            to_value: item.to_value,
            sender_domain: item.sender_domain,
            subject_hint: item.subject_hint,
        })
        .collect();

    let today_iso = mail_agent_intel::thread::iso8601_from_millis(now);
    let today = &today_iso[..10.min(today_iso.len())];
    let nonce = format!("triage-{}", entry.conversation_id);
    let prompt_input = PromptInput {
        today,
        timezone: "UTC",
        account_name: &mailbox.display_name,
        account_address: &mailbox.email,
        summary_language: language_label,
        categories: &offered,
        recent_corrections: &recent,
        previous_correction: previous_correction.as_ref(),
        facts: &assembled.facts,
        thread: &assembled.text,
        nonce: &nonce,
    };
    let user_prompt = build_user_prompt(&prompt_input);

    // Record the call before it starts so hourly caps count it.
    {
        let mut state = shared.state.lock().await;
        prune_hourly(&mut state.hourly_calls, now);
        state.hourly_calls.push_back(now);
    }
    shared.calling.store(true, Ordering::Relaxed);
    let timeout = Duration::from_secs(if available.local { 120 } else { 45 });
    let request = ChatRequest {
        system: Some(system_prompt(assembled.needs_summary)),
        messages: vec![ChatMessage::new(
            Role::User,
            vec![Part::text(user_prompt.clone())],
        )],
        tools: Vec::new(),
        tool_choice: ToolChoice::None,
        temperature: Some(0.0),
        max_tokens: Some(800),
        metadata: std::collections::BTreeMap::new(),
    };
    let first = call_model(&available.model, request.clone(), cancel, timeout).await;
    let call_result: Result<_, CallFailure> = match first {
        Ok(first) => {
            let validation_ctx = ValidationContext {
                needs_summary: assembled.needs_summary,
                facts: &assembled.facts,
                offered_categories: &offered,
                dismissed_categories: &dismissed,
                applied_categories: &applied,
                interface_language: language_code,
            };
            match validate_output(&first.text, &validation_ctx) {
                Ok(output) => Ok((output, first.usage)),
                Err(error) => {
                    let corrective = corrective_message(&error);
                    let mut retry_request = request;
                    retry_request.messages.push(ChatMessage::new(
                        Role::Assistant,
                        vec![Part::text(first.text.clone())],
                    ));
                    retry_request
                        .messages
                        .push(ChatMessage::user_text(corrective));
                    match call_model(&available.model, retry_request, cancel, timeout).await {
                        Ok(second) => {
                            let usage = first.usage.combined(second.usage);
                            match validate_output(&second.text, &validation_ctx) {
                                Ok(output) => Ok((output, usage)),
                                Err(ValidationError::MissingSummary(partial)) => {
                                    Ok((*partial, usage))
                                }
                                Err(_) => Err(CallFailure::Invalid("invalid", usage)),
                            }
                        }
                        Err(failure) => Err(failure.with_usage(first.usage)),
                    }
                }
            }
        }
        Err(failure) => Err(failure),
    };
    shared.calling.store(false, Ordering::Relaxed);

    match call_result {
        Ok((mut output, usage)) => {
            let auto_apply = preferences
                .get("triageApplyCategories")
                .and_then(Value::as_str)
                == Some("auto");
            let mut categories: Vec<TriageCategoryEntry> = output
                .categories
                .drain(..)
                .map(|name| TriageCategoryEntry {
                    name,
                    state: "suggested".to_owned(),
                })
                .collect();
            if auto_apply && !categories.is_empty() {
                auto_apply_categories(&shared.state, mailbox, &counted_ids, &mut categories, now)
                    .await;
            }
            let actions: Vec<TriageActionEntry> = output
                .actions
                .iter()
                .enumerate()
                .map(|(index, action)| TriageActionEntry {
                    id: format!("a{}", index + 1),
                    kind: action.kind.as_str().to_owned(),
                    hint: action.hint.clone(),
                })
                .collect();
            let same_fingerprint = existing
                .as_ref()
                .is_some_and(|result| result.fingerprint == fingerprint);
            let (user_view, done_at) = if same_fingerprint {
                existing
                    .as_ref()
                    .map(|result| (result.user_view.clone(), result.done_at))
                    .unwrap_or((None, None))
            } else {
                (None, None)
            };
            let record = TriageResultRecord {
                conversation_id: entry.conversation_id.clone(),
                fingerprint,
                prompt_version: PROMPT_VERSION as i64,
                covered_through: assembled.facts.newest_at.unwrap_or(now),
                view: output.view.as_str().to_owned(),
                user_view,
                reason: output.reason.clone(),
                summary: output.summary.clone().unwrap_or_default(),
                summary_state: output.summary_state.as_str().to_owned(),
                action_needed: output.action_needed.clone(),
                categories,
                actions,
                last_from_me: assembled.facts.last_from_me,
                my_last_sent_at: assembled.facts.my_last_sent_at,
                done_at,
                status: "ready".to_owned(),
                error_kind: None,
                provider: Some(config.provider.clone()),
                model: Some(config.model.clone()),
                input_tokens: Some(usage.input_tokens as i64),
                output_tokens: Some(usage.output_tokens as i64),
                cost_micros: Some(usage.cost_micros as i64),
                updated_at: now,
            };
            let _ = store.put_triage_result(&record);
            let _ = store.delete_triage_queue(&entry.conversation_id);
            let _ = store.record_triage_usage(
                &local_day(now),
                false,
                usage.input_tokens as i64,
                usage.output_tokens as i64,
                usage.cost_micros as i64,
            );
            emit_changed(shared, mailbox, vec![entry.conversation_id.clone()]).await;
            EntryOutcome::Done
        }
        Err(CallFailure::Cancelled) => EntryOutcome::Cancelled,
        Err(CallFailure::Invalid(kind, usage)) => {
            let _ = store.put_triage_result(&failed_record(
                entry,
                &fingerprint,
                assembled.facts.newest_at.unwrap_or(now),
                &assembled.facts,
                config,
                kind,
                now,
            ));
            let _ = store.delete_triage_queue(&entry.conversation_id);
            let _ = store.record_triage_usage(
                &local_day(now),
                true,
                usage.input_tokens as i64,
                usage.output_tokens as i64,
                usage.cost_micros as i64,
            );
            emit_changed(shared, mailbox, vec![entry.conversation_id.clone()]).await;
            EntryOutcome::Done
        }
        Err(CallFailure::Auth(kind, usage)) => {
            let _ = store.put_triage_result(&failed_record(
                entry,
                &fingerprint,
                assembled.facts.newest_at.unwrap_or(now),
                &assembled.facts,
                config,
                kind,
                now,
            ));
            let _ = store.delete_triage_queue(&entry.conversation_id);
            let _ = store.record_triage_usage(
                &local_day(now),
                true,
                usage.input_tokens as i64,
                usage.output_tokens as i64,
                usage.cost_micros as i64,
            );
            *shared.auth_error.lock().await = Some(
                "The triage provider rejected the sign-in. Check the provider in Settings."
                    .to_owned(),
            );
            emit_changed(shared, mailbox, vec![entry.conversation_id.clone()]).await;
            EntryOutcome::AuthStopped
        }
        Err(CallFailure::Transient(kind, usage)) => {
            let _ = store.put_triage_result(&failed_record(
                entry,
                &fingerprint,
                assembled.facts.newest_at.unwrap_or(now),
                &assembled.facts,
                config,
                kind,
                now,
            ));
            let _ = store.record_triage_usage(
                &local_day(now),
                true,
                usage.input_tokens as i64,
                usage.output_tokens as i64,
                usage.cost_micros as i64,
            );
            let attempts = entry.attempts + 1;
            if attempts >= 5 {
                let _ = store.delete_triage_queue(&entry.conversation_id);
            } else {
                let delay_ms = match attempts {
                    1 => 30_000,
                    2 => 60_000,
                    3 => 120_000,
                    _ => 300_000,
                };
                let _ = store.defer_triage(&entry.conversation_id, now + delay_ms, attempts);
            }
            emit_changed(shared, mailbox, vec![entry.conversation_id.clone()]).await;
            EntryOutcome::Deferred
        }
        Err(CallFailure::Unavailable) => {
            let _ = store.defer_triage(&entry.conversation_id, now + 60_000, entry.attempts);
            EntryOutcome::Unavailable
        }
    }
}

async fn auto_apply_categories(
    state: &Mutex<WorkerState>,
    mailbox: &Arc<Mailbox>,
    counted_ids: &[String],
    categories: &mut [TriageCategoryEntry],
    now: i64,
) {
    let mut targets = Vec::new();
    for id in counted_ids {
        if let Ok(Some(item)) = mailbox.store.get_item(id)
            && let Some(key) = item.change_key.as_deref()
        {
            targets.push(crate::writes::MailItemRef::message(
                mail_agent_ews::ItemId::with_change_key(item.id.clone(), key.to_owned()),
            ));
        }
    }
    if targets.is_empty() {
        return;
    }
    for category in categories.iter_mut() {
        let remaining = {
            let mut state = state.lock().await;
            while state
                .auto_apply_items
                .front()
                .is_some_and(|at| now - *at >= 3_600_000)
            {
                state.auto_apply_items.pop_front();
            }
            (60usize).saturating_sub(state.auto_apply_items.len())
        };
        if remaining == 0 {
            break;
        }
        let batch: Vec<_> = targets.iter().take(remaining).cloned().collect();
        let report = {
            let mut client = mailbox.client.lock().await;
            crate::writes::UserMailbox::new(&mut client)
                .categorize(&batch, std::slice::from_ref(&category.name), &[])
                .await
        };
        if report.updated > 0 {
            category.state = "applied".to_owned();
            let mut state = state.lock().await;
            for _ in 0..report.updated {
                state.auto_apply_items.push_back(now);
            }
        }
    }
}

fn failed_record(
    entry: &TriageQueueEntry,
    fingerprint: &str,
    covered_through: i64,
    facts: &ThreadFacts,
    config: &TriageModelConfig,
    error_kind: &str,
    now: i64,
) -> TriageResultRecord {
    TriageResultRecord {
        conversation_id: entry.conversation_id.clone(),
        fingerprint: fingerprint.to_owned(),
        prompt_version: PROMPT_VERSION as i64,
        covered_through,
        view: "done".to_owned(),
        user_view: None,
        reason: String::new(),
        summary: String::new(),
        summary_state: "skipped".to_owned(),
        action_needed: None,
        categories: Vec::new(),
        actions: Vec::new(),
        last_from_me: facts.last_from_me,
        my_last_sent_at: facts.my_last_sent_at,
        done_at: None,
        status: "failed".to_owned(),
        error_kind: Some(error_kind.to_owned()),
        provider: Some(config.provider.clone()),
        model: Some(config.model.clone()),
        input_tokens: None,
        output_tokens: None,
        cost_micros: None,
        updated_at: now,
    }
}

async fn emit_changed(shared: &Arc<TriageShared>, mailbox: &Arc<Mailbox>, changed: Vec<String>) {
    let status = triage_status(shared, &mailbox.store).await;
    let payload = TriageEventPayload {
        changed_conversations: changed,
        status: serde_json::to_value(status).unwrap_or(Value::Null),
    };
    let _ = shared.events.send(payload);
}

#[derive(Default, Clone, Copy)]
struct Usage {
    input_tokens: u64,
    output_tokens: u64,
    cost_micros: u64,
}

impl Usage {
    fn combined(self, other: Self) -> Self {
        Self {
            input_tokens: self.input_tokens + other.input_tokens,
            output_tokens: self.output_tokens + other.output_tokens,
            cost_micros: self.cost_micros + other.cost_micros,
        }
    }
}

enum CallFailure {
    Auth(&'static str, Usage),
    Transient(&'static str, Usage),
    Invalid(&'static str, Usage),
    Cancelled,
    Unavailable,
}

impl CallFailure {
    fn with_usage(self, add: Usage) -> Self {
        match self {
            Self::Auth(kind, usage) => Self::Auth(kind, usage.combined(add)),
            Self::Transient(kind, usage) => Self::Transient(kind, usage.combined(add)),
            Self::Invalid(kind, usage) => Self::Invalid(kind, usage.combined(add)),
            Self::Cancelled => Self::Cancelled,
            Self::Unavailable => Self::Unavailable,
        }
    }
}

async fn call_model(
    model: &Arc<dyn ChatModel>,
    request: ChatRequest,
    cancel: &CancellationToken,
    timeout: Duration,
) -> Result<CallOutput, CallFailure> {
    let fut = async {
        let mut stream = model
            .stream(request, cancel.clone())
            .await
            .map_err(|error| classify_llm_error(&error, Usage::default()))?;
        let mut text = String::new();
        let mut usage = Usage::default();
        loop {
            tokio::select! {
                _ = cancel.cancelled() => return Err(CallFailure::Cancelled),
                item = stream.next() => match item {
                    None => break,
                    Some(Err(error)) => return Err(classify_llm_error(&error, usage)),
                    Some(Ok(event)) => match event {
                        ModelEvent::TextDelta { text: delta } => text.push_str(&delta),
                        ModelEvent::Usage { input_tokens, output_tokens, cost_micros } => {
                            usage.input_tokens += input_tokens;
                            usage.output_tokens += output_tokens;
                            usage.cost_micros += cost_micros;
                        }
                        ModelEvent::Done { .. } => break,
                        _ => {}
                    }
                }
            }
        }
        Ok(CallOutput { text, usage })
    };
    match tokio::time::timeout(timeout, fut).await {
        Ok(result) => result,
        Err(_) => Err(CallFailure::Transient("timeout", Usage::default())),
    }
}

struct CallOutput {
    text: String,
    usage: Usage,
}

fn classify_llm_error(error: &LlmError, usage: Usage) -> CallFailure {
    match error.kind {
        LlmErrorKind::Cancelled => CallFailure::Cancelled,
        LlmErrorKind::Authentication => CallFailure::Auth("auth", usage),
        LlmErrorKind::RateLimited => CallFailure::Transient("rate", usage),
        LlmErrorKind::Timeout => CallFailure::Transient("timeout", usage),
        LlmErrorKind::Network => CallFailure::Transient("other", usage),
        LlmErrorKind::InvalidRequest => CallFailure::Transient("other", usage),
        _ => CallFailure::Transient("other", usage),
    }
}

fn prune_hourly(calls: &mut VecDeque<i64>, now: i64) {
    while calls.front().is_some_and(|at| now - *at >= 3_600_000) {
        calls.pop_front();
    }
}

pub fn local_day(now_ms: i64) -> String {
    let iso = mail_agent_intel::thread::iso8601_from_millis(now_ms);
    iso[..10.min(iso.len())].to_owned()
}

fn next_midnight(now_ms: i64) -> i64 {
    let day = 86_400_000i64;
    (now_ms.div_euclid(day) + 1) * day
}

fn next_hour(now_ms: i64) -> i64 {
    let hour = 3_600_000i64;
    (now_ms.div_euclid(hour) + 1) * hour
}

/// Build the UI `TriageResult` shape for one conversation.
pub(crate) async fn triage_result_view(
    shared: &Arc<TriageShared>,
    mailbox: &Mailbox,
    preferences: &Value,
    conversation_id: &str,
    colors: &HashMap<String, crate::presentation::CategoryColor>,
) -> Value {
    let store = &mailbox.store;
    let record = store.get_triage_result(conversation_id).ok().flatten();
    let queued = store
        .peek_triage_queue()
        .unwrap_or_default()
        .iter()
        .any(|entry| entry.conversation_id == conversation_id);
    let now = now_millis();
    let waiting_days = preferences
        .get("triageWaitingDays")
        .and_then(Value::as_u64)
        .unwrap_or(3) as i64;

    let Some(record) = record else {
        let status = if queued { "pending" } else { "off" };
        return json!({
            "conversationId": conversation_id,
            "status": status,
            "categories": [],
            "actions": []
        });
    };

    if record.status == "failed" {
        return json!({
            "conversationId": conversation_id,
            "status": "failed",
            "errorKind": record.error_kind.clone().unwrap_or_else(|| "other".to_owned()),
            "categories": [],
            "actions": [],
            "updatedAt": mail_agent_intel::thread::iso8601_from_millis(record.updated_at),
            "model": record.model,
        });
    }

    // Fingerprint for the stored result's counted items.
    let items = mail_items_only(
        store,
        store
            .list_conversation_items(conversation_id)
            .unwrap_or_default(),
    );
    let labels = folder_labels(store, &mailbox.inbox_id);
    let counted_ids: Vec<String> = items
        .iter()
        .filter(|item| !item.is_draft)
        .filter(|item| {
            let label = labels
                .get(&item.folder_id)
                .cloned()
                .unwrap_or_default()
                .to_ascii_lowercase();
            !(label.contains("draft") || label.contains("deleted") || label.contains("junk"))
        })
        .map(|item| item.id.clone())
        .collect();
    let language_pref = preferences
        .get("triageSummaryLanguage")
        .and_then(Value::as_str)
        .unwrap_or("ui");
    let current_fingerprint = fingerprint(PROMPT_VERSION, &counted_ids, language_pref);
    let stale = current_fingerprint != record.fingerprint;
    let preferences_paused = preferences
        .get("triagePaused")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let triage_available = {
        let status = triage_status(shared, store).await;
        status.state == "on" && !status.paused
    };
    let status = if queued {
        "pending"
    } else if stale && (!triage_available || preferences_paused) {
        "stale"
    } else {
        "ready"
    };
    let effective_view = record.effective_view();
    let user_source = record.user_view.is_some();
    let waiting = effective_view == "waiting-reply"
        && record.done_at.is_none()
        && record
            .my_last_sent_at
            .is_some_and(|sent| now.saturating_sub(sent) > waiting_days * 86_400_000);
    let elapsed_days = record
        .my_last_sent_at
        .map(|sent| (now.saturating_sub(sent) / 86_400_000).max(1))
        .unwrap_or(0);
    let categories: Vec<Value> = record
        .categories
        .iter()
        .filter(|category| category.state != "dismissed")
        .map(|category| {
            let key = category_name_key(&category.name);
            let color = colors
                .get(&key)
                .copied()
                .map(categories::color_name)
                .unwrap_or("gray");
            json!({
                "name": category.name,
                "color": color,
                "state": category.state,
            })
        })
        .collect();
    let actions: Vec<Value> = record
        .actions
        .iter()
        .map(|action| {
            let mut value = json!({
                "id": action.id,
                "kind": action.kind,
            });
            if let Some(hint) = &action.hint {
                value["hint"] = Value::String(hint.clone());
            }
            value
        })
        .collect();
    let mut value = json!({
        "conversationId": conversation_id,
        "status": status,
        "view": effective_view,
        "viewSource": if user_source { "user" } else { "ai" },
        "reason": record.reason,
        "summaryState": record.summary_state,
        "categories": categories,
        "actions": actions,
        "overdue": waiting,
        "done": record.done_at.is_some(),
        "updatedAt": mail_agent_intel::thread::iso8601_from_millis(record.updated_at),
    });
    if !record.summary.is_empty() {
        value["summary"] = Value::String(record.summary.clone());
    }
    if let Some(action_needed) = record.action_needed {
        value["actionNeeded"] = Value::String(action_needed);
    }
    if waiting {
        value["waitingDays"] = json!(elapsed_days);
    }
    if let Some(model) = record.model {
        value["model"] = Value::String(model);
    }
    value
}

/// Map a stored view string to the presentation label.
pub fn triage_label_from_str(view: &str) -> Option<TriageLabel> {
    match view {
        "needs-reply" => Some(TriageLabel::NeedsReply),
        "waiting-reply" => Some(TriageLabel::WaitingReply),
        "needs-action" => Some(TriageLabel::NeedsAction),
        "fyi" => Some(TriageLabel::Fyi),
        "newsletter" => Some(TriageLabel::Newsletter),
        "notification" => Some(TriageLabel::Notification),
        "done" => Some(TriageLabel::Done),
        "vip" => Some(TriageLabel::Vip),
        _ => None,
    }
}

/// Apply an AI label to a summary from the stored triage result.
pub fn apply_triage_to_summary(
    summary: &mut crate::presentation::ConversationSummary,
    record: &TriageResultRecord,
    row_summary: bool,
) {
    if record.status != "ready" {
        return;
    }
    summary.ai_triage = triage_label_from_str(record.effective_view());
    if row_summary && record.summary_state == "present" && !record.summary.trim().is_empty() {
        summary.ai_summary = Some(record.summary.clone());
    }
}

/// Parse the first JSON object from model text, for debugging only.
pub fn first_json(text: &str) -> Option<String> {
    extract_first_json_object(text)
}

/// Build a result row for unit tests of the schema.
pub fn schema_for(needs_summary: bool) -> Value {
    output_schema(needs_summary)
}

/// Fixed action prompt for a stored kind.
pub fn prompt_for_action(kind: &str, language: &str) -> Option<&'static str> {
    TriageActionKind::parse(kind).map(|kind| action_prompt(kind, language))
}

/// Fixed view list for the UI/tests.
pub fn all_views() -> Vec<&'static str> {
    TriageView::ALL.iter().map(|view| view.as_str()).collect()
}

/// Feedback helper used by runtime ops.
pub fn feedback_for_view(
    conversation_id: &str,
    from: Option<String>,
    to: Option<String>,
    at: i64,
) -> NewTriageFeedback {
    NewTriageFeedback {
        conversation_id: conversation_id.to_owned(),
        kind: "view".to_owned(),
        from_value: from,
        to_value: to,
        sender_domain: None,
        subject_hint: None,
        at,
    }
}

/// The current summary state label for a record.
pub fn summary_state_label(record: &TriageResultRecord) -> &'static str {
    match SummaryState::parse(&record.summary_state).unwrap_or(SummaryState::Skipped) {
        SummaryState::Present => "present",
        SummaryState::Skipped => "skipped",
        SummaryState::Missing => "missing",
    }
}

/// Default test/diagnostic summary of the sync engine's thread key behavior.
pub fn sent_folder_label() -> &'static str {
    "Sent"
}

/// Validate names in categorize requests and normalize them.
pub fn normalize_category_names(names: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for name in names {
        let name = mail_agent_intel::validate_category_name(name)?;
        let key = category_name_key(&name);
        if seen.insert(key) {
            out.push(name);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_kind_round_trips() {
        for kind in ProviderKind::ALL {
            let name = provider_kind_name(kind);
            assert_eq!(parse_provider_kind(&name), Some(kind));
        }
        assert_eq!(parse_provider_kind("unknown"), None);
    }

    #[test]
    fn day_and_hour_boundaries_are_stable() {
        let now = 1_700_000_000_000i64;
        assert_eq!(local_day(now), "2023-11-14");
        assert!(next_midnight(now) > now);
        assert!(next_hour(now) > now);
        assert!(next_hour(now) - now <= 3_600_000);
    }
}
