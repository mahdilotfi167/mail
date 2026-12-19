//! Shared thread assembly for triage and agent context.
//!
//! Both features must see the same model-facing text and the same deterministic
//! facts. Mail text is sanitized here and never left raw for a caller to wrap.

use std::collections::{HashMap, HashSet};

use mail_agent_sanitize::sanitize_text_for_model;
use mail_agent_store::{AttachmentRecord, ItemRecord, MessageBody, Participant};
use serde::{Deserialize, Serialize};

/// A message needs a summary when its unique text is longer than this many
/// characters. Tuned by the eval set; changing it bumps `PROMPT_VERSION`.
pub const SUMMARY_MIN_CHARS: usize = 1_200;
/// A thread with at least this many messages needs a summary.
pub const SUMMARY_MIN_MESSAGES: usize = 4;

/// Where the newest body is cut, as a last resort.
const NEWEST_MAX_CHARS: usize = 6_000;
/// How much of a non-newest message is kept when the thread is too long.
const OTHER_MAX_CHARS: usize = 1_500;

/// Character-based token estimate shared by the agent context meter and triage.
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// Deterministic facts computed by the app, never by the model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadFacts {
    pub last_from_me: bool,
    pub i_am_in_to: bool,
    pub i_am_in_cc: bool,
    pub recipient_count: usize,
    pub message_count: usize,
    pub newest_at: Option<i64>,
    pub my_last_sent_at: Option<i64>,
    pub has_attachments: bool,
    pub has_meeting: bool,
    pub has_draft_reply: bool,
    /// The newest non-draft sender, when there is exactly one address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newest_sender_address: Option<String>,
    /// The newest non-draft sender is not the account owner.
    pub newest_from_other: bool,
    /// A rough language of the thread (`en`, `fa` or `mixed`).
    pub language: String,
    /// Heuristic: the newest text mentions a date, time or meeting.
    pub proposes_date_or_time: bool,
}

/// One item handed to the assembler.
pub struct ThreadItem<'a> {
    pub item: &'a ItemRecord,
    pub body: Option<&'a MessageBody>,
    pub folder_label: Option<&'a str>,
    pub attachments: Option<&'a [AttachmentRecord]>,
}

/// Options controlling budget, incremental mode and summary forcing.
#[derive(Debug, Clone)]
pub struct AssembleOptions<'a> {
    /// Token budget for the assembled text.
    pub budget_tokens: usize,
    /// The account owner's address.
    pub me: &'a str,
    /// Ask for a summary even on a short thread (D22).
    pub forced_summary: bool,
    /// Previous stored summary for incremental mode.
    pub previous_summary: Option<&'a str>,
    /// Received time (ms) of the newest item the previous summary covered.
    pub previous_covered_through_ms: Option<i64>,
}

impl<'a> AssembleOptions<'a> {
    pub fn new(budget_tokens: usize, me: &'a str) -> Self {
        Self {
            budget_tokens,
            me,
            forced_summary: false,
            previous_summary: None,
            previous_covered_through_ms: None,
        }
    }
}

/// The assembled model-facing thread plus facts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssembledThread {
    pub text: String,
    pub facts: ThreadFacts,
    /// Characters of unique sanitized text across counted messages.
    pub unique_chars: usize,
    /// Whether the model should be asked for a summary (D22).
    pub needs_summary: bool,
    /// Whether the budget forced any shortening or omission.
    pub truncated: bool,
    pub omitted_count: usize,
    /// Whether the previous summary was used instead of older messages.
    pub incremental: bool,
    /// How many messages were counted in the thread.
    pub message_count: usize,
}

/// Simple wrapper for callers that already have bodies by item id.
pub fn assemble(
    items: &[ItemRecord],
    bodies: &HashMap<String, MessageBody>,
    budget_tokens: usize,
    me: &str,
) -> AssembledThread {
    let entries: Vec<ThreadItem<'_>> = items
        .iter()
        .map(|item| ThreadItem {
            item,
            body: bodies.get(&item.id),
            folder_label: None,
            attachments: None,
        })
        .collect();
    assemble_with(&entries, &AssembleOptions::new(budget_tokens, me))
}

/// Assemble a conversation thread: oldest first, sanitized, budgeted and with
/// deterministic facts. Drafts, Deleted Items and Junk are excluded from the
/// text; a draft in the thread still sets `has_draft_reply`.
pub fn assemble_with(items: &[ThreadItem<'_>], options: &AssembleOptions<'_>) -> AssembledThread {
    let me = options.me.trim().to_ascii_lowercase();
    let mut counted: Vec<&ThreadItem<'_>> = Vec::new();
    let mut has_draft_reply = false;
    for entry in items {
        let label = folder_label_for(entry);
        let lower = label.to_ascii_lowercase();
        if entry.item.is_draft || lower.contains("draft") {
            has_draft_reply = true;
            continue;
        }
        if lower.contains("deleted") || lower.contains("junk") || lower.contains("trash") {
            continue;
        }
        counted.push(entry);
    }
    counted.sort_by(|left, right| {
        left.item
            .received_at
            .or(left.item.sent_at)
            .unwrap_or(i64::MIN)
            .cmp(
                &right
                    .item
                    .received_at
                    .or(right.item.sent_at)
                    .unwrap_or(i64::MIN),
            )
            .then_with(|| left.item.id.cmp(&right.item.id))
    });

    let records: Vec<PreparedMessage> = counted.iter().map(|entry| prepare(entry, &me)).collect();
    let message_count = records.len();
    let unique_chars = records
        .iter()
        .map(|record| record.unique_text.chars().count())
        .sum::<usize>();

    let facts = compute_facts(&records, &me, has_draft_reply);

    let budget_chars = options.budget_tokens.max(1).saturating_mul(4);
    let mut truncated = false;

    let mut rendered: Vec<Option<String>> = records
        .iter()
        .map(|record| Some(render_message(record)))
        .collect();

    if rendered
        .iter()
        .flatten()
        .map(|text| text.chars().count())
        .sum::<usize>()
        > budget_chars
    {
        // 1. Truncate every non-newest message to 1,500 characters, head and tail.
        if records.len() > 1 {
            for (index, text) in rendered.iter_mut().enumerate() {
                if index + 1 == records.len() {
                    continue;
                }
                if let Some(value) = text.as_mut() {
                    let (cut, changed) = truncate_middle(value, OTHER_MAX_CHARS);
                    if changed {
                        *value = cut;
                        truncated = true;
                    }
                }
            }
        }
    }

    let mut omitted = 0usize;
    if rendered
        .iter()
        .flatten()
        .map(|text| text.chars().count())
        .sum::<usize>()
        > budget_chars
        && records.len() > 5
    {
        // 2. Drop the oldest middle messages, keeping the first and last four.
        let keep_from = records.len() - 4;
        for slot in rendered.iter_mut().take(keep_from).skip(1) {
            if slot.is_some() {
                omitted += 1;
                *slot = None;
            }
        }
        if omitted > 0 {
            truncated = true;
        }
    }

    if rendered
        .iter()
        .flatten()
        .map(|text| text.chars().count())
        .sum::<usize>()
        > budget_chars
        && let Some(last) = rendered.last_mut().and_then(|slot| slot.as_mut())
    {
        // 3. Cut the newest message last.
        let (cut, changed) = truncate_middle(last, NEWEST_MAX_CHARS);
        if changed {
            *last = cut;
            truncated = true;
        }
    }

    let mut incremental = false;
    let mut text = render_thread(&rendered, omitted);
    if text.chars().count() > budget_chars
        && let Some(summary) = options
            .previous_summary
            .filter(|summary| !summary.trim().is_empty())
    {
        // 4. Incremental mode: previous summary plus messages after it.
        incremental = true;
        let covered = options.previous_covered_through_ms.unwrap_or(i64::MIN);
        let mut newer = Vec::new();
        for record in &records {
            if record.received_at.unwrap_or(i64::MAX) > covered {
                let rendered_one = render_message(record);
                newer.push(Some(rendered_one));
            }
        }
        let mut body = format!(
            "[Earlier messages summary]\n{}\n\n[Messages after the summary]\n",
            sanitize_text_for_model(summary)
        );
        for message in newer.into_iter().flatten() {
            body.push_str(&message);
            body.push('\n');
            if body.chars().count() > budget_chars {
                break;
            }
        }
        text = truncate_tail(
            &body,
            budget_chars,
            "\n[thread truncated to fit the budget]",
        );
        truncated = true;
    }

    let needs_summary = options.forced_summary
        || unique_chars > SUMMARY_MIN_CHARS
        || message_count >= SUMMARY_MIN_MESSAGES
        || truncated;

    AssembledThread {
        text,
        facts,
        unique_chars,
        needs_summary,
        truncated,
        omitted_count: omitted,
        incremental,
        message_count,
    }
}

struct PreparedMessage {
    sender_name: String,
    sender_address: String,
    to: Vec<String>,
    cc: Vec<String>,
    date_ms: Option<i64>,
    folder: String,
    attachments: Vec<String>,
    meeting: Option<String>,
    unique_text: String,
    body_missing: bool,
    from_me: bool,
    received_at: Option<i64>,
    text_for_language: String,
}

fn prepare(entry: &ThreadItem<'_>, me: &str) -> PreparedMessage {
    let item = entry.item;
    let sender = item
        .sender
        .as_ref()
        .map(|participant| {
            (
                sanitize_text_for_model(participant.name.as_deref().unwrap_or_default()),
                sanitize_text_for_model(&participant.address),
            )
        })
        .unwrap_or_else(|| (String::new(), String::new()));
    let address_lower = sender.1.trim().to_ascii_lowercase();
    let folder = folder_label_for(entry);
    let folder_lower = folder.to_ascii_lowercase();
    let from_me = (!me.is_empty() && address_lower == me)
        || folder_lower == "sent"
        || folder_lower == "sent items"
        || folder_lower == "sentitems"
        || item.folder_id.to_ascii_lowercase().contains("sent");

    let (unique_text, body_missing) = match entry.body {
        Some(body) => {
            let raw = body
                .unique_text
                .as_deref()
                .or(body.text.as_deref())
                .map(str::to_owned)
                .or_else(|| body.html.as_deref().map(mail_agent_sanitize::html_to_text))
                .unwrap_or_default();
            (sanitize_text_for_model(&raw).trim().to_owned(), false)
        }
        None => (String::new(), true),
    };

    let attachments = entry
        .attachments
        .map(|records| {
            records
                .iter()
                .map(|record| {
                    let name = sanitize_text_for_model(&record.name);
                    match record
                        .content_type
                        .as_deref()
                        .filter(|value| !value.trim().is_empty())
                    {
                        Some(mime) => format!("{name} ({mime})"),
                        None => name,
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let meeting = meeting_line(entry);
    let language_text = format!("{} {}", sanitize_text_for_model(&item.subject), unique_text);

    PreparedMessage {
        sender_name: sender.0,
        sender_address: sanitize_text_for_model(&sender.1),
        to: participants(&item.to),
        cc: participants(&item.cc),
        date_ms: item.received_at.or(item.sent_at),
        folder,
        attachments,
        meeting: meeting.clone(),
        unique_text,
        body_missing,
        from_me,
        received_at: item.received_at.or(item.sent_at),
        text_for_language: language_text,
    }
}

fn folder_label_for(entry: &ThreadItem<'_>) -> String {
    if let Some(label) = entry.folder_label.filter(|value| !value.trim().is_empty()) {
        return sanitize_text_for_model(label);
    }
    let folder_id = entry.item.folder_id.to_ascii_lowercase();
    if folder_id.contains("sent") {
        "Sent".to_owned()
    } else if folder_id.contains("inbox") {
        "Inbox".to_owned()
    } else if folder_id.contains("draft") {
        "Drafts".to_owned()
    } else if folder_id.contains("deleted") {
        "Deleted Items".to_owned()
    } else if folder_id.contains("junk") {
        "Junk".to_owned()
    } else if folder_id.contains("archive") {
        "Archive".to_owned()
    } else if folder_id.is_empty() {
        "Mail".to_owned()
    } else {
        sanitize_text_for_model(&entry.item.folder_id)
    }
}

fn participants(list: &[Participant]) -> Vec<String> {
    list.iter().map(format_participant).collect()
}

fn format_participant(participant: &Participant) -> String {
    let name = sanitize_text_for_model(participant.name.as_deref().unwrap_or_default());
    let address = sanitize_text_for_model(&participant.address);
    let name = name.trim();
    let address = address.trim();
    if name.is_empty() {
        address.to_owned()
    } else if address.is_empty() {
        name.to_owned()
    } else {
        format!("{name} <{address}>")
    }
}

fn format_recipients(list: &[String]) -> String {
    if list.is_empty() {
        return String::new();
    }
    if list.len() > 6 {
        // Names only for long recipient lists: keep tokens low.
        list.iter()
            .map(|entry| {
                entry
                    .split_once(" <")
                    .map(|(name, _)| name.to_owned())
                    .unwrap_or_else(|| entry.clone())
            })
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        list.join(", ")
    }
}

fn meeting_line(entry: &ThreadItem<'_>) -> Option<String> {
    let mut parts = Vec::new();
    let title = sanitize_text_for_model(&entry.item.subject);
    if !title.trim().is_empty() {
        parts.push(title.trim().to_owned());
    }
    let mut has_meeting = entry.item.meeting.is_some();
    if let Some(body) = entry.body
        && let Some(parts_json) = body.parts_json.as_deref()
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(parts_json)
        && let Some(meeting) = value.get("meeting")
    {
        has_meeting = true;
        if let Some(start) = meeting.get("start").and_then(|value| value.as_str()) {
            parts.push(format!("starts {start}"));
        }
        if let Some(end) = meeting.get("end").and_then(|value| value.as_str()) {
            parts.push(format!("ends {end}"));
        }
        if let Some(location) = meeting.get("location").and_then(|value| value.as_str()) {
            let location = sanitize_text_for_model(location);
            if !location.trim().is_empty() {
                parts.push(format!("at {}", location.trim()));
            }
        }
        if let Some(organizer) = meeting.get("organizer")
            && let Some(email) = organizer.get("email").and_then(|value| value.as_str())
        {
            let name = organizer
                .get("name")
                .and_then(|value| value.as_str())
                .unwrap_or_default();
            let name = sanitize_text_for_model(name);
            let email = sanitize_text_for_model(email);
            parts.push(format!(
                "organizer {}",
                if name.trim().is_empty() {
                    email
                } else {
                    format!("{} <{}>", name.trim(), email.trim())
                }
            ));
        }
        if let Some(response) = meeting.get("response").and_then(|value| value.as_str()) {
            parts.push(format!("my response {response}"));
        }
    }
    if !has_meeting {
        return None;
    }
    Some(format!("Meeting: {}", parts.join("; ")))
}

fn render_message(record: &PreparedMessage) -> String {
    let mut lines = Vec::new();
    let from = match (
        record.sender_name.trim().is_empty(),
        record.sender_address.trim().is_empty(),
    ) {
        (false, false) => format!(
            "{} <{}>",
            record.sender_name.trim(),
            record.sender_address.trim()
        ),
        (true, false) => record.sender_address.trim().to_owned(),
        (false, true) => record.sender_name.trim().to_owned(),
        (true, true) => "Unknown sender".to_owned(),
    };
    lines.push(format!("From: {from}"));
    if !record.to.is_empty() {
        lines.push(format!("To: {}", format_recipients(&record.to)));
    }
    if !record.cc.is_empty() {
        lines.push(format!("Cc: {}", format_recipients(&record.cc)));
    }
    if let Some(date) = record.date_ms {
        lines.push(format!("Date: {}", iso8601_from_millis(date)));
    }
    lines.push(format!("Folder: {}", record.folder));
    if !record.attachments.is_empty() {
        lines.push(format!("Attachments: {}", record.attachments.join(", ")));
    }
    if let Some(meeting) = &record.meeting {
        lines.push(meeting.clone());
    }
    lines.push(String::new());
    if record.body_missing {
        lines.push("[message body is not available locally]".to_owned());
    } else {
        lines.push(record.unique_text.clone());
    }
    lines.join("\n")
}

fn render_thread(rendered: &[Option<String>], omitted: usize) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    let total = rendered.iter().filter(|slot| slot.is_some()).count();
    for (index, slot) in rendered.iter().enumerate() {
        let Some(message) = slot else {
            continue;
        };
        count += 1;
        // The omission marker sits where the middle messages were dropped.
        if omitted > 0 && count == 2 {
            out.push_str(&format!("[{} earlier messages omitted]\n\n", omitted));
        }
        out.push_str(&format!("=== Message {count} of {total} ===\n"));
        out.push_str(message);
        out.push_str("\n\n");
        let _ = index;
    }
    if omitted > 0 && rendered.iter().filter(|slot| slot.is_some()).count() < 2 {
        out.push_str(&format!("[{} earlier messages omitted]\n", omitted));
    }
    out.trim_end().to_owned()
}

fn compute_facts(records: &[PreparedMessage], me: &str, has_draft_reply: bool) -> ThreadFacts {
    let newest = records.last();
    let last_from_me = newest.is_some_and(|record| record.from_me);
    let (i_am_in_to, i_am_in_cc) = match newest {
        Some(record) => (
            record.to.iter().any(|entry| address_matches(entry, me)),
            record.cc.iter().any(|entry| address_matches(entry, me)),
        ),
        None => (false, false),
    };
    let recipient_count = newest
        .map(|record| {
            let mut seen = HashSet::new();
            for entry in record.to.iter().chain(record.cc.iter()) {
                if let Some(address) = address_of(entry) {
                    seen.insert(address.to_ascii_lowercase());
                }
            }
            seen.len()
        })
        .unwrap_or(0);
    let my_last_sent_at = records
        .iter()
        .filter(|record| record.from_me)
        .filter_map(|record| record.received_at)
        .max();
    let newest_sender_address = newest
        .map(|record| record.sender_address.trim().to_owned())
        .filter(|address| !address.is_empty() && address.contains('@'));
    let newest_from_other = newest.is_some_and(|record| !record.from_me);
    let language = detect_language(
        &records
            .iter()
            .map(|record| record.text_for_language.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    );
    let proposes_date_or_time = newest.is_some_and(|record| {
        mentions_date_or_time(&format!(
            "{}\n{}",
            record.text_for_language, record.unique_text
        ))
    });
    ThreadFacts {
        last_from_me,
        i_am_in_to,
        i_am_in_cc,
        recipient_count,
        message_count: records.len(),
        newest_at: newest.and_then(|record| record.received_at),
        my_last_sent_at,
        has_attachments: records.iter().any(|record| !record.attachments.is_empty()),
        has_meeting: records.iter().any(|record| record.meeting.is_some()),
        has_draft_reply,
        newest_sender_address,
        newest_from_other,
        language,
        proposes_date_or_time,
    }
}

fn address_of(entry: &str) -> Option<&str> {
    if let Some((_, rest)) = entry.split_once(" <") {
        rest.strip_suffix('>')
    } else if entry.contains('@') {
        Some(entry)
    } else {
        None
    }
}

fn address_matches(entry: &str, me: &str) -> bool {
    !me.is_empty() && address_of(entry).is_some_and(|address| address.eq_ignore_ascii_case(me))
}

/// A rough language detection for the translate action.
pub fn detect_language(text: &str) -> String {
    let mut persian = 0usize;
    let mut latin = 0usize;
    for character in text.chars() {
        if matches!(character, '\u{0600}'..='\u{06FF}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
        {
            persian += 1;
        } else if character.is_ascii_alphabetic() {
            latin += 1;
        }
    }
    let total = persian + latin;
    if total == 0 {
        return "unknown".to_owned();
    }
    if persian * 5 >= total {
        "fa".to_owned()
    } else if persian == 0 {
        "en".to_owned()
    } else {
        "mixed".to_owned()
    }
}

fn mentions_date_or_time(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    const WORDS: [&str; 24] = [
        "tomorrow",
        "today",
        "tonight",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
        "meeting",
        "schedule",
        "invite",
        "invitation",
        "calendar",
        "deadline",
        "due ",
        "by ",
        "at ",
        "am",
        "pm",
        "فردا",
        "امروز",
        "جلسه",
    ];
    if WORDS.iter().any(|word| lower.contains(word)) {
        return true;
    }
    // A clock time such as 10:30 or a numeric date such as 2026-12-20.
    let bytes = lower.as_bytes();
    bytes
        .windows(5)
        .any(|window| window[2] == b':' && window[0].is_ascii_digit())
        || looks_like_iso_date(&lower)
}

fn looks_like_iso_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.windows(10).any(|window| {
        window[0].is_ascii_digit()
            && window[1].is_ascii_digit()
            && window[2].is_ascii_digit()
            && window[3].is_ascii_digit()
            && window[4] == b'-'
            && window[7] == b'-'
            && window[5..7].iter().all(u8::is_ascii_digit)
            && window[8..10].iter().all(u8::is_ascii_digit)
    })
}

/// Keep the head and tail of an over-long string with a marker in the middle.
pub fn truncate_middle(text: &str, max_chars: usize) -> (String, bool) {
    let count = text.chars().count();
    if count <= max_chars {
        return (text.to_owned(), false);
    }
    let marker = "\n[…]\n";
    let marker_len = marker.chars().count();
    let keep = max_chars.saturating_sub(marker_len);
    let head = (keep * 2) / 3;
    let tail = keep.saturating_sub(head);
    let mut out: String = text.chars().take(head).collect();
    out.push_str(marker);
    let tail_text: String = text.chars().skip(count.saturating_sub(tail)).collect();
    out.push_str(&tail_text);
    (out, true)
}

fn truncate_tail(text: &str, max_chars: usize, marker: &str) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let keep = max_chars.saturating_sub(marker.chars().count());
    let mut out: String = text.chars().take(keep).collect();
    out.push_str(marker);
    out
}

/// ISO 8601 UTC from UNIX milliseconds, without pulling a date crate.
pub fn iso8601_from_millis(millis: i64) -> String {
    let seconds = millis.div_euclid(1_000);
    let millis_part = millis.rem_euclid(1_000);
    let days = seconds.div_euclid(86_400);
    let time = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis_part:03}Z",
        time / 3_600,
        (time % 3_600) / 60,
        time % 60
    )
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (year + i64::from(month <= 2), month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mail_agent_store::{MeetingIdentity, Participant};

    fn item(id: &str, from: &str, folder: &str, text: &str) -> (ItemRecord, MessageBody) {
        let item = ItemRecord {
            id: id.to_owned(),
            folder_id: folder.to_owned(),
            conversation_id: Some("c1".to_owned()),
            subject: format!("Subject {id}"),
            sender: Some(Participant {
                name: Some(format!("Sender {id}")),
                address: from.to_owned(),
            }),
            received_at: Some(1_700_000_000_000 + id.len() as i64 * 1_000),
            ..ItemRecord::default()
        };
        let body = MessageBody {
            item_id: id.to_owned(),
            unique_text: Some(text.to_owned()),
            ..MessageBody::default()
        };
        (item, body)
    }

    #[test]
    fn assembly_is_oldest_first_and_sanitized() {
        let (newer, newer_body) = item("b", "sara@example.test", "inbox", "Second\u{202E} line");
        let (older, older_body) = item("a", "me@example.test", "sentitems", "First line");
        let entries = vec![
            ThreadItem {
                item: &newer,
                body: Some(&newer_body),
                folder_label: Some("Inbox"),
                attachments: None,
            },
            ThreadItem {
                item: &older,
                body: Some(&older_body),
                folder_label: Some("Sent"),
                attachments: None,
            },
        ];
        let assembled = assemble_with(&entries, &AssembleOptions::new(2000, "me@example.test"));
        let first = assembled.text.find("First line").unwrap();
        let second = assembled.text.find("Second line").unwrap();
        assert!(first < second);
        assert!(!assembled.text.contains('\u{202E}'));
        assert!(!assembled.facts.last_from_me);
        assert_eq!(assembled.facts.my_last_sent_at, Some(1_700_000_001_000));
        assert_eq!(assembled.facts.message_count, 2);
        // Two short messages do not need a summary.
        assert!(!assembled.needs_summary);
    }

    #[test]
    fn long_or_multi_message_threads_need_a_summary() {
        let (a, ab) = item("a", "sara@example.test", "inbox", "short");
        let mut records = vec![(a, ab)];
        let assembled = assemble_with(
            &[ThreadItem {
                item: &records[0].0,
                body: Some(&records[0].1),
                folder_label: Some("Inbox"),
                attachments: None,
            }],
            &AssembleOptions::new(2000, "me@example.test"),
        );
        assert!(!assembled.needs_summary);
        for index in 0..3 {
            let (next, next_body) = item(
                &format!("m{index}"),
                "sara@example.test",
                "inbox",
                &"x".repeat(10),
            );
            records.push((next, next_body));
        }
        let entries: Vec<ThreadItem<'_>> = records
            .iter()
            .map(|(item, body)| ThreadItem {
                item,
                body: Some(body),
                folder_label: Some("Inbox"),
                attachments: None,
            })
            .collect();
        let assembled = assemble_with(&entries, &AssembleOptions::new(2000, "me@example.test"));
        assert!(assembled.needs_summary, "four messages need a summary");
        let long_text = "a".repeat(SUMMARY_MIN_CHARS + 1);
        let (long, long_body) = item("x", "sara@example.test", "inbox", &long_text);
        let assembled = assemble_with(
            &[ThreadItem {
                item: &long,
                body: Some(&long_body),
                folder_label: Some("Inbox"),
                attachments: None,
            }],
            &AssembleOptions::new(4000, "me@example.test"),
        );
        assert!(assembled.needs_summary);
    }

    #[test]
    fn budget_truncates_older_messages_before_the_newest() {
        let mut records = Vec::new();
        for index in 0..8 {
            let (next, body) = item(
                &format!("m{index}"),
                "sara@example.test",
                "inbox",
                &format!("{index}{}", "y".repeat(1800)),
            );
            records.push((next, body));
        }
        let entries: Vec<ThreadItem<'_>> = records
            .iter()
            .map(|(item, body)| ThreadItem {
                item,
                body: Some(body),
                folder_label: Some("Inbox"),
                attachments: None,
            })
            .collect();
        let assembled = assemble_with(&entries, &AssembleOptions::new(1500, "me@example.test"));
        assert!(assembled.truncated);
        assert!(assembled.omitted_count > 0);
        assert!(assembled.text.contains("earlier messages omitted"));
        assert!(assembled.needs_summary);
        assert!(assembled.text.contains("m7") || assembled.text.contains("Subject m7"));
    }

    #[test]
    fn incremental_mode_uses_previous_summary() {
        let mut records = Vec::new();
        for index in 0..8 {
            let (next, body) = item(
                &format!("m{index}"),
                "sara@example.test",
                "inbox",
                &format!("body-{index} {}", "z".repeat(2500)),
            );
            records.push((next, body));
        }
        let entries: Vec<ThreadItem<'_>> = records
            .iter()
            .map(|(item, body)| ThreadItem {
                item,
                body: Some(body),
                folder_label: Some("Inbox"),
                attachments: None,
            })
            .collect();
        let mut options = AssembleOptions::new(300, "me@example.test");
        options.previous_summary = Some("Earlier summary");
        options.previous_covered_through_ms = Some(records[6].0.received_at.unwrap());
        let assembled = assemble_with(&entries, &options);
        assert!(assembled.incremental);
        assert!(assembled.text.contains("Earlier summary"));
    }

    #[test]
    fn facts_include_draft_reply_and_attachment_flag() {
        let (item_record, body) = item("a", "sara@example.test", "inbox", "Hi");
        let mut draft = item_record.clone();
        draft.id = "d".to_owned();
        draft.is_draft = true;
        let draft_body = MessageBody {
            item_id: "d".to_owned(),
            text: Some("draft".to_owned()),
            ..MessageBody::default()
        };
        let mut attach_item = item_record.clone();
        attach_item.has_attachments = true;
        let attachment = AttachmentRecord {
            id: "att".to_owned(),
            item_id: "a".to_owned(),
            name: "report.pdf".to_owned(),
            content_type: Some("application/pdf".to_owned()),
            ..AttachmentRecord::default()
        };
        let entries = vec![
            ThreadItem {
                item: &attach_item,
                body: Some(&body),
                folder_label: Some("Inbox"),
                attachments: Some(std::slice::from_ref(&attachment)),
            },
            ThreadItem {
                item: &draft,
                body: Some(&draft_body),
                folder_label: Some("Drafts"),
                attachments: None,
            },
        ];
        let assembled = assemble_with(&entries, &AssembleOptions::new(2000, "me@example.test"));
        assert!(assembled.facts.has_attachments);
        assert!(assembled.facts.has_draft_reply);
        assert!(assembled.text.contains("report.pdf (application/pdf)"));
        assert!(!assembled.text.contains("draft"));
    }

    #[test]
    fn from_me_uses_address_and_folder_and_language_is_detected() {
        let mut item_record = ItemRecord {
            id: "i1".to_owned(),
            folder_id: "custom-folder".to_owned(),
            conversation_id: Some("c".to_owned()),
            sender: Some(Participant {
                name: Some("Me".to_owned()),
                address: "me@example.test".to_owned(),
            }),
            received_at: Some(1000),
            ..ItemRecord::default()
        };
        let body = MessageBody {
            item_id: "i1".to_owned(),
            unique_text: Some("سلام، جلسه فردا ساعت ۱۰ برگزار می‌شود".to_owned()),
            ..MessageBody::default()
        };
        let assembled = assemble_with(
            &[ThreadItem {
                item: &item_record,
                body: Some(&body),
                folder_label: None,
                attachments: None,
            }],
            &AssembleOptions::new(2000, "me@example.test"),
        );
        assert!(assembled.facts.last_from_me);
        assert_eq!(assembled.facts.language, "fa");
        assert!(assembled.facts.proposes_date_or_time);
        item_record.folder_id = "sentitems".to_owned();
        item_record.sender.as_mut().unwrap().address = "other@example.test".to_owned();
        let assembled = assemble_with(
            &[ThreadItem {
                item: &item_record,
                body: Some(&body),
                folder_label: None,
                attachments: None,
            }],
            &AssembleOptions::new(2000, "me@example.test"),
        );
        assert!(assembled.facts.last_from_me);
    }

    #[test]
    fn meeting_identity_marks_meeting() {
        let item_record = ItemRecord {
            id: "m".to_owned(),
            folder_id: "inbox".to_owned(),
            subject: "Review".to_owned(),
            meeting: Some(MeetingIdentity {
                kind: "request".to_owned(),
                ..MeetingIdentity::default()
            }),
            ..ItemRecord::default()
        };
        let assembled = assemble_with(
            &[ThreadItem {
                item: &item_record,
                body: None,
                folder_label: Some("Inbox"),
                attachments: None,
            }],
            &AssembleOptions::new(2000, "me@example.test"),
        );
        assert!(assembled.facts.has_meeting);
        assert!(assembled.text.contains("Meeting: Review"));
        assert!(
            assembled
                .text
                .contains("message body is not available locally")
        );
    }
}
