//! One sync scheduler per account.
//!
//! Phase 0 of the mail-sync plan: every caller (the shell, a write, a folder
//! open) asks this coordinator for a sync instead of calling [`crate::refresh`]
//! directly. The coordinator runs one sync at a time, coalesces duplicate
//! requests, publishes observable [`SyncEvent`]s and owns the pause flag.
//!
//! The coordinator is deliberately small and has no timer yet. Phase 1 adds the
//! polling loop on top of the same request queue.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::Instant as TokioInstant;

use mail_agent_ews::MailError;
use mail_agent_store::now_millis;

use crate::sync::{SyncAllSummary, SyncEngine, SyncError, SyncSummary};

/// Returning to the window syncs every folder when the last full sync is older
/// than this, so Sent Items, Deleted Items and custom folders catch up too.
const FOCUS_ALL_STALE: Duration = Duration::from_secs(20);

/// Marker in `changed_folders` for a folder-hierarchy change. It is not a real
/// Exchange folder id; consumers use it to refresh folder counts.
pub const FOLDER_CHANGES_MARKER: &str = "folders";

/// What to synchronize.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncRequest {
    /// Inbox only, delta. Cheap.
    Inbox,
    /// A specific folder, for example when the user opens it.
    Folder(String),
    /// Every folder: sign-in, "Sync now", pull-to-refresh.
    All,
}

impl SyncRequest {
    pub fn folder_id(&self) -> Option<&str> {
        match self {
            Self::Folder(id) => Some(id),
            _ => None,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Inbox => "inbox".to_owned(),
            Self::Folder(id) => format!("folder:{id}"),
            Self::All => "all".to_owned(),
        }
    }
}

/// One genuinely new unread message, safe to cross the runtime boundary.
pub use mail_agent_store::NewMailRef;

/// Coarse state shown by the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncStatus {
    Idle,
    Syncing,
    Offline,
    Paused,
    Error,
}

impl SyncStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Syncing => "syncing",
            Self::Offline => "offline",
            Self::Paused => "paused",
            Self::Error => "error",
        }
    }
}

/// Why a sync failed, in terms a user can act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    Offline,
    Auth,
    Server,
    Other,
}

/// Health of the optional Exchange streaming subscription. Polling is always
/// the floor; this only changes the cadence and the diagnostics panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", content = "reason", rename_all = "snake_case")]
pub enum StreamHealth {
    Connected,
    Connecting,
    Unavailable(String),
}

impl Default for StreamHealth {
    fn default() -> Self {
        Self::Unavailable("streaming has not started".to_owned())
    }
}

/// Failure returned to the caller that asked for a sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncFailure {
    pub kind: FailureKind,
    pub message: String,
}

impl SyncFailure {
    pub fn new(kind: FailureKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    fn paused() -> Self {
        Self::new(FailureKind::Other, "Background sync is paused")
    }

    fn already_syncing() -> Self {
        Self::new(FailureKind::Other, "A sync is already running")
    }
}

impl std::fmt::Display for SyncFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

/// Events the shell subscribes to. They never contain message bodies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum SyncEvent {
    Started {
        scope: SyncRequest,
    },
    Finished {
        scope: SyncRequest,
        changed_folders: Vec<String>,
        new_unread: Vec<NewMailRef>,
        #[serde(default)]
        new_items: Vec<NewMailRef>,
    },
    Failed {
        scope: SyncRequest,
        kind: FailureKind,
    },
    StateChanged(SyncStatus),
}

/// A public snapshot for diagnostics and shell wiring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncState {
    pub status: SyncStatus,
    pub last_synced_at: Option<i64>,
    pub last_error: Option<String>,
    pub paused: bool,
    /// Streaming subscription health, for the settings/diagnostics panel.
    pub stream: StreamHealth,
}

/// One completed (or partially completed) sync.
#[derive(Debug, Clone)]
pub struct SyncReport {
    pub scope: SyncRequest,
    pub changed_folders: Vec<String>,
    pub new_unread: Vec<NewMailRef>,
    pub new_items: Vec<NewMailRef>,
    pub upserted_items: u32,
    pub deleted_items: u32,
    /// Present when some folders failed in an `All` sync. The successful part
    /// of the report is still useful and was already published.
    pub failure: Option<SyncFailure>,
    pub duration_ms: u64,
}

impl SyncReport {
    pub fn is_empty(&self) -> bool {
        self.changed_folders.is_empty() && self.new_unread.is_empty()
    }
}

/// Timing knobs. Defaults match Phase 1; they are read from preferences so the
/// cadence can be tuned without a rebuild.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncConfig {
    pub inbox_interval: Duration,
    pub background_interval: Duration,
    pub all_interval: Duration,
    pub focus_debounce: Duration,
    /// How long a caller waits for a queued sync before being told one is
    /// already running.
    pub request_timeout: Duration,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            inbox_interval: Duration::from_secs(30),
            background_interval: Duration::from_secs(120),
            all_interval: Duration::from_secs(600),
            focus_debounce: Duration::from_millis(500),
            request_timeout: Duration::from_secs(120),
        }
    }
}

impl SyncConfig {
    pub fn from_preferences(preferences: &Value) -> Self {
        let defaults = Self::default();
        let seconds = |key: &str, default: Duration| {
            preferences
                .get(key)
                .and_then(Value::as_u64)
                .map(|value| Duration::from_secs(value.clamp(5, 3_600)))
                .unwrap_or(default)
        };
        let millis = |key: &str, default: Duration| {
            preferences
                .get(key)
                .and_then(Value::as_u64)
                .map(|value| Duration::from_millis(value.clamp(0, 5_000)))
                .unwrap_or(default)
        };
        Self {
            inbox_interval: seconds("syncInboxSeconds", defaults.inbox_interval),
            background_interval: seconds("syncBackgroundSeconds", defaults.background_interval),
            all_interval: seconds("syncAllSeconds", defaults.all_interval),
            focus_debounce: millis("syncFocusDebounceMillis", defaults.focus_debounce),
            request_timeout: seconds("syncRequestTimeoutSeconds", defaults.request_timeout),
        }
    }
}

#[derive(Debug)]
struct StatusCell {
    status: SyncStatus,
    last_synced_at: Option<i64>,
    last_error: Option<String>,
    paused: bool,
}

impl StatusCell {
    fn new(paused: bool) -> Self {
        Self {
            status: if paused {
                SyncStatus::Paused
            } else {
                SyncStatus::Idle
            },
            last_synced_at: None,
            last_error: None,
            paused,
        }
    }
}

type Waiters = Vec<oneshot::Sender<Result<SyncReport, SyncFailure>>>;

/// Coalescing queue. Duplicate work never adds a second run: extra callers are
/// parked on the same entry and receive the same result.
#[derive(Default)]
struct Pending {
    all: Option<(bool, Waiters)>,
    inbox: Option<Waiters>,
    folders: Vec<(String, Waiters)>,
}

impl Pending {
    fn push(&mut self, scope: SyncRequest, force: bool, waiters: Waiters) {
        match scope {
            SyncRequest::All => {
                // All absorbs queued Inbox and Folder work, including callers
                // waiting for those scopes.
                if let Some((existing_force, existing)) = &mut self.all {
                    *existing_force |= force;
                    existing.extend(waiters);
                } else {
                    let mut merged = waiters;
                    if let Some(mut queued) = self.inbox.take() {
                        merged.append(&mut queued);
                    }
                    for (_, mut queued) in self.folders.drain(..) {
                        merged.append(&mut queued);
                    }
                    self.all = Some((force, merged));
                }
            }
            SyncRequest::Inbox => {
                if let Some((_, waiters_all)) = &mut self.all {
                    waiters_all.extend(waiters);
                } else if let Some(existing) = &mut self.inbox {
                    existing.extend(waiters);
                } else {
                    self.inbox = Some(waiters);
                }
            }
            SyncRequest::Folder(folder_id) => {
                if let Some((_, waiters_all)) = &mut self.all {
                    waiters_all.extend(waiters);
                    return;
                }
                if let Some((_, existing)) = self
                    .folders
                    .iter_mut()
                    .find(|(queued, _)| *queued == folder_id)
                {
                    existing.extend(waiters);
                    return;
                }
                self.folders.push((folder_id, waiters));
            }
        }
    }

    fn take_next(&mut self, paused: bool) -> Option<(SyncRequest, Waiters)> {
        // While paused, only an explicit "Sync now" (a forced All) runs.
        if let Some((force, waiters)) = self.all.take() {
            if paused && !force {
                fail_waiters(waiters, SyncFailure::paused());
            } else {
                return Some((SyncRequest::All, waiters));
            }
        }
        if let Some(waiters) = self.inbox.take() {
            if paused {
                fail_waiters(waiters, SyncFailure::paused());
            } else {
                return Some((SyncRequest::Inbox, waiters));
            }
        }
        while let Some((folder_id, waiters)) = self.folders.pop() {
            if paused {
                fail_waiters(waiters, SyncFailure::paused());
            } else {
                return Some((SyncRequest::Folder(folder_id), waiters));
            }
        }
        None
    }

    fn drain(&mut self, failure: SyncFailure) {
        if let Some((_, waiters)) = self.all.take() {
            fail_waiters(waiters, failure.clone());
        }
        if let Some(waiters) = self.inbox.take() {
            fail_waiters(waiters, failure.clone());
        }
        for (_, waiters) in self.folders.drain(..) {
            fail_waiters(waiters, failure.clone());
        }
    }

    fn has_work(&self) -> bool {
        self.all.is_some() || self.inbox.is_some() || !self.folders.is_empty()
    }
}

fn fail_waiters(waiters: Waiters, failure: SyncFailure) {
    for waiter in waiters {
        let _ = waiter.send(Err(failure.clone()));
    }
}

fn finish_waiters(waiters: Waiters, result: &Result<SyncReport, SyncFailure>) {
    for waiter in waiters {
        let _ = waiter.send(result.clone());
    }
}

/// Shared state for the polling task. Grouped so the task has one argument
/// instead of an eight-parameter function.
struct PollContext {
    tx: mpsc::Sender<CoordinatorMessage>,
    state: Arc<Mutex<StatusCell>>,
    config: SyncConfig,
    app_active: Arc<AtomicBool>,
    activity: Arc<tokio::sync::Notify>,
    last_all: Arc<Mutex<Option<TokioInstant>>>,
    stream: Arc<Mutex<StreamHealth>>,
}

enum CoordinatorMessage {
    Request {
        scope: SyncRequest,
        force: bool,
        reply: Option<oneshot::Sender<Result<SyncReport, SyncFailure>>>,
    },
    Pause {
        reply: oneshot::Sender<()>,
    },
    Resume {
        reply: oneshot::Sender<()>,
    },
    Shutdown,
}

/// Handle to one account's sync coordinator. Cloning is cheap and safe; the
/// task exits when the owning runtime drops every handle.
#[derive(Clone)]
pub struct SyncCoordinator {
    tx: mpsc::Sender<CoordinatorMessage>,
    events: broadcast::Sender<SyncEvent>,
    state: Arc<Mutex<StatusCell>>,
    config: SyncConfig,
    app_active: Arc<AtomicBool>,
    activity: Arc<tokio::sync::Notify>,
    stream: Arc<Mutex<StreamHealth>>,
}

impl SyncCoordinator {
    /// Start the coordinator task. The caller keeps the join handle so an
    /// account replacement can abort the old task.
    pub(crate) fn spawn(
        mailbox: Arc<crate::Mailbox>,
        config: SyncConfig,
        paused: bool,
        app_active: Arc<AtomicBool>,
    ) -> (Self, Vec<JoinHandle<()>>) {
        let (tx, rx) = mpsc::channel(64);
        let (events, event_rx) = broadcast::channel(64);
        let state = Arc::new(Mutex::new(StatusCell::new(paused)));
        let activity = Arc::new(tokio::sync::Notify::new());
        let last_all = Arc::new(Mutex::new(None));
        let stream = Arc::new(Mutex::new(StreamHealth::default()));
        let handle = Self {
            tx: tx.clone(),
            events: events.clone(),
            state: state.clone(),
            config: config.clone(),
            app_active: app_active.clone(),
            activity: activity.clone(),
            stream: stream.clone(),
        };
        let poll_task = tokio::spawn(poll_loop(
            PollContext {
                tx,
                state: state.clone(),
                config,
                app_active,
                activity,
                last_all: last_all.clone(),
                stream,
            },
            event_rx,
        ));
        let sync_task = tokio::spawn(run(rx, mailbox, events, state, last_all, paused));
        (handle, vec![sync_task, poll_task])
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SyncEvent> {
        self.events.subscribe()
    }

    pub fn status(&self) -> SyncStatus {
        lock_state(&self.state).status
    }

    pub fn is_paused(&self) -> bool {
        lock_state(&self.state).paused
    }

    /// Record that a sync completed outside the coordinator (sign-in restore).
    pub(crate) fn record_synced(&self) {
        let mut state = lock_state(&self.state);
        state.last_synced_at = Some(now_millis());
        state.last_error = None;
    }

    /// Forward window focus. This is called from Tauri's synchronous window
    /// callback, so it must never spawn or await; the poll loop owns the
    /// debounce and the actual request.
    pub fn set_app_active(&self, active: bool) {
        self.app_active.store(active, Ordering::SeqCst);
        // `notify_one` stores a permit when the loop is not waiting, so a focus
        // event between polls cannot be lost.
        self.activity.notify_one();
    }

    pub fn stream_health(&self) -> StreamHealth {
        self.stream
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub(crate) fn set_stream_health(&self, health: StreamHealth) {
        let mut current = self
            .stream
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *current != health {
            *current = health;
            self.activity.notify_one();
        }
    }

    pub fn snapshot(&self) -> SyncState {
        let state = lock_state(&self.state);
        SyncState {
            status: state.status,
            last_synced_at: state.last_synced_at,
            last_error: state.last_error.clone(),
            paused: state.paused,
            stream: self.stream_health(),
        }
    }

    /// Queue a sync and wait for its result. Duplicate requests share the run.
    pub async fn request(&self, scope: SyncRequest) -> Result<SyncReport, SyncFailure> {
        self.submit(scope, false).await
    }

    /// Explicit "Sync now": runs even while paused and swallows queued scopes.
    pub async fn sync_now(&self) -> Result<SyncReport, SyncFailure> {
        self.submit(SyncRequest::All, true).await
    }

    /// Fire-and-forget request for background work.
    pub fn try_request(&self, scope: SyncRequest) {
        let _ = self.tx.try_send(CoordinatorMessage::Request {
            scope,
            force: false,
            reply: None,
        });
    }

    async fn submit(&self, scope: SyncRequest, force: bool) -> Result<SyncReport, SyncFailure> {
        let (reply, response) = oneshot::channel();
        self.tx
            .send(CoordinatorMessage::Request {
                scope,
                force,
                reply: Some(reply),
            })
            .await
            .map_err(|_| SyncFailure::new(FailureKind::Other, "Sync is not running"))?;
        match tokio::time::timeout(self.config.request_timeout, response).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(SyncFailure::new(
                FailureKind::Other,
                "The sync request was cancelled",
            )),
            Err(_) => Err(SyncFailure::already_syncing()),
        }
    }

    /// Stop background work. A sync already in flight is allowed to finish.
    pub async fn pause(&self) -> Result<(), SyncFailure> {
        let (reply, response) = oneshot::channel();
        self.tx
            .send(CoordinatorMessage::Pause { reply })
            .await
            .map_err(|_| SyncFailure::new(FailureKind::Other, "Sync is not running"))?;
        let _ = tokio::time::timeout(Duration::from_secs(5), response).await;
        Ok(())
    }

    /// Clear pause and queue one Inbox sync.
    pub async fn resume(&self) -> Result<(), SyncFailure> {
        let (reply, response) = oneshot::channel();
        self.tx
            .send(CoordinatorMessage::Resume { reply })
            .await
            .map_err(|_| SyncFailure::new(FailureKind::Other, "Sync is not running"))?;
        let _ = tokio::time::timeout(Duration::from_secs(5), response).await;
        Ok(())
    }

    /// Best-effort clean shutdown for sign-out or account replacement.
    pub fn shutdown(&self) {
        let _ = self.tx.try_send(CoordinatorMessage::Shutdown);
    }
}

fn lock_state(state: &Arc<Mutex<StatusCell>>) -> std::sync::MutexGuard<'_, StatusCell> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn publish(events: &broadcast::Sender<SyncEvent>, event: SyncEvent) {
    let _ = events.send(event);
}

fn set_status(
    state: &Arc<Mutex<StatusCell>>,
    events: &broadcast::Sender<SyncEvent>,
    status: SyncStatus,
    last_synced_at: Option<i64>,
    last_error: Option<String>,
) {
    let mut cell = lock_state(state);
    let effective = if cell.paused
        && matches!(
            status,
            SyncStatus::Idle | SyncStatus::Syncing | SyncStatus::Error | SyncStatus::Offline
        ) {
        SyncStatus::Paused
    } else {
        status
    };
    if let Some(at) = last_synced_at {
        cell.last_synced_at = Some(at);
    }
    cell.last_error = last_error;
    let changed = cell.status != effective;
    cell.status = effective;
    drop(cell);
    if changed {
        publish(events, SyncEvent::StateChanged(effective));
    }
}

async fn run(
    mut rx: mpsc::Receiver<CoordinatorMessage>,
    mailbox: Arc<crate::Mailbox>,
    events: broadcast::Sender<SyncEvent>,
    state: Arc<Mutex<StatusCell>>,
    last_all: Arc<Mutex<Option<TokioInstant>>>,
    mut paused: bool,
) {
    let mut pending = Pending::default();
    let mut receiver_open = true;

    loop {
        let Some((scope, waiters)) = pending.take_next(paused) else {
            if !receiver_open {
                return;
            }
            match rx.recv().await {
                Some(message) => {
                    if !handle_message(message, &mut pending, &mut paused, &state, &events) {
                        pending.drain(SyncFailure::new(FailureKind::Other, "Sync stopped"));
                        return;
                    }
                }
                None => return,
            }
            continue;
        };

        set_status(&state, &events, SyncStatus::Syncing, None, None);
        let syncing = run_sync(&mailbox, &scope, &events, &state);
        tokio::pin!(syncing);
        let result = loop {
            if !receiver_open {
                break syncing.await;
            }
            tokio::select! {
                result = &mut syncing => break result,
                message = rx.recv() => match message {
                    Some(message) => {
                        if !handle_message(
                            message,
                            &mut pending,
                            &mut paused,
                            &state,
                            &events,
                        ) {
                            pending.drain(SyncFailure::new(
                                FailureKind::Other,
                                "Sync stopped",
                            ));
                            return;
                        }
                    }
                    None => receiver_open = false,
                },
            }
        };

        finish_waiters(waiters, &result);
        // An All sync already covered the Inbox. Requests that arrived while
        // it ran (for example the stream's reconnect safety net) share its
        // result instead of immediately starting a second run.
        if scope == SyncRequest::All
            && result.is_ok()
            && let Some(inbox_waiters) = pending.inbox.take()
        {
            finish_waiters(inbox_waiters, &result);
        }
        if scope == SyncRequest::All {
            *last_all
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(TokioInstant::now());
        }
        if !receiver_open && !pending.has_work() {
            return;
        }
    }
}

/// Background polling. It never calls `refresh`; it only asks the coordinator
/// for an Inbox or All sync, so a focus request and a timer request coalesce.
async fn poll_loop(context: PollContext, mut events: broadcast::Receiver<SyncEvent>) {
    let PollContext {
        tx,
        state,
        config,
        app_active,
        activity,
        last_all,
        stream,
    } = context;
    let mut inbox_due = TokioInstant::now() + jittered(config.inbox_interval);
    let mut all_due = TokioInstant::now() + jittered(config.all_interval);
    let mut last_tick = TokioInstant::now();
    let mut failures = 0u32;
    let mut auth_blocked = false;

    loop {
        let paused = lock_state(&state).paused;
        let health = stream
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let interval = inbox_interval(&config, app_active.load(Ordering::SeqCst), &health);

        if paused || auth_blocked {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                _ = activity.notified() => {}
                event = events.recv() => observe_timer_event(event, &mut failures, &mut auth_blocked),
            }
            continue;
        }

        let now = TokioInstant::now();
        let gap = now.saturating_duration_since(last_tick);
        last_tick = now;
        // A tick gap far beyond the cadence means the machine slept. Do not
        // wait another full interval before the first sync.
        if gap > interval.saturating_mul(2) {
            inbox_due = now;
        }

        let next = inbox_due.min(all_due);
        tokio::select! {
            _ = tokio::time::sleep_until(next) => {
                let now = TokioInstant::now();
                if now >= all_due {
                    let _ = tx.try_send(CoordinatorMessage::Request {
                        scope: SyncRequest::All,
                        force: false,
                        reply: None,
                    });
                    all_due = now + jittered(config.all_interval);
                }
                if now >= inbox_due {
                    let _ = tx.try_send(CoordinatorMessage::Request {
                        scope: SyncRequest::Inbox,
                        force: false,
                        reply: None,
                    });
                    inbox_due = now + jittered(interval);
                }
            }
            _ = activity.notified() => {
                let now = TokioInstant::now();
                if app_active.load(Ordering::SeqCst) {
                    // Debounced focus: do not wake for every focus change.
                    let focus_due = now + config.focus_debounce;
                    let all_is_stale = last_all
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .as_ref()
                        .is_some_and(|at| at.elapsed() > FOCUS_ALL_STALE);
                    if all_is_stale {
                        all_due = all_due.min(focus_due);
                    } else {
                        inbox_due = inbox_due.min(focus_due);
                    }
                }
            }
            event = events.recv() => {
                match &event {
                    Ok(SyncEvent::Failed { kind, .. }) if *kind != FailureKind::Auth => {
                        failures = (failures + 1).min(3);
                        inbox_due = TokioInstant::now() + backoff_after(failures, *kind);
                    }
                    _ => {}
                }
                observe_timer_event(event, &mut failures, &mut auth_blocked);
            }
        }
    }
}

fn observe_timer_event(
    event: Result<SyncEvent, broadcast::error::RecvError>,
    failures: &mut u32,
    auth_blocked: &mut bool,
) {
    match event {
        Ok(SyncEvent::Finished { .. }) => {
            *failures = 0;
            *auth_blocked = false;
        }
        Ok(SyncEvent::Failed {
            kind: FailureKind::Auth,
            ..
        }) => *auth_blocked = true,
        Ok(SyncEvent::StateChanged(SyncStatus::Idle)) => {
            *failures = 0;
            *auth_blocked = false;
        }
        _ => {}
    }
}

fn inbox_interval(config: &SyncConfig, active: bool, health: &StreamHealth) -> Duration {
    if matches!(health, StreamHealth::Connected) {
        // Streaming is alive; polling is only a 5-minute safety net.
        return Duration::from_secs(300);
    }
    if active {
        config.inbox_interval
    } else {
        config.background_interval
    }
}

fn backoff_after(failures: u32, kind: FailureKind) -> Duration {
    if matches!(kind, FailureKind::Offline) {
        return Duration::from_secs(300);
    }
    match failures {
        0 | 1 => Duration::from_secs(30),
        2 => Duration::from_secs(60),
        3 => Duration::from_secs(120),
        _ => Duration::from_secs(300),
    }
}

/// ±15% jitter so several windows or machines do not align. The seed is
/// monotonic-ish and cheap; tests only assert the bounds.
fn jittered(base: Duration) -> Duration {
    let millis = u64::try_from(base.as_millis()).unwrap_or(u64::MAX);
    if millis < 100 {
        return base;
    }
    let spread = millis * 15 / 100;
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| u64::from(duration.subsec_nanos()))
        .unwrap_or(0);
    let mixed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    let offset = (mixed >> 33) % (spread * 2 + 1);
    Duration::from_millis(millis - spread + offset)
}

/// Returns `false` when the task should stop.
fn handle_message(
    message: CoordinatorMessage,
    pending: &mut Pending,
    paused: &mut bool,
    state: &Arc<Mutex<StatusCell>>,
    events: &broadcast::Sender<SyncEvent>,
) -> bool {
    match message {
        CoordinatorMessage::Request {
            scope,
            force,
            reply,
        } => {
            if *paused && !force {
                if let Some(reply) = reply {
                    let _ = reply.send(Err(SyncFailure::paused()));
                }
                return true;
            }
            let waiters: Waiters = reply.into_iter().collect();
            pending.push(scope, force, waiters);
            true
        }
        CoordinatorMessage::Pause { reply } => {
            *paused = true;
            let mut cell = lock_state(state);
            cell.paused = true;
            let changed = cell.status != SyncStatus::Paused;
            cell.status = SyncStatus::Paused;
            drop(cell);
            pending.drain(SyncFailure::paused());
            if changed {
                publish(events, SyncEvent::StateChanged(SyncStatus::Paused));
            }
            let _ = reply.send(());
            true
        }
        CoordinatorMessage::Resume { reply } => {
            *paused = false;
            {
                let mut cell = lock_state(state);
                cell.paused = false;
                if cell.status == SyncStatus::Paused {
                    cell.status = SyncStatus::Idle;
                    drop(cell);
                    publish(events, SyncEvent::StateChanged(SyncStatus::Idle));
                }
            }
            pending.push(SyncRequest::Inbox, false, Vec::new());
            let _ = reply.send(());
            true
        }
        CoordinatorMessage::Shutdown => false,
    }
}

async fn run_sync(
    mailbox: &crate::Mailbox,
    scope: &SyncRequest,
    events: &broadcast::Sender<SyncEvent>,
    state: &Arc<Mutex<StatusCell>>,
) -> Result<SyncReport, SyncFailure> {
    publish(
        events,
        SyncEvent::Started {
            scope: scope.clone(),
        },
    );
    set_status(state, events, SyncStatus::Syncing, None, None);

    crate::synclog::line(format_args!("coordinator: start {}", scope_label(scope)));
    match perform_sync(mailbox, scope).await {
        Ok(report) => {
            if crate::synclog::enabled() {
                crate::synclog::line(format_args!(
                    "coordinator: done {} in {}ms changed_folders={} items +{} -{} new_unread={} failure={:?}",
                    scope_label(&report.scope),
                    report.duration_ms,
                    report.changed_folders.len(),
                    report.upserted_items,
                    report.deleted_items,
                    report.new_unread.len(),
                    report.failure.as_ref().map(|failure| failure.kind)
                ));
                log_inbox_state(mailbox);
            }
            publish(
                events,
                SyncEvent::Finished {
                    scope: report.scope.clone(),
                    changed_folders: report.changed_folders.clone(),
                    new_unread: report.new_unread.clone(),
                    new_items: report.new_items.clone(),
                },
            );
            if let Some(failure) = &report.failure {
                publish(
                    events,
                    SyncEvent::Failed {
                        scope: report.scope.clone(),
                        kind: failure.kind,
                    },
                );
                set_status(
                    state,
                    events,
                    status_for_failure(failure.kind),
                    Some(now_millis()),
                    Some(failure.message.clone()),
                );
                Err(failure.clone())
            } else {
                set_status(state, events, SyncStatus::Idle, Some(now_millis()), None);
                Ok(report)
            }
        }
        Err(failure) => {
            crate::synclog::line(format_args!(
                "coordinator: {} failed kind={:?}",
                scope_label(scope),
                failure.kind
            ));
            publish(
                events,
                SyncEvent::Failed {
                    scope: scope.clone(),
                    kind: failure.kind,
                },
            );
            set_status(
                state,
                events,
                status_for_failure(failure.kind),
                None,
                Some(failure.message.clone()),
            );
            Err(failure)
        }
    }
}

fn scope_label(scope: &SyncRequest) -> String {
    match scope {
        SyncRequest::Inbox => "inbox".to_owned(),
        SyncRequest::All => "all".to_owned(),
        SyncRequest::Folder(id) => format!("folder {}", crate::synclog::tag(id)),
    }
}

/// What the local store holds for the Inbox after a sync: a count and the
/// newest date, so a stale list can be told apart from a stale store.
fn log_inbox_state(mailbox: &crate::Mailbox) {
    let query = mail_agent_store::SearchQuery {
        folder_id: Some(mailbox.inbox_id.clone()),
        limit: 1,
        ..mail_agent_store::SearchQuery::default()
    };
    match mailbox.store.search(&query) {
        Ok(found) => {
            let newest = found.hits.first().and_then(|hit| hit.item.received_at);
            crate::synclog::line(format_args!(
                "store: inbox total={} newest_received_at={:?}",
                found.total, newest
            ));
        }
        Err(_) => crate::synclog::line(format_args!("store: inbox query failed")),
    }
    log_recent_inbox(mailbox);
    log_where_recent_mail_lives(mailbox);
}

/// Recent rows per folder, and the Inbox rows that sort last (the ones with no
/// usable date). Counts, times and short folder tags only.
fn log_where_recent_mail_lives(mailbox: &crate::Mailbox) {
    let since = now_millis() - 36 * 60 * 60 * 1000;
    if let Ok(folders) = mailbox.store.list_folders() {
        for folder in folders {
            let query = mail_agent_store::SearchQuery {
                folder_id: Some(folder.id.clone()),
                received_after: Some(since),
                limit: 1,
                ..mail_agent_store::SearchQuery::default()
            };
            if let Ok(found) = mailbox.store.search(&query)
                && found.total > 0
            {
                crate::synclog::line(format_args!(
                    "recent by folder {} inbox={}: {}",
                    crate::synclog::tag(&folder.id),
                    folder.id == mailbox.inbox_id,
                    found.total
                ));
            }
        }
    }
    let all = mail_agent_store::SearchQuery {
        folder_id: Some(mailbox.inbox_id.clone()),
        limit: 1,
        ..mail_agent_store::SearchQuery::default()
    };
    let Ok(total) = mailbox.store.search(&all).map(|found| found.total) else {
        return;
    };
    let tail = mail_agent_store::SearchQuery {
        folder_id: Some(mailbox.inbox_id.clone()),
        offset: u32::try_from(total.saturating_sub(5)).unwrap_or(0),
        limit: 5,
        ..mail_agent_store::SearchQuery::default()
    };
    if let Ok(found) = mailbox.store.search(&tail) {
        for hit in &found.hits {
            crate::synclog::line(format_args!(
                "oldest-sorted inbox row: received={:?} sent={:?}",
                hit.item.received_at.map(|ms| ms / 1000),
                hit.item.sent_at.map(|ms| ms / 1000)
            ));
        }
    }
}

/// The Inbox rows from the last 36 hours, ungrouped and grouped, so a message
/// that is stored but hidden by grouping can be told from one never stored.
/// Times and short id tags only; no subjects, addresses or text.
fn log_recent_inbox(mailbox: &crate::Mailbox) {
    let since = now_millis() - 36 * 60 * 60 * 1000;
    for grouped in [false, true] {
        let query = mail_agent_store::SearchQuery {
            folder_id: Some(mailbox.inbox_id.clone()),
            received_after: Some(since),
            group_by_conversation: grouped,
            limit: 40,
            ..mail_agent_store::SearchQuery::default()
        };
        let Ok(found) = mailbox.store.search(&query) else {
            crate::synclog::line(format_args!("recent: query failed grouped={grouped}"));
            continue;
        };
        crate::synclog::line(format_args!(
            "recent grouped={grouped}: total={} shown={}",
            found.total,
            found.hits.len()
        ));
        for hit in &found.hits {
            let item = &hit.item;
            let in_conversation = item
                .conversation_id
                .as_deref()
                .filter(|id| !id.trim().is_empty())
                .and_then(|id| mailbox.store.list_conversation_items(id).ok())
                .map(|items| {
                    items
                        .iter()
                        .filter(|other| other.folder_id == item.folder_id)
                        .count()
                });
            crate::synclog::line(format_args!(
                "  t={:?} sent={:?} conv={} in_conv={:?} read={} imp={:?} draft={}",
                item.received_at.map(|ms| ms / 1000),
                item.sent_at.map(|ms| ms / 1000),
                item.conversation_id
                    .as_deref()
                    .map_or_else(|| "none".to_owned(), crate::synclog::tag),
                in_conversation,
                item.is_read,
                item.importance,
                item.is_draft
            ));
        }
    }
}

fn status_for_failure(kind: FailureKind) -> SyncStatus {
    match kind {
        FailureKind::Offline => SyncStatus::Offline,
        FailureKind::Auth | FailureKind::Server | FailureKind::Other => SyncStatus::Error,
    }
}

async fn perform_sync(
    mailbox: &crate::Mailbox,
    scope: &SyncRequest,
) -> Result<SyncReport, SyncFailure> {
    let started = Instant::now();
    let mut client = mailbox.client.lock().await;
    let sent_id = mailbox
        .store
        .list_folders()
        .unwrap_or_default()
        .into_iter()
        .find(|folder| {
            folder.id.eq_ignore_ascii_case("sentitems")
                || folder.display_name.eq_ignore_ascii_case("sent items")
                || folder.display_name.eq_ignore_ascii_case("sent")
        })
        .map(|folder| folder.id);
    let mut new_item_folders = vec![mailbox.inbox_id.clone()];
    if let Some(sent_id) = sent_id {
        new_item_folders.push(sent_id);
    }
    let mut engine = SyncEngine::new(&mut client, &mailbox.store)
        .with_new_mail_filter(mailbox.inbox_id.as_str(), mailbox.email.as_str())
        .with_new_item_folders(new_item_folders);
    let result = match scope {
        SyncRequest::Inbox => engine
            .sync_folder(&mailbox.inbox_id)
            .await
            .map(|summary| report_from_summary(scope.clone(), summary, started, &mailbox.inbox_id)),
        SyncRequest::Folder(folder_id) => engine
            .sync_folder(folder_id)
            .await
            .map(|summary| report_from_summary(scope.clone(), summary, started, folder_id)),
        SyncRequest::All => engine
            .sync_all()
            .await
            .map(|summary| report_from_all(summary, started)),
    };
    drop(client);
    result.map_err(|error| {
        crate::synclog::line(format_args!("perform: {}", crate::sync::describe(&error)));
        failure_from_sync(&error)
    })
}

fn report_from_summary(
    scope: SyncRequest,
    summary: SyncSummary,
    started: Instant,
    folder_id: &str,
) -> SyncReport {
    let changed = summary.total_changes() > 0 || summary.restarted_from_invalid_state;
    let changed_folders = if changed {
        vec![folder_id.to_owned()]
    } else {
        Vec::new()
    };
    SyncReport {
        scope,
        changed_folders,
        new_unread: summary.new_unread,
        new_items: summary.new_items,
        upserted_items: summary.upserted_items,
        deleted_items: summary.deleted_items,
        failure: None,
        duration_ms: elapsed_millis(started),
    }
}

fn report_from_all(summary: SyncAllSummary, started: Instant) -> SyncReport {
    let mut changed_folders = Vec::new();
    let mut new_unread = Vec::new();
    let mut new_items = Vec::new();
    let mut seen_folders = HashSet::new();
    let mut seen_items = HashSet::new();
    let mut seen_new_items = HashSet::new();
    let mut failure = None;

    if summary.hierarchy.total_changes() > 0 || summary.hierarchy.restarted_from_invalid_state {
        changed_folders.push(FOLDER_CHANGES_MARKER.to_owned());
    }

    for folder in &summary.folders {
        match &folder.result {
            Ok(folder_summary) => {
                if (folder_summary.total_changes() > 0
                    || folder_summary.restarted_from_invalid_state)
                    && seen_folders.insert(folder.folder_id.clone())
                {
                    changed_folders.push(folder.folder_id.clone());
                }
                for mail in &folder_summary.new_unread {
                    if seen_items.insert(mail.item_id.clone()) {
                        new_unread.push(mail.clone());
                    }
                }
                for mail in &folder_summary.new_items {
                    if seen_new_items.insert(mail.item_id.clone()) {
                        new_items.push(mail.clone());
                    }
                }
            }
            Err(error) => {
                if failure.is_none() {
                    failure = Some(failure_from_sync(error));
                }
            }
        }
    }

    SyncReport {
        scope: SyncRequest::All,
        changed_folders,
        new_unread,
        new_items,
        upserted_items: summary
            .folders
            .iter()
            .filter_map(|folder| folder.result.as_ref().ok())
            .map(|summary| summary.upserted_items)
            .sum(),
        deleted_items: summary
            .folders
            .iter()
            .filter_map(|folder| folder.result.as_ref().ok())
            .map(|summary| summary.deleted_items)
            .sum(),
        failure,
        duration_ms: elapsed_millis(started),
    }
}

fn elapsed_millis(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Map an internal error to a safe, action-oriented failure. Server text is
/// never forwarded: it may contain mailbox details.
fn failure_from_sync(error: &SyncError) -> SyncFailure {
    let kind = match error {
        SyncError::Ews(error) => failure_kind(error),
        SyncError::Store(_) => FailureKind::Other,
        SyncError::CursorConflict { .. } | SyncError::Stalled { .. } => FailureKind::Other,
        SyncError::InvalidFolderId | SyncError::Sanitizer | SyncError::StaleDetails => {
            FailureKind::Other
        }
    };
    let message = match kind {
        FailureKind::Offline => "Could not reach Exchange",
        FailureKind::Auth => "Exchange rejected the sign-in",
        FailureKind::Server => "Exchange could not complete the sync",
        FailureKind::Other => "The mailbox could not be synchronized",
    };
    SyncFailure::new(kind, message)
}

fn failure_kind(error: &MailError) -> FailureKind {
    match error {
        MailError::Auth(_) => FailureKind::Auth,
        MailError::Transport(_) => FailureKind::Offline,
        MailError::HttpStatus { status, .. } => match *status {
            401 | 403 | 407 | 440 => FailureKind::Auth,
            408 | 429 => FailureKind::Server,
            500..=599 => FailureKind::Server,
            _ => FailureKind::Other,
        },
        MailError::Ews { code, .. } => {
            if code.contains("Auth") || code.contains("AccessDenied") {
                FailureKind::Auth
            } else {
                FailureKind::Server
            }
        }
        MailError::Config(_) => FailureKind::Other,
        MailError::NotUtf8
        | MailError::ResponseTooLarge(_)
        | MailError::Xml(_)
        | MailError::SoapFault { .. }
        | MailError::Missing(_)
        | MailError::InvalidResponse(_) => FailureKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waiters() -> (Waiters, oneshot::Receiver<Result<SyncReport, SyncFailure>>) {
        let (tx, rx) = oneshot::channel();
        (vec![tx], rx)
    }

    #[test]
    fn duplicate_inbox_requests_merge_into_one_pending_run() {
        let mut pending = Pending::default();
        let (first, _first_rx) = waiters();
        let (second, second_rx) = waiters();
        pending.push(SyncRequest::Inbox, false, first);
        pending.push(SyncRequest::Inbox, false, second);

        let (scope, mut merged) = pending.take_next(false).expect("one inbox run");
        assert_eq!(scope, SyncRequest::Inbox);
        assert_eq!(merged.len(), 2, "both callers share the run");
        assert!(!pending.has_work());
        merged.clear();
        drop(second_rx);
    }

    #[test]
    fn all_absorbs_queued_inbox_and_folder_waits() {
        let mut pending = Pending::default();
        let (inbox, _inbox_rx) = waiters();
        let (folder, _folder_rx) = waiters();
        let (all, _all_rx) = waiters();
        pending.push(SyncRequest::Inbox, false, inbox);
        pending.push(SyncRequest::Folder("archive".into()), false, folder);
        pending.push(SyncRequest::All, false, all);

        let (scope, merged) = pending.take_next(false).expect("all run");
        assert_eq!(scope, SyncRequest::All);
        assert_eq!(merged.len(), 3, "all absorbs the queued callers");
        assert!(!pending.has_work());
    }

    #[test]
    fn pause_drops_background_work_but_not_forced_all() {
        let mut pending = Pending::default();
        let (inbox, _inbox_rx) = waiters();
        let (forced, _forced_rx) = waiters();
        pending.push(SyncRequest::Inbox, false, inbox);
        pending.push(SyncRequest::All, true, forced);

        // Forced All runs first and absorbs the Inbox waiter, even though the
        // coordinator is paused.
        let (scope, merged) = pending.take_next(true).expect("forced all");
        assert_eq!(scope, SyncRequest::All);
        assert_eq!(merged.len(), 2);
        assert!(!pending.has_work());
    }

    #[test]
    fn paused_queue_reports_paused_without_running() {
        let mut pending = Pending::default();
        let (inbox, inbox_rx) = waiters();
        pending.push(SyncRequest::Inbox, false, inbox);
        assert!(pending.take_next(true).is_none());
        assert!(!pending.has_work());
        let result = inbox_rx.blocking_recv().expect("failure reply");
        assert_eq!(result.unwrap_err().message, "Background sync is paused");
    }

    #[test]
    fn config_is_read_from_preferences_with_bounds() {
        let preferences = serde_json::json!({
            "syncInboxSeconds": 45,
            "syncBackgroundSeconds": 0,
            "syncAllSeconds": 999_999,
            "syncFocusDebounceMillis": 250,
            "syncRequestTimeoutSeconds": 90
        });
        let config = SyncConfig::from_preferences(&preferences);
        assert_eq!(config.inbox_interval, Duration::from_secs(45));
        assert_eq!(config.background_interval, Duration::from_secs(5));
        assert_eq!(config.all_interval, Duration::from_secs(3_600));
        assert_eq!(config.focus_debounce, Duration::from_millis(250));
        assert_eq!(config.request_timeout, Duration::from_secs(90));
    }
}
