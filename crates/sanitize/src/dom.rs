use std::borrow::Cow;
use std::cell::RefCell;

use html5ever::serialize::{SerializeOpts, TraversalScope, serialize};
use html5ever::tendril::TendrilSink;
use html5ever::{Attribute, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom, SerializableHandle};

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

/// Moves live image sources into inert data attributes before sanitization.
///
/// `cid:` sources become `data-cid`, remote `http(s):` sources become
/// `data-remote-src`, and small `data:image/...` sources stay as `src`. Every
/// other source is removed. Doing this on the DOM (rather than by string
/// replacement) keeps attribute quoting and entity handling correct.
pub(crate) fn rewrite_image_sources(input: &str) -> Cow<'_, str> {
    if !may_have_img(input) {
        return Cow::Borrowed(input);
    }

    let mut bytes = input.as_bytes();
    let Ok(dom) = parse_document(RcDom::default(), Default::default())
        .from_utf8()
        .read_from(&mut bytes)
    else {
        return Cow::Borrowed(input);
    };

    let mut changed = false;
    let mut body: Option<Handle> = None;
    find_body(&dom.document, &mut body);
    let scope = body.clone().unwrap_or_else(|| dom.document.clone());

    let mut stack = vec![scope];
    while let Some(node) = stack.pop() {
        if let NodeData::Element { name, attrs, .. } = &node.data {
            let local: &str = name.local.as_ref();
            if local == "img" {
                changed |= rewrite_img_attributes(attrs);
            }
        }
        let children = node.children.borrow();
        for child in children.iter() {
            stack.push(child.clone());
        }
    }

    if !changed {
        return Cow::Borrowed(input);
    }

    let mut out = Vec::new();
    let serializable = SerializableHandle::from(body.unwrap_or_else(|| dom.document.clone()));
    if serialize(
        &mut out,
        &serializable,
        SerializeOpts {
            traversal_scope: TraversalScope::ChildrenOnly(None),
            ..SerializeOpts::default()
        },
    )
    .is_err()
    {
        return Cow::Borrowed(input);
    }

    match String::from_utf8(out) {
        Ok(html) => Cow::Owned(html),
        Err(_) => Cow::Borrowed(input),
    }
}

fn may_have_img(input: &str) -> bool {
    let bytes = input.as_bytes();
    bytes
        .windows(4)
        .any(|window| window.eq_ignore_ascii_case(b"<img"))
}

fn find_body(node: &Handle, body: &mut Option<Handle>) {
    if body.is_some() {
        return;
    }
    let mut stack = vec![node.clone()];
    while let Some(node) = stack.pop() {
        if let NodeData::Element { name, .. } = &node.data {
            let local: &str = name.local.as_ref();
            if local == "body" {
                *body = Some(node.clone());
                return;
            }
        }
        let children = node.children.borrow();
        for child in children.iter().rev() {
            stack.push(child.clone());
        }
    }
}

/// Returns true when the element was changed.
fn rewrite_img_attributes(attrs: &RefCell<Vec<Attribute>>) -> bool {
    let mut attributes = attrs.borrow_mut();
    let Some(src) = attributes
        .iter()
        .find(|attribute| {
            let local: &str = attribute.name.local.as_ref();
            local == "src"
        })
        .map(|attribute| attribute.value.to_string())
    else {
        return false;
    };

    let trimmed = src.trim();
    let lower = trimmed.to_ascii_lowercase();
    let replacement = if lower.starts_with("cid:") {
        let cid = percent_decode(trimmed[4..].trim().trim_matches(['<', '>']));
        (!cid.is_empty()).then(|| ("data-cid".to_owned(), cid))
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        (!trimmed.chars().any(char::is_control))
            .then(|| ("data-remote-src".to_owned(), trimmed.to_owned()))
    } else if lower.starts_with("data:image/") {
        return false;
    } else {
        None
    };

    let Some(attribute) = attributes.iter_mut().find(|attribute| {
        let local: &str = attribute.name.local.as_ref();
        local == "src"
    }) else {
        return false;
    };
    match replacement {
        Some((name, value)) => {
            attribute.name.local = name.into();
            attribute.value = value.into();
        }
        None => {
            attributes.retain(|attribute| {
                let local: &str = attribute.name.local.as_ref();
                local != "src"
            });
        }
    }
    true
}

/// Percent-decodes a Content-ID. Mail clients routinely encode `@` as `%40`.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                out.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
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
