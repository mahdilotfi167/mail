use std::cell::RefCell;

use html5ever::parse_document;
use html5ever::tendril::TendrilSink;
use markup5ever_rcdom::{Handle, NodeData, RcDom};

use crate::format::{normalize_arabic_presentation_forms, strip_unsafe_format_chars};

/// Extracts plain text from already-sanitized HTML.
///
/// The parser is the same HTML5 parser family that `ammonia` uses, so entities
/// and malformed markup are handled the same way the viewer would handle them.
pub(crate) fn html_to_plain_text(html: &str) -> String {
    let mut bytes = html.as_bytes();
    let dom = match parse_document(RcDom::default(), Default::default())
        .from_utf8()
        .read_from(&mut bytes)
    {
        Ok(dom) => dom,
        // In-memory parsing of a `&str` should not fail, but falling back to
        // the sanitized source as text is safe and keeps the model path usable.
        Err(_) => {
            let cleaned = strip_unsafe_format_chars(html);
            let model_text = normalize_arabic_presentation_forms(&cleaned);
            return normalize_plain_text(&model_text);
        }
    };

    let mut out = String::with_capacity(html.len().min(16 * 1024));
    render(&dom.document, &mut out);
    drop_tree_iteratively(&dom.document);
    let cleaned = strip_unsafe_format_chars(&out);
    let model_text = normalize_arabic_presentation_forms(&cleaned);
    normalize_plain_text(&model_text)
}

/// Drops a parsed tree without recursing through its children.
///
/// `RcDom` owns children by `Rc`; dropping a very deep chain recursively would
/// overflow the stack. Draining each node's children first turns the drop into
/// a flat sequence.
fn drop_tree_iteratively(root: &Handle) {
    let mut nodes = vec![root.clone()];
    while let Some(node) = nodes.pop() {
        let mut children = node.children.borrow_mut();
        nodes.extend(children.drain(..));
    }
}

/// Tags whose text is code, CSS or fallback content, not reader content.
///
/// This mirrors the sanitizer's clean-content list so flattening a body before
/// sanitization cannot leak script or style text into the plain-text copy.
fn is_discarded_text_tag(tag: &str) -> bool {
    matches!(
        tag,
        "applet"
            | "audio"
            | "canvas"
            | "embed"
            | "frame"
            | "frameset"
            | "head"
            | "iframe"
            | "math"
            | "noframes"
            | "noscript"
            | "object"
            | "script"
            | "source"
            | "style"
            | "svg"
            | "template"
            | "title"
            | "track"
            | "video"
            | "xml"
    )
}

/// Extracts plain text from an over-limit body without building a DOM.
///
/// The normal path parses sanitized HTML with `html5ever`, which is fine within
/// the limits. A hostile shape that is already past those limits must not be
/// parsed just to keep its text, so this scan is linear, iterative and bounded
/// by the input length alone. It skips the same code/CSS/fallback tags as the
/// renderer, then applies the same cleanup and normalisation.
pub(crate) fn html_to_plain_text_linear(html: &str) -> String {
    let bytes = html.as_bytes();
    let length = bytes.len();
    let mut out = String::with_capacity(html.len().min(16 * 1024));
    let mut index = 0;

    while index < length {
        let Some(open) = find_byte(bytes, b'<', index) else {
            decode_entities_into(&html[index..], &mut out);
            break;
        };
        if open > index {
            decode_entities_into(&html[index..open], &mut out);
        }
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
            out.push('<');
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
        index = end + 1;

        let tag = std::str::from_utf8(name)
            .unwrap_or_default()
            .to_ascii_lowercase();

        if tag == "br" {
            out.push('\n');
            continue;
        }
        if !closing && tag == "li" {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str("\u{2022} ");
        }
        if is_block(&tag) {
            out.push('\n');
        }

        if !closing && is_discarded_text_tag(&tag) {
            index = find_tag_close(bytes, index, name).unwrap_or(length);
        }
    }

    let cleaned = strip_unsafe_format_chars(&out);
    let model_text = normalize_arabic_presentation_forms(&cleaned);
    normalize_plain_text(&model_text)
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

fn decode_entities_into(raw: &str, out: &mut String) {
    let mut index = 0;
    while let Some(offset) = raw[index..].find('&') {
        let amp = index + offset;
        out.push_str(&raw[index..amp]);

        let rest = &raw[amp..];
        let semicolon = rest
            .as_bytes()
            .iter()
            .take(12)
            .position(|byte| *byte == b';');
        if let Some(end) = semicolon
            && let Some(character) = decode_entity(&rest[1..end])
        {
            out.push(character);
            index = amp + end + 1;
            continue;
        }

        out.push('&');
        index = amp + 1;
    }
    out.push_str(&raw[index..]);
}

fn decode_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => return Some('&'),
        "lt" => return Some('<'),
        "gt" => return Some('>'),
        "quot" => return Some('"'),
        "apos" | "#39" => return Some('\''),
        "nbsp" => return Some(' '),
        _ => {}
    }
    if let Some(hex) = entity
        .strip_prefix("#x")
        .or_else(|| entity.strip_prefix("#X"))
    {
        return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
    }
    if let Some(decimal) = entity.strip_prefix('#') {
        return decimal.parse::<u32>().ok().and_then(char::from_u32);
    }
    None
}

fn render(root: &Handle, out: &mut String) {
    enum Frame {
        Enter(Handle),
        Exit { node: Handle, start: usize },
    }

    let mut stack = vec![Frame::Enter(root.clone())];

    while let Some(frame) = stack.pop() {
        match frame {
            Frame::Enter(node) => match &node.data {
                NodeData::Text { contents } => out.push_str(&contents.borrow()),
                NodeData::Element { name, .. } => {
                    let tag: &str = name.local.as_ref();

                    if is_discarded_text_tag(tag) {
                        continue;
                    }

                    if tag == "br" {
                        out.push('\n');
                        continue;
                    }

                    let is_list_item = tag == "li";
                    let is_row = tag == "tr";
                    let is_cell = tag == "td" || tag == "th";
                    let is_block = is_block(tag) || is_row;

                    if is_list_item {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                        out.push_str("\u{2022} ");
                    } else if is_row || is_block {
                        out.push('\n');
                    } else if is_cell && !out.is_empty() && !out.ends_with('\n') {
                        out.push_str(" | ");
                    }

                    let start = out.len();
                    stack.push(Frame::Exit {
                        node: node.clone(),
                        start,
                    });
                    let children = node.children.borrow();
                    for child in children.iter().rev() {
                        stack.push(Frame::Enter(child.clone()));
                    }
                }
                _ => {
                    let children = node.children.borrow();
                    for child in children.iter().rev() {
                        stack.push(Frame::Enter(child.clone()));
                    }
                }
            },
            Frame::Exit { node, start } => {
                if let NodeData::Element { name, attrs, .. } = &node.data {
                    let tag: &str = name.local.as_ref();

                    if tag == "a" {
                        append_link_target(attrs, out, start);
                    }

                    if is_block(tag) || tag == "tr" {
                        out.push('\n');
                    }
                }
            }
        }
    }
}

fn append_link_target(attrs: &RefCell<Vec<html5ever::Attribute>>, out: &mut String, start: usize) {
    let href = match attrs.borrow().iter().find(|attribute| {
        let local: &str = attribute.name.local.as_ref();
        local == "href"
    }) {
        Some(attribute) => attribute.value.to_string(),
        None => return,
    };

    if href.is_empty() {
        return;
    }

    // Keep the plain-text link target from visually breaking out of the
    // `<...>` delimiter when the URL contains angle brackets.
    let href = href.replace('<', "%3C").replace('>', "%3E");

    let link_text = out[start..].trim();
    if link_text.is_empty() || link_text == href || link_text.contains(&href) {
        return;
    }

    out.push_str(" <");
    out.push_str(&href);
    out.push('>');
}

fn is_block(tag: &str) -> bool {
    matches!(
        tag,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "caption"
            | "center"
            | "dd"
            | "div"
            | "dl"
            | "dt"
            | "figcaption"
            | "figure"
            | "footer"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "table"
            | "tbody"
            | "tfoot"
            | "thead"
            | "ul"
    )
}

/// Collapses whitespace while preserving up to one blank line between blocks.
///
/// ZWNJ, ZWJ, LRM, RLM, and bidi isolates are not Unicode whitespace, so they
/// survive this pass.
pub(crate) fn normalize_plain_text(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(normalized.len());
    let mut pending_space = false;
    let mut pending_newlines = 0usize;

    for ch in normalized.chars() {
        match ch {
            '\n' => {
                pending_space = false;
                pending_newlines = (pending_newlines + 1).min(2);
            }
            c if c.is_whitespace() => {
                if pending_newlines == 0 {
                    pending_space = true;
                }
            }
            c => {
                if pending_newlines > 0 {
                    if !out.is_empty() {
                        out.push_str(if pending_newlines == 1 { "\n" } else { "\n\n" });
                    }
                    pending_newlines = 0;
                } else if pending_space && !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
                pending_space = false;
                out.push(c);
            }
        }
    }

    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_whitespace_but_keeps_a_blank_line() {
        assert_eq!(normalize_plain_text(" a \n b \n\n\n c "), "a\nb\n\nc");
        assert_eq!(normalize_plain_text("\r\na\r\nb\r\n"), "a\nb");
    }

    #[test]
    fn keeps_directional_marks() {
        let text = "سلام\u{200C}دنیا \u{200F}abc\u{2066}1\u{2069}";
        assert_eq!(normalize_plain_text(text), text);
    }

    #[test]
    fn renders_blocks_breaks_and_cells() {
        let text = html_to_plain_text(
            "<p>one</p><p>two<br>three</p>\
             <table><tr><td>a</td><td>b</td></tr></table>",
        );
        assert_eq!(text, "one\n\ntwo\nthree\n\na | b");
    }

    #[test]
    fn flattening_does_not_leak_script_or_style_text() {
        let text = html_to_plain_text(
            "<p>keep</p><script>alert('secret')</script>\
             <style>body{background:url(x)}</style><title>hidden</title>",
        );
        assert_eq!(text, "keep");
    }
}
