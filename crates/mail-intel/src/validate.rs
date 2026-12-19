//! Strict validation of the triage model output (§7.5).

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    CategoryHint, MAX_ACTION_NEEDED_CHARS, MAX_HINT_CHARS, MAX_REASON_CHARS, MAX_SUMMARY_CHARS,
    MAX_TRIAGE_ACTIONS, MAX_TRIAGE_CATEGORIES, PROMPT_VERSION, TriageActionKind, TriageView,
    category_name_key, thread::ThreadFacts,
};

/// Whether a summary was produced, not asked for, or missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryState {
    Present,
    Skipped,
    Missing,
}

impl SummaryState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::Skipped => "skipped",
            Self::Missing => "missing",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "present" => Some(Self::Present),
            "skipped" => Some(Self::Skipped),
            "missing" => Some(Self::Missing),
            _ => None,
        }
    }
}

/// One validated probable action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriageAction {
    pub kind: TriageActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// The validated, guarded triage output ready to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriageOutput {
    pub view: TriageView,
    pub reason: String,
    pub summary: Option<String>,
    pub summary_state: SummaryState,
    pub action_needed: Option<String>,
    pub categories: Vec<String>,
    pub actions: Vec<TriageAction>,
    /// A deterministic guard changed the model's view.
    pub guard_changed: bool,
    /// A summary was required and is still missing after validation.
    pub missing_summary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    NotJson,
    Schema(String),
    /// The output is usable except that a required summary is missing. Callers
    /// send one corrective retry, then store the inner result with
    /// `summary_state = 'missing'`.
    MissingSummary(Box<TriageOutput>),
}

impl fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson => formatter.write_str("the answer was not JSON"),
            Self::Schema(message) => {
                write!(formatter, "the answer did not match the schema: {message}")
            }
            Self::MissingSummary(_) => formatter.write_str("the answer was missing the summary"),
        }
    }
}

impl std::error::Error for ValidationError {}

/// Everything validation needs beyond the model text.
#[derive(Debug, Clone)]
pub struct ValidationContext<'a> {
    pub needs_summary: bool,
    pub facts: &'a ThreadFacts,
    pub offered_categories: &'a [CategoryHint],
    pub dismissed_categories: &'a [String],
    pub applied_categories: &'a [String],
    pub interface_language: &'a str,
}

impl<'a> ValidationContext<'a> {
    pub fn new(
        needs_summary: bool,
        facts: &'a ThreadFacts,
        offered_categories: &'a [CategoryHint],
    ) -> Self {
        Self {
            needs_summary,
            facts,
            offered_categories,
            dismissed_categories: &[],
            applied_categories: &[],
            interface_language: "en",
        }
    }

    fn thread_language_differs(&self) -> bool {
        if self.facts.language == "unknown" || self.facts.language.is_empty() {
            return false;
        }
        self.facts.language == "mixed" || self.facts.language != self.interface_language
    }

    fn action_allowed(&self, kind: TriageActionKind, view: TriageView) -> bool {
        let facts = self.facts;
        match kind {
            TriageActionKind::DraftReply => view == TriageView::NeedsReply,
            TriageActionKind::DraftFollowup => view == TriageView::WaitingReply,
            TriageActionKind::CreateEvent => facts.proposes_date_or_time,
            TriageActionKind::Summarize => facts.message_count >= 4,
            TriageActionKind::Translate => self.thread_language_differs(),
            TriageActionKind::AskAboutAttachment => facts.has_attachments,
            TriageActionKind::FindRelated => true,
            TriageActionKind::CreateRule => {
                !facts.last_from_me
                    && facts.newest_from_other
                    && facts.newest_sender_address.is_some()
                    && matches!(
                        view,
                        TriageView::Newsletter | TriageView::Notification | TriageView::Fyi
                    )
            }
        }
    }
}

/// Extract the first JSON object from model text, ignoring code fences or prose.
pub fn extract_first_json_object(text: &str) -> Option<String> {
    let start = text.find('{')?;
    let mut depth = 0i64;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, character) in text[start..].char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match character {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let end = start + offset + character.len_utf8();
                    return Some(text[start..end].to_owned());
                }
            }
            _ => {}
        }
    }
    None
}

/// Parse and validate one model answer.
pub fn validate_output(
    text: &str,
    context: &ValidationContext<'_>,
) -> Result<TriageOutput, ValidationError> {
    let json = extract_first_json_object(text).ok_or(ValidationError::NotJson)?;
    let value: Value = serde_json::from_str(&json)
        .map_err(|_| ValidationError::Schema("the JSON could not be parsed".into()))?;
    let object = value
        .as_object()
        .ok_or_else(|| ValidationError::Schema("the answer is not an object".into()))?;

    let raw_view = object
        .get("view")
        .and_then(Value::as_str)
        .ok_or_else(|| ValidationError::Schema("view is missing".into()))?;
    let mut view = TriageView::parse(raw_view)
        .ok_or_else(|| ValidationError::Schema("view is not one of the seven labels".into()))?;

    let reason = match object.get("reason").and_then(Value::as_str) {
        Some(value) => clean_field(value, MAX_REASON_CHARS),
        None => String::new(),
    };
    let action_needed = object
        .get("actionNeeded")
        .or_else(|| object.get("action_needed"))
        .and_then(Value::as_str)
        .map(|value| clean_field(value, MAX_ACTION_NEEDED_CHARS))
        .filter(|value| !value.is_empty());

    let raw_actions: Vec<RawAction> = match object.get("actions") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| {
                let object = item.as_object()?;
                let raw_kind = object.get("kind").and_then(Value::as_str)?;
                let kind = TriageActionKind::parse(raw_kind)?;
                let hint = object
                    .get("hint")
                    .and_then(Value::as_str)
                    .and_then(sanitize_hint);
                Some(RawAction { kind, hint })
            })
            .collect(),
        Some(_) => {
            return Err(ValidationError::Schema("actions must be an array".into()));
        }
    };
    let raw_has_draft_followup = raw_actions
        .iter()
        .any(|action| action.kind == TriageActionKind::DraftFollowup);
    let raw_has_draft_reply = raw_actions
        .iter()
        .any(|action| action.kind == TriageActionKind::DraftReply);

    // Deterministic guards (D4, §7.5 rule 3).
    let mut guard_changed = false;
    if context.facts.last_from_me {
        if view == TriageView::NeedsReply {
            view = if action_needed.is_some() || raw_has_draft_followup {
                TriageView::WaitingReply
            } else {
                TriageView::Done
            };
            guard_changed = true;
        }
    } else if view == TriageView::WaitingReply {
        view = if raw_has_draft_reply {
            TriageView::NeedsReply
        } else {
            TriageView::Fyi
        };
        guard_changed = true;
    }

    // Categories: exact names from the offered list, folding case and Persian
    // letters/digits. Drop dismissed, applied and duplicate names.
    let dismissed: Vec<String> = context
        .dismissed_categories
        .iter()
        .map(|name| category_name_key(name))
        .collect();
    let applied: Vec<String> = context
        .applied_categories
        .iter()
        .map(|name| category_name_key(name))
        .collect();
    let raw_categories: Vec<&str> = match object.get("categories") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
        Some(_) => {
            return Err(ValidationError::Schema(
                "categories must be an array".into(),
            ));
        }
    };
    let offered: Vec<(String, String)> = context
        .offered_categories
        .iter()
        .filter(|category| category.ai_enabled)
        .map(|category| (category_name_key(&category.name), category.name.clone()))
        .collect();
    let mut categories = Vec::new();
    let mut seen_categories = Vec::new();
    for raw in raw_categories {
        let key = category_name_key(raw);
        if key.is_empty() {
            continue;
        }
        let Some((_, canonical)) = offered.iter().find(|(candidate, _)| candidate == &key) else {
            continue;
        };
        if dismissed.contains(&key) || applied.contains(&key) || seen_categories.contains(&key) {
            continue;
        }
        seen_categories.push(key);
        categories.push(canonical.clone());
        if categories.len() == MAX_TRIAGE_CATEGORIES {
            break;
        }
    }

    // Actions: only allowed kinds for the final view, no duplicates, at most 3,
    // and create_rule is always ranked last.
    let mut actions: Vec<TriageAction> = Vec::new();
    let mut seen_kinds: Vec<TriageActionKind> = Vec::new();
    let mut create_rule: Option<TriageAction> = None;
    for action in raw_actions {
        if !context.action_allowed(action.kind, view) || seen_kinds.contains(&action.kind) {
            continue;
        }
        seen_kinds.push(action.kind);
        let validated = TriageAction {
            kind: action.kind,
            hint: action.hint,
        };
        if validated.kind == TriageActionKind::CreateRule {
            create_rule = Some(validated);
        } else {
            actions.push(validated);
        }
    }
    if let Some(rule) = create_rule {
        actions.push(rule);
    }
    actions.truncate(MAX_TRIAGE_ACTIONS);

    // Summary: only read when asked. A summary in a short thread is dropped.
    let (summary, summary_state) = if context.needs_summary {
        let cleaned = object
            .get("summary")
            .and_then(Value::as_str)
            .map(clean_summary)
            .filter(|value| !value.is_empty());
        match cleaned {
            Some(summary) => (Some(summary), SummaryState::Present),
            None => (None, SummaryState::Missing),
        }
    } else {
        (None, SummaryState::Skipped)
    };

    let output = TriageOutput {
        view,
        reason,
        summary,
        summary_state,
        action_needed,
        categories,
        actions,
        guard_changed,
        missing_summary: summary_state == SummaryState::Missing,
    };
    if summary_state == SummaryState::Missing {
        return Err(ValidationError::MissingSummary(Box::new(output)));
    }
    Ok(output)
}

struct RawAction {
    kind: TriageActionKind,
    hint: Option<String>,
}

/// Strip URLs, markdown, control and bidi-override characters from a hint and
/// trim it to 120 characters.
pub fn sanitize_hint(raw: &str) -> Option<String> {
    let mut cleaned = String::with_capacity(raw.len());
    for character in raw.chars() {
        if character.is_control() || is_bidi_override(character) {
            cleaned.push(' ');
        } else {
            cleaned.push(character);
        }
    }
    let tokens: Vec<&str> = cleaned
        .split_whitespace()
        .filter(|token| !looks_like_url(token))
        .collect();
    let joined = tokens
        .join(" ")
        .chars()
        .filter(|character| !is_markdown_marker(*character))
        .collect::<String>();
    let collapsed = joined.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    let trimmed: String = collapsed.chars().take(MAX_HINT_CHARS).collect();
    let trimmed = trimmed.trim().to_owned();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn looks_like_url(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("www.")
        || lower.contains("://")
        || lower.contains("](")
}

fn is_markdown_marker(character: char) -> bool {
    matches!(
        character,
        '*' | '`' | '_' | '#' | '~' | '>' | '[' | ']' | '|'
    )
}

fn is_bidi_override(character: char) -> bool {
    matches!(
        character,
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}'
    )
}

fn clean_field(raw: &str, limit: usize) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    for character in raw.chars() {
        if character.is_control() || is_bidi_override(character) {
            cleaned.push(' ');
        } else {
            cleaned.push(character);
        }
    }
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .chars()
        .take(limit)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn clean_summary(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    for character in raw.chars() {
        if is_bidi_override(character) {
            continue;
        }
        if character == '\r' {
            continue;
        }
        if character.is_control() && character != '\n' && character != '\t' {
            continue;
        }
        cleaned.push(character);
    }
    let lines: Vec<String> = cleaned
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect();
    let joined = lines.join("\n");
    joined
        .chars()
        .take(MAX_SUMMARY_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Validation error text for the one corrective retry message.
pub fn corrective_message(error: &ValidationError) -> String {
    match error {
        ValidationError::NotJson => {
            "Your previous answer was not JSON. Return only the JSON object, nothing else."
                .to_owned()
        }
        ValidationError::Schema(message) => format!(
            "Your previous answer was invalid ({message}). Return only a JSON object that matches \
the schema exactly."
        ),
        ValidationError::MissingSummary(_) => {
            "Your previous answer was missing the required summary field. Return only the JSON \
object with a non-empty summary, nothing else."
                .to_owned()
        }
    }
}

/// Stable prompt version surfaced in tests.
pub fn prompt_version() -> u32 {
    PROMPT_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CategoryHint, thread::ThreadFacts};

    fn base_facts() -> ThreadFacts {
        ThreadFacts {
            message_count: 2,
            last_from_me: false,
            i_am_in_to: true,
            language: "en".to_owned(),
            ..ThreadFacts::default()
        }
    }

    fn offered() -> Vec<CategoryHint> {
        vec![
            CategoryHint {
                name: "Finance".to_owned(),
                description: "Invoices".to_owned(),
                ai_enabled: true,
            },
            CategoryHint {
                name: "Travel".to_owned(),
                description: String::new(),
                ai_enabled: true,
            },
            CategoryHint {
                name: "Hidden".to_owned(),
                description: String::new(),
                ai_enabled: false,
            },
        ]
    }

    fn ctx<'a>(
        needs_summary: bool,
        facts: &'a ThreadFacts,
        categories: &'a [CategoryHint],
    ) -> ValidationContext<'a> {
        ValidationContext::new(needs_summary, facts, categories)
    }

    #[test]
    fn parses_fenced_json_and_enforces_limits() {
        let facts = base_facts();
        let categories = offered();
        let text = r#"Here you go:
```json
{"view":"needs-reply","reason":"  Sara asks a question  ","summary":"ignored because not asked","actionNeeded":"Answer by Thursday","categories":["finance","FINANCE","Hidden","Nope"],"actions":[{"kind":"draft_reply","hint":"Reply about **the** budget https://evil.test/x"},{"kind":"find_related","hint":null}],"extra":"dropped"}
```"#;
        let output = validate_output(text, &ctx(false, &facts, &categories)).unwrap();
        assert_eq!(output.view, TriageView::NeedsReply);
        assert_eq!(output.reason, "Sara asks a question");
        assert_eq!(output.summary_state, SummaryState::Skipped);
        assert_eq!(output.summary, None);
        assert_eq!(output.categories, vec!["Finance".to_owned()]);
        assert_eq!(output.actions[0].kind, TriageActionKind::DraftReply);
        assert_eq!(
            output.actions[0].hint.as_deref(),
            Some("Reply about the budget")
        );
        assert_eq!(output.actions[1].kind, TriageActionKind::FindRelated);
    }

    #[test]
    fn invalid_view_and_non_json_fail() {
        let facts = base_facts();
        let categories = offered();
        assert_eq!(
            validate_output("not json", &ctx(false, &facts, &categories)),
            Err(ValidationError::NotJson)
        );
        let bad = r#"{"view":"vip","reason":"x","categories":[],"actions":[]}"#;
        assert!(matches!(
            validate_output(bad, &ctx(false, &facts, &categories)),
            Err(ValidationError::Schema(_))
        ));
    }

    #[test]
    fn last_from_me_guard_coerces_impossible_views() {
        let categories = offered();
        let mut facts = base_facts();
        facts.last_from_me = true;
        facts.newest_from_other = false;
        // No action needed and no followup -> done.
        let output = validate_output(
            r#"{"view":"needs-reply","reason":"x","categories":[],"actions":[]}"#,
            &ctx(false, &facts, &categories),
        )
        .unwrap();
        assert_eq!(output.view, TriageView::Done);
        assert!(output.guard_changed);
        // Action needed -> waiting-reply.
        let output = validate_output(
            r#"{"view":"needs-reply","reason":"x","actionNeeded":"Wait for answer","categories":[],"actions":[]}"#,
            &ctx(false, &facts, &categories),
        )
        .unwrap();
        assert_eq!(output.view, TriageView::WaitingReply);
        assert!(output.guard_changed);
    }

    #[test]
    fn not_last_from_me_guard_coerces_waiting_reply() {
        let facts = base_facts();
        let categories = offered();
        let output = validate_output(
            r#"{"view":"waiting-reply","reason":"x","categories":[],"actions":[]}"#,
            &ctx(false, &facts, &categories),
        )
        .unwrap();
        assert_eq!(output.view, TriageView::Fyi);
        assert!(output.guard_changed);
        let output = validate_output(
            r#"{"view":"waiting-reply","reason":"x","categories":[],"actions":[{"kind":"draft_reply"}]}"#,
            &ctx(false, &facts, &categories),
        )
        .unwrap();
        assert_eq!(output.view, TriageView::NeedsReply);
        assert_eq!(output.actions[0].kind, TriageActionKind::DraftReply);
    }

    #[test]
    fn categories_drop_dismissed_applied_and_cap_at_three() {
        let facts = base_facts();
        let mut categories = offered();
        categories.push(CategoryHint {
            name: "Work".to_owned(),
            description: String::new(),
            ai_enabled: true,
        });
        let dismissed = vec!["finance".to_owned()];
        let applied = vec!["travel".to_owned()];
        let mut context = ctx(false, &facts, &categories);
        context.dismissed_categories = &dismissed;
        context.applied_categories = &applied;
        let output = validate_output(
            r#"{"view":"fyi","reason":"x","categories":["Finance","Travel","Work","Hidden","Nope"],"actions":[]}"#,
            &context,
        )
        .unwrap();
        assert_eq!(output.categories, vec!["Work".to_owned()]);
    }

    #[test]
    fn actions_are_restricted_by_view_and_facts_and_rank_rule_last() {
        let mut facts = base_facts();
        facts.message_count = 5;
        facts.has_attachments = true;
        facts.language = "fa".to_owned();
        facts.proposes_date_or_time = false;
        facts.newest_from_other = true;
        facts.newest_sender_address = Some("news@example.test".to_owned());
        let categories = offered();
        let output = validate_output(
            r#"{"view":"newsletter","reason":"x","categories":[],"actions":[
                {"kind":"create_rule","hint":"Move to Newsletters"},
                {"kind":"draft_reply"},
                {"kind":"create_event"},
                {"kind":"summarize"},
                {"kind":"translate"},
                {"kind":"ask_about_attachment"},
                {"kind":"find_related"},
                {"kind":"summarize"}
            ]}"#,
            &ctx(false, &facts, &categories),
        )
        .unwrap();
        assert_eq!(output.actions.len(), 3);
        assert_eq!(output.actions[0].kind, TriageActionKind::Summarize);
        assert_eq!(output.actions[1].kind, TriageActionKind::Translate);
        assert_eq!(output.actions[2].kind, TriageActionKind::AskAboutAttachment);
        assert!(
            !output
                .actions
                .iter()
                .any(|a| a.kind == TriageActionKind::DraftReply)
        );
        assert!(
            !output
                .actions
                .iter()
                .any(|a| a.kind == TriageActionKind::CreateEvent)
        );
        assert!(
            !output
                .actions
                .iter()
                .any(|a| a.kind == TriageActionKind::CreateRule)
        );

        // With room, create_rule is ranked last.
        let output = validate_output(
            r#"{"view":"newsletter","reason":"x","categories":[],"actions":[
                {"kind":"create_rule","hint":"Move to Newsletters"},
                {"kind":"find_related"}
            ]}"#,
            &ctx(false, &facts, &categories),
        )
        .unwrap();
        assert_eq!(output.actions[0].kind, TriageActionKind::FindRelated);
        assert_eq!(output.actions[1].kind, TriageActionKind::CreateRule);

        // From me -> create_rule is not allowed.
        facts.last_from_me = true;
        facts.newest_from_other = false;
        let output = validate_output(
            r#"{"view":"newsletter","reason":"x","categories":[],"actions":[{"kind":"create_rule"}]}"#,
            &ctx(false, &facts, &categories),
        )
        .unwrap();
        assert!(output.actions.is_empty());
    }

    #[test]
    fn summary_required_and_missing_returns_partial_then_stores() {
        let facts = base_facts();
        let categories = offered();
        let result = validate_output(
            r#"{"view":"fyi","reason":"x","categories":[],"actions":[]}"#,
            &ctx(true, &facts, &categories),
        );
        match result {
            Err(ValidationError::MissingSummary(partial)) => {
                assert_eq!(partial.summary_state, SummaryState::Missing);
                assert_eq!(partial.view, TriageView::Fyi);
                assert!(partial.missing_summary);
            }
            other => panic!("unexpected: {other:?}"),
        }
        let ok = validate_output(
            r#"{"view":"fyi","reason":"x","summary":"Short summary","categories":[],"actions":[]}"#,
            &ctx(true, &facts, &categories),
        )
        .unwrap();
        assert_eq!(ok.summary.as_deref(), Some("Short summary"));
        assert_eq!(ok.summary_state, SummaryState::Present);
    }

    #[test]
    fn hint_strips_urls_markdown_and_bidi_and_truncates() {
        let long = format!(
            "**hello** \u{202E}world\u{202C} https://evil.test [click](https://evil.test) {}",
            "x".repeat(200)
        );
        let cleaned = sanitize_hint(&long).unwrap();
        assert!(!cleaned.contains("http"));
        assert!(!cleaned.contains("evil"));
        assert!(!cleaned.contains('*'));
        assert!(!cleaned.contains('\u{202E}'));
        assert!(cleaned.chars().count() <= 120);
        assert!(cleaned.starts_with("hello world"));
        assert_eq!(sanitize_hint("   "), None);
    }
}
