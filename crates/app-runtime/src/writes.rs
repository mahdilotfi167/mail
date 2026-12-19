//! Direct, user-initiated mailbox mutations.
//!
//! This module is the write side of the desktop/mailbox contract, built on the
//! typed `mail-agent-ews` client. It is deliberately only for actions the user
//! performed in the UI: there is no approval, permit or agent entry point here.
//! Agent-originated writes are gated elsewhere and must not be routed through
//! [`UserMailbox`].
//!
//! Every write is **one EWS request per item**. Nothing in this module retries.
//! When a failure may have reached Exchange (`MailError::may_have_succeeded`),
//! a batch stops immediately, marks the remaining items `NotAttempted`, and
//! sets [`WriteReport::needs_reconcile`]. The caller must reconcile through sync
//! before offering the same action to the user again.
//!
//! EWS support is intentionally not faked:
//!
//! - Categories are supported through `UpdateItem`.
//! - Follow-up flags are handled separately with a fresh item revision, never
//!   via a conversation-wide mutation.
//! - Creating drafts, sending, attachments, creating/deleting calendar events
//!   and meeting responses use the client's dedicated operations.
//! - Existing drafts can be refreshed and their subject, body and complete
//!   To/Cc/Bcc lists updated with a fresh `ChangeKey`. An empty list clears the
//!   corresponding recipients.
//! - Existing-event time/attendee edits and calendar cancellations are not
//!   expressible through the current client surface.

use mail_agent_ews::{
    AttachmentId, ChangedItem, CreatedItem, DeleteMode, EwsClient, FolderRef, ItemChange, ItemId,
    ItemKind, ItemShape, MailError, Mailbox, MeetingResponse, NewAttachment, NewCalendarEvent,
    NewMessage, SaveMode,
};

/// An item the user selected in the UI.
///
/// For existing-item mutations, construct [`ItemId`] with the current
/// `ChangeKey` whenever the local store has one. Exchange then rejects the
/// write instead of silently overwriting a newer revision.
#[derive(Debug, Clone)]
pub struct MailItemRef {
    pub id: ItemId,
    pub kind: ItemKind,
}

impl MailItemRef {
    pub fn message(id: ItemId) -> Self {
        Self {
            id,
            kind: ItemKind::Message,
        }
    }

    pub fn calendar_item(id: ItemId) -> Self {
        Self {
            id,
            kind: ItemKind::CalendarItem,
        }
    }

    pub fn new(kind: ItemKind, id: ItemId) -> Self {
        Self { id, kind }
    }

    pub fn with_change_key(
        kind: ItemKind,
        id: impl Into<String>,
        change_key: impl Into<String>,
    ) -> Self {
        Self {
            id: ItemId::with_change_key(id, change_key),
            kind,
        }
    }
}

/// How a user-initiated delete should be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteStyle {
    /// The user-facing Trash action: move the item to Deleted Items.
    ToDeletedItems,
    /// EWS `SoftDelete`: hide the item from normal views and keep it for
    /// recovery, without putting it in Deleted Items.
    SoftDelete,
}

impl DeleteStyle {
    fn as_mode(self) -> DeleteMode {
        match self {
            Self::ToDeletedItems => DeleteMode::MoveToDeletedItems,
            Self::SoftDelete => DeleteMode::SoftDelete,
        }
    }
}

/// A user-ready failure for one item in a batch.
///
/// `ews_code` is for logging/audit only. It must not cross the IPC boundary;
/// the UI shows `message`.
#[derive(Debug, Clone)]
pub struct WriteFailure {
    pub message: String,
    pub ews_code: Option<String>,
    pub may_have_succeeded: bool,
}

impl From<&MailError> for WriteFailure {
    fn from(error: &MailError) -> Self {
        let message = match error {
            MailError::Ews { code, .. } => match code.as_str() {
                "ErrorItemNotFound" | "ErrorInvalidItemId" | "ErrorItemCorrupt" => {
                    "The item is no longer available."
                }
                "ErrorAccessDenied" => "You don't have permission to change this item.",
                "ErrorIrresolvableConflict"
                | "ErrorObjectChanged"
                | "ErrorChangeKeyRequired"
                | "ErrorChangeKeyRequiredForWriteOperations" => {
                    "The item changed on the server. Refresh and try again."
                }
                "ErrorServerBusy"
                | "ErrorTimeoutExpired"
                | "ErrorInternalServerTransientError"
                | "ErrorConnectionFailed" => {
                    "The server didn't confirm the change. Check the mailbox before trying again."
                }
                _ => "The server couldn't complete this change.",
            },
            MailError::HttpStatus { status, .. } => match status {
                401 | 403 | 440 => "You don't have permission to change this item.",
                404 => "The item is no longer available.",
                408 | 429 => {
                    "The server didn't confirm the change. Check the mailbox before trying again."
                }
                value if (500..=599).contains(value) => {
                    "The server didn't confirm the change. Check the mailbox before trying again."
                }
                _ => "The server couldn't complete this change.",
            },
            MailError::Transport(_) | MailError::ResponseTooLarge(_) => {
                "The server didn't confirm the change. Check the mailbox before trying again."
            }
            MailError::Auth(_) => "Sign in again to change this item.",
            MailError::Config(_) => "This mailbox operation isn't available.",
            _ => "The server couldn't complete this change.",
        };
        Self {
            message: message.to_owned(),
            ews_code: error.ews_code().map(str::to_owned),
            may_have_succeeded: error.may_have_succeeded(),
        }
    }
}

/// The confirmed result for one selected item.
#[derive(Debug, Clone)]
pub enum ItemWriteOutcome {
    /// Exchange confirmed the write. `id` is the new item id (it can differ
    /// after a move); `change_key` is the revision the store should persist.
    Changed {
        id: String,
        change_key: Option<String>,
    },
    /// The requested state was already present, so no write was sent.
    Unchanged,
    /// This item's write failed. Definitive failures do not stop the batch.
    Failed(WriteFailure),
    /// A previous item failed ambiguously, so this item was not attempted.
    NotAttempted,
}

/// Per-item confirmation for a batch mutation.
#[derive(Debug, Clone)]
pub struct ItemWrite {
    /// The id the user selected, before any move.
    pub requested_id: String,
    pub outcome: ItemWriteOutcome,
}

/// Result of a batch mailbox mutation.
#[derive(Debug, Clone, Default)]
pub struct WriteReport {
    /// Number of items Exchange confirmed as changed.
    pub updated: usize,
    /// One entry per selected item, in request order.
    pub items: Vec<ItemWrite>,
    /// A failure may have reached Exchange. Stop and reconcile via sync; do not
    /// retry the affected user action automatically.
    pub needs_reconcile: bool,
}

impl WriteReport {
    pub fn has_failures(&self) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item.outcome, ItemWriteOutcome::Failed(_)))
    }
}

/// A fresh view of an existing draft, including the current `ChangeKey`.
///
/// `GetItem` is the source of the key used by the next update or send, so a
/// stale key held by the local store cannot overwrite a newer draft revision.
#[derive(Debug, Clone)]
pub struct DraftSnapshot {
    /// The item id returned by Exchange; `id.change_key` is the fresh revision.
    pub id: ItemId,
    pub kind: ItemKind,
    pub item_class: Option<String>,
    pub subject: String,
    pub body: String,
    pub to: Vec<Mailbox>,
    pub cc: Vec<Mailbox>,
    pub bcc: Vec<Mailbox>,
    pub has_attachments: bool,
}

/// User-initiated writes for one signed-in mailbox.
///
/// Construct this in the user command path, around that mailbox's EWS client.
/// Do not construct it in the agent/approval path; agent writes have their own
/// permit-gated surface.
pub struct UserMailbox<'a> {
    client: &'a mut EwsClient,
}

impl<'a> UserMailbox<'a> {
    pub fn new(client: &'a mut EwsClient) -> Self {
        Self { client }
    }

    /// Apply an explicit flag state to one exact message, with no retry. A
    /// failed preflight read can't possibly have changed the message.
    pub async fn set_message_flag(
        &mut self,
        id: &ItemId,
        flagged: bool,
    ) -> Result<Option<ItemId>, WriteFailure> {
        let fresh = self
            .client
            .get_message_flag(id)
            .await
            .map_err(|error| WriteFailure {
                message: "Could not read the message flag; nothing was changed".into(),
                ews_code: error.ews_code().map(str::to_owned),
                may_have_succeeded: false,
            })?;
        self.client
            .set_message_flag(fresh, flagged)
            .await
            .map_err(flag_write_failure)
    }

    // ---------------------------------------------------------------------
    // Read state and categories
    // ---------------------------------------------------------------------

    pub async fn mark_read(&mut self, items: &[MailItemRef]) -> WriteReport {
        self.set_read(items, true).await
    }

    pub async fn mark_unread(&mut self, items: &[MailItemRef]) -> WriteReport {
        self.set_read(items, false).await
    }

    async fn set_read(&mut self, items: &[MailItemRef], read: bool) -> WriteReport {
        let mut report = WriteReport::default();
        for item in items {
            if report.needs_reconcile {
                push_not_attempted(&mut report, item);
                continue;
            }
            let mut change = ItemChange::new(item.kind, item.id.clone());
            change.is_read = Some(read);
            let result = self.client.update_item(change).await.map(confirmed_change);
            record_write(&mut report, item, result);
        }
        report
    }

    /// Replace the complete category list on each selected item.
    ///
    /// The caller that already has the current list in the local store should
    /// prefer this. If it only has "add"/"remove" from the UI, use
    /// [`Self::categorize`] instead.
    pub async fn set_categories(
        &mut self,
        items: &[MailItemRef],
        categories: &[String],
    ) -> WriteReport {
        let mut report = WriteReport::default();
        for item in items {
            if report.needs_reconcile {
                push_not_attempted(&mut report, item);
                continue;
            }
            let mut change = ItemChange::new(item.kind, item.id.clone());
            change.categories = Some(categories.to_vec());
            let result = self.client.update_item(change).await.map(confirmed_change);
            record_write(&mut report, item, result);
        }
        report
    }

    /// Add and remove category names, matching the desktop `categorize_messages`
    /// operation.
    ///
    /// This reads each item immediately before writing it so add/remove is
    /// applied to the server's current list rather than a stale local copy. A
    /// read failure never causes a write. For an item whose categories do not
    /// change, the report contains `Unchanged` and no request is sent.
    pub async fn categorize(
        &mut self,
        items: &[MailItemRef],
        add: &[String],
        remove: &[String],
    ) -> WriteReport {
        let mut report = WriteReport::default();
        if add.is_empty() && remove.is_empty() {
            for item in items {
                report.items.push(ItemWrite {
                    requested_id: item.id.id.clone(),
                    outcome: ItemWriteOutcome::Unchanged,
                });
            }
            return report;
        }

        for item in items {
            if report.needs_reconcile {
                push_not_attempted(&mut report, item);
                continue;
            }

            let (fresh_id, current) =
                match self.client.get_item(&item.id, ItemShape::default()).await {
                    Ok(Some(current)) => (current.id, current.categories),
                    Ok(None) => {
                        record_read_failure(&mut report, item, &MailError::Missing("Item"));
                        continue;
                    }
                    Err(error) => {
                        record_read_failure(&mut report, item, &error);
                        continue;
                    }
                };

            let next = apply_category_changes(&current, add, remove);
            if next == current {
                report.items.push(ItemWrite {
                    requested_id: item.id.id.clone(),
                    outcome: ItemWriteOutcome::Unchanged,
                });
                continue;
            }

            // Use the change key from the read that produced `current`, so the
            // add/remove applies to exactly the list we just observed.
            let mut change = ItemChange::new(item.kind, fresh_id);
            change.categories = Some(next);
            let result = self.client.update_item(change).await.map(confirmed_change);
            record_write(&mut report, item, result);
        }
        report
    }

    // ---------------------------------------------------------------------
    // Move and delete
    // ---------------------------------------------------------------------

    pub async fn move_to_folder(
        &mut self,
        items: &[MailItemRef],
        destination: FolderRef<'_>,
    ) -> WriteReport {
        let mut report = WriteReport::default();
        for item in items {
            if report.needs_reconcile {
                push_not_attempted(&mut report, item);
                continue;
            }
            let result = self
                .client
                .move_item(&item.id, destination)
                .await
                .map(moved_change);
            record_write(&mut report, item, result);
        }
        report
    }

    /// Move selected messages to the mailbox archive folder.
    pub async fn archive(&mut self, items: &[MailItemRef]) -> WriteReport {
        self.move_to_folder(items, FolderRef::distinguished("archive"))
            .await
    }

    /// The user-facing Trash action: move selected items to Deleted Items.
    pub async fn delete_messages(&mut self, items: &[MailItemRef]) -> WriteReport {
        self.delete(items, DeleteStyle::ToDeletedItems).await
    }

    /// Apply an EWS soft delete without placing the item in Deleted Items.
    pub async fn soft_delete(&mut self, items: &[MailItemRef]) -> WriteReport {
        self.delete(items, DeleteStyle::SoftDelete).await
    }

    pub async fn delete(&mut self, items: &[MailItemRef], style: DeleteStyle) -> WriteReport {
        let mode = style.as_mode();
        let mut report = WriteReport::default();
        for item in items {
            if report.needs_reconcile {
                push_not_attempted(&mut report, item);
                continue;
            }
            let result = self.client.delete_item(&item.id, mode).await.map(|()| {
                Some(ConfirmedChange {
                    id: item.id.id.clone(),
                    change_key: None,
                })
            });
            record_write(&mut report, item, result);
        }
        report
    }

    // ---------------------------------------------------------------------
    // Drafts and sending
    // ---------------------------------------------------------------------

    /// Read an existing draft immediately before updating or sending it.
    ///
    /// The returned [`DraftSnapshot::id`] carries the current `ChangeKey`.
    /// Callers must use that id for the next write and must not retry an
    /// ambiguous update/send.
    pub async fn draft_snapshot(&mut self, id: &ItemId) -> Result<DraftSnapshot, MailError> {
        let item = self
            .client
            .get_item(id, ItemShape::default())
            .await?
            .ok_or(MailError::Missing("Draft"))?;
        let body = item.body.map(|body| body.value).unwrap_or_default();
        Ok(DraftSnapshot {
            id: item.id,
            kind: item.kind,
            item_class: item.item_class,
            subject: item.subject.unwrap_or_default(),
            body,
            to: item.to,
            cc: item.cc,
            bcc: item.bcc,
            has_attachments: item.has_attachments.unwrap_or(false),
        })
    }

    /// Update an existing draft's subject, body and complete recipient lists.
    ///
    /// The snapshot must come from [`Self::draft_snapshot`] so its `ChangeKey`
    /// is fresh. This is one EWS `UpdateItem` attempt and never retries.
    /// An empty recipient list is written as `Some(vec![])`, which clears that
    /// list on the server rather than leaving the old recipients in place.
    pub async fn update_draft(
        &mut self,
        snapshot: &DraftSnapshot,
        message: &NewMessage,
    ) -> Result<ChangedItem, MailError> {
        if snapshot.id.change_key.is_none() {
            return Err(MailError::Missing("Draft ChangeKey"));
        }
        let mut change = ItemChange::new(ItemKind::Message, snapshot.id.clone());
        change.subject = Some(message.subject.clone());
        change.body = Some(message.body.clone());
        change.to = Some(message.to.clone());
        change.cc = Some(message.cc.clone());
        change.bcc = Some(message.bcc.clone());
        self.client.update_item(change).await
    }

    /// Create a draft without sending it.
    pub async fn save_draft(&mut self, message: &NewMessage) -> Result<CreatedItem, MailError> {
        self.client
            .create_message(message.clone(), SaveMode::SaveOnly)
            .await
    }

    /// Attach a file to an existing draft. Call once per attachment; a failure
    /// is definitive for that attachment and the draft itself still exists.
    pub async fn attach_to_draft(
        &mut self,
        draft: &ItemId,
        attachment: NewAttachment,
    ) -> Result<AttachmentId, MailError> {
        self.client.create_attachment(draft, attachment).await
    }

    /// Send a previously saved draft, keeping a copy in Sent Items.
    pub async fn send_draft(&mut self, draft: &ItemId) -> Result<(), MailError> {
        self.client.send_item(draft, true).await
    }

    /// Create and immediately send a message, keeping a copy in Sent Items.
    ///
    /// `Ok` means Exchange confirmed the send. The item id is `None` because
    /// Exchange returns none for a sent message; the copy arrives in Sent Items
    /// with the next sync. An error may still mean the message was sent (a
    /// transport failure): never resend without reconciling through the Sent
    /// Items sync first.
    pub async fn send_new(
        &mut self,
        message: NewMessage,
    ) -> Result<Option<CreatedItem>, MailError> {
        self.client.send_message(message).await
    }

    // ---------------------------------------------------------------------
    // Calendar and meetings
    // ---------------------------------------------------------------------

    /// Create a calendar event and send invitations to its attendees.
    pub async fn save_calendar_event(
        &mut self,
        event: NewCalendarEvent,
    ) -> Result<CreatedItem, MailError> {
        self.client.create_calendar_event(event).await
    }

    /// Delete a calendar event to Deleted Items.
    ///
    /// The current low-level client does not expose EWS meeting-cancellation
    /// disposition; this is a plain delete.
    pub async fn delete_calendar_event(&mut self, event: &ItemId) -> Result<(), MailError> {
        self.client
            .delete_item(event, DeleteMode::MoveToDeletedItems)
            .await
    }

    /// Accept, tentatively accept or decline a meeting invitation.
    pub async fn respond_to_meeting(
        &mut self,
        event: &ItemId,
        response: MeetingResponse,
    ) -> Result<(), MailError> {
        self.client.respond_to_meeting(event, response).await
    }
}

fn flag_write_failure(error: MailError) -> WriteFailure {
    let mut failure = WriteFailure::from(&error);
    // A malformed or unrelated response is not a rejection (the write may
    // already have committed). Do not change classification for other writes.
    failure.may_have_succeeded |= matches!(
        error,
        MailError::NotUtf8
            | MailError::Xml(_)
            | MailError::Missing(_)
            | MailError::InvalidResponse(_)
            | MailError::SoapFault { .. }
            | MailError::HttpStatus {
                status: 408 | 429,
                ..
            }
    ) || matches!(&error, MailError::Ews { response_class, .. } if response_class != "Error");
    if failure.may_have_succeeded {
        failure.message = "Exchange did not confirm the flag change. Check the message in Outlook before trying again.".into();
    }
    failure
}

struct ConfirmedChange {
    id: String,
    change_key: Option<String>,
}

fn confirmed_change(changed: mail_agent_ews::ChangedItem) -> Option<ConfirmedChange> {
    Some(ConfirmedChange {
        id: changed.id.id,
        change_key: changed.change_key.map(|key| key.0),
    })
}

fn moved_change(moved: CreatedItem) -> Option<ConfirmedChange> {
    Some(ConfirmedChange {
        id: moved.id.id,
        change_key: moved.change_key.map(|key| key.0),
    })
}

fn record_write(
    report: &mut WriteReport,
    item: &MailItemRef,
    result: Result<Option<ConfirmedChange>, MailError>,
) {
    let outcome = match result {
        Ok(Some(changed)) => {
            report.updated += 1;
            ItemWriteOutcome::Changed {
                id: changed.id,
                change_key: changed.change_key,
            }
        }
        Ok(None) => ItemWriteOutcome::Unchanged,
        Err(error) => {
            let failure = WriteFailure::from(&error);
            if failure.may_have_succeeded {
                report.needs_reconcile = true;
            }
            ItemWriteOutcome::Failed(failure)
        }
    };
    report.items.push(ItemWrite {
        requested_id: item.id.id.clone(),
        outcome,
    });
}

/// A read that happens before a write never changes anything, so even a
/// transport failure must not be reported as a possibly-applied write.
fn record_read_failure(report: &mut WriteReport, item: &MailItemRef, error: &MailError) {
    let mut failure = WriteFailure::from(error);
    failure.message = "The item couldn't be read, so nothing was changed.".to_owned();
    failure.may_have_succeeded = false;
    report.items.push(ItemWrite {
        requested_id: item.id.id.clone(),
        outcome: ItemWriteOutcome::Failed(failure),
    });
}

fn push_not_attempted(report: &mut WriteReport, item: &MailItemRef) {
    report.items.push(ItemWrite {
        requested_id: item.id.id.clone(),
        outcome: ItemWriteOutcome::NotAttempted,
    });
}

fn apply_category_changes(current: &[String], add: &[String], remove: &[String]) -> Vec<String> {
    let mut next: Vec<String> = current
        .iter()
        .filter(|category| {
            !remove
                .iter()
                .any(|removed| category.eq_ignore_ascii_case(removed))
        })
        .cloned()
        .collect();
    for category in add {
        if !next
            .iter()
            .any(|present| present.eq_ignore_ascii_case(category))
        {
            next.push(category.clone());
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_write_does_not_confirm_unclear_responses() {
        for error in [
            MailError::Transport("reset".into()),
            MailError::Missing("one item result"),
            MailError::Xml("truncated".into()),
            MailError::HttpStatus {
                status: 408,
                message: "timeout".into(),
            },
            MailError::InvalidResponse("wrong item returned".into()),
        ] {
            let failure = flag_write_failure(error);
            assert!(failure.may_have_succeeded);
            assert!(failure.message.contains("before trying again"));
        }
        let conflict = flag_write_failure(MailError::Ews {
            response_class: "Error".into(),
            code: "ErrorIrresolvableConflict".into(),
            message: "changed".into(),
            backoff_ms: None,
        });
        assert!(!conflict.may_have_succeeded);
        assert!(conflict.message.contains("changed on the server"));
    }

    #[test]
    fn category_changes_are_case_insensitive_and_keep_order() {
        let current = vec!["Blue".to_owned(), "Work".to_owned()];
        let next = apply_category_changes(
            &current,
            &["work".to_owned(), "Red".to_owned()],
            &["blue".to_owned()],
        );
        assert_eq!(next, vec!["Work".to_owned(), "Red".to_owned()]);
    }

    #[test]
    fn empty_category_edit_is_only_a_read() {
        let current = vec!["Blue".to_owned()];
        assert_eq!(
            apply_category_changes(&current, &[], &[]),
            vec!["Blue".to_owned()]
        );
    }

    #[test]
    fn transport_failures_are_reported_as_possibly_applied() {
        let error = MailError::Transport("connection reset".to_owned());
        let failure = WriteFailure::from(&error);
        assert!(failure.may_have_succeeded);
        assert!(failure.message.contains("didn't confirm"));
    }

    #[test]
    fn ambiguous_write_requires_reconcile() {
        let item = MailItemRef::message(ItemId::new("i1"));
        let mut report = WriteReport::default();
        record_write(
            &mut report,
            &item,
            Err(MailError::Transport("connection reset".to_owned())),
        );
        assert!(report.needs_reconcile);
        assert_eq!(report.updated, 0);
        assert!(matches!(
            &report.items[0].outcome,
            ItemWriteOutcome::Failed(failure) if failure.may_have_succeeded
        ));
    }

    #[test]
    fn definite_failure_does_not_require_reconcile() {
        let item = MailItemRef::message(ItemId::new("i1"));
        let mut report = WriteReport::default();
        record_write(
            &mut report,
            &item,
            Err(MailError::Ews {
                response_class: "Error".to_owned(),
                code: "ErrorItemNotFound".to_owned(),
                message: "gone".to_owned(),
                backoff_ms: None,
            }),
        );
        assert!(!report.needs_reconcile);
        assert!(report.has_failures());
    }

    #[test]
    fn not_found_is_user_ready_and_not_possibly_applied() {
        let error = MailError::Ews {
            response_class: "Error".to_owned(),
            code: "ErrorItemNotFound".to_owned(),
            message: "gone".to_owned(),
            backoff_ms: None,
        };
        let failure = WriteFailure::from(&error);
        assert!(!failure.may_have_succeeded);
        assert_eq!(failure.message, "The item is no longer available.");
        assert_eq!(failure.ews_code.as_deref(), Some("ErrorItemNotFound"));
    }
}
