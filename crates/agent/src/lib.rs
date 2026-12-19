//! Agent services: authorization, approvals, tools, context and audit.
//!
//! The native engine is replaceable; these services are not. A tool runs
//! only through [`ToolHost`](agent_api::ToolHost), a write needs a permit,
//! and the authorization service is the only issuer of permits.

pub mod audit;
pub mod authorization;
pub mod context;
pub mod sqlite;
pub mod store;
pub mod testing;
pub mod tools;
pub mod validate;

pub use audit::{JsonlAudit, MemoryAudit};
pub use authorization::{AuthorizationService, DefaultPolicy};
pub use context::ScopedContextPolicy;
pub use sqlite::{SqliteConversationStore, StoreKey};
pub use store::{MemoryStore, StoreSnapshot};
pub use tools::{
    CalendarEventSummary, FolderSummary, MailBody, MailReadProvider, MailSummary, PersonSummary,
    ReadError, SearchHit, SearchResult, ToolRegistry, WriteExecutor, read_tool_specs,
    wrap_untrusted,
};
