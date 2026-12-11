//! Native notification policy and delivery.
//!
//! The runtime publishes sync events; this module decides whether a desktop
//! notification is appropriate, groups a short burst, and routes a click back
//! into the main window. Message text is only ever plain subject/sender text.

use std::sync::{Arc, Mutex};

use mail_agent_app_runtime::scheduler::NewMailRef;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

const GROUP_WINDOW_SECS: u64 = 5;
const MAX_TITLE_CHARS: usize = 120;
const MAX_BODY_CHARS: usize = 240;

/// Pure policy: every rule the notification plan lists before delivery.
pub(crate) fn should_notify(
    settings: &Value,
    app_active: bool,
    now_ms: i64,
    app_started_at_ms: i64,
    mail: &NewMailRef,
) -> bool {
    let enabled = settings
        .get("notifications")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    enabled
        && !app_active
        && mail.received_at_ms >= app_started_at_ms
        && mail.received_at_ms <= now_ms
        && !mail.sender_address.trim().is_empty()
}

pub(crate) fn group_window_ms() -> i64 {
    (GROUP_WINDOW_SECS * 1_000) as i64
}

/// Text for one notification group. Never contains HTML.
pub(crate) fn notification_text(mails: &[NewMailRef], preview: bool) -> (String, String) {
    if mails.len() > 1 {
        return (format!("{} new messages", mails.len()), String::new());
    }
    let Some(mail) = mails.first() else {
        return (String::new(), String::new());
    };
    let sender = sender_label(mail);
    if !preview {
        return ("New message".to_owned(), format!("from {sender}"));
    }
    let mut body = mail.subject.trim().to_owned();
    if !mail.preview.trim().is_empty() {
        if !body.is_empty() {
            body.push_str(" — ");
        }
        body.push_str(mail.preview.trim());
    }
    if body.is_empty() {
        body = format!("from {sender}");
    }
    (sender, truncate(&body, MAX_BODY_CHARS))
}

fn sender_label(mail: &NewMailRef) -> String {
    let name = mail.sender_name.trim();
    let address = mail.sender_address.trim();
    let value = if name.is_empty() { address } else { name };
    truncate(&plain(value), MAX_TITLE_CHARS)
}

fn truncate(value: &str, limit: usize) -> String {
    let mut text: String = value.chars().take(limit).collect();
    if value.chars().count() > limit {
        text.push('…');
    }
    text
}

fn plain(value: &str) -> String {
    value
        .chars()
        .filter(|character| !character.is_control())
        .collect()
}

#[derive(Clone)]
pub(crate) struct NotificationCenter {
    app: AppHandle,
    target: Arc<Mutex<Option<String>>>,
}

impl NotificationCenter {
    /// Register one action handler for the process lifetime.
    pub(crate) fn install(app: AppHandle) -> Self {
        let center = Self {
            app,
            target: Arc::new(Mutex::new(None)),
        };
        let target = center.target.clone();
        let app = center.app.clone();
        let _ = center.app.notification().on_action(move |_action| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
            let target = target
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            match target {
                Some(conversation_id) => {
                    let _ = app.emit("mailagent://open-conversation", conversation_id);
                }
                None => {
                    let _ = app.emit("mailagent://shell-intent", "open-inbox");
                }
            }
        });
        center
    }

    pub(crate) fn show(&self, mails: &[NewMailRef], preview: bool) {
        if mails.is_empty() {
            return;
        }
        let target = if mails.len() == 1 {
            let conversation = mails[0].conversation_id.trim();
            (!conversation.is_empty()).then(|| conversation.to_owned())
        } else {
            None
        };
        *self
            .target
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = target;
        let (title, body) = notification_text(mails, preview);
        if title.is_empty() {
            return;
        }
        let _ = self
            .app
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(sender: &str, subject: &str, preview: &str, received: i64) -> NewMailRef {
        NewMailRef {
            item_id: "i1".to_owned(),
            folder_id: "inbox".to_owned(),
            conversation_id: "c1".to_owned(),
            sender_name: sender.to_owned(),
            sender_address: "sender@example.test".to_owned(),
            subject: subject.to_owned(),
            preview: preview.to_owned(),
            received_at_ms: received,
        }
    }

    #[test]
    fn policy_requires_setting_background_and_new_mail() {
        let now = 10_000;
        let started = 5_000;
        let item = mail("Sara", "Subject", "Preview", 6_000);
        let on = serde_json::json!({"notifications": true});
        assert!(should_notify(&on, false, now, started, &item));
        assert!(!should_notify(&on, true, now, started, &item));
        assert!(!should_notify(
            &serde_json::json!({"notifications": false}),
            false,
            now,
            started,
            &item
        ));
        let old = mail("Sara", "Subject", "Preview", 4_000);
        assert!(!should_notify(&on, false, now, started, &old));
    }

    #[test]
    fn text_is_plain_and_grouped() {
        let one = mail("Sara", "Weekly plan", "Line one\nLine two", 6_000);
        let (title, body) = notification_text(&[one], true);
        assert_eq!(title, "Sara");
        assert!(body.contains("Weekly plan"));
        assert!(!body.contains('\n'));

        let (title, body) =
            notification_text(&[mail("Sara", "A", "", 1), mail("Reza", "B", "", 2)], true);
        assert_eq!(title, "2 new messages");
        assert!(body.is_empty());
    }

    #[test]
    fn preview_off_only_names_the_sender() {
        let (title, body) = notification_text(&[mail("Sara", "Secret subject", "x", 1)], false);
        assert_eq!(title, "New message");
        assert_eq!(body, "from Sara");
    }
}
