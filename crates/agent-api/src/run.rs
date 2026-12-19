//! Run status, limits and turn input.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::ids::{RunId, ThreadId, TimestampMs};

/// Where a run stands.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Running,
    WaitingApproval,
    Completed,
    Cancelled,
    BudgetExceeded,
    Failed,
}

impl RunStatus {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Cancelled | Self::BudgetExceeded | Self::Failed
        )
    }

    pub fn is_waiting(self) -> bool {
        matches!(self, Self::WaitingApproval)
    }
}

/// The saved state of one run.
///
/// Counters live here so a resumed run continues its budget instead of
/// starting over. Engine-private state is never stored here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunState {
    pub run: RunId,
    pub thread: ThreadId,
    pub status: RunStatus,
    pub steps: u32,
    pub tool_calls: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_micros: u64,
    pub corrections: u32,
    pub started_at_ms: TimestampMs,
    pub updated_at_ms: TimestampMs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl RunState {
    pub fn new(run: RunId, thread: ThreadId, at_ms: TimestampMs) -> Self {
        Self {
            run,
            thread,
            status: RunStatus::Running,
            steps: 0,
            tool_calls: 0,
            input_tokens: 0,
            output_tokens: 0,
            cost_micros: 0,
            corrections: 0,
            started_at_ms: at_ms,
            updated_at_ms: at_ms,
            error: None,
        }
    }
}

/// The hard bounds of one run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunLimits {
    pub max_steps: u32,
    pub max_tool_calls: u32,
    pub max_input_tokens: u64,
    pub max_output_tokens: u64,
    pub max_cost_micros: u64,
    pub wall_clock_ms: u64,
    pub max_parallel_reads: usize,
    pub max_tool_result_bytes: usize,
    /// How many unknown-tool or invalid-argument corrections the model gets.
    pub max_corrections: u32,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            max_steps: 24,
            max_tool_calls: 48,
            max_input_tokens: 200_000,
            max_output_tokens: 32_000,
            max_cost_micros: 2_000_000,
            wall_clock_ms: 10 * 60 * 1_000,
            max_parallel_reads: 3,
            max_tool_result_bytes: 256 * 1024,
            max_corrections: 1,
        }
    }
}

/// One user turn handed to an engine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnInput {
    pub text: String,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    /// Attached context snapshot stored on the user message (D14).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<crate::message::ContextPart>,
}

impl TurnInput {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            metadata: BTreeMap::new(),
            context: None,
        }
    }
}

/// The current wall clock, injected so tests and replay are deterministic.
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> TimestampMs;
}

/// The system clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> TimestampMs {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as TimestampMs)
            .unwrap_or(0)
    }
}

/// A clock that can be advanced by a test.
#[derive(Debug)]
pub struct ManualClock {
    now_ms: std::sync::atomic::AtomicI64,
}

impl ManualClock {
    pub fn new(now_ms: TimestampMs) -> Self {
        Self {
            now_ms: std::sync::atomic::AtomicI64::new(now_ms),
        }
    }

    pub fn set(&self, now_ms: TimestampMs) {
        self.now_ms
            .store(now_ms, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn advance(&self, delta_ms: TimestampMs) {
        self.now_ms
            .fetch_add(delta_ms, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now_ms(&self) -> TimestampMs {
        self.now_ms.load(std::sync::atomic::Ordering::SeqCst)
    }
}
