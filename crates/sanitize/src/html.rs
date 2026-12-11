use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use ammonia::{Builder, UrlRelative};

use crate::SanitizedBody;
use crate::dom::{document_direction, is_over_limit};
use crate::format::strip_unsafe_format_chars;
use crate::text::{html_to_plain_text, html_to_plain_text_linear};
use crate::text_to_paragraphs;

/// Tags that can appear in a sanitized mail body.
///
/// This is deliberately a presentation subset. Active content, embedded media,
/// forms, and layout-breaking elements are omitted; `ammonia` strips them while
/// keeping their text where that is safe. Images are allowed, but their source
/// is never a live remote URL: `cid:` references become `data-cid` and remote
/// `http(s):` sources become `data-remote-src`, so the UI can decide when to
/// fetch them through the native proxy.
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
    "img",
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
    "noframes", "noscript", "object", "script", "source", "style", "svg", "template", "title",
    "track", "video", "xml",
];

/// CSS properties allowed back into `style` attributes.
///
/// Everything else is dropped. The list is intentionally limited to properties
/// that can only affect the look of the element itself; none of them can place
/// content over the app, load a URL, or run a behavior.
const ALLOWED_STYLE_PROPERTIES: &[&str] = &[
    "background-color",
    "border",
    "border-bottom",
    "border-bottom-color",
    "border-bottom-style",
    "border-bottom-width",
    "border-collapse",
    "border-color",
    "border-left",
    "border-left-color",
    "border-left-style",
    "border-left-width",
    "border-radius",
    "border-right",
    "border-right-color",
    "border-right-style",
    "border-right-width",
    "border-spacing",
    "border-style",
    "border-top",
    "border-top-color",
    "border-top-style",
    "border-top-width",
    "border-width",
    "color",
    "direction",
    "font-family",
    "font-size",
    "font-style",
    "font-weight",
    "letter-spacing",
    "line-height",
    "list-style-type",
    "margin",
    "margin-bottom",
    "margin-left",
    "margin-right",
    "margin-top",
    "max-width",
    "padding",
    "padding-bottom",
    "padding-left",
    "padding-right",
    "padding-top",
    "text-align",
    "text-decoration",
    "text-decoration-color",
    "text-decoration-line",
    "text-decoration-style",
    "vertical-align",
    "white-space",
    "width",
    "word-break",
    "overflow-wrap",
];

/// Substrings that must never appear in a style value, even under an allowed
/// property name. `url(` covers `background`, `list-style-image`, `cursor` and
/// friends; `var(` would let a sender read or replace app tokens; the rest can
/// take an element out of flow, hide content or run legacy behaviors.
const BLOCKED_STYLE_TOKENS: &[&str] = &[
    "url(",
    "expression",
    "javascript:",
    "vbscript:",
    "@import",
    "var(",
    "position",
    "z-index",
    "transform",
    "filter",
    "behavior",
    "-webkit",
    "-moz",
    "content:",
    "animation",
    "transition",
    "cursor",
    "pointer-events",
    "clip",
    "mask",
    "opacity",
];

/// Builds the one policy used by every sanitize entry point.
fn build_builder() -> Builder<'static> {
    let mut builder = Builder::default();

    builder.tags(ALLOWED_TAGS.iter().copied().collect());
    builder.clean_content_tags(CLEAN_CONTENT_TAGS.iter().copied().collect());
    builder.generic_attributes(["dir", "lang", "title", "style"].into_iter().collect());
    builder.tag_attributes(tag_attributes());
    builder.filter_style_properties(ALLOWED_STYLE_PROPERTIES.iter().copied().collect());
    // `data` is needed for self-contained inline images. Link attributes still
    // reject it in `is_safe_url_value`, so a `data:` href can never survive.
    builder.url_schemes(
        ["http", "https", "mailto", "tel", "data"]
            .into_iter()
            .collect(),
    );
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

        if attribute == "style" {
            return sanitize_style(&cleaned).map(Cow::Owned);
        }

        if element == "img" {
            return match attribute {
                "src" => sanitized_inline_image_source(&cleaned),
                "data-cid" => sanitized_content_id(&cleaned),
                "data-remote-src" => sanitized_remote_source(&cleaned),
                "width" | "height" => sanitized_dimension_value(&cleaned),
                _ => Some(cleaned),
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
        (
            "img",
            HashSet::from([
                "src",
                "alt",
                "width",
                "height",
                "data-cid",
                "data-remote-src",
            ]),
        ),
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

/// Allows only self-contained `data:image/...` sources after the pre-pass has
/// moved `cid:` and remote sources into inert data attributes.
fn sanitized_inline_image_source(value: &str) -> Option<Cow<'static, str>> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("data:image/") {
        return None;
    }
    // Bound inline images so a message cannot ship an unbounded payload
    // through IPC.
    if trimmed.len() > 2 * 1024 * 1024 || trimmed.contains(char::is_whitespace) {
        return None;
    }
    Some(Cow::Owned(trimmed.to_owned()))
}

fn sanitized_content_id(value: &str) -> Option<Cow<'static, str>> {
    let trimmed = value.trim().trim_matches(['<', '>']);
    if trimmed.is_empty() || trimmed.len() > 512 || trimmed.chars().any(char::is_control) {
        return None;
    }
    Some(Cow::Owned(trimmed.to_owned()))
}

fn sanitized_remote_source(value: &str) -> Option<Cow<'static, str>> {
    let trimmed = value.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://"))
        || !is_safe_url_value(trimmed)
    {
        return None;
    }
    Some(Cow::Owned(trimmed.to_owned()))
}

fn sanitized_dimension_value(value: &str) -> Option<Cow<'static, str>> {
    let trimmed = value.trim();
    let number = trimmed.strip_suffix("px").unwrap_or(trimmed).trim();
    let parsed: u32 = number.parse().ok()?;
    (1..=1600)
        .contains(&parsed)
        .then(|| Cow::Owned(parsed.to_string()))
}

/// Validates a style attribute declaration by declaration.
///
/// Returns `None` when nothing usable is left. The parser is intentionally
/// simple: it keeps only `property: value` pairs with allowlisted properties
/// and plain, bounded values. CSS comments, at-rules and anything with a
/// function call are dropped.
pub(crate) fn sanitize_style(value: &str) -> Option<String> {
    let allowed: HashSet<&str> = ALLOWED_STYLE_PROPERTIES.iter().copied().collect();
    let mut declarations = Vec::new();

    for declaration in value.split(';') {
        let Some((property, raw_value)) = declaration.split_once(':') else {
            continue;
        };
        let property = property.trim().to_ascii_lowercase();
        if !allowed.contains(property.as_str()) {
            continue;
        }
        let raw_value = raw_value.trim();
        if raw_value.is_empty() {
            continue;
        }
        let lower = raw_value.to_ascii_lowercase();
        if BLOCKED_STYLE_TOKENS
            .iter()
            .any(|token| lower.contains(token))
        {
            continue;
        }
        if raw_value.contains(['<', '>', '{', '}', '\\', '@', '!']) {
            continue;
        }
        if !valid_style_value(&property, raw_value) {
            continue;
        }
        declarations.push(format!("{property}: {raw_value}"));
    }

    if declarations.is_empty() {
        None
    } else {
        Some(declarations.join("; "))
    }
}

fn valid_style_value(property: &str, value: &str) -> bool {
    // A small colour/typography vocabulary, plus bounded numeric lengths.
    let length = |value: &str, min: f64, max: f64| -> bool {
        let value = value.trim().to_ascii_lowercase();
        let (number, unit) = if let Some(number) = value.strip_suffix("px") {
            (number, "px")
        } else if let Some(number) = value.strip_suffix('%') {
            (number, "%")
        } else if let Some(number) = value.strip_suffix("em") {
            (number, "em")
        } else if let Some(number) = value.strip_suffix("pt") {
            (number, "pt")
        } else if let Some(number) = value.strip_suffix("rem") {
            (number, "rem")
        } else if value == "0" {
            return true;
        } else {
            (value.as_str(), "")
        };
        if !matches!(unit, "px" | "%" | "em" | "pt" | "rem") {
            return false;
        }
        number
            .parse::<f64>()
            .map(|number| number.is_finite() && number >= min && number <= max)
            .unwrap_or(false)
    };

    match property {
        "color"
        | "background-color"
        | "border-color"
        | "border-top-color"
        | "border-right-color"
        | "border-bottom-color"
        | "border-left-color"
        | "text-decoration-color" => valid_color(value),
        "font-size" => length(value, 8.0, 32.0),
        "font-family" => value.len() <= 200 && !value.contains('('),
        "font-weight" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "normal"
                | "bold"
                | "bolder"
                | "lighter"
                | "100"
                | "200"
                | "300"
                | "400"
                | "500"
                | "600"
                | "700"
                | "800"
                | "900"
        ),
        "font-style" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "normal" | "italic" | "oblique"
        ),
        "text-align" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "start" | "end" | "left" | "right" | "center" | "justify"
        ),
        "direction" => matches!(value.trim().to_ascii_lowercase().as_str(), "ltr" | "rtl"),
        "vertical-align" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "baseline" | "top" | "middle" | "bottom" | "text-top" | "text-bottom" | "sub" | "super"
        ),
        "line-height" => {
            let trimmed = value.trim().to_ascii_lowercase();
            trimmed
                .parse::<f64>()
                .map(|number| (1.0..=4.0).contains(&number))
                .unwrap_or_else(|_| length(trimmed.as_str(), 12.0, 72.0))
        }
        "letter-spacing" => length(value, -2.0, 8.0),
        "white-space" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "normal" | "nowrap" | "pre" | "pre-wrap" | "pre-line" | "break-spaces"
        ),
        "word-break" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "normal" | "break-all" | "keep-all" | "break-word"
        ),
        "overflow-wrap" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "normal" | "break-word" | "anywhere"
        ),
        "list-style-type" => {
            value.len() <= 40
                && value
                    .chars()
                    .all(|character| character.is_ascii_alphabetic() || character == '-')
        }
        "border-collapse" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "collapse" | "separate"
        ),
        "border-spacing" => trimmed_lengths(value, 2),
        "border-radius" | "max-width" | "width" => length_or_auto(value),
        "padding" | "padding-top" | "padding-right" | "padding-bottom" | "padding-left" => {
            trimmed_lengths(value, 4)
        }
        "margin" | "margin-top" | "margin-right" | "margin-bottom" | "margin-left" => {
            trimmed_lengths(value, 4)
        }
        property if property.starts_with("border") => valid_border(value),
        "text-decoration" | "text-decoration-line" => value.split_whitespace().all(|part| {
            matches!(
                part.to_ascii_lowercase().as_str(),
                "none" | "underline" | "overline" | "line-through" | "blink"
            )
        }),
        "text-decoration-style" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "solid" | "double" | "dotted" | "dashed" | "wavy"
        ),
        _ => false,
    }
}

/// Accepts a CSS colour keyword, a hex colour, or `rgb()/rgba()/hsl()`.
fn valid_color(value: &str) -> bool {
    let value = value.trim().to_ascii_lowercase();
    if value.len() > 60 {
        return false;
    }
    if let Some(hex) = value.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    if let Some(rest) = value.strip_prefix("rgb(") {
        return rest
            .strip_suffix(')')
            .map(|inner| valid_color_arguments(inner, 3))
            .unwrap_or(false);
    }
    if let Some(rest) = value.strip_prefix("rgba(") {
        return rest
            .strip_suffix(')')
            .map(|inner| valid_color_arguments(inner, 4))
            .unwrap_or(false);
    }
    if let Some(rest) = value.strip_prefix("hsl(") {
        return rest
            .strip_suffix(')')
            .map(|inner| valid_color_arguments(inner, 3))
            .unwrap_or(false);
    }
    value.chars().all(|c| c.is_ascii_alphabetic()) && !value.is_empty()
}

fn valid_color_arguments(inner: &str, expected: usize) -> bool {
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    parts.len() == expected
        && parts.iter().all(|part| {
            part.strip_suffix('%')
                .unwrap_or(part)
                .parse::<f64>()
                .map(|number| number.is_finite() && (0.0..=255.0).contains(&number))
                .unwrap_or(false)
        })
}

fn length_or_auto(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower == "auto" || lower == "100%" || bounded_length(value)
}

fn bounded_length(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    let (number, percentage) = match lower.strip_suffix('%') {
        Some(number) => (number, true),
        None => (lower.strip_suffix("px").unwrap_or(&lower), false),
    };
    number
        .parse::<f64>()
        .map(|number| {
            number.is_finite() && number >= 0.0 && number <= if percentage { 100.0 } else { 1600.0 }
        })
        .unwrap_or(false)
}

fn trimmed_lengths(value: &str, max_parts: usize) -> bool {
    let parts: Vec<&str> = value.split_whitespace().collect();
    !parts.is_empty() && parts.len() <= max_parts && parts.iter().all(|part| bounded_length(part))
}

fn valid_border(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    if lower == "none" || lower == "0" {
        return true;
    }
    let parts: Vec<&str> = lower.split_whitespace().collect();
    if parts.is_empty() || parts.len() > 3 {
        return false;
    }
    parts.iter().all(|part| {
        matches!(
            *part,
            "solid" | "dashed" | "dotted" | "double" | "groove" | "ridge" | "inset" | "outset"
        ) || valid_color(part)
            || part
                .strip_suffix("px")
                .and_then(|number| number.parse::<f64>().ok())
                .map(|number| number.is_finite() && (0.0..=16.0).contains(&number))
                .unwrap_or(false)
    })
}

/// Sanitizes `input` and returns the allowlisted HTML fragment.
pub(crate) fn sanitize_html(input: &str) -> String {
    if is_over_limit(input) {
        // Keep the text, drop the structure. The text walker is iterative, so
        // this is safe for any nesting, and escaping the paragraphs keeps the
        // result inert even though it never went through ammonia.
        return text_to_paragraphs(&html_to_plain_text_linear(input));
    }
    sanitize_html_within_limits(input)
}

/// Sanitizes a body already known to be within the size limits.
fn sanitize_html_within_limits(input: &str) -> String {
    // Document-level tags are stripped during fragment parsing, but a sender's
    // `<html dir>` or `<body dir>` still controls how the whole message reads.
    let document_dir = document_direction(input);

    // Clean before parsing so tag names and URL schemes are judged on the text
    // the viewer will actually see. Image sources are moved into inert
    // `data-cid` / `data-remote-src` attributes by a DOM pre-pass so nothing
    // remote is ever a live `src`.
    let precleaned = strip_unsafe_format_chars(input);
    let rewritten = crate::dom::rewrite_image_sources(precleaned.as_ref());
    let document = build_builder().clean(rewritten.as_ref());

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
    if is_over_limit(input) {
        let text = html_to_plain_text_linear(input);
        let html = text_to_paragraphs(&text);
        return SanitizedBody { html, text };
    }

    let html = sanitize_html_within_limits(input);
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

    #[test]
    fn allows_bounded_styles_and_rejects_escape_attempts() {
        let style = sanitize_style("color: #b42318; font-weight: 700; background: url(https://x)");
        assert_eq!(style.as_deref(), Some("color: #b42318; font-weight: 700"));

        let style = sanitize_style("position: fixed; z-index: 9999");
        assert!(style.is_none());

        let style = sanitize_style("color: var(--content-default-primary)");
        assert!(style.is_none());

        let style = sanitize_style("font-size: 900px");
        assert!(style.is_none());

        let style = sanitize_style("margin: -9999px");
        assert!(style.is_none());

        let style = sanitize_style("background-color: #ff0; text-align: right");
        assert_eq!(
            style.as_deref(),
            Some("background-color: #ff0; text-align: right")
        );
    }

    #[test]
    fn rewrites_image_sources() {
        let html = sanitize_html(
            r#"<img src="cid:logo%401x" alt="Logo" width="120" height="40">
               <img src="https://tracker.example/pixel.gif" alt="track">
               <img src="data:image/png;base64,AAAA" alt="inline">
               <img src="javascript:alert(1)" alt="bad">"#,
        );
        assert!(html.contains(r#"data-cid="logo@1x""#));
        assert!(html.contains(r#"data-remote-src="https://tracker.example/pixel.gif""#));
        assert!(html.contains(r#"src="data:image/png;base64,AAAA""#));
        assert!(!html.contains("javascript:"));
        assert!(!html.contains(r#" src="https://"#));
        assert!(!html.contains(r#"src="cid:"#));

        let html = sanitize_html(r#"<img src="https://x" width="99999">"#);
        assert!(!html.contains("99999"));
        assert!(html.contains("<img"));
    }

    #[test]
    fn keeps_styles_but_not_invisible_text_attacks() {
        let html =
            sanitize_html(r#"<p style="color: red; font-size: 900px; position: fixed">text</p>"#);
        assert!(html.contains("color:red"));
        assert!(!html.contains("900px"));
        assert!(!html.contains("position"));
    }
}
