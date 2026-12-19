//! A small, bounded XML tree used to parse Exchange SOAP responses.
//!
//! `quick-xml` does the streaming; this module keeps only a bounded tree so the
//! typed operation parsers can be straightforward. Response bytes are capped
//! before this runs and the parser never dereferences external entities.

use std::collections::BTreeMap;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::error::MailError;

pub const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub struct XmlNode {
    pub name: String,
    pub attrs: BTreeMap<String, String>,
    pub children: Vec<XmlNode>,
    pub text: String,
}

impl XmlNode {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.get(name).map(String::as_str)
    }

    pub fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children.iter().find(|child| child.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a XmlNode> {
        self.children.iter().filter(move |child| child.name == name)
    }

    pub fn child_text(&self, name: &str) -> Option<String> {
        self.child(name)
            .map(|child| child.text.trim().to_owned())
            .filter(|value| !value.is_empty())
    }

    pub fn child_text_nonempty(&self, name: &str) -> Option<String> {
        self.child_text(name)
    }

    pub fn descendant(&self, name: &str) -> Option<&XmlNode> {
        if self.name == name {
            return Some(self);
        }
        for child in &self.children {
            if let Some(found) = child.descendant(name) {
                return Some(found);
            }
        }
        None
    }

    pub fn descendants<'a>(&'a self, name: &'a str, out: &mut Vec<&'a XmlNode>) {
        if self.name == name {
            out.push(self);
        }
        for child in &self.children {
            child.descendants(name, out);
        }
    }

    pub fn descendants_named<'a>(&'a self, name: &'a str) -> Vec<&'a XmlNode> {
        let mut out = Vec::new();
        self.descendants(name, &mut out);
        out
    }

    fn new(name: String, attrs: BTreeMap<String, String>) -> Self {
        Self {
            name,
            attrs,
            children: Vec::new(),
            text: String::new(),
        }
    }
}

pub struct ParsedResponse {
    pub root: XmlNode,
    pub server_version: Option<String>,
    pub fault: Option<(String, String)>,
    pub response_class: Option<String>,
    pub response_code: Option<String>,
}

pub fn parse_response(body: &[u8], max_bytes: usize) -> Result<ParsedResponse, MailError> {
    if body.len() > max_bytes {
        return Err(MailError::ResponseTooLarge(body.len()));
    }
    let text = std::str::from_utf8(body).map_err(|_| MailError::NotUtf8)?;
    let root = parse_tree(text)?;

    let server_version = root.descendant("ServerVersionInfo").map(version_string);

    let fault = root.descendant("Fault").map(|fault| {
        (
            fault
                .descendant("faultcode")
                .map(|n| n.text.trim().to_owned())
                .unwrap_or_default(),
            fault
                .descendant("faultstring")
                .map(|n| n.text.trim().to_owned())
                .unwrap_or_else(|| "SOAP Fault".to_owned()),
        )
    });

    let mut response_class = None;
    let mut response_code = None;
    let messages = response_messages(&root);
    if let Some(message) = messages
        .iter()
        .find(|message| message.attr("ResponseClass") != Some("Success"))
        .or_else(|| messages.first())
    {
        response_class = message.attr("ResponseClass").map(str::to_owned);
        response_code = message.child_text("ResponseCode");
    }

    Ok(ParsedResponse {
        root,
        server_version,
        fault,
        response_class,
        response_code,
    })
}

pub fn response_messages(root: &XmlNode) -> Vec<&XmlNode> {
    let mut out = Vec::new();
    collect_response_messages(root, &mut out);
    out
}

fn collect_response_messages<'a>(node: &'a XmlNode, out: &mut Vec<&'a XmlNode>) {
    if node.name.ends_with("ResponseMessage") && node.attr("ResponseClass").is_some() {
        out.push(node);
    }
    for child in &node.children {
        collect_response_messages(child, out);
    }
}

pub fn ensure_success(parsed: &ParsedResponse) -> Result<(), MailError> {
    if let Some((code, message)) = &parsed.fault {
        return Err(MailError::SoapFault {
            code: code.clone(),
            message: message.clone(),
        });
    }

    let messages = response_messages(&parsed.root);
    if messages.is_empty() {
        return Err(MailError::Missing("ResponseMessages"));
    }

    for message in &messages {
        let class = message.attr("ResponseClass").unwrap_or("Error");
        let code = message.child_text("ResponseCode").unwrap_or_default();
        if class != "Success" || (!code.is_empty() && code != "NoError") {
            let message_text = message
                .child_text("MessageText")
                .map(|text| truncate(text, 500))
                .unwrap_or_default();
            let backoff_ms = message
                .descendants_named("Value")
                .into_iter()
                .find(|node| node.attr("Name") == Some("BackOffMilliseconds"))
                .and_then(|node| node.text.trim().parse::<u64>().ok());
            return Err(MailError::Ews {
                response_class: class.to_owned(),
                code: if code.is_empty() {
                    "UnknownError".to_owned()
                } else {
                    code
                },
                message: message_text,
                backoff_ms,
            });
        }
    }
    Ok(())
}

/// A checked envelope for a single-item write. Verify the operation and shape
/// before interpreting a response class as either success or rejection.
pub(crate) fn exact_item_response<'a>(
    root: &'a XmlNode,
    operation: &str,
) -> Result<&'a XmlNode, MailError> {
    let response = format!("{operation}Response");
    let Some([message]) = (root.name == "Envelope")
        .then_some(root)
        .and_then(|root| root.child("Body"))
        .and_then(|body| match body.children.as_slice() {
            [only] if only.name == response => Some(only),
            _ => None,
        })
        .and_then(|response| response.child("ResponseMessages"))
        .map(|messages| messages.children.as_slice())
    else {
        return Err(MailError::Missing("one item response message"));
    };
    let codes: Vec<_> = message.children_named("ResponseCode").collect();
    if message.name != format!("{operation}ResponseMessage")
        || message.attr("ResponseClass").is_none()
        || !matches!(codes.as_slice(), [code] if !code.text.trim().is_empty())
        || !matches!(response_messages(root).as_slice(), [only] if std::ptr::eq(*only, message))
    {
        return Err(MailError::InvalidResponse(
            "unexpected item response".into(),
        ));
    }
    Ok(message)
}

pub fn first_message(root: &XmlNode) -> Result<&XmlNode, MailError> {
    response_messages(root)
        .into_iter()
        .next()
        .ok_or(MailError::Missing("ResponseMessage"))
}

fn version_string(node: &XmlNode) -> String {
    let part = |name: &str| node.attr(name).unwrap_or("?");
    format!(
        "{}.{}.{}.{}",
        part("MajorVersion"),
        part("MinorVersion"),
        part("MajorBuildNumber"),
        part("MinorBuildNumber")
    )
}

pub(crate) fn parse_tree(text: &str) -> Result<XmlNode, MailError> {
    let mut reader = Reader::from_str(text);
    // Keep inter-element whitespace: mixed text such as `Tom &amp; Jerry`
    // arrives as "Tom ", a reference event, then " Jerry". Trimming each text
    // event would turn that into "Tom&Jerry". Consumers trim whole values.
    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = true;
    // DTDs are not supported by quick-xml's event reader; custom/external
    // entities therefore never resolve. We only decode the five XML entities
    // and numeric character references below.

    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<XmlNode> = None;

    loop {
        match reader
            .read_event()
            .map_err(|e| MailError::Xml(e.to_string()))?
        {
            Event::Start(event) => stack.push(node_from_start(&event)?),
            Event::Empty(event) => {
                let node = node_from_start(&event)?;
                attach(node, &mut stack, &mut root)?;
            }
            Event::End(_) => {
                let node = stack
                    .pop()
                    .ok_or_else(|| MailError::Xml("unexpected closing tag".to_owned()))?;
                attach(node, &mut stack, &mut root)?;
            }
            Event::Text(event) => {
                if let Some(node) = stack.last_mut() {
                    let raw = event.xml10_content();
                    match quick_xml::escape::unescape(&raw) {
                        Ok(decoded) => node.text.push_str(&decoded),
                        Err(_) => node.text.push_str(&raw),
                    }
                }
            }
            Event::CData(event) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(event.as_ref());
                }
            }
            Event::GeneralRef(event) => {
                if let Some(node) = stack.last_mut() {
                    let raw = format!("&{};", event.as_ref());
                    if let Ok(decoded) = quick_xml::escape::unescape(&raw) {
                        node.text.push_str(&decoded);
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if !stack.is_empty() {
        return Err(MailError::Xml("unclosed XML element".to_owned()));
    }
    root.ok_or_else(|| MailError::Xml("empty XML document".to_owned()))
}

fn attach(
    node: XmlNode,
    stack: &mut [XmlNode],
    root: &mut Option<XmlNode>,
) -> Result<(), MailError> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else if root.is_none() {
        *root = Some(node);
    } else {
        return Err(MailError::Xml("multiple document elements".to_owned()));
    }
    Ok(())
}

fn node_from_start(event: &BytesStart<'_>) -> Result<XmlNode, MailError> {
    let name = event.local_name().as_ref().to_owned();
    let mut attrs = BTreeMap::new();
    for attr in event.attributes() {
        let attr = attr.map_err(|e| MailError::Xml(e.to_string()))?;
        let key = attr.key.local_name().as_ref().to_owned();
        let value = attr
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|e| MailError::Xml(e.to_string()))?
            .into_owned();
        attrs.insert(key, value);
    }
    Ok(XmlNode::new(name, attrs))
}

fn truncate(mut value: String, max: usize) -> String {
    if value.len() > max {
        value.truncate(max);
        value.push('…');
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_success_and_keeps_server_version() {
        let xml = r#"<?xml version="1.0"?>
        <s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
          <s:Header><t:ServerVersionInfo xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types"
            MajorVersion="15" MinorVersion="2" MajorBuildNumber="2562" MinorBuildNumber="57"/></s:Header>
          <s:Body>
            <m:GetFolderResponse xmlns:m="http://schemas.microsoft.com/exchange/services/2006/messages">
              <m:ResponseMessages>
                <m:GetFolderResponseMessage ResponseClass="Success">
                  <m:ResponseCode>NoError</m:ResponseCode>
                  <m:Folders><t:Folder xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types">
                    <t:FolderId Id="abc" ChangeKey="ck"/>
                  </t:Folder></m:Folders>
                </m:GetFolderResponseMessage>
              </m:ResponseMessages>
            </m:GetFolderResponse>
          </s:Body>
        </s:Envelope>"#;
        let parsed = parse_response(xml.as_bytes(), MAX_RESPONSE_BYTES).unwrap();
        assert_eq!(parsed.server_version.as_deref(), Some("15.2.2562.57"));
        assert_eq!(parsed.response_class.as_deref(), Some("Success"));
        ensure_success(&parsed).unwrap();
        let folder = parsed.root.descendant("Folder").unwrap();
        assert_eq!(folder.child("FolderId").unwrap().attr("Id"), Some("abc"));
    }

    #[test]
    fn maps_exchange_error_and_backoff() {
        let xml = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body>
          <m:FindItemResponse xmlns:m="http://schemas.microsoft.com/exchange/services/2006/messages">
            <m:ResponseMessages><m:FindItemResponseMessage ResponseClass="Error">
              <m:ResponseCode>ErrorServerBusy</m:ResponseCode>
              <m:MessageText>Try later</m:MessageText>
              <m:MessageXml><t:Value xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types"
                Name="BackOffMilliseconds">2500</t:Value></m:MessageXml>
            </m:FindItemResponseMessage></m:ResponseMessages>
          </m:FindItemResponse></s:Body></s:Envelope>"#;
        let parsed = parse_response(xml.as_bytes(), MAX_RESPONSE_BYTES).unwrap();
        let err = ensure_success(&parsed).unwrap_err();
        assert_eq!(err.ews_code(), Some("ErrorServerBusy"));
        assert_eq!(err.backoff(), Some(std::time::Duration::from_millis(2500)));
    }

    #[test]
    fn decodes_entities() {
        let xml = r#"<a><b>Tom &amp; Jerry &#x1F600;</b></a>"#;
        let parsed = parse_response(xml.as_bytes(), MAX_RESPONSE_BYTES).unwrap();
        assert!(
            parsed
                .root
                .descendant("b")
                .unwrap()
                .text
                .contains("Tom & Jerry")
        );
    }
}
