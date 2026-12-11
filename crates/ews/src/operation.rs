//! EWS operation names and their SOAP actions.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    GetFolder,
    FindFolder,
    FindItem,
    GetItem,
    GetAttachment,
    ResolveNames,
    SyncFolderHierarchy,
    SyncFolderItems,
    CreateItem,
    UpdateItem,
    SendItem,
    MoveItem,
    CopyItem,
    DeleteItem,
    AcceptItem,
    TentativelyAcceptItem,
    DeclineItem,
    CreateAttachment,
    CreateFolder,
    UpdateFolder,
    MoveFolder,
    GetUserOofSettings,
    SetUserOofSettings,
    GetInboxRules,
    UpdateInboxRules,
    GetUserConfiguration,
    GetRooms,
    GetRoomLists,
    Subscribe,
    Unsubscribe,
    GetStreamingEvents,
}

impl Operation {
    pub fn action(self) -> &'static str {
        match self {
            Self::GetFolder => "GetFolder",
            Self::FindFolder => "FindFolder",
            Self::FindItem => "FindItem",
            Self::GetItem => "GetItem",
            Self::GetAttachment => "GetAttachment",
            Self::ResolveNames => "ResolveNames",
            Self::SyncFolderHierarchy => "SyncFolderHierarchy",
            Self::SyncFolderItems => "SyncFolderItems",
            Self::CreateItem => "CreateItem",
            Self::UpdateItem => "UpdateItem",
            Self::SendItem => "SendItem",
            Self::MoveItem => "MoveItem",
            Self::CopyItem => "CopyItem",
            Self::DeleteItem => "DeleteItem",
            Self::AcceptItem => "AcceptItem",
            Self::TentativelyAcceptItem => "TentativelyAcceptItem",
            Self::DeclineItem => "DeclineItem",
            Self::CreateAttachment => "CreateAttachment",
            Self::CreateFolder => "CreateFolder",
            Self::UpdateFolder => "UpdateFolder",
            Self::MoveFolder => "MoveFolder",
            Self::GetUserOofSettings => "GetUserOofSettings",
            Self::SetUserOofSettings => "SetUserOofSettings",
            Self::GetInboxRules => "GetInboxRules",
            Self::UpdateInboxRules => "UpdateInboxRules",
            Self::GetUserConfiguration => "GetUserConfiguration",
            Self::GetRooms => "GetRooms",
            Self::GetRoomLists => "GetRoomLists",
            Self::Subscribe => "Subscribe",
            Self::Unsubscribe => "Unsubscribe",
            Self::GetStreamingEvents => "GetStreamingEvents",
        }
    }

    pub fn soap_action(self) -> String {
        format!(
            "\"http://schemas.microsoft.com/exchange/services/2006/messages/{}\"",
            self.action()
        )
    }

    /// A write operation must never be retried automatically.
    pub fn is_write(self) -> bool {
        matches!(
            self,
            Self::CreateItem
                | Self::UpdateItem
                | Self::SendItem
                | Self::MoveItem
                | Self::CopyItem
                | Self::DeleteItem
                | Self::AcceptItem
                | Self::TentativelyAcceptItem
                | Self::DeclineItem
                | Self::CreateAttachment
                | Self::CreateFolder
                | Self::UpdateFolder
                | Self::MoveFolder
                | Self::SetUserOofSettings
                | Self::UpdateInboxRules
        )
    }
}
