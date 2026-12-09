//! D4 mailbox settings: automatic replies (OOF) and inbox rules.
//!
//! This module is the user-initiated settings side of the desktop/mailbox
//! contract. It is built on the typed `mail-agent-ews` client and deliberately
//! has **no** approval, permit or agent entry point. Anything an automation or
//! the assistant proposes must stay on its own approval-gated surface; do not
//! route it through this module.
//!
//! # Safety model
//!
//! - Every write is **one EWS request**. Nothing here retries a write.
//! - Validation runs before any request, so an invalid form never reaches
//!   Exchange.
//! - [`MailboxSettingsError::may_have_succeeded`] is `true` for a write when the
//!   failure was ambiguous (`MailError::may_have_succeeded`). The caller must
//!   reconcile by reading the settings before offering the action again.
//! - Errors are user-ready and redacted. The EWS response code is kept only for
//!   local audit/logging through [`MailboxSettingsError::ews_code`]; it must not
//!   cross the IPC boundary.
//! - After a rule write Exchange does not return the new rule id, so this module
//!   performs one follow-up **read** to return the current rule list. The read is
//!   not part of the write and is never retried. If it fails, the write is still
//!   reported as applied with `needsReconcile: true` and no rule list; a failed
//!   read must never invite a repeated write.
//!
//! # Wiring
//!
//! `lib.rs` declares `mod mailbox_settings;`. Its dispatch recognizes the six
//! `op` values below, locks the connected mailbox and checks
//! [`MailboxSettingsRequest::account_id`] before calling
//! [`MailboxSettingsRequest::execute`]:
//!
//! ```text
//! get_auto_reply / set_auto_reply
//! list_inbox_rules / create_inbox_rule
//! set_inbox_rule_enabled / delete_inbox_rule
//! ```
//!
//! The typed variants, if the command is folded into the main `Request` enum,
//! are:
//!
//! ```text
//! GetAutoReply { account_id: String },
//! SetAutoReply {
//!     account_id: String,
//!     settings: mailbox_settings::AutoReplySettings,
//! },
//! ListInboxRules { account_id: String },
//! CreateInboxRule {
//!     account_id: String,
//!     rule: mailbox_settings::NewInboxRule,
//! },
//! SetInboxRuleEnabled {
//!     account_id: String,
//!     id: String,
//!     enabled: bool,
//! },
//! DeleteInboxRule { account_id: String, id: String },
//! ```
//!
//! Lower-level wiring can instead call the per-operation helpers
//! [`get_auto_reply`], [`set_auto_reply`], [`list_inbox_rules`],
//! [`create_inbox_rule`], [`set_inbox_rule_enabled`] and
//! [`delete_inbox_rule`] directly on the selected mailbox's client.
//!
//! IPC response shapes (camelCase):
//!
//! ```text
//! get_auto_reply        -> { autoReply: AutoReplySettings }
//! set_auto_reply        -> { autoReply: AutoReplySettings, needsReconcile: false }
//! list_inbox_rules      -> { rules: InboxRuleSummary[] }
//! create_inbox_rule     -> { updated: 1, rules?: InboxRuleSummary[], needsReconcile: bool }
//! set_inbox_rule_enabled-> { updated: 1, rules?: InboxRuleSummary[], needsReconcile: bool }
//! delete_inbox_rule     -> { updated: 1, rules?: InboxRuleSummary[], needsReconcile: bool }
//! ```
//!
//! `AutoReplySettings.state` is `disabled`, `enabled` or `scheduled`.
//! `externalAudience` is `none`, `known` or `all`. Scheduled times must be UTC
//! ISO 8601 (`YYYY-MM-DDTHH:MM:SS[.fff]Z`), matching the UI's date contract.

// The typed helpers are the wiring contract. Some accessors are used only by
// audit callers or tests until the settings UI and IPC surface land.
#![allow(dead_code)]

use std::fmt;

use mail_agent_ews::{
    BodyType, EwsClient, FolderId, InboxRule, InboxRuleOperation, MailError, OofReply, OofSettings,
    OofState,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MAX_REPLY_CHARS: usize = 12_000;
const MAX_RULE_NAME_CHARS: usize = 255;
const MAX_RULE_FROM_CHARS: usize = 320;
const MAX_RULE_PRIORITY: i32 = 100;
const MAX_RULE_ID_BYTES: usize = 1_024;
const MAX_FOLDER_ID_BYTES: usize = 4_096;

// ---------------------------------------------------------------------------
// Typed IPC contract
// ---------------------------------------------------------------------------

/// The automatic-reply settings exchanged with the desktop UI.
///
/// The same shape is used for reading and writing. Fields that the UI omits are
/// treated as `None`; `externalAudience` defaults to `none`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AutoReplySettings {
    pub state: AutoReplyState,
    #[serde(default)]
    pub external_audience: AutoReplyAudience,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub internal_reply: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_reply: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutoReplyState {
    Disabled,
    Enabled,
    Scheduled,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutoReplyAudience {
    #[default]
    None,
    Known,
    All,
}

/// A new inbox rule from the desktop UI.
///
/// Only the conditions and actions already modelled by `mail-agent-ews` are
/// accepted: a sender name/address condition plus move-to-folder and/or
/// mark-as-read. The rule must have at least one action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewInboxRule {
    pub display_name: String,
    pub priority: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_contains: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_to_folder: Option<String>,
    #[serde(default)]
    pub mark_as_read: bool,
}

/// A rule as the UI needs it for display and follow-up actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxRuleSummary {
    pub id: String,
    pub display_name: String,
    pub priority: Option<i32>,
    pub enabled: bool,
    pub conditions_summary: Option<String>,
    pub actions_summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoReplyResponse {
    pub auto_reply: AutoReplySettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetAutoReplyResponse {
    pub auto_reply: AutoReplySettings,
    pub needs_reconcile: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxRulesResponse {
    pub rules: Vec<InboxRuleSummary>,
}

/// The result of one rule write.
///
/// `rules` is `None` only when Exchange confirmed the write but the follow-up
/// read failed. In that case `needs_reconcile` is `true`; refresh the list before
/// offering the same action again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxRuleMutationResponse {
    pub updated: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules: Option<Vec<InboxRuleSummary>>,
    pub needs_reconcile: bool,
}

/// The complete settings operation set, mirrored into the runtime's `Request`
/// enum by the lead.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "op",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum MailboxSettingsRequest {
    GetAutoReply {
        account_id: String,
    },
    SetAutoReply {
        account_id: String,
        settings: AutoReplySettings,
    },
    ListInboxRules {
        account_id: String,
    },
    CreateInboxRule {
        account_id: String,
        rule: NewInboxRule,
    },
    SetInboxRuleEnabled {
        account_id: String,
        id: String,
        enabled: bool,
    },
    DeleteInboxRule {
        account_id: String,
        id: String,
    },
}

impl MailboxSettingsRequest {
    pub fn account_id(&self) -> &str {
        match self {
            Self::GetAutoReply { account_id }
            | Self::SetAutoReply { account_id, .. }
            | Self::ListInboxRules { account_id }
            | Self::CreateInboxRule { account_id, .. }
            | Self::SetInboxRuleEnabled { account_id, .. }
            | Self::DeleteInboxRule { account_id, .. } => account_id,
        }
    }

    /// Validate the request, perform its single EWS interaction and serialize
    /// the typed response.
    ///
    /// The caller must have selected the mailbox matching `account_id`; this
    /// method cannot see the runtime's mailbox handle.
    pub async fn execute(self, client: &mut EwsClient) -> Result<Value, MailboxSettingsError> {
        match self {
            Self::GetAutoReply { account_id } => {
                ensure_account(&account_id, MailboxSettingsOperation::ReadAutoReply)?;
                encode(
                    MailboxSettingsOperation::ReadAutoReply,
                    get_auto_reply(client).await?,
                )
            }
            Self::SetAutoReply {
                account_id,
                settings,
            } => {
                ensure_account(&account_id, MailboxSettingsOperation::WriteAutoReply)?;
                encode(
                    MailboxSettingsOperation::WriteAutoReply,
                    set_auto_reply(client, settings).await?,
                )
            }
            Self::ListInboxRules { account_id } => {
                ensure_account(&account_id, MailboxSettingsOperation::ReadInboxRules)?;
                encode(
                    MailboxSettingsOperation::ReadInboxRules,
                    list_inbox_rules(client).await?,
                )
            }
            Self::CreateInboxRule { account_id, rule } => {
                ensure_account(&account_id, MailboxSettingsOperation::WriteInboxRules)?;
                encode(
                    MailboxSettingsOperation::WriteInboxRules,
                    create_inbox_rule(client, rule).await?,
                )
            }
            Self::SetInboxRuleEnabled {
                account_id,
                id,
                enabled,
            } => {
                ensure_account(&account_id, MailboxSettingsOperation::WriteInboxRules)?;
                encode(
                    MailboxSettingsOperation::WriteInboxRules,
                    set_inbox_rule_enabled(client, &id, enabled).await?,
                )
            }
            Self::DeleteInboxRule { account_id, id } => {
                ensure_account(&account_id, MailboxSettingsOperation::WriteInboxRules)?;
                encode(
                    MailboxSettingsOperation::WriteInboxRules,
                    delete_inbox_rule(client, &id).await?,
                )
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Runtime helpers (one EWS interaction per call)
// ---------------------------------------------------------------------------

/// Read the mailbox's automatic-reply (OOF) settings.
pub async fn get_auto_reply(
    client: &mut EwsClient,
) -> Result<AutoReplyResponse, MailboxSettingsError> {
    let settings = client.get_oof_settings().await.map_err(|error| {
        MailboxSettingsError::from_mail(MailboxSettingsOperation::ReadAutoReply, &error)
    })?;
    Ok(AutoReplyResponse {
        auto_reply: AutoReplySettings::from_ews(settings),
    })
}

/// Replace the mailbox's automatic-reply settings.
///
/// Validation happens before the single `SetUserOofSettings` attempt. An
/// ambiguous failure is reported with
/// [`MailboxSettingsError::may_have_succeeded`] set; do not retry it blindly.
pub async fn set_auto_reply(
    client: &mut EwsClient,
    settings: AutoReplySettings,
) -> Result<SetAutoReplyResponse, MailboxSettingsError> {
    let settings = settings.normalized();
    settings.validate().map_err(|message| {
        MailboxSettingsError::invalid(MailboxSettingsOperation::WriteAutoReply, message)
    })?;
    client
        .set_oof_settings(&settings.to_ews())
        .await
        .map_err(|error| {
            MailboxSettingsError::from_mail(MailboxSettingsOperation::WriteAutoReply, &error)
        })?;
    Ok(SetAutoReplyResponse {
        auto_reply: settings,
        needs_reconcile: false,
    })
}

/// Read the mailbox's inbox rules.
pub async fn list_inbox_rules(
    client: &mut EwsClient,
) -> Result<InboxRulesResponse, MailboxSettingsError> {
    Ok(InboxRulesResponse {
        rules: load_inbox_rules(client).await?,
    })
}

/// Create one inbox rule and return the refreshed list.
pub async fn create_inbox_rule(
    client: &mut EwsClient,
    rule: NewInboxRule,
) -> Result<InboxRuleMutationResponse, MailboxSettingsError> {
    rule.validate().map_err(|message| {
        MailboxSettingsError::invalid(MailboxSettingsOperation::WriteInboxRules, message)
    })?;
    let operation = InboxRuleOperation::Create {
        display_name: rule.display_name.trim().to_owned(),
        priority: rule.priority,
        from_contains: rule
            .from_contains
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned),
        move_to_folder: rule
            .move_to_folder
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(FolderId::new),
        mark_as_read: rule.mark_as_read,
    };
    apply_rule_write(client, &[operation]).await
}

/// Enable or disable one existing inbox rule.
pub async fn set_inbox_rule_enabled(
    client: &mut EwsClient,
    id: &str,
    enabled: bool,
) -> Result<InboxRuleMutationResponse, MailboxSettingsError> {
    validate_rule_id(id).map_err(|message| {
        MailboxSettingsError::invalid(MailboxSettingsOperation::WriteInboxRules, message)
    })?;
    let operation = InboxRuleOperation::SetEnabled {
        id: id.to_owned(),
        enabled,
    };
    apply_rule_write(client, &[operation]).await
}

/// Delete one existing inbox rule.
pub async fn delete_inbox_rule(
    client: &mut EwsClient,
    id: &str,
) -> Result<InboxRuleMutationResponse, MailboxSettingsError> {
    validate_rule_id(id).map_err(|message| {
        MailboxSettingsError::invalid(MailboxSettingsOperation::WriteInboxRules, message)
    })?;
    let operation = InboxRuleOperation::Delete { id: id.to_owned() };
    apply_rule_write(client, &[operation]).await
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// The EWS interaction a settings failure belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailboxSettingsOperation {
    ReadAutoReply,
    WriteAutoReply,
    ReadInboxRules,
    WriteInboxRules,
}

impl MailboxSettingsOperation {
    fn is_write(self) -> bool {
        matches!(self, Self::WriteAutoReply | Self::WriteInboxRules)
    }
}

/// A validation, read or write failure for a mailbox-settings action.
///
/// `message` is redacted and safe for the UI. `ews_code` is for local audit and
/// logging only and must not cross IPC.
#[derive(Debug, Clone)]
pub struct MailboxSettingsError {
    operation: MailboxSettingsOperation,
    message: String,
    ews_code: Option<String>,
    may_have_succeeded: bool,
}

impl MailboxSettingsError {
    fn from_mail(operation: MailboxSettingsOperation, error: &MailError) -> Self {
        let write = operation.is_write();
        let message = match error {
            MailError::Ews { code, .. } => match code.as_str() {
                "ErrorAccessDenied" => {
                    if write {
                        "You don't have permission to change these mailbox settings."
                    } else {
                        "You don't have permission to read these mailbox settings."
                    }
                }
                "ErrorItemNotFound" | "ErrorInvalidItemId" | "ErrorItemCorrupt"
                | "ErrorRuleNotFound" => {
                    if write {
                        "The rule is no longer available."
                    } else {
                        "These mailbox settings aren't available."
                    }
                }
                "ErrorServerBusy"
                | "ErrorTimeoutExpired"
                | "ErrorInternalServerTransientError"
                | "ErrorConnectionFailed" => {
                    if write {
                        "The server didn't confirm the change. Check the mailbox before trying again."
                    } else {
                        "The server couldn't be reached. Try again."
                    }
                }
                _ => {
                    if write {
                        "The server couldn't complete this change."
                    } else {
                        "The mailbox settings couldn't be read."
                    }
                }
            },
            MailError::HttpStatus { status, .. } => match status {
                401 | 403 | 440 => {
                    if write {
                        "Sign in again to change these mailbox settings."
                    } else {
                        "Sign in again to read these mailbox settings."
                    }
                }
                404 => {
                    if write {
                        "The rule is no longer available."
                    } else {
                        "These mailbox settings aren't available."
                    }
                }
                408 | 429 => {
                    if write {
                        "The server didn't confirm the change. Check the mailbox before trying again."
                    } else {
                        "The server couldn't be reached. Try again."
                    }
                }
                value if (500..=599).contains(value) => {
                    if write {
                        "The server didn't confirm the change. Check the mailbox before trying again."
                    } else {
                        "The server couldn't be reached. Try again."
                    }
                }
                _ => {
                    if write {
                        "The server couldn't complete this change."
                    } else {
                        "The mailbox settings couldn't be read."
                    }
                }
            },
            MailError::Transport(_) | MailError::ResponseTooLarge(_) => {
                if write {
                    "The server didn't confirm the change. Check the mailbox before trying again."
                } else {
                    "The server couldn't be reached. Try again."
                }
            }
            MailError::Auth(_) => {
                if write {
                    "Sign in again to change these mailbox settings."
                } else {
                    "Sign in again to read these mailbox settings."
                }
            }
            MailError::Config(_) => "These mailbox settings aren't available.",
            _ => {
                if write {
                    "The server couldn't complete this change."
                } else {
                    "The mailbox settings couldn't be read."
                }
            }
        };
        Self {
            operation,
            message: message.to_owned(),
            ews_code: error.ews_code().map(str::to_owned),
            may_have_succeeded: write && error.may_have_succeeded(),
        }
    }

    fn invalid(operation: MailboxSettingsOperation, message: &'static str) -> Self {
        Self {
            operation,
            message: message.to_owned(),
            ews_code: None,
            may_have_succeeded: false,
        }
    }

    pub fn operation(&self) -> MailboxSettingsOperation {
        self.operation
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    /// True when a write may have reached Exchange. Never retry such a write
    /// automatically; reconcile by reading the current settings first.
    pub fn may_have_succeeded(&self) -> bool {
        self.may_have_succeeded
    }

    /// EWS response code for local audit/logging only. Do not send it over IPC.
    pub fn ews_code(&self) -> Option<&str> {
        self.ews_code.as_deref()
    }
}

impl fmt::Display for MailboxSettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for MailboxSettingsError {}

// ---------------------------------------------------------------------------
// EWS mapping and validation
// ---------------------------------------------------------------------------

impl AutoReplySettings {
    fn from_ews(settings: OofSettings) -> Self {
        Self {
            state: match settings.state {
                OofState::Disabled => AutoReplyState::Disabled,
                OofState::Enabled => AutoReplyState::Enabled,
                OofState::Scheduled => AutoReplyState::Scheduled,
            },
            external_audience: match settings.external_audience.as_deref() {
                Some("All") => AutoReplyAudience::All,
                Some("Known") => AutoReplyAudience::Known,
                _ => AutoReplyAudience::None,
            },
            start: settings.start_time,
            end: settings.end_time,
            internal_reply: settings.internal_reply.map(|reply| reply.message),
            external_reply: settings.external_reply.map(|reply| reply.message),
        }
    }

    fn normalized(mut self) -> Self {
        if self.state != AutoReplyState::Scheduled {
            self.start = None;
            self.end = None;
        }
        self
    }

    fn validate(&self) -> Result<(), &'static str> {
        for reply in [&self.internal_reply, &self.external_reply]
            .into_iter()
            .flatten()
        {
            if reply.chars().count() > MAX_REPLY_CHARS {
                return Err("The reply message is too long.");
            }
        }

        if self.state != AutoReplyState::Disabled {
            if !has_text(&self.internal_reply) {
                return Err("Add a reply message.");
            }
            if self.external_audience != AutoReplyAudience::None && !has_text(&self.external_reply)
            {
                return Err(
                    "Add an external reply message or choose not to reply to external senders.",
                );
            }
        }

        if self.state == AutoReplyState::Scheduled {
            let (Some(start), Some(end)) = (self.start.as_deref(), self.end.as_deref()) else {
                return Err("Enter both a start and end time for scheduled replies.");
            };
            let Some(start_key) = utc_timestamp_key(start) else {
                return Err("Use a UTC time such as 2026-01-01T09:00:00Z.");
            };
            let Some(end_key) = utc_timestamp_key(end) else {
                return Err("Use a UTC time such as 2026-01-01T09:00:00Z.");
            };
            if end_key <= start_key {
                return Err("The end time must be after the start time.");
            }
        }

        Ok(())
    }

    fn to_ews(&self) -> OofSettings {
        OofSettings {
            state: match self.state {
                AutoReplyState::Disabled => OofState::Disabled,
                AutoReplyState::Enabled => OofState::Enabled,
                AutoReplyState::Scheduled => OofState::Scheduled,
            },
            external_audience: Some(
                match self.external_audience {
                    AutoReplyAudience::None => "None",
                    AutoReplyAudience::Known => "Known",
                    AutoReplyAudience::All => "All",
                }
                .to_owned(),
            ),
            start_time: self.start.clone(),
            end_time: self.end.clone(),
            internal_reply: self.internal_reply.clone().map(|message| OofReply {
                message,
                body_type: BodyType::Text,
            }),
            external_reply: self.external_reply.clone().map(|message| OofReply {
                message,
                body_type: BodyType::Text,
            }),
        }
    }
}

impl NewInboxRule {
    fn validate(&self) -> Result<(), &'static str> {
        let name = self.display_name.trim();
        if name.is_empty() {
            return Err("Give the rule a name.");
        }
        if name.chars().count() > MAX_RULE_NAME_CHARS {
            return Err("The rule name is too long.");
        }
        if name.chars().any(char::is_control) {
            return Err("The rule name contains unsupported characters.");
        }
        if !(1..=MAX_RULE_PRIORITY).contains(&self.priority) {
            return Err("The rule priority must be between 1 and 100.");
        }

        let Some(from) = self
            .from_contains
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            return Err("Add a sender condition to the rule.");
        };
        if from.chars().count() > MAX_RULE_FROM_CHARS {
            return Err("The sender condition is too long.");
        }
        if from.chars().any(char::is_control) {
            return Err("The sender condition contains unsupported characters.");
        }

        if let Some(folder) = self
            .move_to_folder
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            validate_folder_id(folder)?;
        } else if !self.mark_as_read {
            return Err("Choose an action for the rule.");
        }

        Ok(())
    }
}

impl InboxRuleSummary {
    fn from_ews(rule: InboxRule) -> Option<Self> {
        let id = rule
            .id
            .filter(|id| !id.trim().is_empty() && !id.chars().any(char::is_control))?;
        Some(Self {
            id,
            display_name: rule.display_name.unwrap_or_default(),
            priority: rule.priority,
            enabled: rule.enabled,
            conditions_summary: rule.conditions_summary,
            actions_summary: rule.actions_summary,
        })
    }
}

async fn load_inbox_rules(
    client: &mut EwsClient,
) -> Result<Vec<InboxRuleSummary>, MailboxSettingsError> {
    Ok(client
        .get_inbox_rules()
        .await
        .map_err(|error| {
            MailboxSettingsError::from_mail(MailboxSettingsOperation::ReadInboxRules, &error)
        })?
        .into_iter()
        .filter_map(InboxRuleSummary::from_ews)
        .collect())
}

async fn apply_rule_write(
    client: &mut EwsClient,
    operations: &[InboxRuleOperation],
) -> Result<InboxRuleMutationResponse, MailboxSettingsError> {
    client
        .update_inbox_rules(operations)
        .await
        .map_err(|error| {
            MailboxSettingsError::from_mail(MailboxSettingsOperation::WriteInboxRules, &error)
        })?;

    // Exchange confirmed the write. The follow-up read is not a retry and its
    // failure must not make a successful write look failed.
    match load_inbox_rules(client).await {
        Ok(rules) => Ok(InboxRuleMutationResponse {
            updated: operations.len(),
            rules: Some(rules),
            needs_reconcile: false,
        }),
        Err(_) => Ok(InboxRuleMutationResponse {
            updated: operations.len(),
            rules: None,
            needs_reconcile: true,
        }),
    }
}

fn has_text(value: &Option<String>) -> bool {
    value
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
}

fn ensure_account(
    account_id: &str,
    operation: MailboxSettingsOperation,
) -> Result<(), MailboxSettingsError> {
    if account_id.trim().is_empty() {
        Err(MailboxSettingsError::invalid(
            operation,
            "The account is missing.",
        ))
    } else {
        Ok(())
    }
}

fn validate_rule_id(id: &str) -> Result<(), &'static str> {
    validate_opaque_id(id, MAX_RULE_ID_BYTES, "The rule ID isn't valid.")
}

fn validate_folder_id(id: &str) -> Result<(), &'static str> {
    validate_opaque_id(id, MAX_FOLDER_ID_BYTES, "The folder ID isn't valid.")
}

fn validate_opaque_id(
    id: &str,
    max_bytes: usize,
    message: &'static str,
) -> Result<(), &'static str> {
    if id.is_empty()
        || id.len() > max_bytes
        || id.trim() != id
        || id
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err(message);
    }
    Ok(())
}

/// Strict UTC ISO 8601 key used only to compare scheduled start/end.
///
/// Accepted form: `YYYY-MM-DDTHH:MM:SS` with an optional fraction and a
/// trailing `Z`. The key keeps the fixed-width prefix and fractional nanoseconds
/// so lexical comparison is correct even when only one side has milliseconds.
fn utc_timestamp_key(value: &str) -> Option<(String, u64)> {
    let bytes = value.as_bytes();
    if bytes.len() < 20 || *bytes.last()? != b'Z' {
        return None;
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }

    let digits = |range: std::ops::Range<usize>| -> Option<u32> {
        let slice = value.get(range)?;
        if slice.is_empty() || !slice.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        slice.parse().ok()
    };

    digits(0..4)?;
    let month = digits(5..7)?;
    let day = digits(8..10)?;
    let hour = digits(11..13)?;
    let minute = digits(14..16)?;
    let second = digits(17..19)?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }

    let body_end = bytes.len() - 1;
    let fraction = if bytes[19] == b'.' {
        let digits = value.get(20..body_end)?;
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let mut nanos = String::with_capacity(9);
        nanos.push_str(&digits[..digits.len().min(9)]);
        while nanos.len() < 9 {
            nanos.push('0');
        }
        nanos.parse().ok()?
    } else if body_end == 19 {
        0
    } else {
        return None;
    };

    Some((value.get(..19)?.to_owned(), fraction))
}

fn encode<T: Serialize>(
    operation: MailboxSettingsOperation,
    response: T,
) -> Result<Value, MailboxSettingsError> {
    serde_json::to_value(response).map_err(|_| {
        MailboxSettingsError::invalid(
            operation,
            "The mailbox settings response couldn't be prepared.",
        )
    })
}

#[cfg(test)]
mod tests {
    use mail_agent_ews::{Auth, EwsClientConfig, ProxyMode};
    use mock_exchange::{AuthMode, MockConfig, MockServer};
    use serde_json::json;

    use super::*;

    fn client(server: &MockServer) -> EwsClient {
        EwsClient::new(EwsClientConfig {
            endpoint: server.endpoint().clone(),
            auth: Auth::None,
            proxy: ProxyMode::None,
            mailbox_address: Some("demo@example.test".to_owned()),
            ..EwsClientConfig::default()
        })
        .expect("settings client")
    }

    async fn server() -> MockServer {
        MockServer::start(MockConfig {
            auth: AuthMode::None,
            ..MockConfig::default()
        })
        .await
        .expect("start mock exchange")
    }

    fn enabled() -> AutoReplySettings {
        AutoReplySettings {
            state: AutoReplyState::Enabled,
            external_audience: AutoReplyAudience::None,
            start: None,
            end: None,
            internal_reply: Some("I'm away from the office.".to_owned()),
            external_reply: None,
        }
    }

    fn scheduled() -> AutoReplySettings {
        AutoReplySettings {
            state: AutoReplyState::Scheduled,
            external_audience: AutoReplyAudience::All,
            start: Some("2026-12-10T09:00:00Z".to_owned()),
            end: Some("2026-12-10T17:00:00Z".to_owned()),
            internal_reply: Some("Away until Thursday.".to_owned()),
            external_reply: Some("I'll reply when I return.".to_owned()),
        }
    }

    fn valid_rule() -> NewInboxRule {
        NewInboxRule {
            display_name: "Project mail".to_owned(),
            priority: 2,
            from_contains: Some("boss@example.test".to_owned()),
            move_to_folder: Some("projects".to_owned()),
            mark_as_read: true,
        }
    }

    #[tokio::test]
    async fn auto_reply_round_trips_against_the_mock() {
        let server = server().await;
        let mut client = client(&server);

        let initial = get_auto_reply(&mut client)
            .await
            .expect("read automatic replies")
            .auto_reply;
        assert_eq!(initial.state, AutoReplyState::Disabled);
        assert_eq!(initial.external_audience, AutoReplyAudience::All);

        let saved = set_auto_reply(&mut client, enabled())
            .await
            .expect("enable automatic replies");
        assert_eq!(saved.auto_reply, enabled());
        assert!(!saved.needs_reconcile);

        let read = get_auto_reply(&mut client)
            .await
            .expect("read enabled settings")
            .auto_reply;
        assert_eq!(read.state, AutoReplyState::Enabled);
        assert_eq!(read.external_audience, AutoReplyAudience::None);
        assert_eq!(
            read.internal_reply.as_deref(),
            Some("I'm away from the office.")
        );

        let saved = set_auto_reply(&mut client, scheduled())
            .await
            .expect("schedule automatic replies");
        assert_eq!(saved.auto_reply, scheduled());

        let read = get_auto_reply(&mut client)
            .await
            .expect("read scheduled settings")
            .auto_reply;
        assert_eq!(read.state, AutoReplyState::Scheduled);
        assert_eq!(read.external_audience, AutoReplyAudience::All);
        assert_eq!(
            read.external_reply.as_deref(),
            Some("I'll reply when I return.")
        );
        // The synthetic server stores the state and replies but does not echo
        // the scheduled duration, so start/end are not asserted here.

        let writes_before = server.exchange().write_attempts();
        let mut missing_time = scheduled();
        missing_time.start = None;
        let error = set_auto_reply(&mut client, missing_time)
            .await
            .expect_err("scheduled replies need a start time");
        assert_eq!(
            error.to_string(),
            "Enter both a start and end time for scheduled replies."
        );
        assert!(!error.may_have_succeeded());
        assert_eq!(error.ews_code(), None);
        assert_eq!(server.exchange().write_attempts(), writes_before);

        let mut empty_reply = enabled();
        empty_reply.internal_reply = Some("   ".to_owned());
        let error = set_auto_reply(&mut client, empty_reply)
            .await
            .expect_err("enabled replies need a message");
        assert_eq!(error.to_string(), "Add a reply message.");
        assert_eq!(server.exchange().write_attempts(), writes_before);

        server.shutdown().await;
    }

    #[tokio::test]
    async fn inbox_rules_round_trip_against_the_mock() {
        let server = server().await;
        let mut client = client(&server);

        let rules = list_inbox_rules(&mut client)
            .await
            .expect("read inbox rules")
            .rules;
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].id, "rule-1");
        assert_eq!(rules[0].display_name, "Newsletters");
        assert!(rules[0].enabled);

        // The synthetic server seeds `rule-1` and may reuse that id for the
        // first allocated rule, so clear the seeded rule before testing the
        // create/update/delete path.
        let writes_before = server.exchange().write_attempts();
        let deleted = delete_inbox_rule(&mut client, "rule-1")
            .await
            .expect("delete seeded rule");
        assert_eq!(server.exchange().write_attempts(), writes_before + 1);
        assert!(deleted.rules.expect("post-write rule list").is_empty());

        let created = create_inbox_rule(&mut client, valid_rule())
            .await
            .expect("create inbox rule");
        assert_eq!(created.updated, 1);
        assert!(!created.needs_reconcile);
        assert_eq!(server.exchange().write_attempts(), writes_before + 2);
        let rules = created.rules.expect("post-write rule list");
        assert_eq!(rules.len(), 1);
        let rule = &rules[0];
        assert!(!rule.id.is_empty());
        assert_eq!(rule.display_name, "Project mail");
        assert_eq!(rule.priority, Some(2));
        assert!(rule.enabled);
        let id = rule.id.clone();

        let disabled = set_inbox_rule_enabled(&mut client, &id, false)
            .await
            .expect("disable rule");
        assert_eq!(server.exchange().write_attempts(), writes_before + 3);
        let rules = disabled.rules.expect("post-write rule list");
        assert_eq!(rules.len(), 1);
        assert!(!rules[0].enabled);

        let deleted = delete_inbox_rule(&mut client, &id)
            .await
            .expect("delete rule");
        assert_eq!(server.exchange().write_attempts(), writes_before + 4);
        assert!(deleted.rules.expect("post-write rule list").is_empty());

        let writes_before = server.exchange().write_attempts();
        let mut no_action = valid_rule();
        no_action.move_to_folder = None;
        no_action.mark_as_read = false;
        let error = create_inbox_rule(&mut client, no_action)
            .await
            .expect_err("a rule needs an action");
        assert_eq!(error.to_string(), "Choose an action for the rule.");
        assert!(!error.may_have_succeeded());
        assert_eq!(server.exchange().write_attempts(), writes_before);

        let error = delete_inbox_rule(&mut client, "not an id")
            .await
            .expect_err("rule id must be opaque without spaces");
        assert_eq!(error.to_string(), "The rule ID isn't valid.");
        assert_eq!(server.exchange().write_attempts(), writes_before);

        server.shutdown().await;
    }

    #[tokio::test]
    async fn ambiguous_writes_are_redacted_and_not_retried() {
        let server = server().await;
        let mut client = client(&server);

        let writes_before = server.exchange().write_attempts();
        server.exchange().fail_next_writes(1);
        let error = set_auto_reply(&mut client, enabled())
            .await
            .expect_err("injected write failure");
        assert_eq!(server.exchange().write_attempts(), writes_before + 1);
        assert!(error.may_have_succeeded());
        assert_eq!(
            error.to_string(),
            "The server didn't confirm the change. Check the mailbox before trying again."
        );
        assert!(!error.to_string().contains("injected"));
        assert!(!error.to_string().contains("HTTP"));
        assert!(!error.to_string().contains("500"));
        assert_eq!(error.ews_code(), None);

        // The synthetic server rejected before applying, so a read still sees
        // the old state. The important part is that no second write happened.
        let read = get_auto_reply(&mut client)
            .await
            .expect("read after ambiguous write")
            .auto_reply;
        assert_eq!(read.state, AutoReplyState::Disabled);
        assert_eq!(server.exchange().write_attempts(), writes_before + 1);

        server.shutdown().await;
    }

    #[test]
    fn errors_are_redacted_but_keep_the_audit_code() {
        let error = MailboxSettingsError::from_mail(
            MailboxSettingsOperation::WriteAutoReply,
            &MailError::Ews {
                response_class: "Error".to_owned(),
                code: "ErrorAccessDenied".to_owned(),
                message: "server-only detail".to_owned(),
                backoff_ms: None,
            },
        );
        assert_eq!(
            error.to_string(),
            "You don't have permission to change these mailbox settings."
        );
        assert_eq!(error.ews_code(), Some("ErrorAccessDenied"));
        assert!(!error.may_have_succeeded());

        let read = MailboxSettingsError::from_mail(
            MailboxSettingsOperation::ReadInboxRules,
            &MailError::Transport("socket detail".to_owned()),
        );
        assert_eq!(
            read.to_string(),
            "The server couldn't be reached. Try again."
        );
        assert!(!read.may_have_succeeded());
        assert_eq!(read.ews_code(), None);
    }

    #[test]
    fn contract_is_typed_and_rejects_unknown_fields() {
        let request: MailboxSettingsRequest = serde_json::from_value(json!({
            "op": "set_auto_reply",
            "accountId": "account-1",
            "settings": {
                "state": "enabled",
                "externalAudience": "none",
                "internalReply": "Away"
            }
        }))
        .expect("parse typed request");
        assert!(matches!(
            request,
            MailboxSettingsRequest::SetAutoReply { .. }
        ));

        assert!(
            serde_json::from_value::<MailboxSettingsRequest>(json!({
                "op": "set_auto_reply",
                "accountId": "account-1",
                "settings": { "state": "enabled", "internalReply": "Away" },
                "unexpected": true
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<AutoReplySettings>(json!({
                "state": "enabled",
                "internalReply": "Away",
                "unexpected": true
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<NewInboxRule>(json!({
                "displayName": "Rule",
                "priority": 1,
                "fromContains": "a@example.test",
                "markAsRead": true,
                "unexpected": true
            }))
            .is_err()
        );
    }

    #[test]
    fn scheduled_times_require_utc_and_a_positive_range() {
        let mut settings = scheduled();
        settings.start = Some("2026-12-10T09:00:00+03:30".to_owned());
        assert_eq!(
            settings.validate(),
            Err("Use a UTC time such as 2026-01-01T09:00:00Z.")
        );

        settings.start = Some("2026-12-10T17:00:00Z".to_owned());
        settings.end = Some("2026-12-10T09:00:00Z".to_owned());
        assert_eq!(
            settings.validate(),
            Err("The end time must be after the start time.")
        );

        settings.start = Some("2026-12-10T09:00:00.500Z".to_owned());
        settings.end = Some("2026-12-10T09:00:01Z".to_owned());
        assert_eq!(settings.validate(), Ok(()));
    }
}
