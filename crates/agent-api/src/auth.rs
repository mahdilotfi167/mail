//! Approvals, reviews and single-use permits.
//!
//! This module is the integrated authorization surface used by the agent
//! loop and by write backends. A write cannot run without a [`Permit`], and a
//! permit can be consumed exactly once. The rules live here, below every
//! engine, so a different (or buggy) agent engine cannot skip an approval.

use std::collections::BTreeMap;
use std::fmt;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    ids::{AccountId, ApprovalId, PermitId, ThreadId, TimestampMs, ToolCallId},
    store::StoreError,
    tool::{Egress, ToolCall, ToolClass, ToolScope},
};

/// One resource and the change key the user reviewed.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct ResourceVersion {
    pub resource: String,
    pub change_key: String,
}

impl ResourceVersion {
    pub fn new(resource: impl Into<String>, change_key: impl Into<String>) -> Self {
        Self {
            resource: resource.into(),
            change_key: change_key.into(),
        }
    }
}

/// One recipient shown in an approval review.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Recipient {
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    pub external: bool,
}

/// A before/after excerpt shown in the approval sheet.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReviewDiff {
    #[serde(default)]
    pub fields: Vec<String>,
    #[serde(default)]
    pub before: String,
    #[serde(default)]
    pub after: String,
}

/// How dangerous the reviewed operation is.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    #[default]
    Low,
    Medium,
    High,
}

/// What a review source returns before the authorization service binds it to
/// a call, a hash and an expiry.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReviewDraft {
    pub operation: String,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub change_keys: Vec<ResourceVersion>,
    #[serde(default)]
    pub recipients: Vec<Recipient>,
    #[serde(default)]
    pub external_recipients: Vec<String>,
    #[serde(default)]
    pub item_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<ReviewDiff>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub risk: RiskLevel,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

/// The exact object shown in the trusted approval sheet.
///
/// Everything here comes from the review source (a write backend re-reading
/// change keys), never from model text. Model-written explanations belong in
/// the chat, not in this struct.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub approval_id: ApprovalId,
    pub account: AccountId,
    pub thread: ThreadId,
    pub call_id: ToolCallId,
    pub tool: String,
    pub operation: String,
    /// A canonical hash of the tool name and arguments.
    pub input_hash: String,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub change_keys: Vec<ResourceVersion>,
    #[serde(default)]
    pub recipients: Vec<Recipient>,
    #[serde(default)]
    pub external_recipients: Vec<String>,
    #[serde(default)]
    pub item_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<ReviewDiff>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub risk: RiskLevel,
    pub prepared_at_ms: TimestampMs,
    pub expires_at_ms: TimestampMs,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

impl Review {
    /// Whether the review is still valid at `now_ms`.
    pub fn is_expired(&self, now_ms: TimestampMs) -> bool {
        now_ms >= self.expires_at_ms
    }

    /// The reviewed change-key set, sorted for comparison.
    pub fn sorted_change_keys(&self) -> Vec<ResourceVersion> {
        let mut keys = self.change_keys.clone();
        keys.sort();
        keys
    }
}

/// Where an approval stands.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ApprovalState {
    Pending,
    Approved { permit: PermitId },
    Denied { reason: String },
    Expired,
    Cancelled,
}

impl ApprovalState {
    pub fn is_pending(&self) -> bool {
        matches!(self, Self::Pending)
    }

    pub fn is_resolved(&self) -> bool {
        !self.is_pending()
    }
}

/// Durable state for one approval.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PendingApproval {
    pub id: ApprovalId,
    pub thread: ThreadId,
    pub run: crate::ids::RunId,
    pub call: ToolCall,
    pub input_hash: String,
    pub review: Review,
    pub state: ApprovalState,
    pub requested_at_ms: TimestampMs,
    pub expires_at_ms: TimestampMs,
}

impl PendingApproval {
    pub fn from_review(
        thread: ThreadId,
        run: crate::ids::RunId,
        call: ToolCall,
        review: Review,
        at_ms: TimestampMs,
    ) -> Self {
        Self {
            id: review.approval_id.clone(),
            thread,
            run,
            input_hash: review.input_hash.clone(),
            expires_at_ms: review.expires_at_ms,
            call,
            review,
            state: ApprovalState::Pending,
            requested_at_ms: at_ms,
        }
    }

    pub fn is_expired(&self, now_ms: TimestampMs) -> bool {
        now_ms >= self.expires_at_ms
    }
}

/// Who approved or denied.
///
/// Only a dedicated trusted window may approve. A webview click, even from
/// the main UI, is untrusted and rejected by the authorization service.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "actor", rename_all = "snake_case")]
pub enum ApprovalActor {
    TrustedWindow { label: String },
    Webview,
    Cli,
    Automation,
}

impl ApprovalActor {
    pub fn is_trusted(&self) -> bool {
        matches!(self, Self::TrustedWindow { .. })
    }
}

/// The user's answer to a pending approval.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Approve,
    Deny,
}

/// A decision bound to the exact review the user saw.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApprovalDecision {
    pub approval_id: ApprovalId,
    pub decision: Decision,
    /// The hash from the review. A different input is a different approval.
    pub expected_input_hash: String,
    /// The change keys from the review. Any change is stale and must be
    /// reviewed again.
    pub expected_change_keys: Vec<ResourceVersion>,
    pub actor: ApprovalActor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub decided_at_ms: TimestampMs,
}

impl ApprovalDecision {
    pub fn approve(review: &Review, actor: ApprovalActor, at_ms: TimestampMs) -> Self {
        Self {
            approval_id: review.approval_id.clone(),
            decision: Decision::Approve,
            expected_input_hash: review.input_hash.clone(),
            expected_change_keys: review.sorted_change_keys(),
            actor,
            note: None,
            decided_at_ms: at_ms,
        }
    }

    pub fn deny(
        review: &Review,
        actor: ApprovalActor,
        reason: impl Into<String>,
        at_ms: TimestampMs,
    ) -> Self {
        Self {
            approval_id: review.approval_id.clone(),
            decision: Decision::Deny,
            expected_input_hash: review.input_hash.clone(),
            expected_change_keys: review.sorted_change_keys(),
            actor,
            note: Some(reason.into()),
            decided_at_ms: at_ms,
        }
    }
}

/// What the gate says about a call before it runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum GateDecision {
    Allow,
    NeedsApproval(Box<Review>),
    Deny { reason: String, policy: String },
}

/// The claims a permit proves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PermitClaims {
    pub id: PermitId,
    pub approval_id: ApprovalId,
    pub account: AccountId,
    pub thread: ThreadId,
    pub tool: String,
    pub operation: String,
    pub input_hash: String,
    pub change_keys: Vec<ResourceVersion>,
    pub issued_at_ms: TimestampMs,
    pub expires_at_ms: TimestampMs,
}

/// A single-use write permit.
///
/// The value is deliberately not `Clone` and its fields are private. The
/// preferred path is [`PermitVerifier::consume`], which burns the durable
/// record atomically; [`Permit::into_claims`] is the type-level fallback for
/// backends that do not own the authorization service.
#[derive(Debug)]
pub struct Permit {
    claims: PermitClaims,
}

impl Permit {
    /// Build a permit from a durable record.
    ///
    /// This is not proof by itself: a permit is only usable when the
    /// authorization service's verifier finds the matching record. The
    /// public constructor exists so the service (and alternative embedding
    /// backends) can issue and check the same value.
    pub fn from_record(record: PermitRecord) -> Self {
        Self {
            claims: record.claims(),
        }
    }

    pub fn id(&self) -> &PermitId {
        &self.claims.id
    }

    pub fn claims(&self) -> &PermitClaims {
        &self.claims
    }

    pub fn is_expired(&self, now_ms: TimestampMs) -> bool {
        now_ms >= self.claims.expires_at_ms
    }

    /// Consume the permit by value without consulting the durable record.
    ///
    /// Callers that hold an [`AuthorizationService`] should use
    /// [`PermitVerifier::consume`] instead so the single-use marker is
    /// persisted.
    pub fn into_claims(self) -> PermitClaims {
        self.claims
    }
}

/// A permit whose durable record was atomically marked used.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsumedPermit {
    claims: PermitClaims,
    consumed_at_ms: TimestampMs,
}

impl ConsumedPermit {
    /// Wrap claims whose durable record the verifier already burned.
    pub fn from_verified(claims: PermitClaims, consumed_at_ms: TimestampMs) -> Self {
        Self {
            claims,
            consumed_at_ms,
        }
    }

    pub fn claims(&self) -> &PermitClaims {
        &self.claims
    }

    pub fn consumed_at_ms(&self) -> TimestampMs {
        self.consumed_at_ms
    }

    pub fn into_claims(self) -> PermitClaims {
        self.claims
    }
}

/// The durable form of a permit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PermitRecord {
    pub id: PermitId,
    pub approval_id: ApprovalId,
    pub account: AccountId,
    pub thread: ThreadId,
    pub tool: String,
    pub operation: String,
    pub input_hash: String,
    pub change_keys: Vec<ResourceVersion>,
    pub issued_at_ms: TimestampMs,
    pub expires_at_ms: TimestampMs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumed_at_ms: Option<TimestampMs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at_ms: Option<TimestampMs>,
}

impl PermitRecord {
    pub fn claims(&self) -> PermitClaims {
        PermitClaims {
            id: self.id.clone(),
            approval_id: self.approval_id.clone(),
            account: self.account.clone(),
            thread: self.thread.clone(),
            tool: self.tool.clone(),
            operation: self.operation.clone(),
            input_hash: self.input_hash.clone(),
            change_keys: self.change_keys.clone(),
            issued_at_ms: self.issued_at_ms,
            expires_at_ms: self.expires_at_ms,
        }
    }
}

/// Burns a permit's durable record exactly once.
#[async_trait]
pub trait PermitVerifier: Send + Sync {
    async fn consume(&self, permit: Permit) -> Result<ConsumedPermit, PermitError>;
}

/// Why a permit could not be used.
#[derive(Debug, Error, Clone, Eq, PartialEq)]
pub enum PermitError {
    #[error("the permit is not known")]
    NotFound,
    #[error("the permit was already used")]
    AlreadyConsumed,
    #[error("the permit expired")]
    Expired,
    #[error("the permit was revoked")]
    Revoked,
    #[error("the permit does not match the call")]
    BindingMismatch,
    #[error("approval store failed: {0}")]
    Store(String),
}

impl From<crate::audit::AuditError> for PermitError {
    fn from(error: crate::audit::AuditError) -> Self {
        Self::Store(format!("audit: {error}"))
    }
}

/// Why a gate could not produce a permit.
#[derive(Debug, Error, Clone, Eq, PartialEq)]
pub enum GateError {
    #[error("the approval is not known")]
    NotFound,
    #[error("the approval was already resolved")]
    AlreadyResolved,
    #[error("the approval expired")]
    Expired,
    #[error("a reviewed change key is stale")]
    StaleChangeKey,
    #[error("the call does not match the reviewed input")]
    InputMismatch,
    #[error("the approval came from an untrusted surface")]
    UntrustedActor,
    #[error("the user denied the call: {0}")]
    Denied(String),
    #[error("the policy denied the call: {0}")]
    PolicyDenied(String),
    #[error("approval store failed: {0}")]
    Store(String),
}

impl From<StoreError> for GateError {
    fn from(error: StoreError) -> Self {
        Self::Store(error.to_string())
    }
}

impl From<crate::audit::AuditError> for GateError {
    fn from(error: crate::audit::AuditError) -> Self {
        Self::Store(format!("audit: {error}"))
    }
}

/// Why a review could not be prepared.
#[derive(Debug, Error, Clone, Eq, PartialEq)]
pub enum ReviewError {
    #[error("the operation is not supported")]
    Unsupported,
    #[error("the target no longer exists")]
    NotFound,
    #[error("a reviewed change key is stale")]
    StaleChangeKey,
    #[error("the review could not be prepared: {0}")]
    Failed(String),
}

/// Builds the review a user reads, from the write backend.
///
/// Implementations re-read change keys and never use model-supplied state.
#[async_trait]
pub trait ReviewSource: Send + Sync {
    async fn prepare(&self, call: &ToolCall, scope: &ToolScope)
    -> Result<ReviewDraft, ReviewError>;
    /// Re-check change keys immediately before issuing a permit. The default
    /// accepts what `prepare` returned.
    async fn revalidate(&self, _review: &Review) -> Result<(), ReviewError> {
        Ok(())
    }
}

/// A policy layered on top of the approval requirement.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum PolicyDecision {
    Allow,
    RequireApproval,
    Deny { reason: String, policy: String },
}

/// Decides whether a call may run without a review, needs one, or is denied.
pub trait AuthorizationPolicy: Send + Sync {
    fn decide(
        &self,
        call: &ToolCall,
        scope: &ToolScope,
        class: ToolClass,
        egress: Egress,
        draft: Option<&ReviewDraft>,
    ) -> PolicyDecision;
}

/// The durable approval and permit store.
///
/// `issue_permit` must be atomic: either the pending approval is resolved and
/// the permit record exists, or neither changed. That is what makes replay
/// and double-approval safe under a race.
#[async_trait]
pub trait ApprovalStore: Send + Sync {
    async fn put_pending(&self, pending: PendingApproval) -> Result<(), StoreError>;
    async fn get_pending(&self, id: &ApprovalId) -> Result<Option<PendingApproval>, StoreError>;
    async fn list_pending(&self, thread: &ThreadId) -> Result<Vec<PendingApproval>, StoreError>;
    /// An existing pending approval for the same call and input, if any.
    /// The gate uses it to avoid duplicate approval sheets.
    async fn find_pending_for_call(
        &self,
        thread: &ThreadId,
        call: &crate::ids::ToolCallId,
        input_hash: &str,
    ) -> Result<Option<PendingApproval>, StoreError>;
    async fn resolve_pending(
        &self,
        id: &ApprovalId,
        state: ApprovalState,
        at_ms: TimestampMs,
    ) -> Result<(), StoreError>;
    async fn issue_permit(
        &self,
        approval: &ApprovalId,
        record: PermitRecord,
        at_ms: TimestampMs,
    ) -> Result<(), StoreError>;
    async fn get_permit(&self, id: &PermitId) -> Result<Option<PermitRecord>, StoreError>;
    /// Atomically verify that the permit is unconsumed and unexpired, then
    /// mark it consumed. A second call must fail.
    async fn consume_permit(
        &self,
        id: &PermitId,
        at_ms: TimestampMs,
    ) -> Result<PermitRecord, StoreError>;
}

impl fmt::Display for Decision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Approve => "approve",
            Self::Deny => "deny",
        })
    }
}
