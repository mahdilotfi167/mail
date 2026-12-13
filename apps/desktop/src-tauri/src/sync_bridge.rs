//! Runtime sync events → one webview event and the native notification center.
//!
//! The bridge is intentionally dumb about mail data: it forwards only status,
//! timestamps, changed folder ids and a count. Message text stays in the
//! notification path, never in the webview payload.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mail_agent_app_runtime::scheduler::{FailureKind, NewMailRef, SyncEvent};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::time::{sleep, sleep_until, Instant};

use crate::notify::{self, NotificationCenter};
use crate::runtime::RuntimeState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncPayload<'a> {
    status: &'a str,
    last_synced_at: Option<i64>,
    changed_folders: &'a [String],
    new_count: usize,
    stream: Option<serde_json::Value>,
}

pub(crate) async fn run(state: RuntimeState, app: AppHandle) {
    let notifications = NotificationCenter::install(app.clone());

    loop {
        let Some(mut events) = state.subscribe_sync().await else {
            sleep(Duration::from_millis(500)).await;
            continue;
        };
        let mut pending: Vec<NewMailRef> = Vec::new();
        let mut deadline: Option<Instant> = None;

        loop {
            if pending.is_empty() {
                match events.recv().await {
                    Ok(event) => {
                        handle_event(event, &state, &app, &mut pending, &mut deadline).await;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
                continue;
            }

            let at = deadline
                .clone()
                .unwrap_or_else(|| Instant::now() + Duration::from_secs(5));
            tokio::select! {
                event = events.recv() => match event {
                    Ok(event) => {
                        handle_event(event, &state, &app, &mut pending, &mut deadline).await;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                },
                _ = sleep_until(at) => {
                    flush(&state, &notifications, &mut pending).await;
                    deadline = None;
                }
            }
        }

        flush(&state, &notifications, &mut pending).await;
    }
}

async fn handle_event(
    event: SyncEvent,
    state: &RuntimeState,
    app: &AppHandle,
    pending: &mut Vec<NewMailRef>,
    deadline: &mut Option<Instant>,
) {
    let snapshot = state.sync_state().await;
    let last_synced_at = snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.get("lastSyncedAt"))
        .and_then(serde_json::Value::as_i64);
    let stream = snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.get("stream"))
        .cloned();

    match event {
        SyncEvent::Started { .. } => {
            emit(app, "syncing", last_synced_at, stream.clone(), &[], 0);
        }
        SyncEvent::Finished {
            changed_folders,
            new_unread,
            ..
        } => {
            let status = snapshot
                .as_ref()
                .and_then(|snapshot| snapshot.get("status"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("idle")
                .to_owned();
            emit(
                app,
                &status,
                last_synced_at,
                stream.clone(),
                &changed_folders,
                new_unread.len(),
            );
            if !new_unread.is_empty() {
                consider(&state, &new_unread, pending, deadline).await;
            }
        }
        SyncEvent::Failed { kind, .. } => {
            let status = match kind {
                FailureKind::Offline => "offline",
                FailureKind::Auth | FailureKind::Server | FailureKind::Other => "error",
            };
            emit(app, status, last_synced_at, stream.clone(), &[], 0);
        }
        SyncEvent::StateChanged(status) => {
            emit(app, status.as_str(), last_synced_at, stream.clone(), &[], 0);
        }
    }
}

async fn consider(
    state: &RuntimeState,
    mails: &[NewMailRef],
    pending: &mut Vec<NewMailRef>,
    deadline: &mut Option<Instant>,
) {
    let settings = state.preferences_snapshot().await;
    let app_active = state.is_app_active();
    let started = state.app_started_at_ms();
    let now = now_ms();
    let before = pending.len();
    for mail in mails {
        if notify::should_notify(&settings, app_active, now, started, mail) {
            pending.push(mail.clone());
        }
    }
    if pending.len() > before && deadline.is_none() {
        *deadline = Some(Instant::now() + Duration::from_millis(notify::group_window_ms() as u64));
    }
}

async fn flush(state: &RuntimeState, center: &NotificationCenter, pending: &mut Vec<NewMailRef>) {
    if pending.is_empty() {
        return;
    }
    // The user came back while the group window was open: the list is the
    // better surface and a toast would be noise.
    if !state.is_app_active() {
        let settings = state.preferences_snapshot().await;
        let preview = settings
            .get("notificationPreview")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        center.show(pending, preview);
    }
    pending.clear();
}

fn emit(
    app: &AppHandle,
    status: &str,
    last_synced_at: Option<i64>,
    stream: Option<serde_json::Value>,
    changed_folders: &[String],
    new_count: usize,
) {
    if std::env::var("MAIL_AGENT_SYNC_LOG").is_ok_and(|value| value == "1") {
        eprintln!(
            "[sync {}] ui-event: status={status} changed_folders={} new={new_count}",
            now_ms(),
            changed_folders.len()
        );
    }
    let payload = SyncPayload {
        status,
        last_synced_at,
        changed_folders,
        new_count,
        stream,
    };
    let _ = app.emit("mailagent://sync", payload);
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}
