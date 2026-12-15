//! Account-scoped folder writes. Resolve by canonical ID, not display name.

use mail_agent_ews::{ChangeKey, EwsClient, FolderId, FolderRef, FolderWriteState, MailError};
use mail_agent_store::{FolderRecord, Store, now_millis};
use serde_json::{Value, json};

use crate::{
    Mailbox, Runtime,
    presentation::FolderKind,
    sync::{SyncEngine, folder_record, is_mail_folder},
};

pub(crate) const CONFIRMATION_REQUIRED: &str = "Confirm the folder move to Deleted Items first.";
const PROTECTED: &str = "System folders and folders in Deleted Items can't be changed here.";
const UNKNOWN: &str = "Could not verify the folder in Exchange. No change was sent.";
const STALE: &str = "This folder changed. Sync and check the folder before trying again.";
const NONEMPTY: &str = "Only empty folders without subfolders can be moved to Deleted Items.";
const UNKNOWN_CONTENTS: &str = "Could not verify that this folder is empty. No change was sent.";
const INVALID_NAME: &str = "Enter a valid folder name (1–255 characters).";
const RESERVED_NAME: &str = "Choose a name that isn't reserved for a system folder.";

// Well-known folders in the primary IPM subtree, including optional ones with
// opaque/localized IDs. Archive mailbox, public folders and the non-IPM
// subtree cannot pass the ancestry check even if they are in the cache.
const DISTINGUISHED: &[&str] = &[
    "msgfolderroot",
    "deleteditems",
    "inbox",
    "drafts",
    "sentitems",
    "outbox",
    "junkemail",
    "calendar",
    "contacts",
    "journal",
    "notes",
    "tasks",
    "searchfolders",
    "voicemail",
    "syncissues",
    "conflicts",
    "localfailures",
    "serverfailures",
    "conversationhistory",
];

pub(crate) enum FolderWrite {
    Create {
        parent_folder_id: Option<String>,
        name: String,
    },
    Rename {
        folder_id: String,
        expected_name: String,
        name: String,
    },
    Delete {
        folder_id: String,
        confirmed_name: String,
        confirmed_parent_id: Option<String>,
    },
}

struct ProtectedFolders {
    root: FolderId,
    trash: FolderId,
    inbox: FolderId,
    other: Vec<FolderId>,
    archive_entry_id: Option<Vec<u8>>,
}

impl ProtectedFolders {
    async fn read(
        client: &mut EwsClient,
        inbox_id: &str,
        check_archive: bool,
    ) -> Result<Self, &'static str> {
        let mut ids = client
            .get_distinguished_ids(DISTINGUISHED)
            .await
            .map_err(|_| UNKNOWN)?
            .into_iter();
        let root = ids.next().flatten().ok_or(UNKNOWN)?;
        let trash = ids.next().flatten().ok_or(UNKNOWN)?;
        let inbox = ids.next().flatten().ok_or(UNKNOWN)?;
        if inbox.as_str() != inbox_id || root == trash || root == inbox || trash == inbox {
            return Err(UNKNOWN);
        }
        // The primary mailbox's one-click Archive is distinct from the
        // in-place archive mailbox and needn't be named "Archive".
        let archive_entry_id = if check_archive {
            let state = client
                .get_folder_for_write(&inbox)
                .await
                .map_err(|_| UNKNOWN)?;
            if state.folder.id != inbox {
                return Err(UNKNOWN);
            }
            state.archive_entry_id
        } else {
            None
        };
        Ok(Self {
            root,
            trash,
            inbox,
            other: ids.flatten().collect(),
            archive_entry_id,
        })
    }

    fn contains(&self, id: &FolderId) -> bool {
        self.trash == *id || self.root == *id || self.inbox == *id || self.other.contains(id)
    }
}

impl Runtime {
    pub(crate) async fn write_folder(
        &self,
        account_id: &str,
        write: FolderWrite,
    ) -> Result<Value, String> {
        // Account replacement must not race the preflight or a folder write.
        let _connect = self.connect.lock().await;
        let mailbox = self.mailbox_for(account_id).await?;
        write.execute(&mailbox).await.map_err(str::to_owned)
    }
}

impl FolderWrite {
    async fn execute(self, mailbox: &Mailbox) -> Result<Value, &'static str> {
        let store = &mailbox.store;
        // The account's sync worker and other writes share this client lock.
        // Keep it through validation, the single write and reconciliation.
        let mut client = mailbox.client.lock().await;
        let (result, parent, expected_name, deleting) = match &self {
            Self::Create {
                parent_folder_id,
                name,
            } => {
                let name = validate_name(name)?;
                let cached = parent_folder_id
                    .as_deref()
                    .map(|id| cached_folder(store, id))
                    .transpose()?;
                let protected =
                    ProtectedFolders::read(&mut client, &mailbox.inbox_id, cached.is_some())
                        .await?;
                let parent = match cached {
                    None => protected.root.clone(),
                    Some(cached) => {
                        let parent = FolderId::new(cached.id);
                        if parent != protected.inbox {
                            verify_branch(&mut client, &protected, &parent).await?;
                        }
                        parent
                    }
                };
                let result = client.create_folder(FolderRef::Id(&parent), name).await;
                (result.map(|folder| folder.id), parent, name, false)
            }
            Self::Rename {
                folder_id,
                expected_name,
                name,
            } => {
                let name = validate_name(name)?;
                if expected_name == name {
                    return Err("The folder already has that name.");
                }
                let cached = mutable_folder(store, &mailbox.inbox_id, folder_id, expected_name)?;
                let id = FolderId::new(folder_id);
                let protected =
                    ProtectedFolders::read(&mut client, &mailbox.inbox_id, true).await?;
                let (state, parent) = current_target(&mut client, &protected, &id, &cached).await?;
                let key = current_key(&state)?;
                let result = client
                    .update_folder_at_revision(&id, Some(key), name)
                    .await
                    .and_then(|folder| {
                        if folder.id == id {
                            Ok(folder.id)
                        } else {
                            Err(MailError::InvalidResponse(
                                "unexpected updated folder ID".into(),
                            ))
                        }
                    });
                (result, parent, name, false)
            }
            Self::Delete {
                folder_id,
                confirmed_name,
                confirmed_parent_id,
            } => {
                let cached = mutable_folder(store, &mailbox.inbox_id, folder_id, confirmed_name)?;
                if cached.parent_id != *confirmed_parent_id {
                    return Err(STALE);
                }
                let id = FolderId::new(folder_id);
                let protected =
                    ProtectedFolders::read(&mut client, &mailbox.inbox_id, true).await?;
                let (mut state, _) = current_target(&mut client, &protected, &id, &cached).await?;
                if require_empty(&state) == Err(UNKNOWN_CONTENTS)
                    && state.associated_count.is_none()
                    && state.folder.total_count == Some(0)
                    && state.folder.child_folder_count == Some(0)
                {
                    let has_associated = client
                        .folder_has_associated_items(&id)
                        .await
                        .map_err(|_| UNKNOWN_CONTENTS)?;
                    if has_associated {
                        return Err(NONEMPTY);
                    }
                    // Refresh the normal/subfolder counts again after the
                    // fallback read so the last server read precedes the write.
                    let fresh = read_ordinary(&mut client, &protected, &id).await?;
                    validate_target(&fresh, &id, &cached, &protected.root)?;
                    if current_key(&fresh)? != current_key(&state)? {
                        return Err(STALE);
                    }
                    state = fresh;
                    if state.associated_count.is_none() {
                        state.associated_count = Some(0);
                    }
                }
                require_empty(&state)?;
                let key = current_key(&state)?;
                let result = client
                    .delete_folder_to_deleted_items(&id, key)
                    .await
                    .map(|()| id);
                (result, protected.trash, confirmed_name.as_str(), true)
            }
        };

        let id = match result {
            Ok(id) => id,
            Err(error) if ambiguous_write(&error) => {
                // A read-only delta can show what happened. It can never
                // authorize an automatic retry or prove a write by name.
                let _ = SyncEngine::new(&mut client, store).sync_hierarchy().await;
                return Ok(json!({"outcome": "unconfirmed"}));
            }
            Err(error) => return Err(write_rejection(&error)),
        };

        // Exchange acknowledges each operation before we touch the store.
        // DeleteFolder with MoveToDeletedItems is a move: keep the canonical
        // folder (and any cache) under its authoritative parent, not a local
        // recursive delete. Use a fresh read because write replies can be ID-only.
        let refreshed = match client.get_folder_for_reconciliation(&id).await {
            Ok(current) => cache_result(store, current, &id, &parent, expected_name),
            Err(_) => false,
        };
        if !refreshed {
            let _ = SyncEngine::new(&mut client, store).sync_hierarchy().await;
            return Ok(json!({"outcome": "refresh-needed", "folderId": id.as_str()}));
        }
        Ok(
            json!({"outcome": "confirmed", "folderId": id.as_str(), "parentFolderId": parent.as_str(), "movedToDeletedItems": deleting}),
        )
    }
}

fn validate_name(name: &str) -> Result<&str, &'static str> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > 255
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
    {
        return Err(INVALID_NAME);
    }
    if system_label(name) {
        return Err(RESERVED_NAME);
    }
    Ok(name)
}

fn system_label(name: &str) -> bool {
    let label = name
        .split_whitespace()
        .collect::<String>()
        .to_ascii_lowercase();
    FolderKind::from_distinguished_id(&label).is_some() || DISTINGUISHED.contains(&label.as_str())
}

fn cached_folder(store: &Store, id: &str) -> Result<FolderRecord, &'static str> {
    if id.trim().is_empty() || id.trim() != id || id.len() > 512 || id == "f-unified" {
        return Err(UNKNOWN);
    }
    store
        .get_folder(id)
        .map_err(|_| UNKNOWN)?
        .filter(|record| !record.is_deleted && is_mail_folder(record.folder_class.as_deref()))
        .ok_or(UNKNOWN)
}

fn mutable_folder(
    store: &Store,
    inbox_id: &str,
    id: &str,
    name: &str,
) -> Result<FolderRecord, &'static str> {
    let cached = cached_folder(store, id)?;
    // Names are only a deny-list fallback (e.g. the one-click Archive), never
    // evidence that an opaque ID is a custom folder.
    if id == inbox_id || system_label(id) || system_label(&cached.display_name) {
        return Err(PROTECTED);
    }
    if name.trim().is_empty() || name != cached.display_name {
        return Err(STALE);
    }
    Ok(cached)
}

async fn current_target(
    client: &mut EwsClient,
    protected: &ProtectedFolders,
    id: &FolderId,
    cached: &FolderRecord,
) -> Result<(FolderWriteState, FolderId), &'static str> {
    if protected.contains(id) {
        return Err(PROTECTED);
    }
    let cached_parent = cached
        .parent_id
        .as_deref()
        .map(FolderId::new)
        .unwrap_or_else(|| protected.root.clone());
    verify_branch(client, protected, &cached_parent).await?;
    let state = read_ordinary(client, protected, id).await?;
    let parent = validate_target(&state, id, cached, &protected.root)?;
    Ok((state, parent))
}

fn validate_target(
    state: &FolderWriteState,
    id: &FolderId,
    cached: &FolderRecord,
    root: &FolderId,
) -> Result<FolderId, &'static str> {
    let parent = state.folder.parent_id.clone().ok_or(UNKNOWN)?;
    if state.folder.id != *id
        || state.folder.display_name.as_deref() != Some(cached.display_name.as_str())
        || parent.as_str() != cached.parent_id.as_deref().unwrap_or(root.as_str())
    {
        return Err(STALE);
    }
    Ok(parent)
}

// Walk only as far as the primary message root or the canonical Inbox. This
// rejects trash descendants, other special branches, cycles and unknown roots.
async fn verify_branch(
    client: &mut EwsClient,
    protected: &ProtectedFolders,
    parent: &FolderId,
) -> Result<(), &'static str> {
    let mut id = parent.clone();
    let mut seen = Vec::new();
    for _ in 0..64 {
        if id == protected.root || id == protected.inbox {
            return Ok(());
        }
        if protected.contains(&id) || seen.contains(&id) {
            return Err(PROTECTED);
        }
        let folder = read_ordinary(client, protected, &id).await?;
        seen.push(id);
        id = folder.folder.parent_id.ok_or(UNKNOWN)?;
    }
    Err(UNKNOWN)
}

async fn read_ordinary(
    client: &mut EwsClient,
    protected: &ProtectedFolders,
    id: &FolderId,
) -> Result<FolderWriteState, &'static str> {
    let state = client.get_folder_for_write(id).await.map_err(|_| UNKNOWN)?;
    if state.folder.id != *id || state.folder.folder_class.is_none() {
        return Err(UNKNOWN);
    }
    if let Some(archive_entry_id) = &protected.archive_entry_id {
        if state.entry_id.as_ref().ok_or(UNKNOWN)? == archive_entry_id {
            return Err(PROTECTED);
        }
    }
    if !ordinary(&state) {
        return Err(PROTECTED);
    }
    Ok(state)
}

fn ordinary(state: &FolderWriteState) -> bool {
    !state.is_special
        && !state
            .folder
            .display_name
            .as_deref()
            .is_none_or(system_label)
        && is_mail_folder(state.folder.folder_class.as_deref())
        && !state
            .folder_flags
            .is_some_and(|flags| flags & 0b111 != 0b101)
}

fn current_key(state: &FolderWriteState) -> Result<&ChangeKey, &'static str> {
    state
        .folder
        .change_key
        .as_ref()
        .filter(|key| !key.as_str().trim().is_empty())
        .ok_or(UNKNOWN)
}

fn require_empty(state: &FolderWriteState) -> Result<(), &'static str> {
    let counts = [
        state.folder.total_count,
        state.folder.child_folder_count,
        state.associated_count,
    ];
    if counts.into_iter().flatten().any(|count| count > 0)
        || state.folder_flags.is_some_and(|flags| flags & 8 != 0)
    {
        Err(NONEMPTY)
    } else if counts.into_iter().all(|count| count == Some(0)) {
        Ok(())
    } else {
        Err(UNKNOWN_CONTENTS)
    }
}

fn cache_result(
    store: &Store,
    current: mail_agent_ews::Folder,
    id: &FolderId,
    parent: &FolderId,
    expected: &str,
) -> bool {
    if current.id != *id
        || current.parent_id.as_ref() != Some(parent)
        || current.display_name.as_deref() != Some(expected)
        || current.folder_class.is_none()
    {
        return false;
    }
    let Ok(existing) = store.get_folder(id.as_str()) else {
        return false;
    };
    let mut record = folder_record(&current, existing.as_ref(), now_millis());
    if let Some(existing) = existing {
        if current.unread_count.is_none() {
            record.unread_count = existing.unread_count;
        }
        if current.total_count.is_none() {
            record.total_count = existing.total_count;
        }
    }
    store.upsert_folder(&record).is_ok()
}

fn ambiguous_write(error: &MailError) -> bool {
    error.may_have_succeeded()
        || matches!(
            error,
            MailError::HttpStatus { status: 408, .. }
                | MailError::Xml(_)
                | MailError::NotUtf8
                | MailError::Missing(_)
                | MailError::InvalidResponse(_)
                | MailError::SoapFault { .. }
        )
}

fn write_rejection(error: &MailError) -> &'static str {
    match error.ews_code() {
        Some("ErrorFolderExists") => "A folder with that name already exists in the destination.",
        Some(
            "ErrorFolderNotFound"
            | "ErrorItemNotFound"
            | "ErrorInvalidChangeKey"
            | "ErrorStaleObject",
        ) => STALE,
        Some(
            "ErrorCannotDeleteObject"
            | "ErrorCannotDeleteDistinguishedFolder"
            | "ErrorAccessDenied",
        ) => "Exchange doesn't allow that folder change.",
        _ => "Exchange rejected the folder change.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mail_agent_ews::Folder;
    use mail_agent_store::{StoreKey, SyncScope};

    fn state() -> FolderWriteState {
        FolderWriteState {
            folder: Folder {
                id: FolderId::new("target"),
                parent_id: Some(FolderId::new("parent")),
                display_name: Some("Marked folder".into()),
                folder_class: Some("IPF.Note".into()),
                change_key: Some(ChangeKey::new("fresh")),
                total_count: Some(0),
                child_folder_count: Some(0),
                ..Folder::default()
            },
            is_special: false,
            associated_count: Some(0),
            folder_flags: Some(5),
            entry_id: None,
            archive_entry_id: None,
        }
    }

    #[test]
    fn folder_writes_require_exact_confirmed_cached_target() {
        let store = Store::open_in_memory(&StoreKey::from_bytes(vec![1; 32])).unwrap();
        let target = state().folder;
        let mut cached = folder_record(&target, None, 1);
        store.upsert_folder(&cached).unwrap();
        assert!(mutable_folder(&store, "inbox", "target", "Marked folder").is_ok());
        assert!(mutable_folder(&store, "inbox", "Marked folder", "Marked folder").is_err());
        assert!(mutable_folder(&store, "inbox", "target", "Another folder").is_err());
        assert!(mutable_folder(&store, "target", "target", "Marked folder").is_err());
        cached.display_name = "Archive".into();
        store.upsert_folder(&cached).unwrap();
        assert!(mutable_folder(&store, "inbox", "target", "Archive").is_err());
        let missing_confirmation = json!({"op":"delete_folder", "accountId":"a", "folderId":"target", "confirmedName":"Archive"});
        assert!(serde_json::from_value::<crate::Request>(missing_confirmation).is_err());
    }

    #[test]
    fn folder_writes_reject_nonempty_unknown_and_special_folders() {
        let mut state = state();
        assert!(ordinary(&state));
        assert!(require_empty(&state).is_ok());
        state.folder.total_count = Some(2);
        assert_eq!(require_empty(&state), Err(NONEMPTY));
        state.folder.total_count = Some(0);
        state.folder.child_folder_count = Some(1);
        assert_eq!(require_empty(&state), Err(NONEMPTY));
        state.folder.child_folder_count = Some(0);
        state.associated_count = None;
        assert_eq!(require_empty(&state), Err(UNKNOWN_CONTENTS));
        state.associated_count = Some(2);
        assert_eq!(require_empty(&state), Err(NONEMPTY));
        state.is_special = true;
        assert!(!ordinary(&state));
        let known = ProtectedFolders {
            root: FolderId::new("root"),
            trash: FolderId::new("trash"),
            inbox: FolderId::new("inbox"),
            other: vec![FolderId::new("localized-special")],
            archive_entry_id: None,
        };
        assert!(known.contains(&FolderId::new("localized-special")));
        assert!(known.contains(&FolderId::new("trash")));
        assert!(!known.contains(&state.folder.id));
    }

    #[test]
    fn folder_writes_check_remote_parent_and_reconcile_a_move_without_removing_cache() {
        let store = Store::open_in_memory(&StoreKey::from_bytes(vec![1; 32])).unwrap();
        let mut state = state();
        let id = state.folder.id.clone();
        let trash = FolderId::new("trash");
        let root = FolderId::new("root");
        let cached = folder_record(&state.folder, None, 1);
        store.upsert_folder(&cached).unwrap();
        let scope = SyncScope::folder(id.as_str());
        store.set_sync_cursor(&scope, "keep-me", 1).unwrap();
        assert!(validate_target(&state, &id, &cached, &root).is_ok());
        state.folder.parent_id = Some(trash.clone());
        assert_eq!(validate_target(&state, &id, &cached, &root), Err(STALE));
        assert!(!cache_result(
            &store,
            state.folder.clone(),
            &id,
            &trash,
            "Wrong"
        ));
        assert_eq!(
            store
                .get_folder(id.as_str())
                .unwrap()
                .unwrap()
                .parent_id
                .as_deref(),
            Some("parent")
        );
        assert!(cache_result(
            &store,
            state.folder,
            &id,
            &trash,
            "Marked folder"
        ));
        assert_eq!(
            store
                .get_folder(id.as_str())
                .unwrap()
                .unwrap()
                .parent_id
                .as_deref(),
            Some("trash")
        );
        assert_eq!(
            store.get_sync_cursor(&scope).unwrap().unwrap().state,
            "keep-me"
        );
    }

    #[test]
    fn folder_writes_distinguish_ambiguity_from_definite_refusal() {
        assert!(ambiguous_write(&MailError::Missing("FolderId")));
        assert!(ambiguous_write(&MailError::Xml("unexpected end".into())));
        assert!(ambiguous_write(&MailError::Transport("timeout".into())));
        let refused = MailError::Ews {
            response_class: "Error".into(),
            code: "ErrorFolderExists".into(),
            message: "".into(),
            backoff_ms: None,
        };
        assert!(!ambiguous_write(&refused));
        assert_eq!(
            write_rejection(&refused),
            "A folder with that name already exists in the destination."
        );
    }
}
