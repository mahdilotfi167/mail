//! Mail intelligence: shared thread assembly, triage prompt/schema, output
//! validation, deterministic facts, fingerprints and ref types.
//!
//! No Tauri, no network and no Rig. The crate is pure logic so both triage and
//! agent context can be tested against the same assembler and sanitizer.

pub mod prompt;
pub mod thread;
pub mod validate;

use mail_agent_store::normalize_for_search;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub use prompt::{
    PreviousCorrection, PromptInput, RecentCorrection, action_prompt, build_user_prompt,
    output_schema, system_prompt,
};
pub use thread::{
    AssembleOptions, AssembledThread, ThreadFacts, ThreadItem, assemble, assemble_with,
    detect_language, estimate_tokens,
};
pub use validate::{
    SummaryState, TriageAction, TriageOutput, ValidationContext, ValidationError,
    corrective_message, extract_first_json_object, sanitize_hint, validate_output,
};

/// Bump when the prompt, schema, summary thresholds or validation rules change
/// in a way that invalidates stored results.
pub const PROMPT_VERSION: u32 = 1;

/// The seven smart views. `vip` stays in the UI type for compatibility only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TriageView {
    NeedsReply,
    WaitingReply,
    NeedsAction,
    Fyi,
    Newsletter,
    Notification,
    Done,
}

impl TriageView {
    pub const ALL: [Self; 7] = [
        Self::NeedsReply,
        Self::WaitingReply,
        Self::NeedsAction,
        Self::Fyi,
        Self::Newsletter,
        Self::Notification,
        Self::Done,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::NeedsReply => "needs-reply",
            Self::WaitingReply => "waiting-reply",
            Self::NeedsAction => "needs-action",
            Self::Fyi => "fyi",
            Self::Newsletter => "newsletter",
            Self::Notification => "notification",
            Self::Done => "done",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "needs-reply" => Some(Self::NeedsReply),
            "waiting-reply" => Some(Self::WaitingReply),
            "needs-action" => Some(Self::NeedsAction),
            "fyi" => Some(Self::Fyi),
            "newsletter" => Some(Self::Newsletter),
            "notification" => Some(Self::Notification),
            "done" => Some(Self::Done),
            _ => None,
        }
    }

    /// Focused contains untriaged mail plus these views; Other has the rest.
    pub fn is_focused(self) -> bool {
        matches!(
            self,
            Self::NeedsReply | Self::WaitingReply | Self::NeedsAction
        )
    }
}

/// Closed list of probable actions. The model chooses a kind; the app owns the
/// prompt sent to the assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriageActionKind {
    DraftReply,
    DraftFollowup,
    CreateEvent,
    Summarize,
    Translate,
    AskAboutAttachment,
    FindRelated,
    CreateRule,
}

impl TriageActionKind {
    pub const ALL: [Self; 8] = [
        Self::DraftReply,
        Self::DraftFollowup,
        Self::CreateEvent,
        Self::Summarize,
        Self::Translate,
        Self::AskAboutAttachment,
        Self::FindRelated,
        Self::CreateRule,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::DraftReply => "draft_reply",
            Self::DraftFollowup => "draft_followup",
            Self::CreateEvent => "create_event",
            Self::Summarize => "summarize",
            Self::Translate => "translate",
            Self::AskAboutAttachment => "ask_about_attachment",
            Self::FindRelated => "find_related",
            Self::CreateRule => "create_rule",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "draft_reply" => Some(Self::DraftReply),
            "draft_followup" => Some(Self::DraftFollowup),
            "create_event" => Some(Self::CreateEvent),
            "summarize" => Some(Self::Summarize),
            "translate" => Some(Self::Translate),
            "ask_about_attachment" => Some(Self::AskAboutAttachment),
            "find_related" => Some(Self::FindRelated),
            "create_rule" => Some(Self::CreateRule),
            _ => None,
        }
    }
}

/// A category offered to the model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryHint {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub ai_enabled: bool,
}

fn default_true() -> bool {
    true
}

/// A stored triage result category entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredCategory {
    pub name: String,
    pub state: CategoryState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CategoryState {
    Suggested,
    Applied,
    Dismissed,
}

/// One probable action stored with a result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAction {
    pub id: String,
    pub kind: TriageActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// Fingerprint of a conversation's counted items, prompt version and summary
/// language. Read state, flags and categories are deliberately excluded (D19).
pub fn fingerprint(prompt_version: u32, item_ids: &[String], summary_language: &str) -> String {
    let mut ids: Vec<&str> = item_ids.iter().map(String::as_str).collect();
    ids.sort_unstable();
    let mut hasher = Sha256::new();
    hasher.update(prompt_version.to_string().as_bytes());
    hasher.update(b"\n");
    hasher.update(ids.join(",").as_bytes());
    hasher.update(b"\n");
    hasher.update(summary_language.as_bytes());
    hex::encode(hasher.finalize())
}

/// Canonical key for matching a category name case-insensitively with Persian
/// letter and digit folding.
pub fn category_name_key(name: &str) -> String {
    normalize_for_search(name)
}

/// Validate a user-entered category name against the rules in §4.2.
pub fn validate_category_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Enter a category name.".into());
    }
    if trimmed.chars().count() > 100 {
        return Err("Use at most 100 characters.".into());
    }
    if trimmed.contains(',') || trimmed.contains(';') {
        return Err("A category name cannot contain a comma or semicolon.".into());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("The category name contains an invalid character.".into());
    }
    Ok(trimmed.to_owned())
}

/// Maximum number of categories the model may suggest.
pub const MAX_TRIAGE_CATEGORIES: usize = 3;
/// Maximum number of probable actions.
pub const MAX_TRIAGE_ACTIONS: usize = 3;

/// Limits for stored strings.
pub const MAX_REASON_CHARS: usize = 120;
pub const MAX_SUMMARY_CHARS: usize = 280;
pub const MAX_ACTION_NEEDED_CHARS: usize = 140;
pub const MAX_HINT_CHARS: usize = 120;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_round_trips_all_values() {
        for view in TriageView::ALL {
            assert_eq!(TriageView::parse(view.as_str()), Some(view));
        }
        assert_eq!(TriageView::parse("vip"), None);
        assert!(TriageView::NeedsReply.is_focused());
        assert!(!TriageView::Done.is_focused());
    }

    #[test]
    fn fingerprint_ignores_order_and_changes_with_new_items() {
        let one = fingerprint(1, &["b".into(), "a".into()], "ui");
        let two = fingerprint(1, &["a".into(), "b".into()], "ui");
        assert_eq!(one, two);
        let three = fingerprint(1, &["a".into(), "b".into(), "c".into()], "ui");
        assert_ne!(one, three);
        let four = fingerprint(2, &["a".into(), "b".into()], "ui");
        assert_ne!(one, four);
        let five = fingerprint(1, &["a".into(), "b".into()], "thread");
        assert_ne!(one, five);
    }

    #[test]
    fn category_names_fold_persian_and_reject_separators() {
        assert_eq!(category_name_key("پروژه"), category_name_key("پروژه"));
        assert_eq!(category_name_key("همكاري"), category_name_key("همکاری"));
        assert_eq!(validate_category_name("  Finance ").unwrap(), "Finance");
        assert!(validate_category_name("").is_err());
        assert!(validate_category_name(&"x".repeat(101)).is_err());
        assert!(validate_category_name("a,b").is_err());
        assert!(validate_category_name("a;b").is_err());
    }
}
