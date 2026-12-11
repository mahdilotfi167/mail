//! Deterministic splitting of a mail body into the unique part and the quoted
//! history below it.
//!
//! The splitter runs on the **raw** HTML, before sanitization, because the
//! markers that identify a quote (`id="divRplyFwdMsg"`, `class="gmail_quote"`,
//! `type="cite"`) are stripped by the sanitizer. It only splits at a marker
//! when there is real content before it. When no marker is found the caller
//! keeps the full body, so a mis-split can never hide the only content.

use std::collections::HashSet;
use std::io;

use html5ever::parse_document;
use html5ever::serialize::{SerializeOpts, Serializer, TraversalScope, serialize};
use html5ever::tendril::TendrilSink;
use markup5ever_rcdom::{Handle, NodeData, RcDom};

use crate::text::html_to_plain_text;

/// Structured headers parsed out of a quoted header block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuotedHeaders {
    /// Display value of the `From` line.
    pub from: Option<String>,
    /// Display value of the `Sent`/`Date` line.
    pub sent: Option<String>,
    /// Recipients from the `To` line.
    pub to: Vec<String>,
    /// Recipients from the `Cc` line.
    pub cc: Vec<String>,
    /// Subject from the `Subject` line.
    pub subject: Option<String>,
}

impl QuotedHeaders {
    /// Whether any header was found.
    pub fn is_empty(&self) -> bool {
        self.from.is_none()
            && self.sent.is_none()
            && self.to.is_empty()
            && self.cc.is_empty()
            && self.subject.is_none()
    }
}

/// One quoted history block, before sanitization.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuotedPart {
    /// Raw HTML of the quoted block.
    pub html: String,
    /// Headers parsed from the block.
    pub headers: QuotedHeaders,
}

/// The result of the deterministic split.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeuristicSplit {
    /// Raw HTML before the first quote marker.
    pub unique_html: String,
    /// Raw HTML of the quoted history, newest first.
    pub quoted: Vec<QuotedPart>,
}

/// Where the unique part came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SplitKind {
    /// Exchange's `item:UniqueBody` matched the heuristic boundary.
    Server,
    /// A quote marker was found in the HTML.
    Heuristic,
    /// No boundary was found; the full body is shown.
    #[default]
    None,
}

impl SplitKind {
    /// Stable label for the UI contract.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Heuristic => "heuristic",
            Self::None => "none",
        }
    }
}

/// Finds a quote boundary in raw HTML.
pub fn split_quoted_html(input: &str) -> Option<HeuristicSplit> {
    if crate::dom::is_over_limit(input) {
        return None;
    }

    let mut bytes = input.as_bytes();
    let dom = parse_document(RcDom::default(), Default::default())
        .from_utf8()
        .read_from(&mut bytes)
        .ok()?;
    let body = find_body(&dom.document)?;

    // The marker must not be the first thing in the message. A forward with a
    // header block at the top is content, not quoted history. When the first
    // candidate has nothing before it (OWA wraps the new reply text in its own
    // `divRplyFwdMsg`), the next candidate with real content before it wins.
    let marker = pick_marker(&body)?;

    let mut unique = Vec::new();
    let mut quoted = Vec::new();
    if !split_children(&body, &marker, &mut unique, &mut quoted) {
        return None;
    }

    let unique_html = string_from(unique);
    let quoted_html = string_from(quoted);
    if unique_html.trim().is_empty() || quoted_html.trim().is_empty() {
        return None;
    }

    // A quote that is just a separator with no content is not history.
    let quoted_text = html_to_plain_text(&quoted_html);
    if !has_letters(&quoted_text) {
        return None;
    }

    Some(HeuristicSplit {
        unique_html,
        quoted: nested_parts(quoted_html, 0),
    })
}

fn nested_parts(html: String, depth: usize) -> Vec<QuotedPart> {
    if depth >= 8 || html.trim().is_empty() {
        return Vec::new();
    }

    let mut bytes = html.as_bytes();
    let Ok(dom) = parse_document(RcDom::default(), Default::default())
        .from_utf8()
        .read_from(&mut bytes)
    else {
        return Vec::new();
    };
    let Some(body) = find_body(&dom.document) else {
        return Vec::new();
    };

    let ranked = ranked_markers(&body);
    let marker = match ranked.first() {
        Some(first) if text_before(&body, first).trim().is_empty() => next_chain_marker(&body),
        Some(first) => Some(first.clone()),
        None => None,
    };

    let Some(marker) = marker else {
        let text = html_to_plain_text(&html);
        return vec![QuotedPart {
            html,
            headers: parse_headers(&text),
        }];
    };

    let mut unique = Vec::new();
    let mut quoted = Vec::new();
    if !split_children(&body, &marker, &mut unique, &mut quoted) {
        let text = html_to_plain_text(&html);
        return vec![QuotedPart {
            html,
            headers: parse_headers(&text),
        }];
    }
    let part_html = string_from(unique);
    let deeper_html = string_from(quoted);
    if part_html.trim().is_empty() {
        return nested_parts(deeper_html, depth + 1);
    }
    let headers = parse_headers(&html_to_plain_text(&part_html));
    let mut parts = vec![QuotedPart {
        html: part_html,
        headers,
    }];
    parts.extend(nested_parts(deeper_html, depth + 1));
    parts
}

// ---------------------------------------------------------------------------
// Marker detection
// ---------------------------------------------------------------------------

/// Marker strength: higher wins when several candidates exist.
const STRENGTH_STRUCTURAL: u8 = 4;
const STRENGTH_PROVIDER: u8 = 3;
const STRENGTH_TEXT: u8 = 2;
const STRENGTH_HEADERS: u8 = 1;

fn find_markers(root: &Handle) -> Vec<(u8, Handle)> {
    let mut found: Vec<(u8, Handle)> = Vec::new();
    let mut stack = vec![root.clone()];

    while let Some(node) = stack.pop() {
        if let NodeData::Element { name, attrs, .. } = &node.data {
            let tag: &str = name.local.as_ref();
            let attrs = attrs.borrow();

            if tag == "hr" && followed_by_headers(&node) {
                consider(&mut found, STRENGTH_STRUCTURAL, &node);
            }

            let id = attr(&attrs, "id").unwrap_or_default();
            let class = attr(&attrs, "class").unwrap_or_default();
            let marker_id =
                id.eq_ignore_ascii_case("divRplyFwdMsg") || id.eq_ignore_ascii_case("appendonsend");
            let marker_class = class
                .split_whitespace()
                .any(|name| matches!(name, "gmail_quote" | "gmail_attr" | "moz-cite-prefix"));
            if marker_id || marker_class {
                // A Gmail-style quote followed by more of the user's text is
                // an inline reply. Leave it alone so no answer is hidden
                // inside "earlier messages".
                let interleaved = !marker_id && has_following_reply_text(&node);
                if !interleaved {
                    // OWA also reuses `divRplyFwdMsg` for blocks of the new
                    // reply, so only one that holds a header block is a
                    // strong boundary.
                    let strength = if id.eq_ignore_ascii_case("divRplyFwdMsg")
                        && !starts_with_header_block(&html_to_plain_text(&serialize_node(&node)))
                    {
                        STRENGTH_HEADERS
                    } else {
                        STRENGTH_STRUCTURAL
                    };
                    consider(&mut found, strength, &node);
                }
            }
            if tag == "blockquote" && !has_following_reply_text(&node) {
                consider(&mut found, STRENGTH_PROVIDER, &node);
            }
        }

        if let Some(text) = text_of(&node) {
            if text_marker_strength(&text).is_some() {
                // Climb to the nearest block so the whole quoted block moves.
                let block = nearest_block(&node).unwrap_or_else(|| node.clone());
                consider(&mut found, STRENGTH_TEXT, &block);
            }
        }

        // Header blocks are only worth a full text render when the element's
        // first line already looks like a label. This keeps large newsletters
        // from turning the splitter into an O(n²) walk.
        if let NodeData::Element { name, .. } = &node.data {
            let tag: &str = name.local.as_ref();
            let blockish = matches!(
                tag,
                "div" | "p" | "section" | "article" | "blockquote" | "td" | "table" | "span"
            );
            if blockish
                && first_text_preview(&node).is_some_and(|preview| starts_like_a_label(&preview))
            {
                let text = html_to_plain_text(&serialize_node(&node));
                if starts_with_header_block(&text) {
                    consider(&mut found, STRENGTH_HEADERS, &node);
                }
            }
        }

        let children = node.children.borrow();
        for child in children.iter().rev() {
            stack.push(child.clone());
        }
    }

    found
}

fn consider(found: &mut Vec<(u8, Handle)>, strength: u8, node: &Handle) {
    if !found
        .iter()
        .any(|(_, seen)| std::rc::Rc::ptr_eq(seen, node))
    {
        found.push((strength, node.clone()));
    }
}

/// How many candidates are tried before giving up.
const MAX_MARKER_TRIES: usize = 12;

/// Candidates ordered strongest first; equal strengths keep document order.
fn ranked_markers(body: &Handle) -> Vec<Handle> {
    let mut candidates = find_markers(body);
    candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.0));
    candidates
        .into_iter()
        .take(MAX_MARKER_TRIES)
        .map(|(_, node)| node)
        .collect()
}

/// The strongest marker that has real text before it.
///
/// A candidate with nothing before it is skipped, and so is everything inside
/// it: that block is a leading header (a forward, or OWA's block for the new
/// reply), not a boundary.
fn pick_marker(body: &Handle) -> Option<Handle> {
    let mut skipped: Vec<Handle> = Vec::new();
    for node in ranked_markers(body) {
        if skipped.iter().any(|outer| subtree_contains(outer, &node)) {
            continue;
        }
        if text_before(body, &node).trim().is_empty() {
            skipped.push(node);
            continue;
        }
        return Some(node);
    }
    None
}

/// Where a quoted block that starts with its own header splits into the next
/// message of the chain: a later marker that comes after the first message's
/// own header block, so a separator line is never split from its headers.
fn next_chain_marker(body: &Handle) -> Option<Handle> {
    let ranked = ranked_markers(body);
    let first = ranked.first()?.clone();
    ranked.into_iter().skip(1).find(|node| {
        !subtree_contains(&first, node)
            && !subtree_contains(node, &first)
            && contains_header_block(&text_before(body, node))
    })
}

fn has_following_reply_text(node: &Handle) -> bool {
    let Some(parent) = parent_of(node) else {
        return false;
    };
    let siblings = parent.children.borrow();
    let Some(index) = siblings
        .iter()
        .position(|child| std::rc::Rc::ptr_eq(child, node))
    else {
        return false;
    };
    siblings.iter().skip(index + 1).any(|sibling| {
        let text = html_to_plain_text(&serialize_node(sibling));
        has_letters(&text) && !text.trim().is_empty()
    })
}

fn text_marker_strength(text: &str) -> Option<u8> {
    for line in text.lines().take(40) {
        let line = line.trim();
        let lower = line.to_ascii_lowercase();
        if lower == "-----original message-----"
            || lower == "----- forwarded message -----"
            || lower == "---------- forwarded message ----------"
            || line.chars().filter(|c| *c == '_').count() > 20
        {
            return Some(STRENGTH_TEXT);
        }
        if (lower.starts_with("on ") && lower.ends_with("wrote:"))
            || line.contains(" نوشت:")
            || line.contains(" نوشت :")
        {
            return Some(STRENGTH_TEXT);
        }
    }
    None
}

fn followed_by_headers(node: &Handle) -> bool {
    let Some(parent) = parent_of(node) else {
        return false;
    };
    let siblings = parent.children.borrow();
    let Some(index) = siblings
        .iter()
        .position(|child| std::rc::Rc::ptr_eq(child, node))
    else {
        return false;
    };
    for sibling in siblings.iter().skip(index + 1).take(3) {
        let text = html_to_plain_text(&serialize_node(sibling));
        if starts_with_header_block(&text) {
            return true;
        }
    }
    false
}

fn parent_of(node: &Handle) -> Option<Handle> {
    let weak = node.parent.take();
    node.parent.set(weak.clone());
    weak.and_then(|weak| weak.upgrade())
}

fn nearest_block(node: &Handle) -> Option<Handle> {
    let mut current = parent_of(node);
    while let Some(parent) = current {
        if let NodeData::Element { name, .. } = &parent.data {
            let tag: &str = name.local.as_ref();
            if matches!(
                tag,
                "div" | "p" | "section" | "article" | "blockquote" | "td" | "li" | "body"
            ) {
                return Some(parent.clone());
            }
        }
        current = parent_of(&parent);
    }
    None
}

fn first_text_preview(node: &Handle) -> Option<String> {
    let mut stack = vec![node.clone()];
    while let Some(node) = stack.pop() {
        if let NodeData::Text { contents } = &node.data {
            let text = contents.borrow();
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.chars().take(300).collect());
            }
        }
        let children = node.children.borrow();
        for child in children.iter().rev() {
            stack.push(child.clone());
        }
    }
    None
}

fn starts_like_a_label(text: &str) -> bool {
    let Some(first) = text.lines().find(|line| !line.trim().is_empty()) else {
        return false;
    };
    let Some((label, _)) = first.split_once(':') else {
        return false;
    };
    normalize_label(label).is_some()
}

fn text_of(node: &Handle) -> Option<String> {
    match &node.data {
        NodeData::Text { contents } => Some(contents.borrow().to_string()),
        _ => None,
    }
}

fn has_letters(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
}

fn text_before(root: &Handle, marker: &Handle) -> String {
    // Serialize the part before the marker by running the splitter into
    // throwaway buffers. Anything the marker contributes is ignored.
    let mut unique = Vec::new();
    let mut quoted = Vec::new();
    let _ = split_children(root, marker, &mut unique, &mut quoted);
    html_to_plain_text(&string_from(unique))
}

/// Pointer identity of a DOM node, for ancestor membership tests.
fn node_ptr(node: &Handle) -> usize {
    std::rc::Rc::as_ptr(node) as usize
}

/// The marker and every element above it, up to the document root.
///
/// Building this once turns "is this child on the path to the marker?" from a
/// whole-subtree walk into a hash lookup. The old per-level `subtree_contains`
/// made splitting cost depth times body size.
fn ancestors_of(marker: &Handle) -> HashSet<usize> {
    let mut ancestors = HashSet::new();
    let mut current = Some(marker.clone());
    while let Some(node) = current {
        if !ancestors.insert(node_ptr(&node)) {
            break;
        }
        current = parent_of(&node);
    }
    ancestors
}

/// Splits the children of `root` at `marker`, without emitting the root tag.
fn split_children(
    root: &Handle,
    marker: &Handle,
    unique: &mut Vec<u8>,
    quoted: &mut Vec<u8>,
) -> bool {
    let ancestors = ancestors_of(marker);
    let children = root.children.borrow();
    for (index, child) in children.iter().enumerate() {
        if !ancestors.contains(&node_ptr(child)) {
            serialize_into(unique, child);
            continue;
        }
        let split = if std::rc::Rc::ptr_eq(child, marker) {
            serialize_into(quoted, child);
            true
        } else {
            split_node(child, marker, &ancestors, unique, quoted)
        };
        if !split {
            serialize_into(unique, child);
            continue;
        }
        for sibling in children.iter().skip(index + 1) {
            serialize_into(quoted, sibling);
        }
        return true;
    }
    false
}

/// A forward whose own header block opens the message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForwardedStrip {
    /// Headers parsed from the first leading block.
    pub headers: QuotedHeaders,
    /// Further header blocks that directly followed it with no text between.
    /// They are older messages of the chain whose text is not in this body.
    pub more: Vec<QuotedHeaders>,
    /// Raw HTML without those blocks, their separator lines and leading
    /// blanks. It can be empty: a forward with nothing written in it.
    pub html: String,
}

/// How many leading header blocks are removed from one message.
const MAX_LEADING_BLOCKS: usize = 8;

/// How many header-block candidates are inspected.
const MAX_STRIP_CANDIDATES: usize = 24;

/// Removes the header blocks that open a forwarded message, so the reader can
/// show them as UI. Only a block with nothing before it qualifies, which
/// leaves replies and the quoted history alone. `None` when the message does
/// not open with a header block.
pub fn strip_leading_header(input: &str) -> Option<ForwardedStrip> {
    if crate::dom::is_over_limit(input) {
        return None;
    }

    let (first, mut html) = strip_one_leading_header(input)?;
    let mut more = Vec::new();
    while more.len() + 1 < MAX_LEADING_BLOCKS {
        let Some((headers, rest)) = strip_one_leading_header(&html) else {
            break;
        };
        more.push(headers);
        html = rest;
    }
    Some(ForwardedStrip {
        headers: first,
        more,
        html,
    })
}

fn strip_one_leading_header(input: &str) -> Option<(QuotedHeaders, String)> {
    let mut bytes = input.as_bytes();
    let dom = parse_document(RcDom::default(), Default::default())
        .from_utf8()
        .read_from(&mut bytes)
        .ok()?;
    let body = find_body(&dom.document)?;

    // Wrapper elements report the same leading header as their own because
    // their first text is inside it. When the nesting is deep, those wrappers
    // can fill `MAX_STRIP_CANDIDATES` and hide the real header block, so skip
    // every candidate that already contains another candidate.
    let found = find_markers(&body);
    let mut wrappers: HashSet<usize> = HashSet::new();
    for (_, node) in &found {
        let mut current = parent_of(node);
        while let Some(parent) = current {
            if !wrappers.insert(node_ptr(&parent)) {
                break;
            }
            current = parent_of(&parent);
        }
    }

    let mut candidates: Vec<Handle> = Vec::new();
    let mut inspected = 0usize;
    for (_, node) in found {
        if wrappers.contains(&node_ptr(&node)) {
            continue;
        }
        inspected += 1;
        if inspected > MAX_STRIP_CANDIDATES {
            break;
        }
        if !matches!(node.data, NodeData::Element { .. }) {
            continue;
        }
        if text_before(&body, &node).trim().is_empty() {
            let is_rule =
                matches!(&node.data, NodeData::Element { name, .. } if &*name.local == "hr");
            if is_rule {
                // Outlook sometimes puts the header lines in a bare `<font>`
                // right after the rule, so the block is the next sibling.
                if let Some(next) = following_header_sibling(&node)
                    && !wrappers.contains(&node_ptr(&next))
                {
                    candidates.push(next);
                }
                continue;
            }
            let text = html_to_plain_text(&serialize_node(&node));
            if starts_with_header_block(&without_leading_separators(&text)) {
                candidates.push(node);
            }
        }
    }
    // The innermost block is the header itself; its wrappers also match.
    let target = candidates
        .iter()
        .find(|node| {
            !candidates
                .iter()
                .any(|other| !std::rc::Rc::ptr_eq(other, node) && subtree_contains(node, other))
        })?
        .clone();

    let headers = parse_headers(&html_to_plain_text(&serialize_node(&target)));
    if headers.is_empty() {
        return None;
    }
    let target = widest_wrapper(&body, target);

    remove_with_separator(&target)?;
    trim_leading_blank(&body);

    let mut out = Vec::new();
    for child in body.children.borrow().iter() {
        serialize_into(&mut out, child);
    }
    let html = string_from(out);
    // The rest can be empty. A forward with nothing written in it is still a
    // forward, and its header belongs in the UI, not in the content.
    let html = if has_letters(&html_to_plain_text(&html))
        || body.children.borrow().iter().any(|child| !is_blank(child))
    {
        html
    } else {
        String::new()
    };
    Some((headers, html))
}

/// Climbs from the header lines to the outermost element that holds nothing
/// else, so no empty wrapper is left behind.
fn widest_wrapper(body: &Handle, node: Handle) -> Handle {
    let mut current = node;
    loop {
        let Some(parent) = parent_of(&current) else {
            break;
        };
        if std::rc::Rc::ptr_eq(&parent, body) {
            break;
        }
        let only_content = parent
            .children
            .borrow()
            .iter()
            .all(|child| std::rc::Rc::ptr_eq(child, &current) || is_blank(child));
        if !only_content {
            break;
        }
        current = parent;
    }
    current
}

/// The first of the next few siblings that opens a header block.
fn following_header_sibling(node: &Handle) -> Option<Handle> {
    let parent = parent_of(node)?;
    let siblings = parent.children.borrow();
    let index = siblings
        .iter()
        .position(|child| std::rc::Rc::ptr_eq(child, node))?;
    siblings
        .iter()
        .skip(index + 1)
        .take(3)
        .find(|sibling| {
            matches!(sibling.data, NodeData::Element { .. })
                && starts_with_header_block(&html_to_plain_text(&serialize_node(sibling)))
        })
        .cloned()
}

/// Drops separator lines such as `________` or `-----Original Message-----`
/// that some clients put in the same block, just above the header lines.
fn without_leading_separators(text: &str) -> String {
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.peek() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        let is_rule = !trimmed.is_empty()
            && trimmed
                .chars()
                .all(|c| matches!(c, '_' | '-' | '=' | '*' | '\u{2014}' | ' '));
        let is_label = lower.contains("original message") || lower.contains("forwarded message");
        if trimmed.is_empty() || is_rule || is_label {
            lines.next();
        } else {
            break;
        }
    }
    lines.collect::<Vec<_>>().join("\n")
}

/// Removes `node` and the `<hr>` separators directly before it.
fn remove_with_separator(node: &Handle) -> Option<()> {
    let parent = parent_of(node)?;
    let mut children = parent.children.borrow_mut();
    let mut index = children
        .iter()
        .position(|child| std::rc::Rc::ptr_eq(child, node))?;
    children.remove(index);
    while index > 0 {
        let previous = children[index - 1].clone();
        let is_hr =
            matches!(&previous.data, NodeData::Element { name, .. } if &*name.local == "hr");
        let is_space = matches!(&previous.data, NodeData::Text { contents } if contents.borrow().trim().is_empty());
        if is_hr || is_space {
            children.remove(index - 1);
            index -= 1;
        } else {
            break;
        }
    }
    Some(())
}

/// Whether a node renders nothing.
///
/// Stays recursive because the public split entries reject bodies deeper than
/// [`crate::MAX_HTML_DEPTH`] first, so the depth is bounded to 128.
fn is_blank(node: &Handle) -> bool {
    match &node.data {
        NodeData::Text { contents } => contents.borrow().trim().is_empty(),
        NodeData::Element { name, .. } => {
            let tag: &str = name.local.as_ref();
            if matches!(tag, "style" | "head" | "script" | "title" | "meta" | "link") {
                return true;
            }
            if matches!(
                tag,
                "img" | "table" | "hr" | "svg" | "video" | "iframe" | "object" | "embed" | "input"
            ) {
                return false;
            }
            node.children.borrow().iter().all(is_blank)
        }
        _ => true,
    }
}

/// Drops empty paragraphs, line breaks and wrappers from the start.
fn trim_leading_blank(node: &Handle) {
    loop {
        let first = node.children.borrow().first().cloned();
        let Some(first) = first else { break };
        if is_blank(&first) {
            node.children.borrow_mut().remove(0);
            continue;
        }
        if let NodeData::Element { name, .. } = &first.data
            && matches!(
                &*name.local,
                "div" | "p" | "span" | "font" | "section" | "center"
            )
        {
            trim_leading_blank(&first);
        }
        break;
    }
}

// ---------------------------------------------------------------------------
// Header parsing
// ---------------------------------------------------------------------------

/// Whether the text starts with at least three consecutive labelled lines.
pub(crate) fn starts_with_header_block(text: &str) -> bool {
    let mut consecutive = 0;
    for line in text.lines().take(30) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if header_label(trimmed).is_some() {
            consecutive += 1;
            if consecutive >= 3 {
                return true;
            }
        } else {
            break;
        }
    }
    false
}

/// Whether the text has a header block of at least three labelled lines
/// anywhere in it.
pub(crate) fn contains_header_block(text: &str) -> bool {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let mut run = 0;
    for line in lines {
        if header_label(line).is_some() {
            run += 1;
            if run >= 3 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

/// Parses the headers out of the first header block in the text.
pub(crate) fn parse_headers_from_remainder(text: &str) -> QuotedHeaders {
    let mut lines = text.lines().skip_while(|line| {
        let line = line.trim();
        line.is_empty() || header_label(line).is_none()
    });
    let block: Vec<&str> = lines.by_ref().take(40).collect();
    parse_headers(&block.join("\n"))
}

fn header_label(line: &str) -> Option<(HeaderKey, &str)> {
    let (label, value) = line.split_once(':')?;
    let key = normalize_label(label)?;
    Some((key, value.trim()))
}

/// Parses the first structured header block out of quoted text.
pub(crate) fn parse_headers(text: &str) -> QuotedHeaders {
    let mut headers = QuotedHeaders::default();
    let mut started = false;

    for line in text.lines().take(40) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let Some((key, value)) = header_label(trimmed) else {
            if started {
                break;
            }
            continue;
        };
        started = true;

        match key {
            HeaderKey::From => headers.from = non_empty(value).map(str::to_owned),
            HeaderKey::Sent => headers.sent = non_empty(value).map(str::to_owned),
            HeaderKey::To => headers.to = split_people(value),
            HeaderKey::Cc => headers.cc = split_people(value),
            HeaderKey::Subject => headers.subject = non_empty(value).map(str::to_owned),
            HeaderKey::Other => {}
        }
    }

    headers
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HeaderKey {
    From,
    Sent,
    To,
    Cc,
    Subject,
    Other,
}

fn normalize_label(label: &str) -> Option<HeaderKey> {
    let label = label
        .trim()
        .trim_end_matches(':')
        .to_ascii_lowercase()
        .replace('ي', "ی")
        .replace('ك', "ک");
    let compact = label.split_whitespace().collect::<Vec<_>>().join(" ");
    let key = match compact.as_str() {
        "from" | "از" | "فرستنده" => HeaderKey::From,
        "sent" | "date" | "ارسال شده" | "ارسال‌شده" | "تاریخ" => {
            HeaderKey::Sent
        }
        "to" | "به" | "گیرنده" => HeaderKey::To,
        "cc" | "رونوشت" | "رونوشت رونوشت" => HeaderKey::Cc,
        "bcc" | "رونوشت مخفی" => HeaderKey::Other,
        "subject" | "موضوع" => HeaderKey::Subject,
        "reply-to" | "پاسخ به" => HeaderKey::Other,
        "importance" | "اهمیت" => HeaderKey::Other,
        _ => return None,
    };
    Some(key)
}

fn split_people(value: &str) -> Vec<String> {
    let mut people = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;

    for character in value.chars() {
        match character {
            '"' | '\'' => {
                if quote == Some(character) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(character);
                }
                current.push(character);
            }
            '<' if quote.is_none() => {
                depth += 1;
                current.push(character);
            }
            '>' if quote.is_none() => {
                depth -= 1;
                current.push(character);
            }
            ';' | ',' if quote.is_none() && depth <= 0 => {
                push_person(&mut people, &mut current);
            }
            _ => current.push(character),
        }
    }
    push_person(&mut people, &mut current);
    people
}

fn push_person(people: &mut Vec<String>, current: &mut String) {
    let value = current.trim();
    if !value.is_empty() {
        people.push(value.to_owned());
    }
    current.clear();
}

fn non_empty(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty()).then_some(value)
}

fn attr(attrs: &[html5ever::Attribute], name: &str) -> Option<String> {
    attrs
        .iter()
        .find(|attribute| {
            let local: &str = attribute.name.local.as_ref();
            local == name
        })
        .map(|attribute| attribute.value.to_string())
}

// ---------------------------------------------------------------------------
// DOM splitting and serialization
// ---------------------------------------------------------------------------

fn find_body(node: &Handle) -> Option<Handle> {
    let mut stack = vec![node.clone()];
    while let Some(node) = stack.pop() {
        if let NodeData::Element { name, .. } = &node.data {
            let local: &str = name.local.as_ref();
            if local == "body" {
                return Some(node.clone());
            }
        }
        let children = node.children.borrow();
        for child in children.iter().rev() {
            stack.push(child.clone());
        }
    }
    None
}

fn subtree_contains(node: &Handle, marker: &Handle) -> bool {
    if std::rc::Rc::ptr_eq(node, marker) {
        return true;
    }
    let mut stack = vec![node.clone()];
    while let Some(node) = stack.pop() {
        if std::rc::Rc::ptr_eq(&node, marker) {
            return true;
        }
        let children = node.children.borrow();
        for child in children.iter() {
            stack.push(child.clone());
        }
    }
    false
}

/// Splits `node` at `marker`, writing the before-content to `unique` and the
/// marker plus everything after to `quoted`. Returns true when the split ran.
///
/// This stays recursive on purpose: both public entry points reject bodies
/// deeper than [`crate::MAX_HTML_DEPTH`] before calling it, so the call depth is
/// bounded to 128 and an explicit stack would only add complexity. Ancestor
/// membership comes from `ancestors`, so each level does a hash lookup instead
/// of walking the subtree again.
fn split_node(
    node: &Handle,
    marker: &Handle,
    ancestors: &HashSet<usize>,
    unique: &mut Vec<u8>,
    quoted: &mut Vec<u8>,
) -> bool {
    if std::rc::Rc::ptr_eq(node, marker) {
        serialize_into(quoted, node);
        return true;
    }

    if let NodeData::Element { name, .. } = &node.data {
        if !ancestors.contains(&node_ptr(node)) {
            serialize_into(unique, node);
            return false;
        }

        // The marker is inside this element. Keep the element open on both
        // sides so each fragment stays well-formed.
        if write_start_tag(unique, name.clone(), &node_attrs(node)).is_err()
            || write_start_tag(quoted, name.clone(), &node_attrs(node)).is_err()
        {
            return false;
        }

        let mut split = false;
        let children = node.children.borrow();
        for child in children.iter() {
            if split {
                serialize_into(quoted, child);
            } else if ancestors.contains(&node_ptr(child)) {
                if !split_node(child, marker, ancestors, unique, quoted) {
                    serialize_into(unique, child);
                } else {
                    split = true;
                }
            } else {
                serialize_into(unique, child);
            }
        }
        let _ = write_end_tag(unique, name.clone());
        let _ = write_end_tag(quoted, name.clone());
        split
    } else {
        serialize_into(unique, node);
        false
    }
}

fn node_attrs(node: &Handle) -> Vec<(html5ever::QualName, String)> {
    match &node.data {
        NodeData::Element { attrs, .. } => attrs
            .borrow()
            .iter()
            .map(|attribute| (attribute.name.clone(), attribute.value.to_string()))
            .collect(),
        _ => Vec::new(),
    }
}

fn write_start_tag(
    out: &mut Vec<u8>,
    name: html5ever::QualName,
    attrs: &[(html5ever::QualName, String)],
) -> io::Result<()> {
    struct StartTag {
        name: html5ever::QualName,
        attrs: Vec<(html5ever::QualName, String)>,
    }
    impl html5ever::serialize::Serialize for StartTag {
        fn serialize<S: Serializer>(
            &self,
            serializer: &mut S,
            _: TraversalScope,
        ) -> io::Result<()> {
            serializer.start_elem(
                self.name.clone(),
                self.attrs
                    .iter()
                    .map(|(name, value)| (name, value.as_str())),
            )
        }
    }
    serialize(
        out,
        &StartTag {
            name,
            attrs: attrs.to_vec(),
        },
        SerializeOpts::default(),
    )
}

fn write_end_tag(out: &mut Vec<u8>, name: html5ever::QualName) -> io::Result<()> {
    struct EndTag(html5ever::QualName);
    impl html5ever::serialize::Serialize for EndTag {
        fn serialize<S: Serializer>(
            &self,
            serializer: &mut S,
            _: TraversalScope,
        ) -> io::Result<()> {
            serializer.end_elem(self.0.clone())
        }
    }
    serialize(out, &EndTag(name), SerializeOpts::default())
}

fn serialize_into(out: &mut Vec<u8>, node: &Handle) {
    let serializable = markup5ever_rcdom::SerializableHandle::from(node.clone());
    let _ = serialize(
        out,
        &serializable,
        SerializeOpts {
            traversal_scope: TraversalScope::IncludeNode,
            ..SerializeOpts::default()
        },
    );
}

fn serialize_node(node: &Handle) -> String {
    let mut out = Vec::new();
    serialize_into(&mut out, node);
    string_from(out)
}

fn string_from(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_outlook_reply_chain() {
        let html = r#"
            <div dir="rtl">
              <p>پاسخ من به این پیام.</p>
              <div id="divRplyFwdMsg">
                <p><b>From:</b> Sara Ahmadi &lt;sara@example.test&gt;<br>
                <b>Sent:</b> Tuesday, December 8, 2026 9:10 AM<br>
                <b>To:</b> Mina Karimi<br>
                <b>Subject:</b> Release TRANSFERS</p>
              </div>
              <div><p>متن پیام قبلی.</p></div>
            </div>"#;
        let split = split_quoted_html(html).expect("split");
        assert!(split.unique_html.contains("پاسخ من"));
        assert!(!split.unique_html.contains("پیام قبلی"));
        assert_eq!(split.quoted.len(), 1);
        assert_eq!(
            split.quoted[0].headers.from.as_deref(),
            Some("Sara Ahmadi <sara@example.test>")
        );
        assert_eq!(
            split.quoted[0].headers.subject.as_deref(),
            Some("Release TRANSFERS")
        );
        assert!(split.quoted[0].html.contains("پیام قبلی"));
    }

    #[test]
    fn splits_gmail_quote() {
        let html = r#"<div>Here is my answer.
            <div class="gmail_quote">
              <div class="gmail_attr">On Tue, Dec 8, 2026 at 9:10 AM Sara &lt;sara@example.test&gt; wrote:</div>
              <blockquote class="gmail_quote">Previous text</blockquote>
            </div>
          </div>"#;
        let split = split_quoted_html(html).expect("split");
        assert!(split.unique_html.contains("Here is my answer"));
        assert!(!split.unique_html.contains("Previous text"));
        assert!(split.quoted[0].html.contains("Previous text"));
    }

    #[test]
    fn splits_outlook_hr_and_header_block() {
        let html = r#"<p>My reply.</p>
            <hr>
            <p>From: Sara &lt;sara@example.test&gt;<br>
            Sent: Tuesday<br>
            To: Mina<br>
            Subject: Budget</p>
            <p>History text.</p>"#;
        let split = split_quoted_html(html).expect("split");
        assert!(split.unique_html.contains("My reply"));
        assert!(!split.unique_html.contains("History text"));
        assert!(split.quoted[0].html.contains("History text"));
        assert_eq!(
            split.quoted[0].headers.from.as_deref(),
            Some("Sara <sara@example.test>")
        );
    }

    #[test]
    fn splits_original_message_text_marker() {
        let html = r#"<div><p>Answer.</p>
            <p>-----Original Message-----</p>
            <p>From: Sara<br>Sent: Tuesday<br>To: Mina<br>Subject: Budget</p>
            <p>Old text.</p></div>"#;
        let split = split_quoted_html(html).expect("split");
        assert!(split.unique_html.contains("Answer"));
        assert!(split.quoted[0].html.contains("Old text"));
    }

    #[test]
    fn does_not_split_a_forward() {
        let html = r#"<div><p>---------- Forwarded message ----------</p>
            <p>From: Sara &lt;sara@example.test&gt;</p>
            <p>Sent: Tuesday</p>
            <p>To: Mina</p>
            <p>Subject: News</p>
            <p>The forwarded body.</p></div>"#;
        assert!(split_quoted_html(html).is_none());
    }

    #[test]
    fn does_not_split_inline_answers() {
        let html = r#"<div><p>First answer.</p>
            <blockquote type="cite"><p>Question one?</p></blockquote>
            <p>Second answer.</p>
            <blockquote type="cite"><p>Question two?</p></blockquote></div>"#;
        let split = split_quoted_html(html).expect("split");
        // The split still happens, but the caller keeps the order: only content
        // after the marker moves into the quoted part.
        assert!(split.unique_html.contains("First answer"));
        assert!(split.unique_html.contains("Second answer"));
        assert!(split.quoted[0].html.contains("Question two"));
    }

    #[test]
    fn header_block_needs_three_lines_and_parses_names() {
        let text = "From: A <a@x>\nSent: Today\nTo: B <b@x>; C <c@x>\nSubject: Hi";
        assert!(starts_with_header_block(text));
        let headers = parse_headers(text);
        assert_eq!(headers.to, vec!["B <b@x>", "C <c@x>"]);

        assert!(!starts_with_header_block("From: A\nSubject: Hi\nbody"));
    }

    #[test]
    fn parses_persian_headers() {
        let text = "از: سارا احمدی\nارسال شده: سه‌شنبه\nبه: مینا کریمی\nموضوع: گزارش";
        assert!(starts_with_header_block(text));
        let headers = parse_headers(text);
        assert_eq!(headers.from.as_deref(), Some("سارا احمدی"));
        assert_eq!(headers.subject.as_deref(), Some("گزارش"));
    }

    #[test]
    fn ignores_a_body_without_markers() {
        assert!(split_quoted_html("<p>Just a message.</p>").is_none());
    }

    #[test]
    fn refuses_over_limit_input_before_parsing_the_split() {
        let depth = 5_000;
        let input = format!(
            "<html><body>{}<p>reply</p><hr><p>From: a<br>Sent: b<br>To: c<br>Subject: d</p>{}</body></html>",
            "<div>".repeat(depth),
            "</div>".repeat(depth)
        );
        assert!(split_quoted_html(&input).is_none());
        assert!(strip_leading_header(&input).is_none());
    }

    #[test]
    fn leading_header_behind_many_wrappers_keeps_the_body() {
        let depth = 40;
        let input = format!(
            "<html><body>{}<hr><div id=\"divRplyFwdMsg\"><p><b>From:</b> a<br><b>Sent:</b> b<br><b>To:</b> c<br><b>Subject:</b> d</p></div><p>forwarded body text</p>{}</body></html>",
            "<span>".repeat(depth),
            "</span>".repeat(depth)
        );

        let strip = strip_leading_header(&input).expect("leading header");
        assert_eq!(strip.headers.from.as_deref(), Some("a"));
        assert_eq!(strip.headers.subject.as_deref(), Some("d"));
        assert!(strip.html.contains("forwarded body text"));
        assert!(!strip.html.contains("From:"));
    }
}
