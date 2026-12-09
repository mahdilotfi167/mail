//! Fixtures for the conformance suite and focused service tests.

use std::collections::BTreeMap;
use std::sync::Arc;

use agent_api::AccountId;
use async_trait::async_trait;

use crate::tools::{
    AttachmentSummary, FolderSummary, MailBody, MailReadProvider, MailSummary, ReadError,
    SearchHit, SearchResult,
};

/// A small in-memory mailbox used instead of a live account.
#[derive(Clone, Debug, Default)]
pub struct FixtureMail {
    pub folders: Vec<FolderSummary>,
    pub messages: BTreeMap<String, MailBody>,
}

impl FixtureMail {
    pub fn sample() -> Self {
        let folders = vec![
            FolderSummary {
                id: "inbox".into(),
                name: "Inbox".into(),
                parent_id: None,
                unread_count: 2,
                total_count: 3,
            },
            FolderSummary {
                id: "sent".into(),
                name: "Sent Items".into(),
                parent_id: None,
                unread_count: 0,
                total_count: 1,
            },
            FolderSummary {
                id: "archive".into(),
                name: "Archive".into(),
                parent_id: None,
                unread_count: 0,
                total_count: 1,
            },
        ];
        let mut messages = BTreeMap::new();
        for (index, (subject, from, folder, body)) in [
            (
                "Quarterly plan",
                "sara@example.test",
                "inbox",
                "The plan is attached. Please review the numbers before Friday.",
            ),
            (
                "Server maintenance",
                "ops@example.test",
                "inbox",
                "We will restart the mail servers at 02:00. No action needed.",
            ),
            (
                "Lunch?",
                "reza@example.test",
                "inbox",
                "Are you free for lunch tomorrow around noon?",
            ),
            (
                "Re: Quarterly plan",
                "me@example.test",
                "sent",
                "I will review it today and send comments.",
            ),
            (
                "Old notice",
                "notice@example.test",
                "archive",
                "This is an archived notice.",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let id = format!("item-{index}");
            let conversation = if subject.starts_with("Re: ") {
                "conv-quarterly"
            } else {
                "conv-{index}"
            };
            messages.insert(
                id.clone(),
                MailBody {
                    id,
                    conversation_id: Some(conversation.into()),
                    subject: subject.into(),
                    from: from.into(),
                    to: vec!["me@example.test".into()],
                    cc: Vec::new(),
                    received_at_ms: Some(1_700_000_000_000 + index as i64 * 60_000),
                    folder: Some(folder.into()),
                    body_text: body.into(),
                    body_truncated: false,
                    attachments: if subject == "Quarterly plan" {
                        vec![AttachmentSummary {
                            id: "att-1".into(),
                            name: "plan.txt".into(),
                            content_type: "text/plain".into(),
                            size: 128,
                        }]
                    } else {
                        Vec::new()
                    },
                    change_key: Some(format!("ck-{index}")),
                },
            );
        }
        Self { folders, messages }
    }

    pub fn account(&self) -> AccountId {
        AccountId::parse("acct-a").expect("fixture account")
    }
}

#[async_trait]
impl MailReadProvider for FixtureMail {
    async fn list_folders(&self, offset: u32, limit: u32) -> Result<Vec<FolderSummary>, ReadError> {
        Ok(self
            .folders
            .iter()
            .skip(offset as usize)
            .take(limit as usize)
            .cloned()
            .collect())
    }

    async fn list_messages(
        &self,
        folder: Option<&str>,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<MailSummary>, ReadError> {
        let folder = folder.unwrap_or("inbox");
        let mut matches: Vec<_> = self
            .messages
            .values()
            .filter(|message| message.folder.as_deref() == Some(folder))
            .cloned()
            .collect();
        matches.sort_by_key(|message| std::cmp::Reverse(message.received_at_ms));
        Ok(matches
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .map(|message| MailSummary {
                id: message.id,
                conversation_id: message.conversation_id,
                subject: message.subject,
                from: message.from,
                to: message.to,
                received_at_ms: message.received_at_ms,
                folder: message.folder,
                snippet: message.body_text.chars().take(120).collect(),
                unread: false,
                has_attachments: !message.attachments.is_empty(),
            })
            .collect())
    }

    async fn search_mail(&self, query: &str, limit: u32) -> Result<SearchResult, ReadError> {
        let query = query.to_lowercase();
        let mut groups: BTreeMap<String, Vec<MailBody>> = BTreeMap::new();
        for message in self.messages.values() {
            if message.subject.to_lowercase().contains(&query)
                || message.body_text.to_lowercase().contains(&query)
            {
                groups
                    .entry(
                        message
                            .conversation_id
                            .clone()
                            .unwrap_or_else(|| message.id.clone()),
                    )
                    .or_default()
                    .push(message.clone());
            }
        }
        let total = groups.len() as u32;
        let hits = groups
            .into_iter()
            .take(limit as usize)
            .map(|(conversation, messages)| {
                let first = messages.first().expect("non-empty group");
                let subject = first.subject.clone();
                let from = first.from.clone();
                let received_at_ms = first.received_at_ms;
                let snippet: String = first.body_text.chars().take(160).collect();
                SearchHit {
                    conversation_id: Some(conversation),
                    subject,
                    from,
                    received_at_ms,
                    item_ids: messages.into_iter().map(|message| message.id).collect(),
                    snippet,
                }
            })
            .collect();
        Ok(SearchResult {
            hits,
            has_more: total > limit,
            total,
        })
    }

    async fn read_message(&self, id: &str) -> Result<Option<MailBody>, ReadError> {
        Ok(self.messages.get(id).cloned())
    }

    async fn read_conversation(&self, id: &str) -> Result<Vec<MailBody>, ReadError> {
        let mut messages: Vec<_> = self
            .messages
            .values()
            .filter(|message| message.conversation_id.as_deref() == Some(id))
            .cloned()
            .collect();
        messages.sort_by_key(|message| std::cmp::Reverse(message.received_at_ms));
        Ok(messages)
    }
}

/// A convenience shared fixture.
pub fn sample_reader() -> Arc<FixtureMail> {
    Arc::new(FixtureMail::sample())
}
