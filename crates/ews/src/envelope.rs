//! SOAP envelope construction.

use crate::operation::Operation;
use crate::types::ExchangeVersion;

pub const EWS_NS_MESSAGES: &str = "http://schemas.microsoft.com/exchange/services/2006/messages";
pub const EWS_NS_TYPES: &str = "http://schemas.microsoft.com/exchange/services/2006/types";
pub const SOAP_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";

#[derive(Debug, Clone)]
pub struct Envelope {
    pub version: ExchangeVersion,
    pub time_zone: Option<String>,
}

impl Envelope {
    pub fn new(version: ExchangeVersion) -> Self {
        Self {
            version,
            time_zone: None,
        }
    }

    pub fn time_zone(mut self, id: impl Into<String>) -> Self {
        self.time_zone = Some(id.into());
        self
    }

    pub fn wrap(&self, operation: Operation, inner: &str) -> String {
        self.wrap_with(operation, "", inner)
    }

    /// `attrs` is an already-built XML attribute fragment (including the
    /// leading space when non-empty), for example `r#" Traversal="Deep""#`.
    pub fn wrap_with(&self, operation: Operation, attrs: &str, inner: &str) -> String {
        let version = xml_escape(self.version.as_str());
        let time_zone = self
            .time_zone
            .as_ref()
            .map(|id| {
                format!(
                    "\n    <t:TimeZoneContext><t:TimeZoneDefinition Id=\"{}\"/></t:TimeZoneContext>",
                    xml_escape(id)
                )
            })
            .unwrap_or_default();
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<soap:Envelope xmlns:soap="{SOAP_NS}" xmlns:m="{EWS_NS_MESSAGES}" xmlns:t="{EWS_NS_TYPES}">
  <soap:Header>
    <t:RequestServerVersion Version="{version}"/>{time_zone}
  </soap:Header>
  <soap:Body>
    <m:{action}{attrs}>{inner}</m:{action}>
  </soap:Body>
</soap:Envelope>"#,
            action = operation.action()
        )
    }
}

pub(crate) fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_has_version_and_escapes_time_zone() {
        let envelope = Envelope::new(ExchangeVersion::Exchange2016).time_zone(r#"UTC"&<"#);
        let xml = envelope.wrap(Operation::GetFolder, "<m:FolderIds/>");
        assert!(xml.contains(r#"Version="Exchange2016""#));
        assert!(xml.contains("UTC&quot;&amp;&lt;"));
        assert!(xml.contains("<m:GetFolder>"));
    }
}
