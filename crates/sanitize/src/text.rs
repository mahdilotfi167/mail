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
    let cleaned = strip_unsafe_format_chars(&out);
    let model_text = normalize_arabic_presentation_forms(&cleaned);
    normalize_plain_text(&model_text)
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
}
