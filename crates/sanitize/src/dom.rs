use std::cell::RefCell;

use html5ever::parse_document;
use html5ever::tendril::TendrilSink;
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// Reads an explicit document-level `dir` from `<body>` or `<html>`.
///
/// Ammonia parses mail as a fragment, so document-level tags are removed. A
/// sender's `<html dir="rtl">` or `<body dir="rtl">` still matters for Persian
/// mail, so the sanitizer re-applies it as a wrapper. `body` wins over `html`,
/// matching the cascade.
pub(crate) fn document_direction(input: &str) -> Option<String> {
    // Avoid a second parse for the common case of a body fragment.
    if !may_have_document_tag(input) {
        return None;
    }

    let mut bytes = input.as_bytes();
    let dom = parse_document(RcDom::default(), Default::default())
        .from_utf8()
        .read_from(&mut bytes)
        .ok()?;

    let mut html = None;
    let mut body = None;
    walk(&dom.document, &mut |tag, attrs| match tag {
        "html" if html.is_none() => html = dir_attribute(attrs),
        "body" if body.is_none() => body = dir_attribute(attrs),
        _ => {}
    });

    body.or(html)
}

fn may_have_document_tag(input: &str) -> bool {
    let bytes = input.as_bytes();
    bytes
        .windows(5)
        .any(|window| window.eq_ignore_ascii_case(b"<html"))
        || bytes
            .windows(5)
            .any(|window| window.eq_ignore_ascii_case(b"<body"))
}

fn walk(node: &Handle, visit: &mut impl FnMut(&str, &RefCell<Vec<html5ever::Attribute>>)) {
    let mut stack = vec![node.clone()];
    while let Some(node) = stack.pop() {
        if let NodeData::Element { name, attrs, .. } = &node.data {
            let tag: &str = name.local.as_ref();
            visit(tag, attrs);
        }

        let children = node.children.borrow();
        for child in children.iter().rev() {
            stack.push(child.clone());
        }
    }
}

fn dir_attribute(attrs: &RefCell<Vec<html5ever::Attribute>>) -> Option<String> {
    let dir = attrs.borrow().iter().find_map(|attribute| {
        let local: &str = attribute.name.local.as_ref();
        (local == "dir").then(|| attribute.value.to_string())
    })?;

    match dir.trim().to_ascii_lowercase().as_str() {
        "ltr" | "rtl" | "auto" => Some(dir.trim().to_ascii_lowercase()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_body_and_html_direction() {
        assert_eq!(
            document_direction(r#"<html dir="rtl"><body><p>x</p></body></html>"#),
            Some("rtl".to_owned())
        );
        assert_eq!(
            document_direction(r#"<body dir="LTR"><p>x</p></body>"#),
            Some("ltr".to_owned())
        );
    }

    #[test]
    fn body_wins_over_html() {
        assert_eq!(
            document_direction(r#"<html dir="rtl"><body dir="ltr"><p>x</p></body></html>"#),
            Some("ltr".to_owned())
        );
    }

    #[test]
    fn ignores_invalid_or_missing_direction() {
        assert_eq!(
            document_direction(r#"<html dir="sideways"><body><p>x</p></body></html>"#),
            None
        );
        assert_eq!(document_direction("<p>x</p>"), None);
    }
}
