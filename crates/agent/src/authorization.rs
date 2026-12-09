//! The approval broker: reviews, durable pending approvals, and single-use
//! permits.
//!
//! This is the integrated authorization API used by the agent loop and by D4
//! write backends. It implements [`Gate`] and [`PermitVerifier`].

use std::{collections::BTreeSet, sync::Arc};

use agent_api::{
    AccountId, ApprovalActor, ApprovalDecision, ApprovalId, ApprovalState, ApprovalStore,
    AuditKind, AuditRecord, AuditSink, AuthorizationPolicy, Clock, Decision, Egress, Gate,
    GateDecision, GateError, PendingApproval, Permit, PermitClaims, PermitError, PermitId,
    PermitRecord, PermitVerifier, PolicyDecision, Review, ReviewDraft, ReviewError, ReviewSource,
    RunId, StoreError, ThreadId, TimestampMs, ToolCall, ToolClass, ToolScope, ToolSpec,
    same_change_keys, tool_call_input_hash,
};
use async_trait::async_trait;

/// Maps a tool name to its read/write class and egress, for the gate.
pub trait ToolClassify: Send + Sync {
    fn classify(&self, tool: &str) -> Option<(ToolClass, Egress)>;
}

/// A classifier built from a tool catalog.
#[derive(Clone, Debug, Default)]
pub struct StaticClassifier {
    entries: std::collections::BTreeMap<String, (ToolClass, Egress)>,
}

impl StaticClassifier {
    pub fn new(specs: impl IntoIterator<Item = ToolSpec>) -> Self {
        Self {
            entries: specs
                .into_iter()
                .map(|spec| (spec.name, (spec.class, spec.egress)))
                .collect(),
        }
    }
}

impl ToolClassify for StaticClassifier {
    fn classify(&self, tool: &str) -> Option<(ToolClass, Egress)> {
        self.entries.get(tool).copied()
    }
}

/// The default product policy: reads run, writes and egress need approval,
/// and a read-only scope denies both.
#[derive(Clone, Debug)]
pub struct DefaultPolicy {
    pub denied_tools: BTreeSet<String>,
    pub require_approval_for_egress: bool,
}

impl Default for DefaultPolicy {
    fn default() -> Self {
        Self {
            denied_tools: BTreeSet::new(),
            require_approval_for_egress: true,
        }
    }
}

impl AuthorizationPolicy for DefaultPolicy {
    fn decide(
        &self,
        call: &ToolCall,
        scope: &ToolScope,
        class: ToolClass,
        egress: Egress,
        _draft: Option<&ReviewDraft>,
    ) -> PolicyDecision {
        if self.denied_tools.contains(&call.name) {
            return PolicyDecision::Deny {
                reason: "the operation is disabled by policy".into(),
                policy: "denied_tools".into(),
            };
        }
        if scope.read_only && (class == ToolClass::Write || egress == Egress::External) {
            return PolicyDecision::Deny {
                reason: "this run is read-only".into(),
                policy: "read_only".into(),
            };
        }
        if egress == Egress::External && !scope.allow_egress {
            return PolicyDecision::Deny {
                reason: "this run may not send data outside the account".into(),
                policy: "egress".into(),
            };
        }
        match (class, egress) {
            (ToolClass::Read, Egress::None) => PolicyDecision::Allow,
            (ToolClass::Write, _) => PolicyDecision::RequireApproval,
            (ToolClass::Read, Egress::External) if self.require_approval_for_egress => {
                PolicyDecision::RequireApproval
            }
            (ToolClass::Read, Egress::External) => PolicyDecision::Allow,
        }
    }
}

/// The single approval and permit authority.
pub struct AuthorizationService {
    store: Arc<dyn ApprovalStore>,
    reviews: Arc<dyn ReviewSource>,
    policy: Arc<dyn AuthorizationPolicy>,
    classifier: Arc<dyn ToolClassify>,
    audit: Arc<dyn AuditSink>,
    clock: Arc<dyn Clock>,
    approval_ttl_ms: TimestampMs,
    permit_ttl_ms: TimestampMs,
}

impl AuthorizationService {
    pub fn new(
        store: Arc<dyn ApprovalStore>,
        reviews: Arc<dyn ReviewSource>,
        policy: Arc<dyn AuthorizationPolicy>,
        classifier: Arc<dyn ToolClassify>,
        audit: Arc<dyn AuditSink>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            store,
            reviews,
            policy,
            classifier,
            audit,
            clock,
            approval_ttl_ms: 5 * 60 * 1_000,
            permit_ttl_ms: 2 * 60 * 1_000,
        }
    }

    pub fn with_ttls(mut self, approval_ttl_ms: TimestampMs, permit_ttl_ms: TimestampMs) -> Self {
        self.approval_ttl_ms = approval_ttl_ms;
        self.permit_ttl_ms = permit_ttl_ms;
        self
    }

    pub fn clock(&self) -> &Arc<dyn Clock> {
        &self.clock
    }

    /// List the approvals still waiting for this thread.
    pub async fn pending(&self, thread: &ThreadId) -> Result<Vec<PendingApproval>, StoreError> {
        self.store.list_pending(thread).await
    }

    /// Look up one approval, pending or resolved.
    pub async fn approval(&self, id: &ApprovalId) -> Result<Option<PendingApproval>, StoreError> {
        self.store.get_pending(id).await
    }

    fn audit(&self, record: AuditRecord) {
        // A failed audit write must not silently un-deny a call. Callers that
        // must fail closed (permit issue/consume) check the result themselves.
        let _ = self.audit.record(record);
    }

    fn deny(
        &self,
        call: &ToolCall,
        scope: &ToolScope,
        reason: impl Into<String>,
        policy: impl Into<String>,
    ) -> GateDecision {
        let reason = reason.into();
        let policy = policy.into();
        self.audit(
            AuditRecord::new(AuditKind::PolicyDenied)
                .account(scope.account.clone())
                .thread(scope.thread.clone())
                .call(call.id.clone())
                .detail("policy", policy.clone())
                .detail("reason", reason.clone()),
        );
        GateDecision::Deny { reason, policy }
    }

    fn review(&self, call: &ToolCall, scope: &ToolScope, draft: ReviewDraft) -> Review {
        let now = self.clock.now_ms();
        Review {
            approval_id: ApprovalId::new(),
            account: scope.account.clone(),
            thread: scope.thread.clone(),
            call_id: call.id.clone(),
            tool: call.name.clone(),
            operation: if draft.operation.is_empty() {
                call.name.clone()
            } else {
                draft.operation
            },
            input_hash: tool_call_input_hash(call),
            title: if draft.title.is_empty() {
                format!("Approve {}", call.name)
            } else {
                draft.title
            },
            summary: draft.summary,
            change_keys: draft.change_keys,
            recipients: draft.recipients,
            external_recipients: draft.external_recipients,
            item_count: draft.item_count,
            diff: draft.diff,
            warnings: draft.warnings,
            risk: draft.risk,
            prepared_at_ms: now,
            expires_at_ms: now + self.approval_ttl_ms,
            metadata: draft.metadata,
        }
    }

    async fn check_inner(&self, call: &ToolCall, scope: &ToolScope) -> GateDecision {
        if !scope.allows_tool(&call.name) {
            return self.deny(
                call,
                scope,
                "the tool is not available in this scope",
                "scope",
            );
        }
        let Some((class, egress)) = self.classifier.classify(&call.name) else {
            return self.deny(call, scope, "the tool is not registered", "unknown_tool");
        };

        // A cheap policy pass first: read-only and disabled tools never touch
        // the write backend.
        if let PolicyDecision::Deny { reason, policy } =
            self.policy.decide(call, scope, class, egress, None)
        {
            return self.deny(call, scope, reason, policy);
        }

        if class == ToolClass::Read && egress == Egress::None {
            return GateDecision::Allow;
        }

        let input_hash = tool_call_input_hash(call);
        let run = scope.run.clone().unwrap_or_default();
        let now = self.clock.now_ms();
        if let Ok(Some(existing)) = self
            .store
            .find_pending_for_call(&scope.thread, &call.id, &input_hash)
            .await
            && existing.run == run
        {
            if !existing.is_expired(now) {
                return GateDecision::NeedsApproval(Box::new(existing.review));
            }
            let _ = self
                .store
                .resolve_pending(&existing.id, ApprovalState::Expired, now)
                .await;
            self.audit(
                AuditRecord::new(AuditKind::ApprovalExpired)
                    .account(existing.review.account.clone())
                    .thread(existing.thread.clone())
                    .run(existing.run.clone())
                    .approval(existing.id.clone())
                    .call(existing.call.id.clone()),
            );
        }

        let draft = match self.reviews.prepare(call, scope).await {
            Ok(draft) => draft,
            Err(ReviewError::Unsupported) => {
                return self.deny(call, scope, "the operation is not supported", "review");
            }
            Err(error) => {
                return self.deny(
                    call,
                    scope,
                    format!("the review could not be prepared: {error}"),
                    "review",
                );
            }
        };

        match self.policy.decide(call, scope, class, egress, Some(&draft)) {
            PolicyDecision::Deny { reason, policy } => self.deny(call, scope, reason, policy),
            PolicyDecision::Allow => GateDecision::Allow,
            PolicyDecision::RequireApproval => {
                let review = self.review(call, scope, draft);
                let pending = PendingApproval::from_review(
                    scope.thread.clone(),
                    run,
                    call.clone(),
                    review.clone(),
                    now,
                );
                if let Err(error) = self.store.put_pending(pending.clone()).await {
                    return self.deny(
                        call,
                        scope,
                        format!("the approval could not be saved: {error}"),
                        "approval",
                    );
                }
                if let Err(error) = self.audit.record(
                    AuditRecord::new(AuditKind::ApprovalRequested)
                        .account(review.account.clone())
                        .thread(review.thread.clone())
                        .run(pending.run.clone())
                        .approval(review.approval_id.clone())
                        .call(review.call_id.clone())
                        .detail("tool", review.tool.clone())
                        .detail("risk", format!("{:?}", review.risk)),
                ) {
                    let _ = self
                        .store
                        .resolve_pending(&pending.id, ApprovalState::Cancelled, now)
                        .await;
                    return self.deny(
                        call,
                        scope,
                        format!("the approval could not be audited: {error}"),
                        "audit",
                    );
                }
                GateDecision::NeedsApproval(Box::new(review))
            }
        }
    }

    fn check_decision_hash(call: &ToolCall, pending: &PendingApproval) -> bool {
        pending.call.id == call.id
            && pending.call.name == call.name
            && pending.input_hash == tool_call_input_hash(call)
    }
}

#[async_trait]
impl Gate for AuthorizationService {
    async fn check(&self, call: &ToolCall, scope: &ToolScope) -> GateDecision {
        self.check_inner(call, scope).await
    }

    async fn register_pending(&self, pending: &PendingApproval) -> Result<(), GateError> {
        // The gate saved the authoritative review when it issued the decision.
        // Never accept an engine-made copy: a different review would let the
        // approval sheet show one thing while the permit binds another.
        let Some(stored) = self.store.get_pending(&pending.id).await? else {
            return Err(GateError::NotFound);
        };
        let same = stored.thread == pending.thread
            && stored.run == pending.run
            && stored.call == pending.call
            && stored.input_hash == pending.input_hash
            && stored.review == pending.review
            && stored.expires_at_ms == pending.expires_at_ms;
        if !same {
            return Err(GateError::InputMismatch);
        }
        Ok(())
    }

    async fn redeem(
        &self,
        call: &ToolCall,
        decision: &ApprovalDecision,
    ) -> Result<Permit, GateError> {
        let Some(pending) = self.store.get_pending(&decision.approval_id).await? else {
            return Err(GateError::NotFound);
        };
        if pending.state.is_resolved() {
            return Err(GateError::AlreadyResolved);
        }
        let now = self.clock.now_ms();
        if pending.is_expired(now) {
            let _ = self
                .store
                .resolve_pending(&pending.id, ApprovalState::Expired, now)
                .await;
            self.audit(
                AuditRecord::new(AuditKind::ApprovalExpired)
                    .account(pending.review.account.clone())
                    .thread(pending.thread.clone())
                    .run(pending.run.clone())
                    .approval(pending.id.clone())
                    .call(pending.call.id.clone()),
            );
            return Err(GateError::Expired);
        }
        if !decision.actor.is_trusted() {
            self.audit(
                AuditRecord::new(AuditKind::ApprovalRejected)
                    .account(pending.review.account.clone())
                    .thread(pending.thread.clone())
                    .run(pending.run.clone())
                    .approval(pending.id.clone())
                    .call(pending.call.id.clone())
                    .detail("reason", "untrusted actor"),
            );
            return Err(GateError::UntrustedActor);
        }
        if !Self::check_decision_hash(call, &pending)
            || decision.expected_input_hash != pending.input_hash
        {
            self.audit(
                AuditRecord::new(AuditKind::ApprovalRejected)
                    .account(pending.review.account.clone())
                    .thread(pending.thread.clone())
                    .run(pending.run.clone())
                    .approval(pending.id.clone())
                    .call(pending.call.id.clone())
                    .detail("reason", "input mismatch"),
            );
            return Err(GateError::InputMismatch);
        }
        if !same_change_keys(
            &decision.expected_change_keys,
            &pending.review.sorted_change_keys(),
        ) {
            self.audit(
                AuditRecord::new(AuditKind::ApprovalRejected)
                    .account(pending.review.account.clone())
                    .thread(pending.thread.clone())
                    .run(pending.run.clone())
                    .approval(pending.id.clone())
                    .call(pending.call.id.clone())
                    .detail("reason", "stale change key"),
            );
            return Err(GateError::StaleChangeKey);
        }

        if decision.decision == Decision::Deny {
            let reason = decision
                .note
                .clone()
                .unwrap_or_else(|| "the user denied the call".into());
            self.store
                .resolve_pending(
                    &pending.id,
                    ApprovalState::Denied {
                        reason: reason.clone(),
                    },
                    now,
                )
                .await?;
            self.audit(
                AuditRecord::new(AuditKind::ApprovalDenied)
                    .account(pending.review.account.clone())
                    .thread(pending.thread.clone())
                    .run(pending.run.clone())
                    .approval(pending.id.clone())
                    .call(pending.call.id.clone()),
            );
            return Err(GateError::Denied(reason));
        }

        if let Err(error) = self.reviews.revalidate(&pending.review).await {
            self.audit(
                AuditRecord::new(AuditKind::ApprovalRejected)
                    .account(pending.review.account.clone())
                    .thread(pending.thread.clone())
                    .run(pending.run.clone())
                    .approval(pending.id.clone())
                    .call(pending.call.id.clone())
                    .detail("reason", format!("revalidation failed: {error}")),
            );
            return Err(match error {
                ReviewError::StaleChangeKey => GateError::StaleChangeKey,
                ReviewError::NotFound => GateError::NotFound,
                other => GateError::PolicyDenied(other.to_string()),
            });
        }

        let permit_id = PermitId::new();
        let record = PermitRecord {
            id: permit_id.clone(),
            approval_id: pending.id.clone(),
            account: pending.review.account.clone(),
            thread: pending.thread.clone(),
            tool: pending.call.name.clone(),
            operation: pending.review.operation.clone(),
            input_hash: pending.input_hash.clone(),
            change_keys: pending.review.sorted_change_keys(),
            issued_at_ms: now,
            expires_at_ms: pending.expires_at_ms.min(now + self.permit_ttl_ms),
            consumed_at_ms: None,
            revoked_at_ms: None,
        };
        self.store
            .issue_permit(&pending.id, record.clone(), now)
            .await?;
        self.audit.record(
            AuditRecord::new(AuditKind::PermitIssued)
                .account(pending.review.account.clone())
                .thread(pending.thread.clone())
                .run(pending.run.clone())
                .approval(pending.id.clone())
                .permit(permit_id)
                .call(pending.call.id.clone())
                .detail("tool", pending.call.name.clone()),
        )?;
        self.audit(
            AuditRecord::new(AuditKind::ApprovalGranted)
                .account(pending.review.account.clone())
                .thread(pending.thread.clone())
                .run(pending.run.clone())
                .approval(pending.id.clone())
                .call(pending.call.id.clone()),
        );
        Ok(Permit::from_record(record))
    }
}

#[async_trait]
impl PermitVerifier for AuthorizationService {
    async fn consume(&self, permit: Permit) -> Result<agent_api::ConsumedPermit, PermitError> {
        let claims = permit.claims().clone();
        let Some(record) = self
            .store
            .get_permit(&claims.id)
            .await
            .map_err(|error| PermitError::Store(error.to_string()))?
        else {
            self.audit(
                AuditRecord::new(AuditKind::PermitRejected)
                    .approval(claims.approval_id.clone())
                    .permit(claims.id.clone())
                    .detail("reason", "unknown permit"),
            );
            return Err(PermitError::NotFound);
        };
        if !record_matches(&record, &claims) {
            self.audit(
                AuditRecord::new(AuditKind::PermitRejected)
                    .approval(claims.approval_id.clone())
                    .permit(claims.id.clone())
                    .detail("reason", "binding mismatch"),
            );
            return Err(PermitError::BindingMismatch);
        }
        if record.revoked_at_ms.is_some() {
            return Err(PermitError::Revoked);
        }
        let now = self.clock.now_ms();
        if record.consumed_at_ms.is_some() {
            return Err(PermitError::AlreadyConsumed);
        }
        if now >= record.expires_at_ms {
            return Err(PermitError::Expired);
        }
        let consumed =
            self.store
                .consume_permit(&claims.id, now)
                .await
                .map_err(|error| match error {
                    StoreError::AlreadyConsumed => PermitError::AlreadyConsumed,
                    StoreError::Expired => PermitError::Expired,
                    other => PermitError::Store(other.to_string()),
                })?;
        self.audit.record(
            AuditRecord::new(AuditKind::PermitConsumed)
                .account(consumed.account.clone())
                .thread(consumed.thread.clone())
                .approval(consumed.approval_id.clone())
                .permit(consumed.id.clone())
                .detail("tool", consumed.tool.clone()),
        )?;
        let consumed_at_ms = consumed.consumed_at_ms.unwrap_or(now);
        Ok(agent_api::ConsumedPermit::from_verified(
            consumed.claims(),
            consumed_at_ms,
        ))
    }
}

fn record_matches(record: &PermitRecord, claims: &PermitClaims) -> bool {
    record.id == claims.id
        && record.approval_id == claims.approval_id
        && record.account == claims.account
        && record.thread == claims.thread
        && record.tool == claims.tool
        && record.operation == claims.operation
        && record.input_hash == claims.input_hash
        && record.change_keys == claims.change_keys
        && record.issued_at_ms == claims.issued_at_ms
        && record.expires_at_ms == claims.expires_at_ms
}

/// The audit record for an approval decision made by a user, exported for the
/// app layer.
pub fn decision_actor_label(actor: &ApprovalActor) -> &'static str {
    match actor {
        ApprovalActor::TrustedWindow { .. } => "trusted_window",
        ApprovalActor::Webview => "webview",
        ApprovalActor::Cli => "cli",
        ApprovalActor::Automation => "automation",
    }
}

/// A typed convenience for backends that only need the permit's account.
pub fn permit_account(permit: &Permit) -> &AccountId {
    &permit.claims().account
}

/// A helper used by tests and adapters to build a review expiry.
pub fn default_review_expiry(now_ms: TimestampMs) -> TimestampMs {
    now_ms + 5 * 60 * 1_000
}

/// Re-export for callers that only need the stored run id.
pub type ApprovalRun = RunId;
