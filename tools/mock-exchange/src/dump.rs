//! Import the exporter's JSONL indexes, with attachment files read on demand.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;

use crate::model::{AttachmentContent, AttachmentRecord, FolderRecord, Mailbox};

#[derive(Debug, Clone)]
pub struct DumpFile {
    root: Arc<Path>,
    relative: PathBuf,
    size: u64,
}

impl DumpFile {
    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn read(&self) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        open_inside(&self.root, &self.relative)?
            .take(self.size.saturating_add(1))
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 != self.size {
            return Err(invalid("dump attachment size changed"));
        }
        Ok(bytes)
    }
}

#[derive(Deserialize)]
struct Manifest {
    schema: String,
    mail_folders: Vec<DumpFolder>,
    calendar_folders: Vec<DumpFolder>,
}

#[derive(Deserialize)]
struct DumpFolder {
    path: String,
}

#[derive(Deserialize)]
struct Entry {
    schema: String,
    id: String,
    subject: Option<String>,
    conversation_id: Option<String>,
    body: Body,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    attachments: Vec<Attachment>,
    sender: Option<Person>,
    author: Option<Person>,
    organizer: Option<Person>,
    #[serde(default)]
    to: Vec<Person>,
    #[serde(default)]
    cc: Vec<Person>,
    #[serde(default)]
    bcc: Vec<Person>,
    #[serde(default)]
    reply_to: Vec<Person>,
    datetime_sent: Option<String>,
    datetime_received: Option<String>,
    datetime_created: Option<String>,
    #[serde(default)]
    is_read: bool,
    importance: Option<String>,
    start: Option<String>,
    end: Option<String>,
    #[serde(default)]
    is_all_day: bool,
    location: Option<String>,
    #[serde(default)]
    required_attendees: Vec<Person>,
    #[serde(default)]
    optional_attendees: Vec<Person>,
    reminder: Option<Reminder>,
}

#[derive(Deserialize)]
struct Reminder {
    is_set: bool,
    minutes_before_start: u32,
}

#[derive(Deserialize)]
struct Person {
    name: Option<String>,
    email: Option<String>,
}

impl Person {
    fn mailbox(self) -> (Option<String>, String) {
        (self.name, self.email.unwrap_or_default())
    }
}

#[derive(Deserialize)]
struct Body {
    text: Option<String>,
    html: Option<String>,
    unique: Option<Box<Body>>,
}

impl Body {
    fn into_value(self) -> (String, &'static str) {
        match self.html {
            Some(html) => (html, "HTML"),
            None => (self.text.unwrap_or_default(), "Text"),
        }
    }
}

#[derive(Deserialize)]
struct Attachment {
    name: Option<String>,
    content_type: Option<String>,
    content_id: Option<String>,
    size: u64,
    is_inline: bool,
    exported: bool,
    path: Option<PathBuf>,
}

pub(crate) fn load(root: &Path) -> io::Result<Mailbox> {
    let root: Arc<Path> = root.canonicalize()?.into();
    let manifest = open_inside(&root, Path::new("manifest.json"))?;
    let manifest: Manifest = serde_json::from_reader(BufReader::new(manifest))
        .map_err(|error| json_error("manifest", error))?;
    if manifest.schema != "outlook-ai.mailbox-dump/1" {
        return Err(invalid("unsupported mailbox dump schema"));
    }

    let mut mailbox = Mailbox::with_standard_folders();
    let mut folders = BTreeMap::new();
    for (calendar, mut entries) in [
        (false, manifest.mail_folders),
        (true, manifest.calendar_folders),
    ] {
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        for (index, folder) in entries.into_iter().enumerate() {
            let folder_path = Path::new(&folder.path);
            let relative = Path::new(if calendar { "calendar" } else { "mail" })
                .join(folder_path)
                .join(if calendar {
                    "events.jsonl"
                } else {
                    "messages.jsonl"
                });
            if !safe_relative(folder_path) {
                return Err(invalid("invalid folder path in dump manifest"));
            }
            let folder_id = ensure_folder(&mut mailbox, &mut folders, calendar, &folder.path);
            let file = open_inside(&root, &relative).map_err(|err| {
                io::Error::new(
                    err.kind(),
                    format!("cannot open dump folder index #{}: {err}", index + 1),
                )
            })?;
            for (row, line) in BufReader::new(file).lines().enumerate() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                let entry: Entry = serde_json::from_str(&line).map_err(|err| {
                    json_error(&format!("folder #{} row {}", index + 1, row + 1), err)
                })?;
                insert_entry(&mut mailbox, &root, &folder_id, calendar, entry).map_err(|err| {
                    io::Error::new(
                        err.kind(),
                        format!("dump folder #{} row {}: {err}", index + 1, row + 1),
                    )
                })?;
            }
        }
    }
    Ok(mailbox)
}

fn ensure_folder(
    mailbox: &mut Mailbox,
    folders: &mut BTreeMap<(bool, String), String>,
    calendar: bool,
    path: &str,
) -> String {
    let mut parent = "msgfolderroot".to_owned();
    let mut full = String::new();
    let class = if calendar {
        "IPF.Appointment"
    } else {
        "IPF.Note"
    };
    for name in path.split('/').filter(|name| !name.is_empty()) {
        if !full.is_empty() {
            full.push('/');
        }
        full.push_str(name);
        let key = (calendar, full.clone());
        parent = folders
            .entry(key)
            .or_insert_with(|| {
                if parent == "msgfolderroot"
                    && let Some(id) = distinguished(calendar, name)
                {
                    mailbox.folders.insert(
                        id.into(),
                        FolderRecord {
                            id: id.into(),
                            parent_id: Some(parent.clone()),
                            display_name: name.into(),
                            folder_class: class.into(),
                        },
                    );
                    return id.into();
                }
                mailbox.create_folder_record(Some(&parent), name, class).id
            })
            .clone();
    }
    parent
}

fn distinguished(calendar: bool, name: &str) -> Option<&'static str> {
    match (calendar, name.to_ascii_lowercase().as_str()) {
        (true, "calendar") => Some("calendar"),
        (false, "inbox") => Some("inbox"),
        (false, "sent items") => Some("sentitems"),
        (false, "deleted items") => Some("deleteditems"),
        (false, "drafts") => Some("drafts"),
        (false, "outbox") => Some("outbox"),
        (false, "junk email") => Some("junkemail"),
        (false, "archive") => Some("archive"),
        _ => None,
    }
}

fn insert_entry(
    mailbox: &mut Mailbox,
    root: &Arc<Path>,
    folder: &str,
    calendar: bool,
    mut entry: Entry,
) -> io::Result<()> {
    let schema = if calendar {
        "outlook-ai.calendar-event/1"
    } else {
        "outlook-ai.message/1"
    };
    if entry.schema != schema || entry.id.is_empty() || mailbox.items.contains_key(&entry.id) {
        return Err(invalid("invalid entry schema or missing/duplicate item ID"));
    }
    let unique = entry.body.unique.take().map(|body| body.into_value());
    let preview = entry
        .body
        .text
        .as_ref()
        .map(|text| text.trim().chars().take(200).collect());
    let (body, body_type) = entry.body.into_value();
    let from = entry
        .author
        .or(entry.sender)
        .or(entry.organizer)
        .map(Person::mailbox);
    let timestamp = entry
        .datetime_received
        .as_deref()
        .or(entry.datetime_sent.as_deref())
        .or(entry.datetime_created.as_deref());
    let mut item = mailbox.new_item_record(
        if calendar { "CalendarItem" } else { "Message" },
        folder,
        entry.subject.as_deref().unwrap_or_default(),
        &body,
        body_type,
        None,
        "",
        calendar || entry.is_read,
        timestamp.unwrap_or_default(),
    );
    item.id = entry.id;
    item.body_preview = preview;
    if let Some((value, kind)) = unique {
        item.unique_body = Some(value);
        item.unique_body_type = Some(kind.to_owned());
    }
    item.from = from;
    item.to = entry.to.into_iter().map(Person::mailbox).collect();
    item.cc = entry.cc.into_iter().map(Person::mailbox).collect();
    item.bcc = entry.bcc.into_iter().map(Person::mailbox).collect();
    item.reply_to = entry.reply_to.into_iter().map(Person::mailbox).collect();
    item.sent_at = entry.datetime_sent;
    item.categories = entry.categories;
    item.conversation_id = entry.conversation_id.filter(|id| !id.is_empty());
    if let Some(importance) = entry.importance {
        item.importance = importance;
    }
    item.start = entry.start;
    item.end = entry.end;
    item.is_all_day = entry.is_all_day;
    item.location = entry.location;
    item.required_attendees = entry
        .required_attendees
        .into_iter()
        .map(Person::mailbox)
        .collect();
    item.optional_attendees = entry
        .optional_attendees
        .into_iter()
        .map(Person::mailbox)
        .collect();
    item.reminder_minutes = entry
        .reminder
        .filter(|r| r.is_set)
        .map(|r| r.minutes_before_start);

    let id = item.id.clone();
    mailbox.add_item(item);
    for attachment in entry.attachments.into_iter().filter(|a| a.exported) {
        let relative = attachment
            .path
            .ok_or_else(|| invalid("exported attachment has no path"))?;
        if !relative.starts_with("mail") && !relative.starts_with("calendar") {
            return Err(invalid("attachment is not in the mail or calendar tree"));
        }
        let file = open_inside(root, &relative)?;
        if file.metadata()?.len() != attachment.size {
            return Err(invalid("dump attachment size does not match the index"));
        }
        mailbox.insert_attachment(AttachmentRecord {
            id: String::new(),
            parent_id: id.clone(),
            name: attachment.name.unwrap_or_else(|| "attachment".into()),
            content_type: attachment
                .content_type
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "application/octet-stream".into()),
            content: AttachmentContent::DumpFile(DumpFile {
                root: root.clone(),
                relative,
                size: attachment.size,
            }),
            is_inline: attachment.is_inline,
            content_id: attachment.content_id,
        });
    }
    Ok(())
}

fn safe_relative(path: &Path) -> bool {
    !path.as_os_str().is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)))
}

fn open_inside(root: &Path, relative: &Path) -> io::Result<File> {
    if !safe_relative(relative) {
        return Err(invalid("invalid relative path in dump"));
    }
    let path = root.join(relative).canonicalize()?;
    if !path.starts_with(root) || !path.is_file() {
        return Err(invalid("dump path is not a regular file inside the dump"));
    }
    File::open(path)
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn json_error(context: &str, error: serde_json::Error) -> io::Error {
    // Error details from serde may quote the offending (private) field value.
    invalid(format!(
        "invalid dump JSON in {context} (line {}, column {})",
        error.line(),
        error.column()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_paths_outside_the_snapshot() {
        assert!(safe_relative(Path::new(
            "mail/Inbox/items/item/attachments/file"
        )));
        assert!(!safe_relative(Path::new("mail/../secret")));
        assert!(!safe_relative(Path::new("/mail/Inbox")));
        assert!(!safe_relative(Path::new("")));
    }
}
