//! Exchange master category list (`CategoryList` user configuration XmlData).
//!
//! The document is XML with `<category name="…" color="0..24" guid="…"/>`
//! entries. Attributes the app does not understand are preserved on write.

use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::envelope::xml_escape;
use crate::error::MailError;
use crate::types::MasterCategory;
use crate::xml::parse_tree;

/// Parse the decoded CategoryList XML document.
pub fn parse_category_list(xml: &str) -> Result<Vec<MasterCategory>, MailError> {
    let root = parse_tree(xml)?;
    let mut out = Vec::new();
    for node in root.descendants_named("category") {
        let Some(name) = node
            .attr("name")
            .map(str::trim)
            .filter(|name| !name.is_empty())
        else {
            continue;
        };
        let color = node
            .attr("color")
            .and_then(|value| value.trim().parse::<u8>().ok())
            .filter(|color| *color <= 24)
            .unwrap_or(0);
        let mut attributes = BTreeMap::new();
        for (key, value) in &node.attrs {
            if key != "name" && key != "color" {
                attributes.insert(key.clone(), value.clone());
            }
        }
        out.push(MasterCategory {
            name: name.to_owned(),
            color,
            attributes,
        });
    }
    Ok(out)
}

/// Serialize categories into the CategoryList XML document.
pub fn serialize_category_list(categories: &[MasterCategory]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<CategoryList xmlns=\"http://schemas.microsoft.com/exchange/2010/08/categories\">",
    );
    for category in categories {
        out.push_str("<category");
        // Keep unknown attributes first (sorted by key from the map), then the
        // typed name and color. All values are escaped.
        for (key, value) in &category.attributes {
            if key == "name" || key == "color" {
                continue;
            }
            out.push_str(&format!(" {}=\"{}\"", xml_escape(key), xml_escape(value)));
        }
        out.push_str(&format!(
            " name=\"{}\" color=\"{}\"/>",
            xml_escape(&category.name),
            category.color.min(24)
        ));
    }
    out.push_str("</CategoryList>");
    out
}

/// Decode the base64 `<m:XmlData>` returned by EWS into categories.
pub fn decode_category_list(xml_data_base64: &str) -> Result<Vec<MasterCategory>, MailError> {
    let bytes = BASE64
        .decode(xml_data_base64.trim())
        .map_err(|_| MailError::Xml("XmlData is not valid base64".to_owned()))?;
    let text =
        String::from_utf8(bytes).map_err(|_| MailError::Xml("XmlData is not UTF-8".to_owned()))?;
    parse_category_list(&text)
}

/// Encode categories as the base64 XmlData payload for UpdateUserConfiguration.
pub fn encode_category_list(categories: &[MasterCategory]) -> String {
    BASE64.encode(serialize_category_list(categories).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_list_round_trip_preserves_guid_and_unknown_attrs() {
        let xml = r#"<?xml version="1.0"?>
<CategoryList xmlns="http://schemas.microsoft.com/exchange/2010/08/categories">
  <category name="Finance &amp; Ops" color="7" guid="{ABC}" extra="keep-me"/>
  <category name="Travel" color="0"/>
</CategoryList>"#;
        let parsed = parse_category_list(xml).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "Finance & Ops");
        assert_eq!(parsed[0].color, 7);
        assert_eq!(parsed[0].guid(), Some("{ABC}"));
        assert_eq!(
            parsed[0].attributes.get("extra").map(String::as_str),
            Some("keep-me")
        );
        let encoded = encode_category_list(&parsed);
        let decoded = decode_category_list(&encoded).unwrap();
        assert_eq!(decoded, parsed);
        let serialized = serialize_category_list(&decoded);
        assert!(serialized.contains(r#"name="Finance &amp; Ops""#));
        assert!(serialized.contains(r#"guid="{ABC}""#));
        assert!(serialized.contains(r#"extra="keep-me""#));
    }

    #[test]
    fn invalid_color_and_guid_are_tolerated() {
        let parsed =
            parse_category_list(r#"<CategoryList><category name="X" color="99"/></CategoryList>"#)
                .unwrap();
        assert_eq!(parsed[0].color, 0);
        assert!(decode_category_list("not base64!").is_err());
    }
}
