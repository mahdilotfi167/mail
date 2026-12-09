//! Typed composer drafts from the desktop UI, with direct save/send execution.
//!
//! [`ComposerDraft`] mirrors `ComposerDraft` in
//! `apps/desktop/ui/src/api/types.ts` field-for-field. Execution goes through
//! the user-initiated writes in [`crate::writes`]: one EWS attempt, never a
//! retry. An ambiguous write error is reported with
//! [`DraftError::may_have_succeeded`] set; the caller must reconcile through
//! sync before offering the action again.
//!
//! The current EWS write surface cannot create a threaded reply, forward, or an
//! attachment from the UI's metadata-only [`Attachment`] list. Those shapes are
//! rejected during validation instead of being silently downgraded to a plain
//! message.
//!
//! Existing drafts are loaded immediately before an update or send so the write
//! uses a fresh `ChangeKey`. Subject, body and the complete To/Cc/Bcc lists are
//! updated in place; an empty list clears that recipient field on the server.

use std::fmt;

use mail_agent_ews::{
    ChangeKey, ChangedItem, CreatedItem, EwsClient, ItemBody, ItemId, ItemKind, Mailbox, NewMessage,
};
use serde::Deserialize;

use crate::writes::{DraftSnapshot, UserMailbox, WriteFailure};

const MAX_DRAFT_ID_LEN: usize = 4096;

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
    /// This is where attachments, replies/forwards, malformed recipients and an
    /// invalid draft id are rejected explicitly. It does not require a subject
    /// or recipient list, because the UI autosaves an otherwise empty new draft.
    pub fn validate(&self) -> Result<(), DraftError> {
        if self.account_id.trim().is_empty() {
            return Err(DraftError::AccountRequired);
        }
        if !self.attachments.is_empty() {
            return Err(DraftError::AttachmentsUnsupported);
        }
        if self.reply_to.is_some()
            || matches!(
                self.kind,
                Some(DraftKind::Reply | DraftKind::ReplyAll | DraftKind::Forward)
            )
        {
            return Err(DraftError::ReplyUnsupported);
        }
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
        self.validate()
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

    /// Save a draft through [`UserMailbox`].
    ///
    /// Without `id` this is one `CreateItem(SaveOnly)` attempt. With `id` it
    /// loads the draft for a fresh `ChangeKey`, applies the supported fields in
    /// one `UpdateItem`, and returns the new key. It never retries.
    pub async fn save(&self, client: &mut EwsClient) -> Result<SavedDraft, DraftError> {
        self.validate_for_save()?;
        if let Some(id) = self.validated_id()? {
            let snapshot = self.load_existing(client, id).await?;
            return self.save_snapshot(client, &snapshot).await;
        }

        let created = UserMailbox::new(client)
            .save_draft(&self.new_message())
            .await
            .map_err(|error| DraftError::write(DraftWriteStage::Save, error))?;
        Ok(SavedDraft::from(created))
    }

    /// Send through [`UserMailbox`].
    ///
    /// Without `id` the message is created and sent in one
    /// `CreateItem(SendAndSaveCopy)` attempt. With `id` the draft is refreshed
    /// for a fresh `ChangeKey`, updated in place with the supported fields, and
    /// then sent. Each step is one attempt; an ambiguous update stops before the
    /// send and an ambiguous send is reported with [`DraftWriteStage::Send`].
    pub async fn send(&self, client: &mut EwsClient) -> Result<SentMessage, DraftError> {
        self.validate_for_send()?;
        if let Some(id) = self.validated_id()? {
            let snapshot = self.load_existing(client, id).await?;
            let saved = self.save_snapshot(client, &snapshot).await?;
            let draft = ItemId {
                id: saved.draft_id,
                change_key: saved.change_key.map(ChangeKey::new),
            };
            UserMailbox::new(client)
                .send_draft(&draft)
                .await
                .map_err(|error| DraftError::write(DraftWriteStage::Send, error))?;
            return Ok(SentMessage {
                message_id: draft.id,
                change_key: None,
            });
        }

        let created = UserMailbox::new(client)
            .send_new(self.new_message())
            .await
            .map_err(|error| DraftError::write(DraftWriteStage::Send, error))?;
        Ok(SentMessage::from(created))
    }

    fn validated_id(&self) -> Result<Option<&str>, DraftError> {
        let Some(id) = self.id.as_deref() else {
            return Ok(None);
        };
        if id.is_empty()
            || id.len() > MAX_DRAFT_ID_LEN
            || id.trim() != id
            || id
                .chars()
                .any(|character| character.is_control() || character.is_whitespace())
        {
            return Err(DraftError::DraftIdInvalid);
        }
        Ok(Some(id))
    }

    async fn load_existing(
        &self,
        client: &mut EwsClient,
        id: &str,
    ) -> Result<DraftSnapshot, DraftError> {
        let snapshot = UserMailbox::new(client)
            .draft_snapshot(&ItemId::new(id))
            .await
            .map_err(DraftError::read)?;

        if snapshot.kind != ItemKind::Message
            || snapshot
                .item_class
                .as_deref()
                .is_some_and(|class| !class.starts_with("IPM.Note"))
        {
            return Err(DraftError::DraftNotMessage);
        }
        if snapshot
            .id
            .change_key
            .as_ref()
            .is_none_or(|key| key.as_str().trim().is_empty())
        {
            return Err(DraftError::MissingChangeKey);
        }
        Ok(snapshot)
    }

    async fn save_snapshot(
        &self,
        client: &mut EwsClient,
        snapshot: &DraftSnapshot,
    ) -> Result<SavedDraft, DraftError> {
        let unchanged = snapshot.subject == self.subject
            && snapshot.body == self.body
            && recipients_match(&snapshot.to, &self.to)
            && recipients_match(&snapshot.cc, &self.cc)
            && recipients_match(&snapshot.bcc, &self.bcc);
        if unchanged {
            return Ok(SavedDraft {
                draft_id: snapshot.id.id.clone(),
                change_key: snapshot.id.change_key.as_ref().map(|key| key.0.clone()),
            });
        }
        let changed = UserMailbox::new(client)
            .update_draft(snapshot, &self.new_message())
            .await
            .map_err(|error| DraftError::write(DraftWriteStage::Update, error))?;
        Ok(SavedDraft::from(changed))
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

/// The confirmed result of sending a message.
///
/// The IPC layer adds its undo token and undo seconds.
#[derive(Debug, Clone)]
pub struct SentMessage {
    pub message_id: String,
    pub change_key: Option<String>,
}

impl From<CreatedItem> for SentMessage {
    fn from(created: CreatedItem) -> Self {
        Self {
            message_id: created.id.id,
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
    ReplyUnsupported,
    RecipientsRequired,
    SubjectRequired,
    InvalidRecipient,
    DraftIdInvalid,
    DraftNotMessage,
    MissingChangeKey,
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
    fn write(stage: DraftWriteStage, error: mail_agent_ews::MailError) -> Self {
        let failure = WriteFailure::from(&error);
        if failure.may_have_succeeded {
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
        matches!(self, Self::Ambiguous { .. })
    }

    /// The write step that failed, if this is a write error rather than a
    /// validation or read error.
    pub fn stage(&self) -> Option<DraftWriteStage> {
        match self {
            Self::Rejected { stage, .. } | Self::Ambiguous { stage, .. } => Some(*stage),
            _ => None,
        }
    }

    /// EWS response code for audit/logging only. Do not send it to the UI.
    pub fn ews_code(&self) -> Option<&str> {
        match self {
            Self::Read(failure)
            | Self::Rejected { failure, .. }
            | Self::Ambiguous { failure, .. } => failure.ews_code.as_deref(),
            _ => None,
        }
    }
}

impl fmt::Display for DraftError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AccountRequired => formatter.write_str("The account is missing."),
            Self::AttachmentsUnsupported => {
                formatter.write_str("Attachments aren't supported yet. Remove them and try again.")
            }
            Self::ReplyUnsupported => formatter
                .write_str("Replies and forwards aren't supported yet. Start a new message."),
            Self::RecipientsRequired => formatter.write_str("Add at least one recipient."),
            Self::SubjectRequired => formatter.write_str("The subject is empty."),
            Self::InvalidRecipient => {
                formatter.write_str("One of the recipient addresses isn't valid.")
            }
            Self::DraftIdInvalid => formatter.write_str("The draft ID isn't valid."),
            Self::DraftNotMessage => {
                formatter.write_str("The selected item isn't a message draft.")
            }
            Self::MissingChangeKey => {
                formatter.write_str("The draft revision is missing. Synchronize and try again.")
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
    if value.is_empty() || value.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    !local.is_empty() && !domain.is_empty() && !domain.contains('@')
}

fn recipients_match(mailboxes: &[Mailbox], contacts: &[Contact]) -> bool {
    let mut current: Vec<(String, String)> = mailboxes
        .iter()
        .map(|mailbox| {
            (
                normalize_email(mailbox.address.as_deref().unwrap_or_default()),
                normalize_name(mailbox.name.as_deref().unwrap_or_default()),
            )
        })
        .collect();
    let mut wanted: Vec<(String, String)> = contacts
        .iter()
        .map(|contact| {
            (
                normalize_email(&contact.email),
                normalize_name(&contact.name),
            )
        })
        .collect();
    current.sort();
    wanted.sort();
    current == wanted
}

fn normalize_email(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

fn normalize_name(value: &str) -> String {
    value.trim().to_lowercase()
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

    #[test]
    fn rejects_replies_and_forwards_explicitly() {
        let mut reply = draft();
        reply["replyTo"] = json!("message-1");
        assert!(matches!(
            parse(reply).unwrap().validate_for_send(),
            Err(DraftError::ReplyUnsupported)
        ));

        let mut forward = draft();
        forward["kind"] = json!("forward");
        assert!(matches!(
            parse(forward).unwrap().validate_for_send(),
            Err(DraftError::ReplyUnsupported)
        ));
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
        assert_eq!(sent.message_id, draft_id);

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
