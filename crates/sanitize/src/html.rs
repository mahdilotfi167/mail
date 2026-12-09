use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use ammonia::{Builder, UrlRelative};

use crate::SanitizedBody;
use crate::dom::document_direction;
use crate::format::strip_unsafe_format_chars;
use crate::text::html_to_plain_text;

/// Tags that can appear in a sanitized mail body.
///
/// This is deliberately a presentation subset. Active content, embedded media,
/// images, forms, and layout-breaking elements are omitted; `ammonia` strips
/// them while keeping their text where that is safe.
const ALLOWED_TAGS: &[&str] = &[
    "a",
    "abbr",
    "address",
    "article",
    "aside",
    "b",
    "bdi",
    "bdo",
    "blockquote",
    "br",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "dd",
    "del",
    "div",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "i",
    "ins",
    "kbd",
    "li",
    "main",
    "mark",
    "nav",
    "ol",
    "p",
    "pre",
    "q",
    "s",
    "samp",
    "section",
    "small",
    "span",
    "strike",
    "strong",
    "sub",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "time",
    "tr",
    "tt",
    "u",
    "ul",
    "var",
    "wbr",
];

/// Tags removed together with everything inside them.
///
/// Text inside these elements is either code/CSS or a fallback that should not
/// reach the reader or the model. The lists must stay disjoint from
/// [`ALLOWED_TAGS`], because `ammonia` panics if a tag is both allowed and
/// content-cleaned.
const CLEAN_CONTENT_TAGS: &[&str] = &[
    "applet", "audio", "canvas", "embed", "frame", "frameset", "head", "iframe", "math",
    "noframes", "noscript", "object", "picture", "script", "source", "style", "svg", "template",
    "title", "track", "video", "xml",
];

/// Builds the one policy used by every sanitize entry point.
fn build_builder() -> Builder<'static> {
    let mut builder = Builder::default();

    builder.tags(ALLOWED_TAGS.iter().copied().collect());
    builder.clean_content_tags(CLEAN_CONTENT_TAGS.iter().copied().collect());
    builder.generic_attributes(["dir", "lang", "title"].into_iter().collect());
    builder.tag_attributes(tag_attributes());
    builder.url_schemes(["http", "https", "mailto", "tel"].into_iter().collect());
    builder.url_relative(UrlRelative::Deny);
    builder.link_rel(Some("noopener noreferrer nofollow"));
    builder.attribute_filter(|element, attribute, value| {
        let cleaned = strip_unsafe_format_chars(value);

        // `dir` is the one attribute whose value changes how text is read. Drop
        // values a browser would ignore rather than passing them through.
        if attribute == "dir" {
            let normalized = cleaned.trim().to_ascii_lowercase();
            return match normalized.as_str() {
                "ltr" | "rtl" | "auto" => Some(Cow::Owned(normalized)),
                _ => None,
            };
        }

        // Re-check URL attributes after invisible characters have been removed.
        // Ammonia still performs its own scheme and relative-URL validation.
        if is_url_attribute(element, attribute) && !is_safe_url_value(&cleaned) {
            return None;
        }

        // Table spans are presentational, but absurd values can make layout
        // hostile. Keep them numeric and bounded.
        if is_numeric_span_attribute(element, attribute) {
            let minimum = if attribute == "span" { 1 } else { 0 };
            let valid = cleaned
                .trim()
                .parse::<u32>()
                .map(|value| (minimum..=1000).contains(&value))
                .unwrap_or(false);
            if !valid {
                return None;
            }
        }

        Some(cleaned)
    });

    builder
}

fn tag_attributes() -> HashMap<&'static str, HashSet<&'static str>> {
    HashMap::from([
        ("a", HashSet::from(["href", "hreflang"])),
        ("blockquote", HashSet::from(["cite"])),
        ("q", HashSet::from(["cite"])),
        ("del", HashSet::from(["cite", "datetime"])),
        ("ins", HashSet::from(["cite", "datetime"])),
        ("time", HashSet::from(["datetime"])),
        ("ol", HashSet::from(["start", "reversed", "type"])),
        ("li", HashSet::from(["value"])),
        ("table", HashSet::from(["summary"])),
        ("col", HashSet::from(["span"])),
        ("colgroup", HashSet::from(["span"])),
        ("td", HashSet::from(["colspan", "rowspan"])),
        ("th", HashSet::from(["colspan", "rowspan", "scope", "abbr"])),
    ])
}

fn is_url_attribute(element: &str, attribute: &str) -> bool {
    matches!(
        (element, attribute),
        ("a", "href") | ("blockquote", "cite") | ("q", "cite") | ("del", "cite") | ("ins", "cite")
    )
}

fn is_numeric_span_attribute(element: &str, attribute: &str) -> bool {
    matches!(
        (element, attribute),
        ("td" | "th", "colspan" | "rowspan") | ("col" | "colgroup", "span")
    )
}

fn is_safe_url_value(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.chars().any(char::is_control) {
        return false;
    }

    let lower = trimmed.to_ascii_lowercase();

    // Reject protocol-relative and backslash tricks. Ammonia also denies
    // relative URLs, but these are easy to recognize explicitly.
    if lower.starts_with("//") || lower.starts_with("\\\\") {
        return false;
    }

    // Reject encoded line breaks and NULs before they reach a mail client or a
    // shell that might treat them as header boundaries.
    if lower.contains("%0d") || lower.contains("%0a") || lower.contains("%00") {
        return false;
    }

    // Defence in depth: reject schemes that must never be reachable even if a
    // parser change or a future option loosens the ammonia policy.
    const BLOCKED_SCHEMES: &[&str] = &[
        "javascript:",
        "vbscript:",
        "data:",
        "file:",
        "about:",
        "blob:",
        "filesystem:",
    ];
    !BLOCKED_SCHEMES
        .iter()
        .any(|scheme| lower.starts_with(scheme))
}

/// Sanitizes `input` and returns the allowlisted HTML fragment.
pub(crate) fn sanitize_html(input: &str) -> String {
    // Document-level tags are stripped during fragment parsing, but a sender's
    // `<html dir>` or `<body dir>` still controls how the whole message reads.
    let document_dir = document_direction(input);

    // Clean before parsing so tag names and URL schemes are judged on the text
    // the viewer will actually see.
    let precleaned = strip_unsafe_format_chars(input);
    let document = build_builder().clean(precleaned.as_ref());

    // Clean after serialization too: entities in the input are decoded by the
    // HTML parser, and text nodes need the same policy as attributes.
    let mut html = strip_unsafe_format_chars(&document.to_string()).into_owned();

    if let Some(dir) = document_dir {
        if !html.is_empty() {
            html = format!("<div dir=\"{dir}\">{html}</div>");
        }
    }

    html
}

/// Sanitizes `input` once and derives both output forms from the same cleaned
/// HTML, so display and model copies cannot drift apart.
pub(crate) fn sanitize_body(input: &str) -> SanitizedBody {
    let html = sanitize_html(input);
    let text = html_to_plain_text(&html);

    SanitizedBody { html, text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_lists_are_disjoint() {
        let allowed: HashSet<&str> = ALLOWED_TAGS.iter().copied().collect();
        for tag in CLEAN_CONTENT_TAGS {
            assert!(!allowed.contains(tag), "{tag} is both allowed and cleaned");
        }
    }

    #[test]
    fn validates_url_values() {
        assert!(is_safe_url_value("https://example.com"));
        assert!(is_safe_url_value("mailto:a@example.com"));
        assert!(!is_safe_url_value("javascript:alert(1)"));
        assert!(!is_safe_url_value(" javascript:alert(1)"));
        assert!(!is_safe_url_value("java\nscript:alert(1)"));
        assert!(!is_safe_url_value("//example.com"));
        assert!(!is_safe_url_value("https://example.com/%0d%0aX: y"));
        assert!(!is_safe_url_value(""));
    }
}
