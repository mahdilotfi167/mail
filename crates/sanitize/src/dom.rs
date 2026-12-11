use std::borrow::Cow;
use std::cell::RefCell;

use html5ever::serialize::{SerializeOpts, TraversalScope, serialize};
use html5ever::tendril::TendrilSink;
use html5ever::{Attribute, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom, SerializableHandle};

use crate::{MAX_HTML_BYTES, MAX_HTML_DEPTH, MAX_HTML_ELEMENTS};

/// The size and structure of a parsed HTML body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shape {
    /// Deepest element nesting in the source markup.
    pub(crate) depth: usize,
    /// Number of start tags that are not void or self-closing.
    pub(crate) elements: usize,
    /// Length of the input in bytes.
    pub(crate) bytes: usize,
}

impl Shape {
    /// Whether every safety limit holds.
    pub(crate) fn within_limits(self) -> bool {
        self.depth <= MAX_HTML_DEPTH
            && self.elements <= MAX_HTML_ELEMENTS
            && self.bytes <= MAX_HTML_BYTES
    }
}

/// Measures a body's shape with one linear scan.
///
/// The scan never builds a DOM and never recurses, so it is cheap even when a
/// hostile body is far past the limits. It skips comments, quoted attribute
/// values and raw-text element bodies so their `<` characters are not counted
/// as tags.
pub(crate) fn shape(input: &str) -> Shape {
    let bytes = input.as_bytes();
    let length = bytes.len();
    let mut index = 0;
    let mut max_depth = 0;
    let mut elements = 0;
    let mut stack: Vec<&[u8]> = Vec::new();

    while index < length {
        let Some(open) = find_byte(bytes, b'<', index) else {
            break;
        };
        index = open;

        if starts_with(bytes, index, b"<!--") {
            index = find_bytes(bytes, index + 4, b"-->").map_or(length, |end| end + 3);
            continue;
        }
        if starts_with(bytes, index, b"<![CDATA[") {
            index = find_bytes(bytes, index + 9, b"]]>").map_or(length, |end| end + 3);
            continue;
        }
        if starts_with(bytes, index, b"<!") || starts_with(bytes, index, b"<?") {
            index = find_byte(bytes, b'>', index + 2).map_or(length, |end| end + 1);
            continue;
        }

        let closing = bytes.get(index + 1) == Some(&b'/');
        let mut cursor = if closing { index + 2 } else { index + 1 };
        let name_start = cursor;
        while cursor < length && is_name_byte(bytes[cursor]) {
            cursor += 1;
        }
        if cursor == name_start {
            index += 1;
            continue;
        }
        let name = &bytes[name_start..cursor];

        let mut quote = None;
        let mut end = cursor;
        while end < length {
            let byte = bytes[end];
            match quote {
                Some(active) if byte == active => quote = None,
                Some(_) => {}
                None if byte == b'"' || byte == b'\'' => quote = Some(byte),
                None if byte == b'>' => break,
                _ => {}
            }
            end += 1;
        }
        if end >= length {
            break;
        }

        let self_closing = end > index && bytes[end - 1] == b'/';
        index = end + 1;

        if closing {
            if let Some(position) = stack
                .iter()
                .rposition(|open| open.eq_ignore_ascii_case(name))
            {
                stack.truncate(position);
            }
            continue;
        }

        elements += 1;
        if self_closing || is_void_element(name) {
            continue;
        }

        stack.push(name);
        max_depth = max_depth.max(stack.len());

        if is_raw_text_element(name) {
            index = find_tag_close(bytes, index, name).unwrap_or(length);
        }
    }

    Shape {
        depth: max_depth,
        elements,
        bytes: length,
    }
}

fn starts_with(bytes: &[u8], index: usize, needle: &[u8]) -> bool {
    bytes
        .get(index..index.saturating_add(needle.len()))
        .is_some_and(|slice| slice == needle)
}

fn find_byte(bytes: &[u8], needle: u8, from: usize) -> Option<usize> {
    bytes
        .get(from..)?
        .iter()
        .position(|byte| *byte == needle)
        .map(|position| position + from)
}

fn find_bytes(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    let haystack = bytes.get(from..)?;
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|position| position + from)
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b':' | b'_')
}

fn is_void_element(name: &[u8]) -> bool {
    [
        b"area".as_slice(),
        b"base",
        b"br",
        b"col",
        b"embed",
        b"hr",
        b"img",
        b"input",
        b"link",
        b"meta",
        b"param",
        b"source",
        b"track",
        b"wbr",
    ]
    .iter()
    .any(|candidate| name.eq_ignore_ascii_case(candidate))
}

fn is_raw_text_element(name: &[u8]) -> bool {
    [
        b"script".as_slice(),
        b"style",
        b"textarea",
        b"title",
        b"xmp",
        b"iframe",
        b"noembed",
        b"noframes",
        b"plaintext",
    ]
    .iter()
    .any(|candidate| name.eq_ignore_ascii_case(candidate))
}

fn find_tag_close(bytes: &[u8], from: usize, name: &[u8]) -> Option<usize> {
    let length = bytes.len();
    let mut index = from;
    while index + name.len() + 2 <= length {
        if bytes[index] == b'<'
            && bytes[index + 1] == b'/'
            && bytes[index + 2..index + 2 + name.len()].eq_ignore_ascii_case(name)
        {
            return Some(index);
        }
        index += 1;
    }
    None
}

/// Whether a body must be flattened before the splitter or sanitizer sees it.
///
/// The byte check runs first so a huge body is rejected without a parse.
pub(crate) fn is_over_limit(input: &str) -> bool {
    input.len() > MAX_HTML_BYTES || !shape(input).within_limits()
}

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

    #[test]
    fn measures_shape_without_recursing() {
        let shape = shape("<div><span><b>text</b></span></div>");
        assert!(shape.depth >= 3);
        assert!(shape.elements >= 3);
        assert_eq!(shape.bytes, "<div><span><b>text</b></span></div>".len());
    }

    #[test]
    fn shape_does_not_overflow_on_deep_nesting() {
        // Benign budget: deep enough to exercise the explicit-stack walk and
        // the iterative teardown, small enough for an ordinary test host.
        let depth = 5_000;
        let input = format!("{}{}", "<b>".repeat(depth), "</b>".repeat(depth));
        let shape = shape(&input);
        assert!(shape.depth >= 1_000);
        assert!(shape.elements >= 1_000);
        assert!(!shape.within_limits());
    }
}
