//! Tool descriptions, calls and outcomes.
//!
//! `ToolSpec` is ours. An engine adapter converts it into a provider or
//! third-party engine format; no tool is ever written against such a format.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    ids::{AccountId, ThreadId, ToolCallId},
    message::Part,
};

/// Whether a tool reads or changes the world.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolClass {
    Read,
    Write,
}

/// Whether data leaves the machine when the tool runs.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Egress {
    /// Data stays local or goes only to the account's own server.
    None,
    /// The call sends mailbox data to a third party (an MCP server or a
    /// remote model provider).
    External,
}

/// The engine-neutral description of one tool.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    /// JSON Schema for the arguments.
    pub input_schema: Value,
    pub class: ToolClass,
    pub egress: Egress,
    /// Whether results contain mail data and must be wrapped as untrusted.
    pub untrusted_output: bool,
}

/// One model-requested tool call.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: ToolCallId,
    pub name: String,
    pub arguments: Value,
}

impl ToolCall {
    pub fn new(id: ToolCallId, name: impl Into<String>, arguments: Value) -> Self {
        Self {
            id,
            name: name.into(),
            arguments,
        }
    }
}

/// The execution result of a tool call.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Ok,
    Error,
    Denied,
    InvalidArguments,
    UnknownTool,
    UnsupportedTool,
    Cancelled,
}

/// What the model sees for one call.
///
/// Content is model-facing. `display` is a short, redacted summary for the
/// UI; it never contains item ids or change keys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolOutcome {
    pub call_id: ToolCallId,
    pub name: String,
    pub status: ToolStatus,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured: Option<Value>,
    #[serde(default)]
    pub untrusted: bool,
    /// The account whose data this result contains. Compaction keeps results
    /// tied to this account.
    pub account: AccountId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    #[serde(default)]
    pub retryable: bool,
}

impl ToolOutcome {
    pub fn ok(
        call: &ToolCall,
        account: AccountId,
        content: impl Into<String>,
        structured: Option<Value>,
        untrusted: bool,
    ) -> Self {
        Self {
            call_id: call.id.clone(),
            name: call.name.clone(),
            status: ToolStatus::Ok,
            content: content.into(),
            structured,
            untrusted,
            account,
            display: None,
            retryable: false,
        }
    }

    pub fn error(
        call: &ToolCall,
        account: AccountId,
        status: ToolStatus,
        message: impl Into<String>,
        retryable: bool,
    ) -> Self {
        Self {
            call_id: call.id.clone(),
            name: call.name.clone(),
            status,
            content: message.into(),
            structured: None,
            untrusted: false,
            account,
            display: None,
            retryable,
        }
    }

    pub fn denied(call: &ToolCall, account: AccountId, reason: impl Into<String>) -> Self {
        Self::error(call, account, ToolStatus::Denied, reason, false)
    }

    pub fn as_part(&self) -> Part {
        Part::ToolResult {
            call_id: self.call_id.clone(),
            name: self.name.clone(),
            outcome: self.clone(),
        }
    }
}

/// The tools and permissions of one run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolScope {
    pub account: AccountId,
    pub thread: ThreadId,
    /// The run this scope belongs to. The native engine sets it so the gate
    /// can save an approval before the engine sees it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<crate::ids::RunId>,
    /// When set, only these tools are exposed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_tools: Option<BTreeSet<String>>,
    /// No writes and no external egress.
    #[serde(default)]
    pub read_only: bool,
    /// Allow calls that send data outside the account's own server.
    #[serde(default)]
    pub allow_egress: bool,
    /// The skill that scoped this run, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
}

impl ToolScope {
    pub fn new(account: AccountId, thread: ThreadId) -> Self {
        Self {
            account,
            thread,
            run: None,
            allowed_tools: None,
            read_only: false,
            allow_egress: false,
            skill: None,
        }
    }

    pub fn for_run(mut self, run: crate::ids::RunId) -> Self {
        self.run = Some(run);
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn allow_egress(mut self, allow_egress: bool) -> Self {
        self.allow_egress = allow_egress;
        self
    }

    pub fn allowed_tools(mut self, tools: impl IntoIterator<Item = String>) -> Self {
        self.allowed_tools = Some(tools.into_iter().collect());
        self
    }

    pub fn allows_tool(&self, name: &str) -> bool {
        self.allowed_tools
            .as_ref()
            .is_none_or(|allowed| allowed.contains(name))
    }
}

impl fmt::Display for ToolStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ok => "ok",
            Self::Error => "error",
            Self::Denied => "denied",
            Self::InvalidArguments => "invalid_arguments",
            Self::UnknownTool => "unknown_tool",
            Self::UnsupportedTool => "unsupported_tool",
            Self::Cancelled => "cancelled",
        })
    }
}
