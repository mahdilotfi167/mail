//! Minimal, read-only EWS SOAP support for the R1 diagnostic.
//!
//! The crate deliberately supports only `GetFolder` and `FindItem`. Both are
//! read operations. No write operation is represented in this module.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use thiserror::Error;

pub const EWS_NS_MESSAGES: &str = "http://schemas.microsoft.com/exchange/services/2006/messages";
pub const EWS_NS_TYPES: &str = "http://schemas.microsoft.com/exchange/services/2006/types";
pub const SOAP_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";
pub const DEFAULT_SERVER_VERSION: &str = "Exchange2016";
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

/// The only operations this spike can issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    GetFolder,
    FindItem,
}

impl Operation {
    pub fn action(self) -> &'static str {
        match self {
            Self::GetFolder => "GetFolder",
            Self::FindItem => "FindItem",
        }
    }

    pub fn soap_action(self) -> &'static str {
        match self {
            Self::GetFolder => {
                "\"http://schemas.microsoft.com/exchange/services/2006/messages/GetFolder\""
            }
            Self::FindItem => {
                "\"http://schemas.microsoft.com/exchange/services/2006/messages/FindItem\""
            }
        }
    }
}

/// Build the `GetFolder(inbox)` request body.
pub fn get_folder_envelope(server_version: &str) -> String {
    let version = xml_attr(server_version);
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<soap:Envelope xmlns:soap="{SOAP_NS}" xmlns:m="{EWS_NS_MESSAGES}" xmlns:t="{EWS_NS_TYPES}">
  <soap:Header>
    <t:RequestServerVersion Version="{version}"/>
  </soap:Header>
  <soap:Body>
    <m:GetFolder>
      <m:FolderShape><t:BaseShape>IdOnly</t:BaseShape></m:FolderShape>
      <m:FolderIds><t:DistinguishedFolderId Id="inbox"/></m:FolderIds>
    </m:GetFolder>
  </soap:Body>
</soap:Envelope>"#
    )
}

/// Build a shallow `FindItem(inbox)` request. The view is intentionally
/// minimal: IDs only, one item per call, no filters and no sorting.
pub fn find_item_envelope(server_version: &str, offset: u32, max_entries: u32) -> String {
    let version = xml_attr(server_version);
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<soap:Envelope xmlns:soap="{SOAP_NS}" xmlns:m="{EWS_NS_MESSAGES}" xmlns:t="{EWS_NS_TYPES}">
  <soap:Header>
    <t:RequestServerVersion Version="{version}"/>
  </soap:Header>
  <soap:Body>
    <m:FindItem Traversal="Shallow">
      <m:ItemShape><t:BaseShape>IdOnly</t:BaseShape></m:ItemShape>
      <m:IndexedPageItemView MaxEntriesReturned="{max_entries}" Offset="{offset}" BasePoint="Beginning"/>
      <m:ParentFolderIds><t:DistinguishedFolderId Id="inbox"/></m:ParentFolderIds>
    </m:FindItem>
  </soap:Body>
</soap:Envelope>"#
    )
}

// The only dynamic values are numeric or an EWS version selected from a small
// internal allowlist, but escaping keeps the builder safe if that changes.
fn xml_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Fields this spike needs from an EWS response. Nothing resembling a mail
/// body, recipient, or attachment is extracted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EwsResponse {
    pub response_class: Option<String>,
    pub response_code: Option<String>,
    pub message_text: Option<String>,
    pub folder_id: Option<String>,
    pub total_items_in_view: Option<u32>,
    pub indexed_paging_offset: Option<u32>,
    pub server_version: Option<String>,
    pub fault_code: Option<String>,
    pub fault_string: Option<String>,
}

impl EwsResponse {
    pub fn is_success(&self) -> bool {
        self.response_class.as_deref() == Some("Success")
            && matches!(self.response_code.as_deref(), Some("NoError"))
    }

    pub fn status_label(&self) -> String {
        match (&self.response_class, &self.response_code) {
            (Some(class), Some(code)) => format!("{class}/{code}"),
            (Some(class), None) => class.clone(),
            (None, Some(code)) => code.clone(),
            (None, None) => "missing".to_owned(),
        }
    }
}

/// Parse an EWS SOAP response using a streaming reader and an allowlist of
/// element names. The input must be UTF-8 and is size-capped by the caller.
pub fn parse_response(body: &[u8]) -> Result<EwsResponse, EwsError> {
    if body.len() > MAX_RESPONSE_BYTES {
        return Err(EwsError::ResponseTooLarge(body.len()));
    }
    let text = std::str::from_utf8(body).map_err(|_| EwsError::NotUtf8)?;

    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);
    reader.config_mut().check_end_names = true;

    let mut out = EwsResponse::default();
    let mut capture: Option<Field> = None;
    let mut buffer = String::new();
    let mut version_parts: [Option<String>; 4] = std::array::from_fn(|_| None);
    let mut in_fault = false;

    loop {
        match reader
            .read_event()
            .map_err(|e| EwsError::Xml(e.to_string()))?
        {
            Event::Start(e) | Event::Empty(e) => {
                let name = local_name(&e);
                if out.response_class.is_none()
                    && let Some(class) = attr_value(&e, "ResponseClass")?
                    && !class.is_empty()
                {
                    out.response_class = Some(class);
                }
                match name.as_str() {
                    "Fault" => in_fault = true,
                    "ResponseClass" => {
                        begin_capture(Field::ResponseClass, &mut capture, &mut buffer)
                    }
                    "ResponseCode" => begin_capture(Field::ResponseCode, &mut capture, &mut buffer),
                    "MessageText" => begin_capture(Field::MessageText, &mut capture, &mut buffer),
                    "TotalItemsInView" => {
                        begin_capture(Field::TotalItemsInView, &mut capture, &mut buffer)
                    }
                    "IndexedPagingOffset" => {
                        begin_capture(Field::IndexedPagingOffset, &mut capture, &mut buffer)
                    }
                    "faultcode" => begin_capture(Field::FaultCode, &mut capture, &mut buffer),
                    "faultstring" => begin_capture(Field::FaultString, &mut capture, &mut buffer),
                    "FolderId" => {
                        if out.folder_id.is_none()
                            && let Some(id) = attr_value(&e, "Id")?
                            && !id.is_empty()
                        {
                            out.folder_id = Some(id);
                        }
                    }
                    "RootFolder" => {
                        if out.total_items_in_view.is_none()
                            && let Some(value) = attr_value(&e, "TotalItemsInView")?
                        {
                            out.total_items_in_view = Some(value.parse().map_err(|_| {
                                EwsError::InvalidNumber("TotalItemsInView".to_owned())
                            })?);
                        }
                        if out.indexed_paging_offset.is_none()
                            && let Some(value) = attr_value(&e, "IndexedPagingOffset")?
                        {
                            out.indexed_paging_offset = Some(value.parse().map_err(|_| {
                                EwsError::InvalidNumber("IndexedPagingOffset".to_owned())
                            })?);
                        }
                    }
                    "ServerVersionInfo" => {
                        version_parts[0] = attr_value(&e, "MajorVersion")?;
                        version_parts[1] = attr_value(&e, "MinorVersion")?;
                        version_parts[2] = attr_value(&e, "MajorBuildNumber")?;
                        version_parts[3] = attr_value(&e, "MinorBuildNumber")?;
                    }
                    _ => {}
                }
            }
            Event::Text(e) => {
                if let Some(field) = capture {
                    buffer.push_str(&e.xml10_content());
                    // Keep the capture tied to the field even if Text is
                    // followed by another event.
                    capture = Some(field);
                }
            }
            Event::GeneralRef(e) => {
                if capture.is_some() {
                    let raw = format!("&{};", e.as_ref());
                    if let Ok(decoded) = quick_xml::escape::unescape(&raw) {
                        buffer.push_str(&decoded);
                    }
                }
            }
            Event::End(e) => {
                let name = e.local_name().as_ref().to_owned();
                if let Some(field) = capture
                    && field.matches(&name)
                {
                    finish_capture(field, &mut capture, &mut buffer, &mut out)?;
                }
                if name == "Fault" {
                    in_fault = false;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if out.fault_code.is_some() || out.fault_string.is_some() {
        return Ok(out);
    }
    if in_fault && out.fault_code.is_none() && out.fault_string.is_none() {
        return Err(EwsError::SoapFault("SOAP Fault without details".to_owned()));
    }

    let version = if version_parts.iter().all(Option::is_some) {
        Some(
            version_parts
                .iter()
                .map(|part| part.as_deref().unwrap_or("?"))
                .collect::<Vec<_>>()
                .join("."),
        )
    } else {
        None
    };
    out.server_version = version;

    if out.response_class.is_none() && out.fault_code.is_none() {
        return Err(EwsError::MissingResponseStatus);
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    ResponseClass,
    ResponseCode,
    MessageText,
    TotalItemsInView,
    IndexedPagingOffset,
    FaultCode,
    FaultString,
}

impl Field {
    fn matches(self, name: &str) -> bool {
        matches!(
            (self, name),
            (Field::ResponseClass, "ResponseClass")
                | (Field::ResponseCode, "ResponseCode")
                | (Field::MessageText, "MessageText")
                | (Field::TotalItemsInView, "TotalItemsInView")
                | (Field::IndexedPagingOffset, "IndexedPagingOffset")
                | (Field::FaultCode, "faultcode")
                | (Field::FaultString, "faultstring")
        )
    }
}

fn begin_capture(field: Field, capture: &mut Option<Field>, buffer: &mut String) {
    if capture.is_none() {
        *capture = Some(field);
        buffer.clear();
    }
}

fn finish_capture(
    field: Field,
    capture: &mut Option<Field>,
    buffer: &mut String,
    out: &mut EwsResponse,
) -> Result<(), EwsError> {
    let value = buffer.trim();
    if value.is_empty() {
        *capture = None;
        buffer.clear();
        return Ok(());
    }
    let owned = value.to_owned();
    match field {
        Field::ResponseClass => out.response_class = Some(owned),
        Field::ResponseCode => out.response_code = Some(owned),
        Field::MessageText => out.message_text = Some(truncate(owned, 300)),
        Field::TotalItemsInView => {
            out.total_items_in_view = Some(
                owned
                    .parse()
                    .map_err(|_| EwsError::InvalidNumber("TotalItemsInView".to_owned()))?,
            )
        }
        Field::IndexedPagingOffset => {
            out.indexed_paging_offset = Some(
                owned
                    .parse()
                    .map_err(|_| EwsError::InvalidNumber("IndexedPagingOffset".to_owned()))?,
            )
        }
        Field::FaultCode => out.fault_code = Some(owned),
        Field::FaultString => out.fault_string = Some(truncate(owned, 300)),
    }
    *capture = None;
    buffer.clear();
    Ok(())
}

fn truncate(mut value: String, max: usize) -> String {
    if value.len() > max {
        value.truncate(max);
        value.push('…');
    }
    value
}

fn local_name(e: &BytesStart<'_>) -> String {
    e.local_name().as_ref().to_owned()
}

fn attr_value(e: &BytesStart<'_>, key: &str) -> Result<Option<String>, EwsError> {
    for attr in e.attributes() {
        let attr = attr.map_err(|err| EwsError::Xml(err.to_string()))?;
        if attr.key.local_name().as_ref() == key {
            let value = attr
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(|err| EwsError::Xml(err.to_string()))?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

#[derive(Debug, Error)]
pub enum EwsError {
    #[error("EWS response is not UTF-8")]
    NotUtf8,
    #[error("EWS response exceeds the {0}-byte limit")]
    ResponseTooLarge(usize),
    #[error("invalid EWS XML: {0}")]
    Xml(String),
    #[error("SOAP fault: {0}")]
    SoapFault(String),
    #[error("EWS response has no ResponseClass")]
    MissingResponseStatus,
    #[error("EWS response has an invalid {0}")]
    InvalidNumber(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    const GET_FOLDER_OK: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
  <s:Header>
    <h:ServerVersionInfo xmlns:h="http://schemas.microsoft.com/exchange/services/2006/types"
      MajorVersion="15" MinorVersion="2" MajorBuildNumber="2562" MinorBuildNumber="57"/>
  </s:Header>
  <s:Body>
    <m:GetFolderResponse xmlns:m="http://schemas.microsoft.com/exchange/services/2006/messages"
      xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types">
      <m:ResponseMessages>
        <m:GetFolderResponseMessage ResponseClass="Success">
          <m:ResponseCode>NoError</m:ResponseCode>
          <m:Folders>
            <t:Folder>
              <t:FolderId Id="AAMkADexample=" ChangeKey="AgAAABY="/>
            </t:Folder>
          </m:Folders>
        </m:GetFolderResponseMessage>
      </m:ResponseMessages>
    </m:GetFolderResponse>
  </s:Body>
</s:Envelope>"#;

    const FIND_ITEM_OK: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
  <s:Body>
    <m:FindItemResponse xmlns:m="http://schemas.microsoft.com/exchange/services/2006/messages"
      xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types">
      <m:ResponseMessages>
        <m:FindItemResponseMessage ResponseClass="Success">
          <m:ResponseCode>NoError</m:ResponseCode>
          <m:RootFolder TotalItemsInView="3" IndexedPagingOffset="1"/>
        </m:FindItemResponseMessage>
      </m:ResponseMessages>
    </m:FindItemResponse>
  </s:Body>
</s:Envelope>"#;

    #[test]
    fn parses_get_folder_without_mail_content() {
        let response = parse_response(GET_FOLDER_OK.as_bytes()).unwrap();
        assert!(response.is_success());
        assert_eq!(response.folder_id.as_deref(), Some("AAMkADexample="));
        assert_eq!(response.server_version.as_deref(), Some("15.2.2562.57"));
    }

    #[test]
    fn parses_find_item_counts() {
        let response = parse_response(FIND_ITEM_OK.as_bytes()).unwrap();
        assert!(response.is_success());
        assert_eq!(response.total_items_in_view, Some(3));
        assert_eq!(response.indexed_paging_offset, Some(1));
    }

    #[test]
    fn parses_exchange_error_response() {
        let xml = r#"<?xml version="1.0"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
  <s:Body>
    <m:GetFolderResponse xmlns:m="http://schemas.microsoft.com/exchange/services/2006/messages">
      <m:ResponseMessages>
        <m:GetFolderResponseMessage ResponseClass="Error">
          <m:ResponseCode>ErrorItemNotFound</m:ResponseCode>
          <m:MessageText>No mailbox here.</m:MessageText>
        </m:GetFolderResponseMessage>
      </m:ResponseMessages>
    </m:GetFolderResponse>
  </s:Body>
</s:Envelope>"#;
        let response = parse_response(xml.as_bytes()).unwrap();
        assert!(!response.is_success());
        assert_eq!(response.response_code.as_deref(), Some("ErrorItemNotFound"));
    }

    #[test]
    fn parses_soap_fault() {
        let xml = r#"<?xml version="1.0"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
  <s:Body>
    <s:Fault>
      <faultcode>s:Client</faultcode>
      <faultstring>Authentication failed</faultstring>
    </s:Fault>
  </s:Body>
</s:Envelope>"#;
        let response = parse_response(xml.as_bytes()).unwrap();
        assert_eq!(response.fault_code.as_deref(), Some("s:Client"));
        assert_eq!(
            response.fault_string.as_deref(),
            Some("Authentication failed")
        );
    }

    #[test]
    fn rejects_non_xml_and_oversized_input() {
        assert!(parse_response(b"not xml").is_err());
        let oversized = vec![b'<'; MAX_RESPONSE_BYTES + 1];
        assert!(matches!(
            parse_response(&oversized),
            Err(EwsError::ResponseTooLarge(_))
        ));
    }

    #[test]
    fn envelopes_are_read_only_and_well_shaped() {
        let get = get_folder_envelope(DEFAULT_SERVER_VERSION);
        assert!(get.contains("<m:GetFolder>"));
        assert!(get.contains("Id=\"inbox\""));
        assert!(!get.contains("<m:CreateItem"));

        let find = find_item_envelope(DEFAULT_SERVER_VERSION, 0, 1);
        assert!(find.contains("<m:FindItem Traversal=\"Shallow\">"));
        assert!(find.contains("MaxEntriesReturned=\"1\" Offset=\"0\""));
    }
}
