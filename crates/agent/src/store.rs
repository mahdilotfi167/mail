//! An in-memory store implementing both the conversation and approval
//! contracts.
//!
//! It is the reference implementation for the conformance suite: snapshot
//! and restore round-trips the exact durable state, so a run paused for
//! approval can be resumed by a new engine instance. The production SQLite
//! implementation lives in `mail-agent-store` and must satisfy the same
//! traits.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use agent_api::{
    ApprovalId, ApprovalState, ApprovalStore, Conversation, ConversationStore, Effect,
    PendingApproval, PermitId, PermitRecord, RunId, RunState, StoreError, ThreadId, TimestampMs,
};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use agent_api::Message;

/// One thread's durable rows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadState {
    pub messages: Vec<Message>,
    pub runs: BTreeMap<RunId, RunState>,
}

/// A serializable dump of every table this store owns.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StoreSnapshot {
    pub threads: BTreeMap<ThreadId, ThreadState>,
    pub approvals: BTreeMap<ApprovalId, PendingApproval>,
    pub permits: BTreeMap<PermitId, PermitRecord>,
}

/// The in-memory reference store.
#[derive(Clone, Default)]
pub struct MemoryStore {
    inner: Arc<Mutex<StoreSnapshot>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> StoreSnapshot {
        self.inner.lock().expect("store lock").clone()
    }

    pub fn restore(&self, snapshot: StoreSnapshot) {
        *self.inner.lock().expect("store lock") = snapshot;
    }

    pub fn from_snapshot(snapshot: StoreSnapshot) -> Self {
        Self {
            inner: Arc::new(Mutex::new(snapshot)),
        }
    }

    fn with<R>(&self, f: impl FnOnce(&mut StoreSnapshot) -> R) -> R {
        let mut guard = self.inner.lock().expect("store lock");
        f(&mut guard)
    }
}

impl From<StoreSnapshot> for MemoryStore {
    fn from(snapshot: StoreSnapshot) -> Self {
        Self::from_snapshot(snapshot)
    }
}

#[async_trait]
impl ConversationStore for MemoryStore {
    async fn load(&self, thread: &ThreadId) -> Result<Conversation, StoreError> {
        self.with(|state| {
            let Some(stored) = state.threads.get(thread) else {
                return Err(StoreError::NotFound);
            };
            let approvals = state
                .approvals
                .values()
                .filter(|approval| &approval.thread == thread)
                .cloned()
                .collect();
            Ok(Conversation {
                thread: thread.clone(),
                messages: stored.messages.clone(),
                runs: stored.runs.clone(),
                approvals,
            })
        })
    }

    async fn apply(&self, thread: &ThreadId, effects: Vec<Effect>) -> Result<(), StoreError> {
        self.with(|state| {
            let thread_state = state
                .threads
                .entry(thread.clone())
                .or_insert_with(ThreadState::default);
            for effect in effects {
                match effect {
                    Effect::StartRun { state: run } => {
                        thread_state.runs.insert(run.run.clone(), *run);
                    }
                    Effect::AppendMessage { message } => {
                        thread_state.messages.push(*message);
                    }
                    Effect::SetRunStatus { run, status, error } => {
                        let Some(state) = thread_state.runs.get_mut(&run) else {
                            return Err(StoreError::RunNotFound);
                        };
                        state.status = status;
                        state.error = error;
                    }
                    Effect::SetRunUsage {
                        run,
                        steps,
                        tool_calls,
                        input_tokens,
                        output_tokens,
                        cost_micros,
                        corrections,
                    } => {
                        let Some(state) = thread_state.runs.get_mut(&run) else {
                            return Err(StoreError::RunNotFound);
                        };
                        state.steps = steps;
                        state.tool_calls = tool_calls;
                        state.input_tokens = input_tokens;
                        state.output_tokens = output_tokens;
                        state.cost_micros = cost_micros;
                        state.corrections = corrections;
                    }
                    Effect::PutApproval { approval } => {
                        let approval = *approval;
                        match state.approvals.get(&approval.id) {
                            None => {
                                state.approvals.insert(approval.id.clone(), approval);
                            }
                            Some(existing)
                                if existing.state != ApprovalState::Pending
                                    && existing == &approval => {}
                            Some(existing) if existing.state == ApprovalState::Pending => {
                                state.approvals.insert(approval.id.clone(), approval);
                            }
                            Some(_) => return Err(StoreError::Conflict("approval".into())),
                        }
                    }
                    Effect::ResolveApproval {
                        approval,
                        state: resolution,
                        at_ms,
                    } => {
                        let Some(existing) = state.approvals.get_mut(&approval) else {
                            return Err(StoreError::ApprovalNotFound);
                        };
                        if existing.state.is_pending() {
                            existing.state = resolution;
                        } else if existing.state != resolution {
                            return Err(StoreError::AlreadyResolved);
                        }
                        let _ = at_ms;
                    }
                }
            }
            Ok(())
        })
    }

    async fn pending_approvals(
        &self,
        thread: &ThreadId,
    ) -> Result<Vec<PendingApproval>, StoreError> {
        Ok(self.with(|state| {
            state
                .approvals
                .values()
                .filter(|approval| {
                    &approval.thread == thread && approval.state == ApprovalState::Pending
                })
                .cloned()
                .collect()
        }))
    }

    async fn run(&self, run: &RunId) -> Result<Option<RunState>, StoreError> {
        Ok(self.with(|state| {
            state
                .threads
                .values()
                .find_map(|thread| thread.runs.get(run).cloned())
        }))
    }
}

#[async_trait]
impl ApprovalStore for MemoryStore {
    async fn put_pending(&self, pending: PendingApproval) -> Result<(), StoreError> {
        self.with(|state| match state.approvals.get(&pending.id) {
            None => {
                state.approvals.insert(pending.id.clone(), pending);
                Ok(())
            }
            Some(existing) if existing == &pending => Ok(()),
            Some(existing) if existing.state == ApprovalState::Pending => {
                state.approvals.insert(pending.id.clone(), pending);
                Ok(())
            }
            Some(_) => Err(StoreError::Conflict("approval".into())),
        })
    }

    async fn get_pending(&self, id: &ApprovalId) -> Result<Option<PendingApproval>, StoreError> {
        Ok(self.with(|state| state.approvals.get(id).cloned()))
    }

    async fn list_pending(&self, thread: &ThreadId) -> Result<Vec<PendingApproval>, StoreError> {
        Ok(self.with(|state| {
            let mut pending: Vec<_> = state
                .approvals
                .values()
                .filter(|approval| {
                    &approval.thread == thread && approval.state == ApprovalState::Pending
                })
                .cloned()
                .collect();
            pending.sort_by_key(|approval| approval.requested_at_ms);
            pending
        }))
    }

    async fn find_pending_for_call(
        &self,
        thread: &ThreadId,
        call: &agent_api::ToolCallId,
        input_hash: &str,
    ) -> Result<Option<PendingApproval>, StoreError> {
        Ok(self.with(|state| {
            state
                .approvals
                .values()
                .filter(|approval| {
                    &approval.thread == thread
                        && approval.state == ApprovalState::Pending
                        && &approval.call.id == call
                        && approval.input_hash == input_hash
                })
                .min_by_key(|approval| approval.requested_at_ms)
                .cloned()
        }))
    }

    async fn resolve_pending(
        &self,
        id: &ApprovalId,
        state: ApprovalState,
        _at_ms: TimestampMs,
    ) -> Result<(), StoreError> {
        self.with(|store| {
            let Some(existing) = store.approvals.get_mut(id) else {
                return Err(StoreError::ApprovalNotFound);
            };
            if existing.state.is_pending() {
                existing.state = state;
                Ok(())
            } else if existing.state == state {
                Ok(())
            } else {
                Err(StoreError::AlreadyResolved)
            }
        })
    }

    async fn issue_permit(
        &self,
        approval: &ApprovalId,
        record: PermitRecord,
        _at_ms: TimestampMs,
    ) -> Result<(), StoreError> {
        self.with(|store| {
            let state = store
                .approvals
                .get(approval)
                .map(|pending| pending.state.clone())
                .ok_or(StoreError::ApprovalNotFound)?;
            match state {
                ApprovalState::Pending => {
                    if store.permits.contains_key(&record.id) {
                        return Err(StoreError::Conflict("permit".into()));
                    }
                    let permit_id = record.id.clone();
                    store.permits.insert(record.id.clone(), record);
                    if let Some(pending) = store.approvals.get_mut(approval) {
                        pending.state = ApprovalState::Approved { permit: permit_id };
                    }
                    Ok(())
                }
                ApprovalState::Approved { permit } if permit == record.id => Ok(()),
                _ => Err(StoreError::AlreadyResolved),
            }
        })
    }

    async fn get_permit(&self, id: &PermitId) -> Result<Option<PermitRecord>, StoreError> {
        Ok(self.with(|state| state.permits.get(id).cloned()))
    }

    async fn consume_permit(
        &self,
        id: &PermitId,
        at_ms: TimestampMs,
    ) -> Result<PermitRecord, StoreError> {
        self.with(|store| {
            let Some(record) = store.permits.get_mut(id) else {
                return Err(StoreError::PermitNotFound);
            };
            if record.revoked_at_ms.is_some() {
                return Err(StoreError::Conflict("permit revoked".into()));
            }
            if record.consumed_at_ms.is_some() {
                return Err(StoreError::AlreadyConsumed);
            }
            if at_ms >= record.expires_at_ms {
                return Err(StoreError::Expired);
            }
            record.consumed_at_ms = Some(at_ms);
            Ok(record.clone())
        })
    }
}
