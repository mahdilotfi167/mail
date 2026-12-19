//! Typed high-level EWS client.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use url::Url;

use crate::auth::Auth;
use crate::error::MailError;
use crate::operation::Operation;
use crate::request;
use crate::response;
use crate::transport::{HttpConfig, ProxyMode, Transport, TransportStats};
use crate::types::*;
use crate::xml::{MAX_RESPONSE_BYTES, ParsedResponse};

#[derive(Clone)]
pub struct EwsClientConfig {
    pub endpoint: Url,
    pub auth: Auth,
    pub exchange_version: ExchangeVersion,
    pub time_zone: Option<String>,
    pub proxy: ProxyMode,
    pub ca_file: Option<PathBuf>,
    pub connect_timeout: Duration,
    pub request_timeout: Duration,
    pub max_response_bytes: usize,
    /// SMTP address used by OOF and inbox-rule operations. Derived from a UPN
    /// username when omitted.
    pub mailbox_address: Option<String>,
    /// Room-list SMTP address used by `GetRooms`.
    pub room_list_address: Option<String>,
}

impl Default for EwsClientConfig {
    fn default() -> Self {
        Self {
            endpoint: Url::parse("https://localhost/EWS/Exchange.asmx")
                .expect("static default URL"),
            auth: Auth::None,
            exchange_version: ExchangeVersion::Exchange2016,
            time_zone: None,
            proxy: ProxyMode::System,
            ca_file: None,
            connect_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(30),
            max_response_bytes: MAX_RESPONSE_BYTES,
            mailbox_address: None,
            room_list_address: None,
        }
    }
}

impl EwsClientConfig {
    pub fn new(endpoint: Url, auth: Auth) -> Self {
        Self {
            endpoint,
            auth,
            ..Self::default()
        }
    }
}

pub struct EwsClient {
    transport: Transport,
    stream_config: HttpConfig,
    config: EwsClientConfig,
    mailbox_address: Option<String>,
    room_list_address: Option<String>,
    version: Option<String>,
    /// Set once the server refused the meeting identity properties, so later
    /// reads do not ask again.
    identity_unsupported: bool,
    /// Set only after a sync shape without the flag succeeds; the narrower
    /// GetItem read may still support the property.
    flag_shape_unsupported: bool,
}

impl EwsClient {
    pub fn new(config: EwsClientConfig) -> Result<Self, MailError> {
        let mailbox_address = config.mailbox_address.clone().or_else(|| {
            let user = match &config.auth {
                Auth::Basic { username, .. } => Some(username.as_str()),
                Auth::Ntlm { user, .. } => Some(user.as_str()),
                Auth::None => None,
            }?;
            user.contains('@').then(|| user.to_owned())
        });
        let room_list_address = config.room_list_address.clone();
        let transport = Transport::new(HttpConfig {
            endpoint: config.endpoint.clone(),
            auth: config.auth.clone(),
            exchange_version: config.exchange_version,
            time_zone: config.time_zone.clone(),
            proxy: config.proxy.clone(),
            ca_file: config.ca_file.clone(),
            connect_timeout: config.connect_timeout,
            request_timeout: config.request_timeout,
            max_response_bytes: config.max_response_bytes,
        })?;
        let stream_config = HttpConfig {
            endpoint: config.endpoint.clone(),
            auth: config.auth.clone(),
            exchange_version: config.exchange_version,
            time_zone: config.time_zone.clone(),
            proxy: config.proxy.clone(),
            ca_file: config.ca_file.clone(),
            connect_timeout: config.connect_timeout,
            request_timeout: config.request_timeout,
            max_response_bytes: config.max_response_bytes,
        };
        Ok(Self {
            transport,
            stream_config,
            config,
            mailbox_address,
            room_list_address,
            version: None,
            identity_unsupported: false,
            flag_shape_unsupported: false,
        })
    }

    pub fn stats(&self) -> Arc<TransportStats> {
        self.transport.stats()
    }

    /// The shape to read with: without the meeting identity properties once
    /// the server has refused them.
    fn meeting_shape(&self, shape: ItemShape) -> ItemShape {
        if self.identity_unsupported {
            shape.without_meeting_identity()
        } else {
            shape
        }
    }

    /// The last `ServerVersionInfo` reported by Exchange.
    pub fn server_version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    // ---------------------------------------------------------------------
    // Reads
    // ---------------------------------------------------------------------

    pub async fn get_folder(&mut self, folder: FolderRef<'_>) -> Result<Folder, MailError> {
        let parsed = self
            .execute(Operation::GetFolder, "", &request::get_folder(folder))
            .await?;
        response::parse_folder_from_response(&parsed.root)
    }

    pub async fn get_folder_for_write(
        &mut self,
        id: &FolderId,
    ) -> Result<FolderWriteState, MailError> {
        let parsed = self
            .execute(Operation::GetFolder, "", &request::get_folder_for_write(id))
            .await?;
        response::parse_folder_write_state(&parsed.root)
    }

    /// Strict single-folder read of the metadata needed to update the cache.
    pub async fn get_folder_for_reconciliation(
        &mut self,
        id: &FolderId,
    ) -> Result<Folder, MailError> {
        let parsed = self
            .execute(
                Operation::GetFolder,
                "",
                &request::get_folder_with_parent(id),
            )
            .await?;
        response::parse_folder_write_result(&parsed.root, "GetFolder")
    }

    /// Results are in request order; a definite not-found is `None`.
    pub async fn get_distinguished_ids(
        &mut self,
        names: &[&str],
    ) -> Result<Vec<Option<FolderId>>, MailError> {
        let parsed = self
            .transport
            .lookup_distinguished_ids(&request::get_distinguished_ids(names))
            .await?;
        response::parse_distinguished_ids(&parsed.root, names.len())
    }

    /// Ask whether the folder has any associated (hidden configuration) items
    /// when Exchange did not return the associated count in GetFolder.
    pub async fn folder_has_associated_items(&mut self, id: &FolderId) -> Result<bool, MailError> {
        let options = FindItemsOptions::new()
            .page(0, 1)
            .shape(ItemShape::id_only());
        let parsed = self
            .execute(
                Operation::FindItem,
                r#" Traversal="Associated""#,
                &request::find_items(FolderRef::Id(id), &options),
            )
            .await?;
        response::parse_associated_item_presence(&parsed.root)
    }

    pub async fn find_folders(
        &mut self,
        parent: FolderRef<'_>,
        traversal: Traversal,
    ) -> Result<Vec<Folder>, MailError> {
        let attrs = format!(r#" Traversal="{}""#, traversal.as_str());
        let parsed = self
            .execute(
                Operation::FindFolder,
                &attrs,
                &request::find_folder(parent, traversal),
            )
            .await?;
        response::parse_find_folders(&parsed.root)
    }

    pub async fn find_items(
        &mut self,
        folder: FolderRef<'_>,
        options: FindItemsOptions,
    ) -> Result<FindItemsResult, MailError> {
        let parsed = self
            .execute(
                Operation::FindItem,
                r#" Traversal="Shallow""#,
                &request::find_items(folder, &options),
            )
            .await?;
        response::parse_find_items(&parsed.root, &options.shape)
    }

    pub async fn get_item(
        &mut self,
        id: &ItemId,
        shape: ItemShape,
    ) -> Result<Option<Item>, MailError> {
        Ok(self
            .get_items(std::slice::from_ref(id), shape)
            .await?
            .into_iter()
            .next())
    }

    pub async fn get_items(
        &mut self,
        ids: &[ItemId],
        shape: ItemShape,
    ) -> Result<Vec<Item>, MailError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        if ids.len() > 50 {
            return Err(MailError::Config(
                "GetItem accepts at most 50 IDs per request".to_owned(),
            ));
        }
        let (parsed, shape) = self
            .read_with_item_shape(Operation::GetItem, shape, |shape| {
                request::get_item(ids, shape)
            })
            .await?;
        response::parse_get_item_with_flags(&parsed.root, shape.asks_for_flag())
    }

    pub async fn get_attachment(&mut self, id: &AttachmentId) -> Result<Attachment, MailError> {
        let parsed = self
            .execute(
                Operation::GetAttachment,
                "",
                &request::get_attachment(std::slice::from_ref(id)),
            )
            .await?;
        response::parse_get_attachment(&parsed.root)?
            .into_iter()
            .next()
            .ok_or(MailError::Missing("Attachment"))
    }

    pub async fn resolve_names(&mut self, query: &str) -> Result<Vec<Mailbox>, MailError> {
        let parsed = self
            .execute(
                Operation::ResolveNames,
                r#" ReturnFullContactData="false""#,
                &request::resolve_names(query),
            )
            .await?;
        Ok(response::parse_resolutions(&parsed.root))
    }

    // ---------------------------------------------------------------------
    // Sync
    // ---------------------------------------------------------------------

    pub async fn sync_folder_hierarchy(
        &mut self,
        state: Option<&str>,
    ) -> Result<SyncHierarchyResult, MailError> {
        let parsed = self
            .execute(
                Operation::SyncFolderHierarchy,
                r#" SyncScope="NormalItems""#,
                &request::sync_folder_hierarchy(state),
            )
            .await?;
        response::parse_sync_hierarchy(&parsed.root)
    }

    pub async fn sync_folder_items(
        &mut self,
        folder: FolderRef<'_>,
        state: Option<&str>,
    ) -> Result<SyncItemsResult, MailError> {
        let (parsed, shape) = self
            .read_with_item_shape(
                Operation::SyncFolderItems,
                ItemShape::sync_feed(),
                |shape| request::sync_folder_items(folder, state, shape),
            )
            .await?;
        response::parse_sync_items_with_flags(&parsed.root, shape.asks_for_flag())
    }

    /// Only reads fall back after a definite property rejection. In particular,
    /// a server rejecting flags must not lose otherwise supported meeting fields.
    async fn read_with_item_shape(
        &mut self,
        operation: Operation,
        shape: ItemShape,
        body: impl Fn(&ItemShape) -> String,
    ) -> Result<(ParsedResponse, ItemShape), MailError> {
        let mut shape = self.meeting_shape(shape);
        if self.config.exchange_version == ExchangeVersion::Exchange2010
            || (operation == Operation::SyncFolderItems && self.flag_shape_unsupported)
        {
            shape = shape.without_flag();
        }
        let mut candidates = vec![shape.clone()];
        if shape.asks_for_meeting_identity() {
            candidates.push(shape.without_meeting_identity());
        }
        if shape.asks_for_flag() {
            candidates.push(shape.clone().without_flag());
            if shape.asks_for_meeting_identity() {
                candidates.push(shape.without_meeting_identity().without_flag());
            }
        }
        let mut candidates = candidates.into_iter().peekable();
        while let Some(candidate) = candidates.next() {
            match self.execute(operation, "", &body(&candidate)).await {
                Ok(parsed) => {
                    self.identity_unsupported |=
                        shape.asks_for_meeting_identity() && !candidate.asks_for_meeting_identity();
                    if operation == Operation::SyncFolderItems {
                        self.flag_shape_unsupported |=
                            shape.asks_for_flag() && !candidate.asks_for_flag();
                    }
                    return Ok((parsed, candidate));
                }
                Err(error) if error.is_property_rejection() && candidates.peek().is_some() => {}
                Err(error) => return Err(error),
            }
        }
        unreachable!("at least one item shape is attempted")
    }

    // ---------------------------------------------------------------------
    // Writes
    // ---------------------------------------------------------------------

    /// Create a message and return its item id.
    ///
    /// Use this with [`SaveMode::SaveOnly`]. Exchange does not return an item
    /// id for `SendOnly` or `SendAndSaveCopy` (the response has an empty
    /// `Items`), so a send must go through [`Self::send_message`]; this method
    /// would report a delivered message as a missing-`ItemId` failure.
    pub async fn create_message(
        &mut self,
        message: NewMessage,
        mode: SaveMode,
    ) -> Result<CreatedItem, MailError> {
        let (attrs, body) = request::create_message(&message, mode);
        let parsed = self
            .execute_exact_item(Operation::CreateItem, &attrs, &body)
            .await?;
        response::parse_created_item(&parsed.root)
    }

    /// Create and send a message, saving a copy in Sent Items.
    ///
    /// A success response is the confirmation. Exchange normally returns no
    /// item id for a sent message, so the id is `None` then; it is `Some` only
    /// when a server happens to include one. A transport or HTTP failure is
    /// still an error and may mean the message was sent.
    pub async fn send_message(
        &mut self,
        message: NewMessage,
    ) -> Result<Option<CreatedItem>, MailError> {
        let (attrs, body) = request::create_message(&message, SaveMode::SendAndSaveCopy);
        let parsed = self
            .execute_exact_item(Operation::CreateItem, &attrs, &body)
            .await?;
        response::confirm_create_and_send(&parsed.root)
    }

    pub async fn create_calendar_event(
        &mut self,
        event: NewCalendarEvent,
    ) -> Result<CreatedItem, MailError> {
        let (attrs, body) = request::create_calendar_event(&event);
        let parsed = self.execute(Operation::CreateItem, &attrs, &body).await?;
        response::parse_created_item(&parsed.root)
    }

    pub async fn create_contact(&mut self, contact: NewContact) -> Result<CreatedItem, MailError> {
        let parsed = self
            .execute(
                Operation::CreateItem,
                r#" MessageDisposition="SaveOnly""#,
                &request::create_contact(&contact),
            )
            .await?;
        response::parse_created_item(&parsed.root)
    }

    pub async fn create_task(&mut self, task: NewTask) -> Result<CreatedItem, MailError> {
        let parsed = self
            .execute(
                Operation::CreateItem,
                r#" MessageDisposition="SaveOnly""#,
                &request::create_task(&task),
            )
            .await?;
        response::parse_created_item(&parsed.root)
    }

    pub async fn update_item(&mut self, change: ItemChange) -> Result<ChangedItem, MailError> {
        let parsed = self
            .execute(
                Operation::UpdateItem,
                request::UPDATE_ITEM_ATTRS,
                &request::update_item(&change),
            )
            .await?;
        response::parse_changed_item(&parsed.root)
    }

    /// Fetch one exact message for a composer write. Never fall back to a shape
    /// that cannot establish whether the item has already been submitted.
    pub async fn get_compose_message(&mut self, id: &ItemId) -> Result<ComposeMessage, MailError> {
        let shape = ItemShape {
            additional_properties: [
                "item:IsDraft",
                "item:IsSubmitted",
                "item:ItemClass",
                "item:HasAttachments",
                "item:Attachments",
                "message:ToRecipients",
                "message:CcRecipients",
                "message:BccRecipients",
                "message:ConversationIndex",
                "message:InternetMessageId",
                "item:InReplyTo",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            ..ItemShape::default()
        };
        let xml = request::get_item(std::slice::from_ref(id), &shape);
        let parsed = self.execute(Operation::GetItem, "", &xml).await?;
        response::parse_compose_message(&parsed.root, id)
    }

    /// Create a server-generated response draft with its original quote and
    /// threading metadata. This method cannot send.
    pub async fn save_message_response(
        &mut self,
        id: &ItemId,
        kind: MessageResponseKind,
        message: &NewMessage,
    ) -> Result<ItemId, MailError> {
        let xml = request::save_message_response(id, kind, message);
        let parsed = self
            .execute_exact_item(
                Operation::CreateItem,
                r#" MessageDisposition="SaveOnly""#,
                &xml,
            )
            .await?;
        response::parse_saved_response(&parsed.root, id)
    }

    /// Apply changes only to this revision of a draft, with no conflict merge.
    pub async fn update_draft_at_revision(
        &mut self,
        change: ItemChange,
    ) -> Result<ItemId, MailError> {
        let parsed = self
            .execute_exact_item(
                Operation::UpdateItem,
                request::UPDATE_DRAFT_ATTRS,
                &request::update_exact_draft(&change),
            )
            .await?;
        response::confirm_draft_update(&parsed.root, &change.id)
    }

    /// Fetch only the flag and current revision for exactly one message.
    pub async fn get_message_flag(
        &mut self,
        id: &ItemId,
    ) -> Result<MessageFlagSnapshot, MailError> {
        if self.config.exchange_version == ExchangeVersion::Exchange2010 {
            return Err(MailError::Config(
                "Item flags require Exchange 2013 or newer".into(),
            ));
        }
        let body = request::get_item(std::slice::from_ref(id), &ItemShape::flag_only());
        let parsed = self.execute(Operation::GetItem, "", &body).await?;
        response::parse_message_flag_snapshot(&parsed.root, id)
    }

    /// Change only this message's follow-up flag. Return the acknowledged
    /// revision, or `None` when no active-flag state change was needed.
    /// Preserve existing metadata on a no-op. Never retry a write.
    pub async fn set_message_flag(
        &mut self,
        snapshot: MessageFlagSnapshot,
        flagged: bool,
    ) -> Result<Option<ItemId>, MailError> {
        if (snapshot.status == FlagStatus::Flagged) == flagged {
            return Ok(None);
        }
        let body = request::update_message_flag(&snapshot.id, snapshot.element, flagged);
        let parsed = self
            .execute(Operation::UpdateItem, request::UPDATE_FLAG_ATTRS, &body)
            .await?;
        response::confirm_message_flag_update(&parsed.root, &snapshot.id).map(Some)
    }

    pub async fn send_item(&mut self, id: &ItemId, save_copy: bool) -> Result<(), MailError> {
        let attrs = if save_copy {
            r#" SaveItemToFolder="true""#
        } else {
            r#" SaveItemToFolder="false""#
        };
        let parsed = self
            .execute_exact_item(
                Operation::SendItem,
                attrs,
                &request::send_item(id, save_copy),
            )
            .await?;
        response::confirm_send_item(&parsed.root)
    }

    pub async fn move_item(
        &mut self,
        id: &ItemId,
        destination: FolderRef<'_>,
    ) -> Result<CreatedItem, MailError> {
        let parsed = self
            .execute(
                Operation::MoveItem,
                "",
                &request::move_or_copy_item(id, destination),
            )
            .await?;
        response::parse_moved_item(&parsed.root)
    }

    pub async fn copy_item(
        &mut self,
        id: &ItemId,
        destination: FolderRef<'_>,
    ) -> Result<CreatedItem, MailError> {
        let parsed = self
            .execute(
                Operation::CopyItem,
                "",
                &request::move_or_copy_item(id, destination),
            )
            .await?;
        response::parse_moved_item(&parsed.root)
    }

    pub async fn delete_item(&mut self, id: &ItemId, mode: DeleteMode) -> Result<(), MailError> {
        let attrs = format!(r#" DeleteType="{}""#, mode.as_str());
        self.execute(Operation::DeleteItem, &attrs, &request::delete_item(id))
            .await?;
        Ok(())
    }

    pub async fn reply_to_item(
        &mut self,
        id: &ItemId,
        reply: ReplyDraft,
        all: bool,
    ) -> Result<CreatedItem, MailError> {
        let (attrs, body) = request::reply_to_item(id, &reply, all, false);
        let parsed = self.execute(Operation::CreateItem, &attrs, &body).await?;
        response::parse_created_item(&parsed.root)
    }

    pub async fn forward_item(
        &mut self,
        id: &ItemId,
        forward: ForwardDraft,
    ) -> Result<CreatedItem, MailError> {
        let (attrs, body) = request::forward_item(id, &forward);
        let parsed = self.execute(Operation::CreateItem, &attrs, &body).await?;
        response::parse_created_item(&parsed.root)
    }

    pub async fn create_attachment(
        &mut self,
        parent: &ItemId,
        attachment: NewAttachment,
    ) -> Result<AttachmentId, MailError> {
        let parsed = self
            .execute(
                Operation::CreateAttachment,
                "",
                &request::create_attachment(parent, &attachment),
            )
            .await?;
        response::parse_get_attachment(&parsed.root)?
            .into_iter()
            .next()
            .map(|attachment| attachment.id)
            .ok_or(MailError::Missing("AttachmentId"))
    }

    pub async fn respond_to_meeting(
        &mut self,
        id: &ItemId,
        response_kind: MeetingResponse,
    ) -> Result<(), MailError> {
        let (attrs, body) = request::meeting_response(id, response_kind);
        self.execute(Operation::CreateItem, &attrs, &body).await?;
        Ok(())
    }

    pub async fn create_folder(
        &mut self,
        parent: FolderRef<'_>,
        name: &str,
    ) -> Result<Folder, MailError> {
        let parsed = self
            .execute(
                Operation::CreateFolder,
                "",
                &request::create_folder(parent, name),
            )
            .await?;
        response::parse_folder_write_result(&parsed.root, "CreateFolder")
    }

    pub async fn update_folder(
        &mut self,
        id: &FolderId,
        name: Option<&str>,
    ) -> Result<Folder, MailError> {
        let name = name.ok_or_else(|| {
            MailError::Config("UpdateFolder needs a display name in this client".to_owned())
        })?;
        self.update_folder_at_revision(id, None, name).await
    }

    pub async fn update_folder_at_revision(
        &mut self,
        id: &FolderId,
        key: Option<&ChangeKey>,
        name: &str,
    ) -> Result<Folder, MailError> {
        let parsed = self
            .execute(
                Operation::UpdateFolder,
                "",
                &request::update_folder_at_revision(id, key, name),
            )
            .await?;
        response::parse_folder_write_result(&parsed.root, "UpdateFolder")
    }

    /// Only the reversible disposal type is exposed. The caller must check
    /// the target and its contents before submitting this single write.
    pub async fn delete_folder_to_deleted_items(
        &mut self,
        id: &FolderId,
        key: &ChangeKey,
    ) -> Result<(), MailError> {
        let parsed = self
            .execute(
                Operation::DeleteFolder,
                request::DELETE_FOLDER_ATTRS,
                &request::delete_folder(id, key),
            )
            .await?;
        response::parse_delete_folder_result(&parsed.root)
    }

    pub async fn move_folder(
        &mut self,
        id: &FolderId,
        destination: FolderRef<'_>,
    ) -> Result<Folder, MailError> {
        let parsed = self
            .execute(
                Operation::MoveFolder,
                "",
                &request::move_folder(id, destination),
            )
            .await?;
        response::parse_folder_from_response(&parsed.root)
    }

    // ---------------------------------------------------------------------
    // Settings
    // ---------------------------------------------------------------------

    pub async fn get_oof_settings(&mut self) -> Result<OofSettings, MailError> {
        let address = self.address()?.to_owned();
        let parsed = self
            .execute(
                Operation::GetUserOofSettings,
                "",
                &request::get_oof_settings(&address),
            )
            .await?;
        response::parse_oof(&parsed.root)
    }

    pub async fn set_oof_settings(&mut self, settings: &OofSettings) -> Result<(), MailError> {
        let address = self.address()?.to_owned();
        self.execute(
            Operation::SetUserOofSettings,
            "",
            &request::set_oof_settings(&address, settings),
        )
        .await?;
        Ok(())
    }

    pub async fn get_inbox_rules(&mut self) -> Result<Vec<InboxRule>, MailError> {
        let address = self.address()?.to_owned();
        let parsed = self
            .execute(
                Operation::GetInboxRules,
                "",
                &request::get_inbox_rules(&address),
            )
            .await?;
        response::parse_inbox_rules(&parsed.root)
    }

    pub async fn update_inbox_rules(
        &mut self,
        operations: &[InboxRuleOperation],
    ) -> Result<(), MailError> {
        let address = self.address()?.to_owned();
        self.execute(
            Operation::UpdateInboxRules,
            r#" RemoveOutlookRuleBlob="false""#,
            &request::update_inbox_rules(&address, operations),
        )
        .await?;
        Ok(())
    }

    pub async fn get_user_configuration(
        &mut self,
        name: UserConfigurationName<'_>,
    ) -> Result<UserConfiguration, MailError> {
        let parsed = self
            .execute(
                Operation::GetUserConfiguration,
                "",
                &request::get_user_configuration(&name),
            )
            .await?;
        response::parse_user_configuration(&parsed.root)
    }

    pub async fn update_user_configuration(
        &mut self,
        name: UserConfigurationName<'_>,
        xml_data: &str,
        change_key: Option<&str>,
    ) -> Result<(), MailError> {
        self.execute(
            Operation::UpdateUserConfiguration,
            "",
            &request::update_user_configuration(&name, xml_data, change_key),
        )
        .await?;
        Ok(())
    }

    pub async fn get_rooms(&mut self) -> Result<Vec<Room>, MailError> {
        let address = self
            .room_list_address
            .as_deref()
            .ok_or_else(|| MailError::Config("room_list_address is not configured".to_owned()))?
            .to_owned();
        let parsed = self
            .execute(Operation::GetRooms, "", &request::get_rooms(&address))
            .await?;
        Ok(response::parse_rooms(&parsed.root))
    }

    pub async fn get_room_lists(&mut self) -> Result<Vec<RoomList>, MailError> {
        let parsed = self.execute(Operation::GetRoomLists, "", "").await?;
        Ok(response::parse_room_lists(&parsed.root))
    }

    // ---------------------------------------------------------------------

    fn address(&self) -> Result<&str, MailError> {
        self.mailbox_address.as_deref().ok_or_else(|| {
            MailError::Config(
                "mailbox_address is required for OOF and inbox-rule operations".to_owned(),
            )
        })
    }

    /// Create a second, independent client with the same configuration. NTLM
    /// is connection-bound, so streaming uses its own authenticated connection.
    pub fn fork(&self) -> Result<Self, MailError> {
        Self::new(self.config.clone())
    }

    /// Create one Inbox streaming subscription. Any non-`NoError` response is
    /// surfaced as [`MailError::Ews`] and the caller falls back to polling.
    pub async fn subscribe_streaming(
        &mut self,
        folder: FolderRef<'_>,
    ) -> Result<String, MailError> {
        let parsed = self
            .execute(
                Operation::Subscribe,
                "",
                &request::subscribe_streaming(
                    folder,
                    &[
                        "NewMailEvent",
                        "CreatedEvent",
                        "DeletedEvent",
                        "ModifiedEvent",
                        "MovedEvent",
                    ],
                ),
            )
            .await?;
        response::parse_subscription_id(&parsed.root)
    }

    /// Best-effort subscription cleanup on sign-out or shutdown.
    pub async fn unsubscribe_streaming(&mut self, subscription_id: &str) -> Result<(), MailError> {
        self.execute(
            Operation::Unsubscribe,
            "",
            &request::unsubscribe(subscription_id),
        )
        .await?;
        Ok(())
    }

    /// Open the long-lived `GetStreamingEvents` response. The reader owns its
    /// dedicated connection and must be dropped to close it.
    pub async fn open_streaming_events(
        &self,
        subscription_id: &str,
        connection_timeout_minutes: u8,
    ) -> Result<crate::stream::StreamingEvents, MailError> {
        crate::stream::open_stream(
            &self.stream_config,
            Operation::GetStreamingEvents,
            "",
            &request::get_streaming_events(subscription_id, connection_timeout_minutes),
        )
        .await
    }

    async fn execute(
        &mut self,
        operation: Operation,
        attrs: &str,
        body: &str,
    ) -> Result<ParsedResponse, MailError> {
        let parsed = self.transport.execute(operation, attrs, body).await?;
        if self.version.is_none() {
            self.version = parsed.server_version.clone();
        }
        Ok(parsed)
    }

    async fn execute_exact_item(
        &mut self,
        operation: Operation,
        attrs: &str,
        body: &str,
    ) -> Result<ParsedResponse, MailError> {
        let parsed = self
            .transport
            .execute_exact_item(operation, attrs, body)
            .await?;
        if self.version.is_none() {
            self.version = parsed.server_version.clone();
        }
        Ok(parsed)
    }
}
