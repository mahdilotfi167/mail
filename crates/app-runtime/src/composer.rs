//! Typed composer drafts from the desktop UI, with direct save/send execution.
//!
//! [`ComposerDraft`] mirrors `ComposerDraft` in
//! `apps/desktop/ui/src/api/types.ts` field-for-field. Execution goes through
//! the user-initiated writes in [`crate::writes`]: one EWS attempt, never a
//! retry. An unconfirmed write is not safe to repeat. Ordinary composer writes
//! reserve a local guard at the IPC boundary before dispatch to Exchange.
//!
//! Responses are composed locally, then staged with Exchange's native response
//! object on Send. Exchange generates the original quote and threading metadata;
//! the resulting draft is verified before it can be sent.
//!
//! Existing drafts are loaded immediately before an update or send so the write
//! uses a fresh `ChangeKey`. Subject, body and the complete To/Cc/Bcc lists are
//! updated in place; an empty list clears that recipient field on the server.

use std::fmt;

use mail_agent_ews::{
    ChangedItem, ComposeMessage, CreatedItem, EwsClient, ItemBody, ItemChange, ItemId, ItemKind,
    MailError, Mailbox, MessageResponseKind, NewMessage,
};
use serde::{Deserialize, Serialize};

use crate::writes::{UserMailbox, WriteFailure};

const MAX_DRAFT_ID_LEN: usize = 4096;
pub(crate) const UNRESOLVED_WRITE: &str = "A previous write to Exchange has not been resolved.";

/// A composer draft exactly as the desktop UI sends it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ComposerDraft {
    pub account_id: String,
    pub id: Option<String>,
    pub to: Vec<Contact>,
    pub cc: Vec<Contact>,
    pub bcc: Vec<Contact>,
    pub subject: String,
    pub body: String,
    pub attachments: Vec<Attachment>,
    pub reply_to: Option<String>,
    pub kind: Option<DraftKind>,
}

/// `Contact` from the UI.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Contact {
    pub id: Option<String>,
    pub name: String,
    pub email: String,
    pub title: Option<String>,
    pub company: Option<String>,
    pub external: Option<bool>,
    pub directory: Option<bool>,
}

/// `Attachment` from the UI. This is metadata only; it carries no bytes.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub mime: String,
    pub kind: AttachmentKind,
    /// The UI's `Attachment` always carries `inline`; it is accepted so an
    /// attachment reaches validation and gets a precise error instead of a
    /// generic "invalid command".
    #[serde(default)]
    pub inline: Option<bool>,
    #[serde(default)]
    pub content_id: Option<String>,
    pub dangerous: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AttachmentKind {
    File,
    Image,
    Calendar,
    Document,
    Archive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DraftKind {
    New,
    Reply,
    #[serde(rename = "reply-all")]
    ReplyAll,
    Forward,
}

impl ComposerDraft {
    /// Validation shared by save and send.
    ///
    /// Validate attachments, response target shapes, recipients and draft ids.
    /// It does not require a subject
    /// or recipient list, because the UI autosaves an otherwise empty new draft.
    pub fn validate(&self) -> Result<(), DraftError> {
        if self.account_id.trim().is_empty() {
            return Err(DraftError::AccountRequired);
        }
        if !self.attachments.is_empty() {
            return Err(DraftError::AttachmentsUnsupported);
        }
        self.response_target()?;
        for contact in self.recipients() {
            if !valid_email(&contact.email) {
                return Err(DraftError::InvalidRecipient);
            }
        }
        self.validated_id()?;
        Ok(())
    }

    /// Validation required before saving. Existing drafts are updated in place.
    pub fn validate_for_save(&self) -> Result<(), DraftError> {
        self.validate()?;
        if self.response_target()?.is_some() {
            return Err(DraftError::ResponseSaveUnsupported);
        }
        Ok(())
    }

    /// Validation required before sending.
    ///
    /// A saved draft (`id` present) is refreshed and updated in place before it
    /// is sent. New messages need a subject and at least one recipient,
    /// matching the composer's pre-send checks.
    pub fn validate_for_send(&self) -> Result<(), DraftError> {
        self.validate()?;
        if self.subject.trim().is_empty() {
            return Err(DraftError::SubjectRequired);
        }
        if self.to.is_empty() && self.cc.is_empty() && self.bcc.is_empty() {
            return Err(DraftError::RecipientsRequired);
        }
        Ok(())
    }

    pub fn validate_sender(&self, account_email: &str) -> Result<(), DraftError> {
        if self.kind == Some(DraftKind::ReplyAll)
            && (!valid_email(account_email)
                || self.recipients().any(|recipient| {
                    recipient
                        .email
                        .trim()
                        .eq_ignore_ascii_case(account_email.trim())
                }))
        {
            return Err(DraftError::ReplyAllIncludesSender);
        }
        Ok(())
    }

    /// Save a draft through [`UserMailbox`].
    ///
    /// Without `id` this is one `CreateItem(SaveOnly)` attempt. With `id` it
    /// loads the draft for a fresh `ChangeKey`, applies the supported fields in
    /// one `UpdateItem`, and returns the new key. It never retries.
    pub async fn save(&self, client: &mut EwsClient) -> Result<SavedDraft, DraftError> {
        self.validate_for_save()?;
        if let Some(id) = self.validated_id()? {
            let snapshot = self.load_existing(client, id).await?;
            return self
                .update_draft(client, &snapshot, true)
                .await
                .map(SavedDraft::from);
        }

        let created = UserMailbox::new(client)
            .save_draft(&self.new_message())
            .await
            .map_err(|error| DraftError::write(DraftWriteStage::Save, error))?;
        Ok(SavedDraft::from(created))
    }

    /// Send through [`UserMailbox`].
    ///
    /// A new message uses `CreateItem(SendAndSaveCopy)`. A native response
    /// creates a verified response draft first; an existing draft is updated
    /// in place. Each write is attempted at most once per user action.
    pub async fn send(&self, client: &mut EwsClient) -> Result<SentMessage, DraftError> {
        self.validate_for_send()?;
        if let Some((kind, original)) = self.response_target()? {
            return self.send_response(client, kind, original).await;
        }
        if let Some(id) = self.validated_id()? {
            let snapshot = self.load_existing(client, id).await?;
            let saved = self.update_draft(client, &snapshot, true).await?;
            return self.send_verified(client, saved).await;
        }

        let created = UserMailbox::new(client)
            .send_new(self.new_message())
            .await
            .map_err(|error| DraftError::write(DraftWriteStage::Send, error))?;
        Ok(created.map(SentMessage::from).unwrap_or(SentMessage {
            message_id: None,
            change_key: None,
        }))
    }

    fn validated_id(&self) -> Result<Option<&str>, DraftError> {
        let Some(id) = self.id.as_deref() else {
            return Ok(None);
        };
        if !valid_id(id) {
            return Err(DraftError::DraftIdInvalid);
        }
        Ok(Some(id))
    }

    fn response_target(&self) -> Result<Option<(MessageResponseKind, &str)>, DraftError> {
        let kind = match self.kind {
            Some(DraftKind::Reply) => MessageResponseKind::Reply,
            Some(DraftKind::ReplyAll) => MessageResponseKind::ReplyAll,
            Some(DraftKind::Forward) => MessageResponseKind::Forward,
            None | Some(DraftKind::New) if self.reply_to.is_none() => return Ok(None),
            _ => return Err(DraftError::ResponseTargetInvalid),
        };
        let original = self.reply_to.as_deref().filter(|id| valid_id(id));
        match (self.id.as_ref(), original) {
            (None, Some(original)) => Ok(Some((kind, original))),
            _ => Err(DraftError::ResponseTargetInvalid),
        }
    }

    async fn send_response(
        &self,
        client: &mut EwsClient,
        kind: MessageResponseKind,
        original: &str,
    ) -> Result<SentMessage, DraftError> {
        let source = client
            .get_compose_message(&ItemId::new(original))
            .await
            .map_err(|_| DraftError::ResponseSourceUnavailable)?;
        validate_response_source(&source, kind)?;
        // Only the user's new content is sent as NewBodyContent. Exchange
        // appends the original itself (including prior quoted history).
        let mut message = self.new_message();
        message.body = response_prefix(&self.body);
        let staged = client
            .save_message_response(&source.item.id, kind, &message)
            .await
            .map_err(|error| DraftError::write(DraftWriteStage::Save, error))?;
        // Even if CreateItem applied defaults, do not send them. Replace only
        // mismatched fields, never touch the generated quote, and verify again.
        self.finish_response(client, &staged, &source, kind)
            .await
            .map_err(|error| DraftError::Staged(Box::new(error)))
    }

    async fn finish_response(
        &self,
        client: &mut EwsClient,
        staged: &ItemId,
        original: &ComposeMessage,
        kind: MessageResponseKind,
    ) -> Result<SentMessage, DraftError> {
        let draft = self.load_existing(client, staged.as_str()).await?;
        if draft.item.id != *staged {
            return Err(DraftError::DraftRevisionChanged);
        }
        let revision = self.update_draft(client, &draft, false).await?;
        let verified = self.verify_draft(client, &revision).await?;
        verify_native_response(&verified, original)?;
        if kind == MessageResponseKind::Forward {
            require_attachment_free(&verified)?;
        }
        send_exact(client, &verified.item.id).await
    }

    async fn load_existing(
        &self,
        client: &mut EwsClient,
        id: &str,
    ) -> Result<ComposeMessage, DraftError> {
        let snapshot = client
            .get_compose_message(&ItemId::new(id))
            .await
            .map_err(DraftError::read)?;
        if !ordinary_message(&snapshot)
            || snapshot.is_draft != Some(true)
            || snapshot.is_submitted != Some(false)
        {
            return Err(DraftError::DraftNotMessage);
        }
        Ok(snapshot)
    }

    async fn update_draft(
        &self,
        client: &mut EwsClient,
        snapshot: &ComposeMessage,
        edit_body: bool,
    ) -> Result<ItemId, DraftError> {
        match self.draft_changes(snapshot, edit_body) {
            Some(change) => client
                .update_draft_at_revision(change)
                .await
                .map_err(|error| DraftError::write(DraftWriteStage::Update, error)),
            None => Ok(snapshot.item.id.clone()),
        }
    }

    fn draft_changes(&self, snapshot: &ComposeMessage, edit_body: bool) -> Option<ItemChange> {
        let item = &snapshot.item;
        let mut change = ItemChange::new(ItemKind::Message, item.id.clone());
        if item.subject.as_deref().unwrap_or_default() != self.subject {
            change.subject = Some(self.subject.clone());
        }
        if edit_body
            && item
                .body
                .as_ref()
                .map(|body| body.value.as_str())
                .unwrap_or_default()
                != self.body
        {
            change.body = Some(ItemBody::text(self.body.clone()));
        }
        if !recipients_match(&item.to, &self.to) {
            change.to = Some(self.to.iter().map(mailbox).collect());
        }
        if !recipients_match(&item.cc, &self.cc) {
            change.cc = Some(self.cc.iter().map(mailbox).collect());
        }
        if !recipients_match(&item.bcc, &self.bcc) {
            change.bcc = Some(self.bcc.iter().map(mailbox).collect());
        }
        (change.subject.is_some()
            || change.body.is_some()
            || change.to.is_some()
            || change.cc.is_some()
            || change.bcc.is_some())
        .then_some(change)
    }

    async fn verify_draft(
        &self,
        client: &mut EwsClient,
        revision: &ItemId,
    ) -> Result<ComposeMessage, DraftError> {
        let verified = self.load_existing(client, revision.as_str()).await?;
        self.check_verified(&verified, revision)?;
        Ok(verified)
    }

    fn check_verified(&self, draft: &ComposeMessage, revision: &ItemId) -> Result<(), DraftError> {
        if draft.item.id != *revision {
            return Err(DraftError::DraftRevisionChanged);
        }
        if self.draft_changes(draft, false).is_some() {
            return Err(DraftError::DraftFieldsUnconfirmed);
        }
        Ok(())
    }

    async fn send_verified(
        &self,
        client: &mut EwsClient,
        revision: ItemId,
    ) -> Result<SentMessage, DraftError> {
        self.verify_draft(client, &revision).await?;
        send_exact(client, &revision).await
    }

    fn recipients(&self) -> impl Iterator<Item = &Contact> {
        self.to.iter().chain(&self.cc).chain(&self.bcc)
    }

    fn new_message(&self) -> NewMessage {
        let mut message = NewMessage::new(self.subject.clone(), ItemBody::text(self.body.clone()));
        message.to = self.to.iter().map(mailbox).collect();
        message.cc = self.cc.iter().map(mailbox).collect();
        message.bcc = self.bcc.iter().map(mailbox).collect();
        message
    }

    pub(crate) fn write_target(&self) -> String {
        if let Some(id) = &self.id {
            return format!("draft:{id}");
        }
        // A newly composed message has no Exchange ID. Match identical content
        // without storing any draft text or contact names in the write guard.
        let addresses = |contacts: &[Contact]| {
            let mut list: Vec<_> = contacts
                .iter()
                .map(|contact| normalize_email(&contact.email))
                .collect();
            list.sort();
            list
        };
        let identity = serde_json::json!([
            self.subject,
            self.body.replace("\r\n", "\n"),
            addresses(&self.to),
            addresses(&self.cc),
            addresses(&self.bcc),
        ]);
        format!(
            "new:v1:{}",
            agent_api::sha256_hex(identity.to_string().as_bytes())
        )
    }
}

async fn send_exact(client: &mut EwsClient, draft: &ItemId) -> Result<SentMessage, DraftError> {
    UserMailbox::new(client)
        .send_draft(draft)
        .await
        .map_err(|error| DraftError::write(DraftWriteStage::Send, error))?;
    Ok(SentMessage {
        message_id: Some(draft.id.clone()),
        change_key: None,
    })
}

pub(crate) fn validate_response_source(
    source: &ComposeMessage,
    kind: MessageResponseKind,
) -> Result<(), DraftError> {
    if !ordinary_message(source)
        || source.is_draft != Some(false)
        || source.is_submitted != Some(false)
    {
        return Err(DraftError::ResponseSourceUnavailable);
    }
    // The native quote is generated by Exchange. Until we can establish what
    // it includes for a sender's own copy, do not respond to a copy with Bcc.
    if !source.item.bcc.is_empty() {
        return Err(DraftError::ResponseSourceHasBcc);
    }
    if kind == MessageResponseKind::Forward {
        require_attachment_free(source)?;
    }
    if !source.has_thread_reference() {
        return Err(DraftError::ResponseThreadUnconfirmed);
    }
    Ok(())
}

fn verify_native_response(
    draft: &ComposeMessage,
    original: &ComposeMessage,
) -> Result<(), DraftError> {
    if !draft.responds_to(original) {
        return Err(DraftError::ResponseThreadUnconfirmed);
    }
    // Both messages were read as text. Ignore conversion/wrapping whitespace
    // and conventional plaintext quote markers, but never accept just the
    // user's new draft text in lieu of a quote.
    let text = |message: &ComposeMessage| {
        message
            .item
            .body
            .as_ref()
            .map(|body| quote_text(&body.value))
            .unwrap_or_default()
    };
    let original_text = text(original);
    if !original_text.is_empty() && !text(draft).contains(&original_text) {
        return Err(DraftError::ResponseQuoteUnconfirmed);
    }
    Ok(())
}

fn quote_text(text: &str) -> String {
    text.lines()
        .flat_map(|line| line.trim_start().trim_start_matches('>').split_whitespace())
        .collect::<Vec<_>>()
        .join(" ")
}

fn ordinary_message(message: &ComposeMessage) -> bool {
    message.item.kind == ItemKind::Message
        && message
            .item
            .item_class
            .as_deref()
            .is_some_and(|class| class.eq_ignore_ascii_case("IPM.Note"))
        && message.item.meeting.is_none()
}

fn require_attachment_free(message: &ComposeMessage) -> Result<(), DraftError> {
    if message.item.has_attachments != Some(false) || !message.item.attachments.is_empty() {
        return Err(DraftError::ForwardAttachmentsUnsupported);
    }
    Ok(())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_DRAFT_ID_LEN
        && !id
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
}

fn response_prefix(text: &str) -> ItemBody {
    // NewBodyContent in HTML doesn't convert the original to plain text. The
    // editor is plain text: escape every user character before adding breaks.
    let escaped = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    ItemBody::html(escaped.replace("\r\n", "\n").replace(['\r', '\n'], "<br>"))
}

/// The confirmed result of saving a draft (new or updated).
///
/// The IPC layer adds `savedAt`; it is not a mail-core concern.
#[derive(Debug, Clone)]
pub struct SavedDraft {
    pub draft_id: String,
    pub change_key: Option<String>,
}

impl From<CreatedItem> for SavedDraft {
    fn from(created: CreatedItem) -> Self {
        Self {
            draft_id: created.id.id,
            change_key: created.change_key.map(|key| key.0),
        }
    }
}

impl From<ChangedItem> for SavedDraft {
    fn from(changed: ChangedItem) -> Self {
        Self {
            draft_id: changed.id.id,
            change_key: changed.change_key.map(|key| key.0),
        }
    }
}

impl From<ItemId> for SavedDraft {
    fn from(id: ItemId) -> Self {
        Self {
            draft_id: id.id,
            change_key: id.change_key.map(|key| key.0),
        }
    }
}

/// The confirmed result of sending a message.
///
/// The IPC layer adds its undo token and undo seconds. `message_id` is `None`
/// when Exchange confirmed the send without returning an item id, which is the
/// normal answer for a message sent in one `CreateItem`.
#[derive(Debug, Clone)]
pub struct SentMessage {
    pub message_id: Option<String>,
    pub change_key: Option<String>,
}

/// A lost or invalid IPC reply is also unknown to the caller. Only a tagged
/// confirmation may close the editor; only rejection permits trying again.
#[derive(Debug, Serialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub(crate) enum SendOutcome {
    Confirmed {
        message_id: Option<String>,
        undo_seconds: u32,
        needs_reconcile: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        receipt: Option<String>,
    },
    Rejected {
        error: String,
    },
    Unknown {
        error: String,
    },
    /// No send occurred, but an already staged response or a local safety
    /// interlock prevents a repeat.
    Blocked {
        error: String,
    },
}

impl SendOutcome {
    pub(crate) fn rejected(error: impl ToString) -> Self {
        Self::Rejected {
            error: error.to_string(),
        }
    }

    pub(crate) fn from_draft_error(error: DraftError) -> Self {
        if error.may_have_succeeded() {
            Self::Unknown {
                error: error.to_string(),
            }
        } else if error.requires_response_recovery() {
            Self::Blocked {
                error: error.to_string(),
            }
        } else {
            Self::rejected(error)
        }
    }
}

impl From<CreatedItem> for SentMessage {
    fn from(created: CreatedItem) -> Self {
        Self {
            message_id: Some(created.id.id),
            change_key: created.change_key.map(|key| key.0),
        }
    }
}

/// The EWS step a write failure belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftWriteStage {
    Save,
    Update,
    Send,
}

/// A validation, read or write failure for a composer action.
#[derive(Debug, Clone)]
pub enum DraftError {
    AccountRequired,
    AttachmentsUnsupported,
    ResponseTargetInvalid,
    ResponseSaveUnsupported,
    ResponseSourceUnavailable,
    ResponseSourceHasBcc,
    ResponseThreadUnconfirmed,
    ResponseQuoteUnconfirmed,
    ReplyAllIncludesSender,
    ForwardAttachmentsUnsupported,
    RecipientsRequired,
    SubjectRequired,
    InvalidRecipient,
    DraftIdInvalid,
    DraftNotMessage,
    DraftRevisionChanged,
    DraftFieldsUnconfirmed,
    /// A native response draft already exists. The composer must not recreate it.
    Staged(Box<DraftError>),
    /// Loading the draft failed before any write was attempted.
    Read(WriteFailure),
    /// The server definitively rejected the write; nothing may have applied.
    Rejected {
        stage: DraftWriteStage,
        failure: WriteFailure,
    },
    /// The write may have applied. Do not retry; reconcile through sync.
    Ambiguous {
        stage: DraftWriteStage,
        failure: WriteFailure,
    },
}

impl DraftError {
    fn write(stage: DraftWriteStage, error: MailError) -> Self {
        let mut failure = WriteFailure::from(&error);
        failure.may_have_succeeded |= matches!(
            error,
            MailError::NotUtf8
                | MailError::Xml(_)
                | MailError::Missing(_)
                | MailError::InvalidResponse(_)
                | MailError::SoapFault { .. }
        ) || matches!(error, MailError::HttpStatus { status, .. } if !matches!(status, 401 | 403 | 440)
        ) || matches!(&error, MailError::Ews { response_class, code, .. }
            if response_class != "Error" || matches!(code.as_str(),
                "UnknownError" | "NoError" | "ErrorInternalServerError" | "ErrorPartialCompletion"));
        if failure.may_have_succeeded {
            failure.message = match stage {
                DraftWriteStage::Save => "Exchange didn't confirm the draft save. Nothing was sent. Check Drafts in Outlook before trying again.",
                DraftWriteStage::Update => "Exchange didn't confirm the draft update. Nothing was sent. Check Drafts in Outlook before trying again.",
                DraftWriteStage::Send => "Exchange didn't confirm the send. Check Sent Items in Outlook before trying again.",
            }.into();
            Self::Ambiguous { stage, failure }
        } else {
            Self::Rejected { stage, failure }
        }
    }

    fn read(error: mail_agent_ews::MailError) -> Self {
        let mut failure = WriteFailure::from(&error);
        failure.message = "The draft couldn't be loaded. Synchronize and try again.".to_owned();
        failure.may_have_succeeded = false;
        Self::Read(failure)
    }

    /// True when a save/update/send may have applied before the error was seen.
    /// Never retry such an action automatically; reconcile through sync.
    pub fn may_have_succeeded(&self) -> bool {
        match self {
            Self::Staged(error) => error.may_have_succeeded(),
            _ => matches!(self, Self::Ambiguous { .. }),
        }
    }

    /// The write step that failed, if this is a write error rather than a
    /// validation or read error.
    pub fn stage(&self) -> Option<DraftWriteStage> {
        match self {
            Self::Rejected { stage, .. } | Self::Ambiguous { stage, .. } => Some(*stage),
            Self::Staged(error) => error.stage(),
            _ => None,
        }
    }

    /// EWS response code for audit/logging only. Do not send it to the UI.
    pub fn ews_code(&self) -> Option<&str> {
        match self {
            Self::Read(failure)
            | Self::Rejected { failure, .. }
            | Self::Ambiguous { failure, .. } => failure.ews_code.as_deref(),
            Self::Staged(error) => error.ews_code(),
            _ => None,
        }
    }

    pub fn requires_response_recovery(&self) -> bool {
        matches!(
            self,
            Self::Staged(_)
                | Self::Ambiguous {
                    stage: DraftWriteStage::Save,
                    ..
                }
        )
    }
}

impl fmt::Display for DraftError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AccountRequired => formatter.write_str("The account is missing."),
            Self::AttachmentsUnsupported => {
                formatter.write_str("Attachments aren't supported yet. Remove them and try again.")
            }
            Self::ResponseTargetInvalid => formatter.write_str("Select a valid original message for the reply or forward."),
            Self::ResponseSaveUnsupported => formatter.write_str("Replies and forwards are not saved before Send."),
            Self::ResponseSourceUnavailable => formatter.write_str("This item could not be verified as a message you can reply to or forward. Refresh and try again."),
            Self::ResponseSourceHasBcc => formatter.write_str("Replying to or forwarding this copy could reveal its Bcc recipients. Nothing was sent."),
            Self::ResponseThreadUnconfirmed => formatter.write_str("Exchange did not confirm a thread link to the original. Nothing was sent."),
            Self::ResponseQuoteUnconfirmed => formatter.write_str("The staged response did not contain the original message text. Nothing was sent."),
            Self::ReplyAllIncludesSender => formatter.write_str("Reply all cannot include the account sending this message."),
            Self::ForwardAttachmentsUnsupported => formatter.write_str("Forwarding messages with attachments isn't supported yet."),
            Self::RecipientsRequired => formatter.write_str("Add at least one recipient."),
            Self::SubjectRequired => formatter.write_str("The subject is empty."),
            Self::InvalidRecipient => {
                formatter.write_str("One of the recipient addresses isn't valid.")
            }
            Self::DraftIdInvalid => formatter.write_str("The draft ID isn't valid."),
            Self::DraftNotMessage => {
                formatter.write_str("The selected item isn't a message draft.")
            }
            Self::DraftRevisionChanged => formatter.write_str("The draft changed on the server. Nothing was sent. Refresh and reopen the draft."),
            Self::DraftFieldsUnconfirmed => formatter.write_str("Exchange returned a different subject or recipient list. Nothing was sent."),
            Self::Staged(error) => {
                write!(formatter, "{error} A response draft was created. In Outlook, check Sent Items first, then verify the exact draft, quote and recipients before deciding what to do.")?;
                if matches!(error.as_ref(), Self::ResponseThreadUnconfirmed | Self::ResponseQuoteUnconfirmed) {
                    formatter.write_str(" Do not send the staged draft as a response.")?;
                }
                Ok(())
            }
            Self::Read(failure)
            | Self::Rejected { failure, .. }
            | Self::Ambiguous { failure, .. } => formatter.write_str(&failure.message),
        }
    }
}

impl std::error::Error for DraftError {}

fn valid_email(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty()
        || value.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | ',' | ';' | ':' | '"')
        })
    {
        return false;
    }
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    !local.is_empty() && !domain.is_empty() && !domain.contains('@')
}

fn recipients_match(mailboxes: &[Mailbox], contacts: &[Contact]) -> bool {
    if mailboxes.iter().any(|mailbox| {
        mailbox
            .address
            .as_deref()
            .is_none_or(|address| !valid_email(address))
            || mailbox
                .routing_type
                .as_deref()
                .is_some_and(|kind| !kind.eq_ignore_ascii_case("SMTP"))
    }) {
        return false;
    }
    let mut current: Vec<String> = mailboxes
        .iter()
        .map(|mailbox| normalize_email(mailbox.address.as_deref().unwrap_or_default()))
        .collect();
    let mut wanted: Vec<String> = contacts
        .iter()
        .map(|contact| normalize_email(&contact.email))
        .collect();
    current.sort();
    wanted.sort();
    current == wanted
}

fn normalize_email(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

fn mailbox(contact: &Contact) -> Mailbox {
    let email = contact.email.trim();
    if contact.name.trim().is_empty() {
        Mailbox::new(email)
    } else {
        Mailbox::named(contact.name.trim(), email)
    }
}

#[cfg(test)]
mod tests {
    use mail_agent_ews::{Auth, EwsClientConfig, ProxyMode};
    use mock_exchange::{MockConfig, MockServer};
    use serde_json::{Value, json};

    use super::*;

    fn contact(email: &str) -> Value {
        json!({ "name": "", "email": email })
    }

    fn draft() -> Value {
        json!({
            "accountId": "acc-1",
            "to": [contact("a@example.com")],
            "cc": [],
            "bcc": [],
            "subject": "Hello",
            "body": "Body",
            "attachments": []
        })
    }

    fn parse(value: Value) -> Result<ComposerDraft, serde_json::Error> {
        serde_json::from_value(value)
    }

    async fn mock_client() -> (MockServer, EwsClient) {
        let server = MockServer::start(MockConfig::basic("mock", "mock"))
            .await
            .expect("start mock");
        let client = EwsClient::new(EwsClientConfig {
            endpoint: server.endpoint().clone(),
            auth: Auth::basic("mock", "mock"),
            proxy: ProxyMode::None,
            ..EwsClientConfig::default()
        })
        .expect("client");
        (server, client)
    }

    #[test]
    fn deserializes_the_ui_shape() {
        let mut value = draft();
        value["id"] = json!("draft-1");
        value["replyTo"] = json!("message-1");
        value["kind"] = json!("new");
        value["cc"] = json!([{
            "id": "contact-1",
            "name": "Sara",
            "email": "sara@example.com",
            "title": "Manager",
            "company": "Example",
            "external": true,
            "directory": false
        }]);
        let parsed = parse(value).unwrap();
        assert_eq!(parsed.account_id, "acc-1");
        assert_eq!(parsed.id.as_deref(), Some("draft-1"));
        assert_eq!(parsed.cc[0].name, "Sara");
        assert_eq!(parsed.cc[0].company.as_deref(), Some("Example"));
        assert_eq!(parsed.kind, Some(DraftKind::New));
    }

    #[test]
    fn rejects_unknown_fields() {
        let mut value = draft();
        value["unexpected"] = json!(true);
        assert!(parse(value).is_err());
    }

    #[test]
    fn rejects_attachments_explicitly() {
        let mut value = draft();
        value["attachments"] = json!([{
            "id": "att-1",
            "name": "a.pdf",
            "size": 12,
            "mime": "application/pdf",
            "kind": "document"
        }]);
        let parsed = parse(value).unwrap();
        assert!(matches!(
            parsed.validate_for_send(),
            Err(DraftError::AttachmentsUnsupported)
        ));
    }

    fn fixture(name: &str) -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/ui-contract")
            .join(name);
        serde_json::from_str(&std::fs::read_to_string(path).expect("fixture")).expect("json")
    }

    /// The fixtures are the exact drafts the composer UI sends (see
    /// `apps/desktop/ui/tests/composer-contract.test.tsx`, which asserts the
    /// UI produces them). Every UI field must be accepted by the parser.
    #[test]
    fn ui_drafts_deserialize_without_unknown_field_errors() {
        for name in [
            "send-plain.json",
            "send-cc-bcc.json",
            "send-with-attachment.json",
            "reply-ui-shape.json",
            "forward-ui-shape.json",
        ] {
            parse(fixture(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
        }
    }

    #[test]
    fn ui_plain_drafts_validate_for_send() {
        for name in ["send-plain.json", "send-cc-bcc.json"] {
            let parsed = parse(fixture(name)).unwrap();
            assert!(parsed.validate_for_send().is_ok(), "{name}");
            assert!(parsed.validate_for_save().is_ok(), "{name}");
        }
    }

    #[test]
    fn ui_attachment_and_reply_drafts_get_precise_errors() {
        assert!(matches!(
            parse(fixture("send-with-attachment.json"))
                .unwrap()
                .validate_for_send(),
            Err(DraftError::AttachmentsUnsupported)
        ));
        assert!(matches!(
            parse(fixture("reply-ui-shape.json"))
                .unwrap()
                .validate_for_save(),
            Err(DraftError::ResponseSaveUnsupported)
        ));
        assert!(matches!(
            parse(fixture("forward-ui-shape.json"))
                .unwrap()
                .validate_for_send(),
            Err(DraftError::AttachmentsUnsupported)
        ));
    }

    #[tokio::test]
    async fn ui_plain_drafts_send_to_the_synthetic_recipients() {
        let (server, mut client) = mock_client().await;
        let before = server.exchange().write_attempts();
        let sent = parse(fixture("send-cc-bcc.json"))
            .unwrap()
            .send(&mut client)
            .await
            .unwrap();
        assert_eq!(server.exchange().write_attempts(), before + 1);
        let snapshot = {
            let mut writer = UserMailbox::new(&mut client);
            writer
                .draft_snapshot(&ItemId::new(sent.message_id.as_deref().unwrap()))
                .await
                .unwrap()
        };
        assert_eq!(snapshot.subject, "Contract cc and bcc send");
        assert_eq!(snapshot.body, "سلام، body");
        assert_eq!(
            snapshot.to[0].address.as_deref(),
            Some("recipient.one@example.test")
        );
        assert_eq!(
            snapshot.cc[0].address.as_deref(),
            Some("recipient.two@example.test")
        );
        assert_eq!(
            snapshot.bcc[0].address.as_deref(),
            Some("recipient.three@example.test")
        );
    }

    /// W7: Exchange confirms a send with success and no item id. That is a
    /// delivered message, not a failure, and it must be sent exactly once.
    #[tokio::test]
    async fn a_confirmed_send_without_an_item_id_is_success_and_is_sent_once() {
        let (server, mut client) = mock_client().await;
        server.exchange().send_omits_item_id(true);
        let sent_before = server.exchange().item_count("sentitems");
        let before = server.exchange().write_attempts();

        let sent = parse(fixture("send-plain.json"))
            .unwrap()
            .send(&mut client)
            .await
            .expect("a confirmed send is not an error");

        assert_eq!(sent.message_id, None, "Exchange returned no id");
        assert_eq!(server.exchange().write_attempts(), before + 1, "one write");
        assert_eq!(
            server.exchange().item_count("sentitems"),
            sent_before + 1,
            "the message was delivered once"
        );
    }

    /// W7: a failure that did not come from a confirmed response still reads as
    /// "may have been sent" so the app never invites a blind resend.
    #[tokio::test]
    async fn an_unconfirmed_send_stays_ambiguous_and_is_not_repeated() {
        let (server, mut client) = mock_client().await;
        server.exchange().fail_next_writes(1);
        let before = server.exchange().write_attempts();

        let error = parse(fixture("send-plain.json"))
            .unwrap()
            .send(&mut client)
            .await
            .unwrap_err();

        assert!(error.may_have_succeeded());
        assert_eq!(error.stage(), Some(DraftWriteStage::Send));
        assert_eq!(server.exchange().write_attempts(), before + 1, "no retry");
    }

    #[test]
    fn response_target_and_saved_id_are_distinct_and_never_interchangeable() {
        let mut reply = draft();
        reply["replyTo"] = json!("message-1");
        assert!(matches!(
            parse(reply.clone()).unwrap().validate_for_send(),
            Err(DraftError::ResponseTargetInvalid)
        ));
        for (ui, kind) in [
            ("reply", MessageResponseKind::Reply),
            ("reply-all", MessageResponseKind::ReplyAll),
            ("forward", MessageResponseKind::Forward),
        ] {
            reply["kind"] = json!(ui);
            let parsed = parse(reply.clone()).unwrap();
            assert_eq!(parsed.response_target().unwrap(), Some((kind, "message-1")));
            assert!(parsed.validate_for_send().is_ok());
            assert!(matches!(
                parsed.validate_for_save(),
                Err(DraftError::ResponseSaveUnsupported)
            ));
        }
        for id in [
            json!(null),
            json!(""),
            json!("message 1"),
            json!("message\n1"),
        ] {
            reply["replyTo"] = id;
            assert!(matches!(
                parse(reply.clone()).unwrap().validate_for_send(),
                Err(DraftError::ResponseTargetInvalid)
            ));
        }
        reply["replyTo"] = json!("message-1");
        reply["id"] = json!("draft-1");
        assert!(matches!(
            parse(reply).unwrap().validate_for_send(),
            Err(DraftError::ResponseTargetInvalid)
        ));
    }

    #[test]
    fn reply_all_refuses_the_active_smtp_account_without_silently_editing_the_list() {
        let mut reply = draft();
        reply["kind"] = json!("reply-all");
        reply["replyTo"] = json!("message-1");
        let parsed = parse(reply).unwrap();
        assert!(parsed.validate_sender("owner@example.com").is_ok());
        assert!(matches!(
            parsed.validate_sender(" A@EXAMPLE.COM "),
            Err(DraftError::ReplyAllIncludesSender)
        ));
        assert_eq!(parsed.to[0].email, "a@example.com");
    }

    fn compose_message() -> ComposeMessage {
        let xml = r#"<Message><ItemId Id="source-1" ChangeKey="rev-1"/><ItemClass>IPM.Note</ItemClass><HasAttachments>false</HasAttachments><Subject>Hello</Subject><Body BodyType="Text">original quote</Body><ToRecipients><Mailbox><EmailAddress>a@example.com</EmailAddress></Mailbox></ToRecipients></Message>"#;
        let parsed = mail_agent_ews::xml::parse_response(xml.as_bytes(), 8192).unwrap();
        ComposeMessage {
            item: mail_agent_ews::response::parse_item(&parsed.root).unwrap(),
            is_draft: Some(false),
            is_submitted: Some(false),
            conversation_index: None,
            internet_message_id: Some("<original@example.test>".into()),
            in_reply_to: None,
        }
    }

    #[test]
    fn response_sources_reject_drafts_submitted_mail_nonmail_bcc_and_forward_attachments() {
        let mut source = compose_message();
        for kind in [
            MessageResponseKind::Reply,
            MessageResponseKind::ReplyAll,
            MessageResponseKind::Forward,
        ] {
            assert!(validate_response_source(&source, kind).is_ok());
        }
        source.is_draft = Some(true);
        assert!(matches!(
            validate_response_source(&source, MessageResponseKind::Reply),
            Err(DraftError::ResponseSourceUnavailable)
        ));
        source.is_draft = Some(false);
        source.is_submitted = Some(true);
        assert!(validate_response_source(&source, MessageResponseKind::Reply).is_err());
        source.is_submitted = None;
        assert!(validate_response_source(&source, MessageResponseKind::Reply).is_err());
        source.is_submitted = Some(false);
        source.item.kind = ItemKind::CalendarItem;
        assert!(validate_response_source(&source, MessageResponseKind::Forward).is_err());
        source.item.kind = ItemKind::Message;
        source.item.bcc.push(Mailbox::new("hidden@example.com"));
        assert!(matches!(
            validate_response_source(&source, MessageResponseKind::ReplyAll),
            Err(DraftError::ResponseSourceHasBcc)
        ));
        source.item.bcc.clear();
        for value in [Some(true), None] {
            source.item.has_attachments = value;
            assert!(matches!(
                validate_response_source(&source, MessageResponseKind::Forward),
                Err(DraftError::ForwardAttachmentsUnsupported)
            ));
        }
    }

    #[test]
    fn response_preserves_server_quote_but_refuses_a_mismatched_recipient_role_or_revision() {
        let draft = parse(draft()).unwrap();
        let mut staged = compose_message();
        staged.is_draft = Some(true);
        let revision = staged.item.id.clone();
        assert!(draft.draft_changes(&staged, false).is_none());
        assert!(draft.check_verified(&staged, &revision).is_ok());

        staged.item.bcc = vec![Mailbox::new("unexpected@example.com")];
        let changes = draft.draft_changes(&staged, false).unwrap();
        assert_eq!(changes.bcc, Some(Vec::new()));
        assert!(changes.body.is_none(), "do not erase the native quote");
        assert!(matches!(
            draft.check_verified(&staged, &revision),
            Err(DraftError::DraftFieldsUnconfirmed)
        ));

        staged.item.bcc.clear();
        staged.item.cc = std::mem::take(&mut staged.item.to);
        assert!(matches!(
            draft.check_verified(&staged, &revision),
            Err(DraftError::DraftFieldsUnconfirmed)
        ));
        assert!(matches!(
            draft.check_verified(&staged, &ItemId::with_change_key(revision.id, "other")),
            Err(DraftError::DraftRevisionChanged)
        ));
    }

    #[test]
    fn response_requires_native_thread_evidence_and_does_not_send_an_empty_quote_body() {
        let mut original = compose_message();
        let mut staged = original.clone();
        staged.item.id = ItemId::with_change_key("draft", "v1");
        assert!(matches!(
            verify_native_response(&staged, &original),
            Err(DraftError::ResponseThreadUnconfirmed)
        ));
        staged.in_reply_to.clone_from(&original.internet_message_id);
        assert!(verify_native_response(&staged, &original).is_ok());
        staged.item.body = Some(ItemBody::text("new body but no quote"));
        assert!(matches!(
            verify_native_response(&staged, &original),
            Err(DraftError::ResponseQuoteUnconfirmed)
        ));
        staged.item.body = Some(ItemBody::text("New body\n\n> original\n> quote"));
        assert!(verify_native_response(&staged, &original).is_ok());

        let parent = vec![1; 22];
        original.conversation_index = Some(parent.clone());
        original.internet_message_id = None;
        let mut child = parent;
        child.extend([0; 5]);
        staged.conversation_index = Some(child.clone());
        assert!(staged.responds_to(&original));
        child[1] = 2;
        staged.conversation_index = Some(child);
        assert!(!staged.responds_to(&original));
        original.conversation_index = None;
        assert!(matches!(
            validate_response_source(&original, MessageResponseKind::Reply),
            Err(DraftError::ResponseThreadUnconfirmed)
        ));
    }

    #[test]
    fn response_prefix_is_plain_user_input_with_safe_html_line_breaks() {
        assert_eq!(
            response_prefix("سلام & <b>\r\nnext").value,
            "سلام &amp; &lt;b&gt;<br>next"
        );
    }

    #[test]
    fn response_requires_manual_recovery_after_any_staged_failure_or_ambiguous_creation() {
        let lost_ack = DraftError::write(DraftWriteStage::Save, MailError::Missing("ItemId"));
        assert!(lost_ack.requires_response_recovery());
        assert!(lost_ack.to_string().contains("Nothing was sent"));
        let refused = DraftError::Staged(Box::new(DraftError::DraftFieldsUnconfirmed));
        assert!(refused.requires_response_recovery());
        assert!(refused.to_string().contains("exact draft"));
        let unavailable = DraftError::ResponseSourceUnavailable;
        assert!(!unavailable.requires_response_recovery());
    }

    #[test]
    fn send_outcome_wire_contract_distinguishes_the_write_status() {
        let rejected = DraftError::write(
            DraftWriteStage::Send,
            MailError::Ews {
                code: "ErrorInvalidRecipients".into(),
                response_class: "Error".into(),
                message: "any locale".into(),
                backoff_ms: None,
            },
        );
        let wire = |error| serde_json::to_value(SendOutcome::from_draft_error(error)).unwrap();
        assert_eq!(wire(rejected)["status"], "rejected");
        for stage in [
            DraftWriteStage::Save,
            DraftWriteStage::Update,
            DraftWriteStage::Send,
        ] {
            for error in [
                MailError::Missing("ResponseMessages"),
                MailError::Transport("timeout".into()),
                MailError::HttpStatus {
                    status: 502,
                    message: "gateway".into(),
                },
            ] {
                assert_eq!(wire(DraftError::write(stage, error))["status"], "unknown");
            }
        }
        assert_eq!(
            wire(DraftError::Staged(Box::new(
                DraftError::DraftFieldsUnconfirmed
            )))["status"],
            "blocked"
        );
        assert_eq!(
            serde_json::to_value(SendOutcome::Confirmed {
                message_id: None,
                receipt: Some("opaque".into()),
                undo_seconds: 0,
                needs_reconcile: true,
            })
            .unwrap(),
            json!({"status":"confirmed", "messageId":null, "receipt":"opaque", "undoSeconds":0, "needsReconcile":true})
        );
    }

    #[test]
    fn ordinary_write_guards_match_saved_ids_or_an_exact_new_message() {
        let first = parse(draft()).unwrap();
        let mut edited = first.clone();
        edited.to[0].email = "A@EXAMPLE.COM".into();
        edited.to[0].name = "Different display name".into();
        assert_eq!(first.write_target(), edited.write_target());
        edited.body.push_str(" edited");
        assert_ne!(first.write_target(), edited.write_target());
        edited.id = Some("saved-1".into());
        let target = edited.write_target();
        edited.subject.clear();
        assert_eq!(target, edited.write_target());
    }

    #[test]
    fn save_accepts_a_valid_existing_draft_id() {
        let mut value = draft();
        value["id"] = json!("draft-1");
        let parsed = parse(value).unwrap();
        assert!(parsed.validate_for_save().is_ok());
    }

    #[test]
    fn rejects_invalid_draft_ids() {
        for id in ["", " draft-1", "draft-1 ", "draft\n1"] {
            let mut value = draft();
            value["id"] = json!(id);
            let parsed = parse(value).unwrap();
            assert!(matches!(
                parsed.validate_for_save(),
                Err(DraftError::DraftIdInvalid)
            ));
        }
    }

    #[test]
    fn recipient_matching_ignores_order_and_case() {
        let mailbox_list = vec![
            Mailbox::named("Sara", "SARA@example.com"),
            Mailbox::new("a@example.com"),
        ];
        let contacts = vec![
            Contact {
                id: None,
                name: String::new(),
                email: "a@example.com".to_owned(),
                title: None,
                company: None,
                external: None,
                directory: None,
            },
            Contact {
                id: None,
                name: "Sara".to_owned(),
                email: "sara@example.com".to_owned(),
                title: None,
                company: None,
                external: None,
                directory: None,
            },
        ];
        assert!(recipients_match(&mailbox_list, &contacts));
        assert!(!recipients_match(&mailbox_list, &contacts[..1]));
    }

    #[test]
    fn send_requires_subject_and_recipient() {
        let mut no_subject = draft();
        no_subject["subject"] = json!("   ");
        assert!(matches!(
            parse(no_subject).unwrap().validate_for_send(),
            Err(DraftError::SubjectRequired)
        ));

        let mut no_recipients = draft();
        no_recipients["to"] = json!([]);
        assert!(matches!(
            parse(no_recipients).unwrap().validate_for_send(),
            Err(DraftError::RecipientsRequired)
        ));
    }

    #[test]
    fn rejects_malformed_recipient_addresses() {
        let mut value = draft();
        value["to"] = json!([contact("not-an-address")]);
        assert!(matches!(
            parse(value).unwrap().validate_for_send(),
            Err(DraftError::InvalidRecipient)
        ));
    }

    #[test]
    fn a_complete_new_draft_passes_both_validators() {
        let parsed = parse(draft()).unwrap();
        assert!(parsed.validate_for_save().is_ok());
        assert!(parsed.validate_for_send().is_ok());
    }

    #[tokio::test]
    async fn existing_draft_updates_recipients_and_sends_against_mock() {
        let (_server, mut client) = mock_client().await;
        let saved = parse(draft()).unwrap().save(&mut client).await.unwrap();
        let draft_id = saved.draft_id.clone();
        let first_key = saved.change_key.expect("new draft key");

        let mut changed = draft();
        changed["id"] = json!(draft_id.clone());
        changed["to"] = json!([contact("bob@example.com")]);
        changed["cc"] = json!([contact("carol@example.com")]);
        changed["subject"] = json!("Updated subject");
        changed["body"] = json!("Updated body");
        let saved = parse(changed).unwrap().save(&mut client).await.unwrap();
        assert_eq!(saved.draft_id, draft_id);
        assert_ne!(saved.change_key.as_deref(), Some(first_key.as_str()));

        let snapshot = {
            let mut writer = UserMailbox::new(&mut client);
            writer
                .draft_snapshot(&ItemId::new(&draft_id))
                .await
                .unwrap()
        };
        assert_eq!(snapshot.subject, "Updated subject");
        assert_eq!(snapshot.body, "Updated body");
        assert_eq!(snapshot.to[0].address.as_deref(), Some("bob@example.com"));
        assert_eq!(snapshot.cc[0].address.as_deref(), Some("carol@example.com"));
        assert!(snapshot.bcc.is_empty());

        let mut cleared = draft();
        cleared["id"] = json!(draft_id.clone());
        cleared["to"] = json!([]);
        cleared["cc"] = json!([]);
        cleared["subject"] = json!("Updated subject");
        cleared["body"] = json!("Updated body");
        parse(cleared).unwrap().save(&mut client).await.unwrap();
        let snapshot = {
            let mut writer = UserMailbox::new(&mut client);
            writer
                .draft_snapshot(&ItemId::new(&draft_id))
                .await
                .unwrap()
        };
        assert!(snapshot.to.is_empty());
        assert!(snapshot.cc.is_empty());
        assert!(snapshot.bcc.is_empty());

        let mut sending = draft();
        sending["id"] = json!(draft_id.clone());
        sending["to"] = json!([contact("bob@example.com")]);
        sending["subject"] = json!("Send this draft");
        sending["body"] = json!("Send body");
        let sent = parse(sending).unwrap().send(&mut client).await.unwrap();
        assert_eq!(sent.message_id.as_deref(), Some(draft_id.as_str()));

        let snapshot = {
            let mut writer = UserMailbox::new(&mut client);
            writer
                .draft_snapshot(&ItemId::new(&draft_id))
                .await
                .unwrap()
        };
        assert_eq!(snapshot.to[0].address.as_deref(), Some("bob@example.com"));
    }

    #[tokio::test]
    async fn ambiguous_existing_draft_update_is_explicit_and_not_retried() {
        let (server, mut client) = mock_client().await;
        let saved = parse(draft()).unwrap().save(&mut client).await.unwrap();
        let draft_id = saved.draft_id;
        let before = server.exchange().write_attempts();

        let mut changed = draft();
        changed["id"] = json!(draft_id.clone());
        changed["subject"] = json!("Should not apply");
        server.exchange().fail_next_writes(1);
        let error = parse(changed).unwrap().save(&mut client).await.unwrap_err();
        assert!(matches!(
            error,
            DraftError::Ambiguous {
                stage: DraftWriteStage::Update,
                ..
            }
        ));
        assert!(error.may_have_succeeded());
        assert_eq!(error.stage(), Some(DraftWriteStage::Update));
        assert_eq!(server.exchange().write_attempts(), before + 1);

        let snapshot = {
            let mut writer = UserMailbox::new(&mut client);
            writer
                .draft_snapshot(&ItemId::new(&draft_id))
                .await
                .unwrap()
        };
        assert_eq!(snapshot.subject, "Hello");
    }

    #[test]
    fn ambiguous_writes_name_the_failed_stage() {
        let error = DraftError::write(
            DraftWriteStage::Send,
            mail_agent_ews::MailError::Transport("connection reset".to_owned()),
        );
        assert!(matches!(
            error,
            DraftError::Ambiguous {
                stage: DraftWriteStage::Send,
                ..
            }
        ));
        assert!(error.may_have_succeeded());
        assert_eq!(error.stage(), Some(DraftWriteStage::Send));
    }

    #[test]
    fn definite_writes_are_rejected_not_ambiguous() {
        let error = DraftError::write(
            DraftWriteStage::Update,
            mail_agent_ews::MailError::Ews {
                response_class: "Error".to_owned(),
                code: "ErrorItemNotFound".to_owned(),
                message: "gone".to_owned(),
                backoff_ms: None,
            },
        );
        assert!(matches!(
            error,
            DraftError::Rejected {
                stage: DraftWriteStage::Update,
                ..
            }
        ));
        assert!(!error.may_have_succeeded());
        assert_eq!(error.stage(), Some(DraftWriteStage::Update));
    }

    #[test]
    fn read_failures_never_look_like_ambiguous_writes() {
        let error = DraftError::read(mail_agent_ews::MailError::Transport(
            "connection reset".to_owned(),
        ));
        assert!(matches!(error, DraftError::Read(_)));
        assert!(!error.may_have_succeeded());
        assert_eq!(error.stage(), None);
    }
}
