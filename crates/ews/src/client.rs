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
        })
    }

    pub fn stats(&self) -> Arc<TransportStats> {
        self.transport.stats()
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
        let parsed = self
            .execute(Operation::GetItem, "", &request::get_item(ids, &shape))
            .await?;
        response::parse_get_item(&parsed.root)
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
        let parsed = self
            .execute(
                Operation::SyncFolderItems,
                "",
                &request::sync_folder_items(folder, state, &ItemShape::default()),
            )
            .await?;
        response::parse_sync_items(&parsed.root)
    }

    // ---------------------------------------------------------------------
    // Writes
    // ---------------------------------------------------------------------

    pub async fn create_message(
        &mut self,
        message: NewMessage,
        mode: SaveMode,
    ) -> Result<CreatedItem, MailError> {
        let (attrs, body) = request::create_message(&message, mode);
        let parsed = self.execute(Operation::CreateItem, &attrs, &body).await?;
        response::parse_created_item(&parsed.root)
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
                r#" ConflictResolution="AutoDetect" MessageDisposition="SaveOnly""#,
                &request::update_item(&change),
            )
            .await?;
        response::parse_changed_item(&parsed.root)
    }

    pub async fn send_item(&mut self, id: &ItemId, save_copy: bool) -> Result<(), MailError> {
        let attrs = if save_copy {
            r#" SaveItemToFolder="true""#
        } else {
            r#" SaveItemToFolder="false""#
        };
        self.execute(
            Operation::SendItem,
            attrs,
            &request::send_item(id, save_copy),
        )
        .await?;
        Ok(())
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
        let operation = match response_kind {
            MeetingResponse::Accept => Operation::AcceptItem,
            MeetingResponse::Tentative => Operation::TentativelyAcceptItem,
            MeetingResponse::Decline => Operation::DeclineItem,
        };
        self.execute(operation, "", &request::meeting_response(id))
            .await?;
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
        response::parse_folder_from_response(&parsed.root)
    }

    pub async fn update_folder(
        &mut self,
        id: &FolderId,
        name: Option<&str>,
    ) -> Result<Folder, MailError> {
        let name = name.ok_or_else(|| {
            MailError::Config("UpdateFolder needs a display name in this client".to_owned())
        })?;
        let parsed = self
            .execute(
                Operation::UpdateFolder,
                "",
                &request::update_folder(id, name),
            )
            .await?;
        response::parse_folder_from_response(&parsed.root)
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
}
