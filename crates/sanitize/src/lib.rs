//! Conservative HTML sanitization for mail and model input.
//!
//! Mail bodies are hostile input. This crate applies a small allowlist with
//! `ammonia`, strips invisible formatting that can spoof addresses or hide
//! prompt injection, and always produces a plain-text copy for the model.
//!
//! The default configuration:
//!
//! * removes scripts, styles, frames, objects, SVG, MathML, media, and images;
//! * removes event handlers, `style`, `class`, `id`, and every URL scheme except
//!   `http`, `https`, `mailto`, and `tel`;
//! * denies relative URLs;
//! * keeps `dir`, `lang`, and `title`, validates `dir`, and sets
//!   `rel="noopener noreferrer nofollow"` on links;
//! * removes bidi overrides, zero-width space, word joiner, BOM, Unicode tag
//!   characters, and control characters, while keeping ZWNJ, ZWJ, LRM, RLM, and
//!   bidi isolates that Persian text needs.
//!
//! ```no_run
//! let body = mail_agent_sanitize::sanitize(
//!     r#"<p dir="rtl" onclick="steal()">سلام <b>world</b></p>"#,
//! );
//! assert!(!body.html.contains("onclick"));
//! assert!(body.html.contains(r#"dir="rtl""#));
//! assert_eq!(body.text, "سلام world");
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod dom;
mod format;
mod html;
mod quote;
pub mod secrets;
mod text;

use std::borrow::Cow;

pub use format::{
    is_arabic_presentation_form, is_unsafe_format_char, normalize_arabic_presentation_forms,
    strip_unsafe_format_chars,
};
pub use quote::{
    ForwardedStrip, HeuristicSplit, QuotedHeaders, QuotedPart, SplitKind, split_quoted_html,
    strip_leading_header,
};
pub use secrets::{RedactedText, RedactionCounts, SecretCategory, SecretRedactor, redact_secrets};

use html::sanitize_body;
use text::html_to_plain_text_linear;

/// Deepest element nesting a mail body may have before it is flattened.
///
/// The real maximum in the reference mailbox is 43. The splitter and the
/// sanitizer both recurse once per level, so anything deeper is rejected before
/// they see it. Keep this in sync with the webview's own guard.
pub const MAX_HTML_DEPTH: usize = 128;

/// Most elements a mail body may have before it is flattened.
///
/// The real maximum in the reference mailbox is 2,209.
pub const MAX_HTML_ELEMENTS: usize = 10_000;

/// Largest raw HTML body the splitter will inspect, in bytes.
///
/// The real maximum in the reference mailbox is 257 KB. Larger input is
/// flattened without parsing, so the splitter never sees an unbounded tree.
pub const MAX_HTML_BYTES: usize = 512 * 1024;

/// A sanitized mail body in both display and model-friendly forms.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SanitizedBody {
    /// The allowlisted HTML fragment, safe to place in the sandboxed viewer.
    pub html: String,

    /// Plain text extracted from the sanitized HTML, safe to give the model.
    pub text: String,
}

impl SanitizedBody {
    /// Whether both the HTML and text forms are empty.
    pub fn is_empty(&self) -> bool {
        self.html.is_empty() && self.text.is_empty()
    }
}

/// A reusable sanitizer with the crate's conservative default policy.
///
/// The value is zero-sized today; keeping a type lets callers pass a policy
/// object around and lets the crate add options without breaking call sites.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sanitizer;

impl Sanitizer {
    /// Creates a sanitizer with the default policy.
    pub fn new() -> Self {
        Self
    }

    /// Sanitizes an HTML fragment and extracts its plain text.
    pub fn sanitize(&self, input: &str) -> SanitizedBody {
        html::sanitize_body(input)
    }

    /// Sanitizes an HTML fragment and returns only the HTML.
    pub fn sanitize_html(&self, input: &str) -> String {
        html::sanitize_html(input)
    }

    /// Sanitizes an HTML fragment and returns only the plain text.
    pub fn to_text(&self, input: &str) -> String {
        html::sanitize_body(input).text
    }
}

/// A quoted history block after sanitization.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SanitizedQuotedPart {
    /// Allowlisted HTML for the quoted message.
    pub html: String,
    /// Plain text of [`Self::html`].
    pub text: String,
    /// Headers parsed from the quoted block, when it had a labelled header.
    pub headers: QuotedHeaders,
}

/// The sanitized unique content plus the sanitized quoted history below it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MailContentParts {
    /// The full sanitized body, before any split.
    pub full_html: String,
    /// Plain text of the full body, before any split.
    pub full_text: String,
    /// The reader-facing unique HTML.
    pub unique_html: String,
    /// Plain text of the unique part.
    pub unique_text: String,
    /// Quoted history, newest first.
    pub quoted: Vec<SanitizedQuotedPart>,
    /// Where the unique part came from.
    pub split: SplitKind,
    /// Headers of the forwarded message that opened the body, when it was one.
    /// The block itself is not part of [`Self::unique_html`].
    pub forwarded: Option<QuotedHeaders>,
    /// True when the body exceeded a safety limit and was flattened to plain
    /// paragraphs. Its formatting is gone, but its text is kept in full.
    pub simplified: bool,
}

/// Splits and sanitizes one message body.
///
/// `server_unique` is Exchange's `item:UniqueBody` HTML when the server
/// returned it. The server value is used only when the deterministic splitter
/// also found a quote boundary and the server text looks like a prefix of the
/// full body; otherwise the heuristic split or the full body wins. That keeps a
/// mis-split from hiding the only real content.
pub fn sanitize_mail(raw_html: &str, server_unique: Option<&str>) -> MailContentParts {
    // Hostile nesting is flattened before the splitter runs. The splitter is
    // recursive on depth, so it must never see a body beyond the limits.
    if dom::is_over_limit(raw_html) {
        return simplified_parts(raw_html);
    }

    let full = sanitize_body(raw_html);
    // A forward opens with the original message's header block. Take it out so
    // it can be shown as UI, then split what remains as usual.
    let strip = strip_leading_header(raw_html);
    let working_html = strip.as_ref().map_or(raw_html, |strip| strip.html.as_str());
    let forwarded = strip.as_ref().map(|strip| strip.headers.clone());
    let heuristic = split_quoted_html(working_html);
    let server = server_unique
        .filter(|unique| !dom::is_over_limit(unique))
        .map(sanitize_body)
        .filter(|body| server_unique_is_usable(&body.text, &full.text));

    let (unique, quoted_raw, split) = match (server, heuristic) {
        (Some(server), Some(heuristic)) => (server, heuristic.quoted, SplitKind::Server),
        (Some(server), None) => {
            // Exchange found a boundary but the HTML has no marker we know.
            // Keep the rest as text-only history so it is never lost.
            let quoted = remainder_after(&server.text, &full.text)
                .map(|rest| {
                    vec![QuotedPart {
                        html: text_to_paragraphs(&rest),
                        headers: quote::parse_headers_from_remainder(&rest),
                    }]
                })
                .unwrap_or_default();
            (server, quoted, SplitKind::Server)
        }
        (None, Some(heuristic)) => (
            sanitize_body(&heuristic.unique_html),
            heuristic.quoted,
            SplitKind::Heuristic,
        ),
        (None, None) => (
            if strip.is_some() {
                sanitize_body(working_html)
            } else {
                full.clone()
            },
            Vec::new(),
            if strip.is_some() {
                SplitKind::Heuristic
            } else {
                SplitKind::None
            },
        ),
    };

    // Header blocks that followed the forward's own with no text between are
    // older messages of the chain. Keep them as header-only history.
    let chain: Vec<SanitizedQuotedPart> = strip
        .as_ref()
        .map(|strip| {
            strip
                .more
                .iter()
                .map(|headers| SanitizedQuotedPart {
                    html: String::new(),
                    text: String::new(),
                    headers: headers.clone(),
                })
                .collect()
        })
        .unwrap_or_default();

    let quoted: Vec<SanitizedQuotedPart> = chain
        .into_iter()
        .chain(quoted_raw.into_iter().filter_map(|part| {
            let body = sanitize_body(&part.html);
            if body.text.trim().is_empty() {
                return None;
            }
            Some(SanitizedQuotedPart {
                html: body.html,
                text: body.text,
                headers: part.headers,
            })
        }))
        .collect();

    // Never hide the only real content. If the unique part lost its letters
    // and is a sliver of the full body, keep the full body instead.
    let unique_lacks_letters = !unique.text.chars().any(char::is_alphabetic);
    let unique_is_sliver = unique.text.len().saturating_mul(100) < full.text.len();
    let full_has_letters = full.text.chars().any(char::is_alphabetic);
    if strip.is_none()
        && split != SplitKind::None
        && unique_lacks_letters
        && unique_is_sliver
        && full_has_letters
    {
        return MailContentParts {
            full_html: full.html.clone(),
            full_text: full.text.clone(),
            unique_html: full.html,
            unique_text: full.text,
            quoted,
            split: SplitKind::None,
            forwarded: None,
            simplified: false,
        };
    }

    MailContentParts {
        full_html: full.html,
        full_text: full.text,
        unique_html: unique.html,
        unique_text: unique.text,
        quoted,
        split,
        forwarded,
        simplified: false,
    }
}

/// Flattens an over-limit body to plain paragraphs.
///
/// The text walker is iterative, so it is safe on any shape. The split, the
/// forwarded-header strip and quote detection are skipped on purpose: they are
/// the recursive and super-linear parts, and this path must stay cheap.
fn simplified_parts(raw_html: &str) -> MailContentParts {
    let text = html_to_plain_text_linear(raw_html);
    let html = text_to_paragraphs(&text);
    MailContentParts {
        full_html: html.clone(),
        full_text: text.clone(),
        unique_html: html,
        unique_text: text,
        quoted: Vec::new(),
        split: SplitKind::None,
        forwarded: None,
        simplified: true,
    }
}

/// Whether Exchange's unique body can be trusted for this message.
///
/// It must be non-empty, start the same way as the full body, be shorter than
/// it, and not contain a header block itself. Exchange sometimes gives up and
/// returns the whole thread; showing that would print the headers as content.
fn server_unique_is_usable(server_text: &str, full_text: &str) -> bool {
    let server = normalized_text(server_text);
    let full = normalized_text(full_text);
    if server.is_empty() || server.chars().count() >= full.chars().count() {
        return false;
    }
    if quote::contains_header_block(server_text) {
        return false;
    }
    let probe: String = server.chars().take(120).collect();
    full.contains(&probe)
}

/// The part of the full text that follows the server's unique text, starting
/// at the next header block. `None` when no such block exists.
fn remainder_after(server_text: &str, full_text: &str) -> Option<String> {
    let server_len = normalized_text(server_text).chars().count();
    let lines: Vec<&str> = full_text.lines().collect();
    let mut seen = 0usize;
    for (index, line) in lines.iter().enumerate() {
        if seen + 1 >= server_len && quote::starts_with_header_block(&lines[index..].join("\n")) {
            let rest = lines[index..].join("\n");
            return (!rest.trim().is_empty()).then_some(rest);
        }
        seen += line
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .count()
            + 1;
    }
    None
}

pub(crate) fn text_to_paragraphs(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let escaped = line
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            format!("<p>{escaped}</p>")
        })
        .collect()
}

fn normalized_text(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Sanitizes an HTML fragment with the default policy.
pub fn sanitize(input: &str) -> SanitizedBody {
    Sanitizer::new().sanitize(input)
}

/// Sanitizes an HTML fragment and returns only the HTML.
pub fn sanitize_html(input: &str) -> String {
    Sanitizer::new().sanitize_html(input)
}

/// Sanitizes an HTML fragment and returns only its plain text.
pub fn html_to_text(input: &str) -> String {
    Sanitizer::new().to_text(input)
}

/// Cleans invisible formatting out of a plain-text field, such as a subject,
/// sender name, or filename.
///
/// This does not escape or parse HTML; use [`sanitize`] for HTML. The result
/// keeps letters exactly as written, including Arabic presentation forms, so it
/// is safe to show to the reader.
pub fn sanitize_text(input: &str) -> String {
    strip_unsafe_format_chars(input).into_owned()
}

/// Prepares a plain-text field for the model.
///
/// In addition to removing unsafe formatting characters, this NFKC-normalizes
/// Arabic presentation forms (U+FB50 to U+FDFF and U+FE70 to U+FEFF), which
/// fixes text pasted or extracted from PDFs. Other letters are left alone. Use
/// [`sanitize_text`] for the copy shown to the reader.
pub fn sanitize_text_for_model(input: &str) -> String {
    let cleaned = strip_unsafe_format_chars(input);
    normalize_arabic_presentation_forms(&cleaned).into_owned()
}

/// Re-export of the cleanup helper's return type for callers that want to avoid
/// importing [`std::borrow::Cow`].
pub type CleanedText<'a> = Cow<'a, str>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_basic_formatting() {
        assert_eq!(
            sanitize_html("<p>Hello <b>world</b></p>"),
            "<p>Hello <b>world</b></p>"
        );
    }

    #[test]
    fn removes_script_and_style_contents() {
        let body = sanitize(
            "before <script>alert('secret')</script> after \
             <style>body { background: url(https://tracker) }</style>",
        );
        assert!(!body.html.contains("alert"));
        assert!(!body.html.contains("secret"));
        assert!(!body.html.contains("tracker"));
        assert!(!body.html.contains("background"));
        assert_eq!(body.text, "before after");
    }

    #[test]
    fn removes_active_content() {
        let body = sanitize(
            r#"<p>keep</p>
               <iframe src="https://evil.example">frame fallback</iframe>
               <object data="x">object fallback</object>
               <embed src="x">
               <svg><script>alert(1)</script><text>svg text</text></svg>
               <math><mi>math text</mi></math>"#,
        );
        assert!(!body.html.contains("iframe"));
        assert!(!body.html.contains("frame fallback"));
        assert!(!body.html.contains("object fallback"));
        assert!(!body.html.contains("<embed"));
        assert!(!body.html.contains("<svg"));
        assert!(!body.html.contains("svg text"));
        assert!(!body.html.contains("<math"));
        assert!(!body.html.contains("math text"));
        assert!(body.html.contains("<p>keep</p>"));
        assert!(!body.text.contains("fallback"));
        assert!(!body.text.contains("svg text"));
    }

    #[test]
    fn keeps_images_but_removes_event_handlers_and_remote_sources() {
        let html = sanitize_html(
            r#"<img src="https://tracker/pixel.gif" onerror="alert(1)">
               <p onmouseover="steal()">text</p>"#,
        );
        assert!(html.contains("<img"));
        assert!(html.contains(r#"data-remote-src="https://tracker/pixel.gif""#));
        assert!(!html.contains(r#"<img src="https://tracker"#));
        assert!(!html.contains("onerror"));
        assert!(!html.contains("onmouseover"));
        assert!(html.contains("<p>text</p>"));
    }

    #[test]
    fn keeps_bounded_styles_and_strips_class_and_id() {
        assert_eq!(
            sanitize_html(r#"<p style="color:red" class="x" id="y">text</p>"#),
            r#"<p style="color:red">text</p>"#
        );
        assert_eq!(
            sanitize_html(r#"<p style="position:fixed">text</p>"#),
            "<p>text</p>"
        );
    }

    #[test]
    fn allows_safe_link_schemes_and_sets_rel() {
        let html = sanitize_html(
            r#"<a href="https://example.com/a?x=1&amp;y=2">ok</a>
               <a href="mailto:a@example.com">mail</a>
               <a href="tel:+123">call</a>
               <a href="javascript:alert(1)">bad</a>
               <a href="data:text/html,<script>alert(1)</script>">data</a>
               <a href="vbscript:msgbox(1)">vb</a>
               <a href="/relative">relative</a>"#,
        );
        assert!(html.contains("https://example.com/a?x=1&amp;y=2"));
        assert!(html.contains("mailto:a@example.com"));
        assert!(html.contains("tel:+123"));
        assert!(html.contains(r#"rel="noopener noreferrer nofollow""#));
        assert!(!html.contains("javascript:"));
        assert!(!html.contains("data:text/html"));
        assert!(!html.contains("vbscript:"));
        assert!(!html.contains(r#"href="/relative""#));
    }

    #[test]
    fn keeps_and_validates_dir() {
        let html = sanitize_html(r#"<p dir="rtl">سلام hello</p>"#);
        assert!(html.contains(r#"dir="rtl""#));

        let html = sanitize_html(r#"<p dir="auto">mixed</p>"#);
        assert!(html.contains(r#"dir="auto""#));

        let html = sanitize_html(r#"<p dir="sideways">x</p>"#);
        assert!(!html.contains("dir="));

        let html = sanitize_html(r#"<p dir="RTL">x</p>"#);
        assert!(html.contains(r#"dir="rtl""#));
    }

    #[test]
    fn reapplies_document_level_direction() {
        let body = sanitize(
            r#"<html dir="rtl"><head><style>x{}</style></head>
               <body><p>سلام hello</p></body></html>"#,
        );
        assert!(body.html.starts_with(r#"<div dir="rtl">"#));
        assert!(body.html.contains("<p>سلام hello</p>"));
        assert!(!body.html.contains("<html"));
        assert!(!body.html.contains("<style"));
        assert_eq!(body.text, "سلام hello");

        let body = sanitize(r#"<html dir="rtl"><body dir="ltr"><p>x</p></body></html>"#);
        assert!(body.html.starts_with(r#"<div dir="ltr">"#));

        let body = sanitize(r#"<body dir="sideways"><p>x</p></body>"#);
        assert!(!body.html.contains("dir="));
    }

    #[test]
    fn strips_bidi_overrides_and_invisible_characters() {
        let input = "a\u{202A}b\u{202B}c\u{202C}d\u{202D}e\u{202E}f\
                     \u{200B}g\u{2060}h\u{FEFF}i\u{E0041}j";
        assert_eq!(strip_unsafe_format_chars(input), "abcdefghij");
        assert!(!strip_unsafe_format_chars(input).contains('\u{202E}'));
    }

    #[test]
    fn keeps_persian_formatting_characters() {
        let input = "سلام\u{200C}دنیا\u{200D}\u{200E}\u{200F}\u{2066}x\u{2069}";
        let cleaned = strip_unsafe_format_chars(input);
        assert_eq!(cleaned, input);
        assert!(matches!(cleaned, Cow::Borrowed(_)));
    }

    #[test]
    fn mixed_direction_text_survives_sanitization() {
        let body = sanitize(
            "<p dir=\"rtl\">سلام\u{202E} hello دنیا\u{200C}xyz \
             <span dir=\"ltr\">English</span></p>",
        );
        assert!(body.html.contains(r#"dir="rtl""#));
        assert!(body.html.contains(r#"dir="ltr""#));
        assert!(!body.html.contains('\u{202E}'));
        assert!(body.html.contains('\u{200C}'));
        assert!(body.text.contains("سلام hello دنیا\u{200C}xyz English"));
    }

    #[test]
    fn plain_text_fallback_has_paragraphs_lists_and_links() {
        let body = sanitize(
            r#"<h1>Title</h1>
               <p>Hello <b>bold</b> &amp; <i>italic</i>.</p>
               <ul><li>One</li><li>Two</li></ul>
               <p>Visit <a href="https://example.com/path">example</a>.</p>"#,
        );
        assert_eq!(
            body.text,
            "Title\n\nHello bold & italic.\n\n• One\n• Two\n\nVisit example <https://example.com/path>."
        );
    }

    #[test]
    fn plain_text_input_is_not_treated_as_markup() {
        let body = sanitize("1 < 2 & 3 > 2");
        assert_eq!(body.text, "1 < 2 & 3 > 2");
        assert!(body.html.contains("1 &lt; 2 &amp; 3 &gt; 2"));
    }

    #[test]
    fn empty_input_stays_empty() {
        let body = sanitize("");
        assert!(body.is_empty());
        assert_eq!(body.html, "");
        assert_eq!(body.text, "");
    }

    #[test]
    fn deeply_nested_markup_does_not_overflow_the_text_walker() {
        let depth = 2_000;
        let input = format!("{}deep{}", "<div>".repeat(depth), "</div>".repeat(depth));
        let body = sanitize(&input);
        assert!(body.text.contains("deep"));
    }

    #[test]
    fn satisfies_no_ptr_sharing_between_input_and_output() {
        // The sanitizer must always produce owned output; this also catches
        // accidental `Cow::Borrowed` leaks into the public body type.
        let input = String::from("<p>hello</p>");
        let body = sanitize(&input);
        drop(input);
        assert_eq!(body.html, "<p>hello</p>");
        assert_eq!(body.text, "hello");
    }

    #[test]
    fn strips_comments() {
        assert_eq!(sanitize_html("a<!-- comment -->b"), "ab");
    }

    #[test]
    fn resists_known_mutation_xss_shapes() {
        let payloads = [
            r#"<noscript><p title="</noscript><img src=x onerror=alert(1)>">"#,
            r#"<svg></p><style><img src=x onerror=alert(1)></style>"#,
            r#"<math><mtext></mtext><script>alert(1)</script></math>"#,
            r#"<iframe srcdoc="<script>alert(1)</script>"></iframe>"#,
            r#"<a href="jav&#x09;ascript:alert(1)">tab</a>"#,
            r#"<a href="&#x6a;avascript:alert(1)">entity</a>"#,
            r#"<a href="java&#x200B;script:alert(1)">zero width</a>"#,
        ];

        for payload in payloads {
            let body = sanitize(payload);
            let combined = format!("{} {}", body.html, body.text);
            assert!(!combined.contains("onerror"), "{payload}");
            assert!(!combined.contains("<script"), "{payload}");
            assert!(!combined.contains("javascript:"), "{payload}");
            assert!(!combined.contains("<img src"), "{payload}");
            assert!(!combined.contains("<iframe"), "{payload}");
        }
    }

    #[test]
    fn keeps_tables_and_limits_their_attributes() {
        let html = sanitize_html(
            r#"<table border="1"><tr><th colspan="2">H</th></tr>
               <tr><td>a</td><td>b</td></tr></table>"#,
        );
        assert!(html.contains(r#"colspan="2""#));
        assert!(!html.contains("border="));

        let html = sanitize_html(
            r#"<table><tr><td colspan="100000">x</td><td colspan="2">y</td></tr></table>"#,
        );
        assert!(!html.contains("100000"));
        assert!(html.contains(r#"colspan="2""#));
        let text = sanitize(
            r#"<table><tr><th colspan="2">H</th></tr>
               <tr><td>a</td><td>b</td></tr></table>"#,
        )
        .text;
        assert!(text.contains('H'));
        assert!(text.contains("a | b"));
    }

    #[test]
    fn splits_and_sanitizes_a_reply_chain() {
        let raw = r#"
            <p>Thanks, I will check the travel line.</p>
            <div id="divRplyFwdMsg">
              <p>From: Sara &lt;sara@example.test&gt;<br>
              Sent: Tuesday<br>
              To: Mina &lt;mina@example.test&gt;<br>
              Subject: Budget</p>
              <p style="color:red" onclick="steal()">Previous message.</p>
            </div>"#;
        let parts = sanitize_mail(raw, None);
        assert_eq!(parts.split, SplitKind::Heuristic);
        assert!(parts.unique_text.contains("travel line"));
        assert!(!parts.unique_html.contains("Previous message"));
        assert!(!parts.unique_html.contains("onclick"));
        assert!(!parts.quoted[0].html.contains("onclick"));
        assert!(parts.quoted[0].html.contains("color:red"));
        assert_eq!(
            parts.quoted[0].headers.from.as_deref(),
            Some("Sara <sara@example.test>")
        );
    }

    #[test]
    fn uses_server_unique_only_when_it_agrees_with_the_split() {
        let raw = r#"<p>My reply.</p>
            <div id="divRplyFwdMsg"><p>From: A<br>Sent: B<br>To: C<br>Subject: D</p>
            <p>History.</p></div>"#;
        let parts = sanitize_mail(raw, Some("<p>My reply.</p>"));
        assert_eq!(parts.split, SplitKind::Server);
        assert_eq!(parts.unique_text, "My reply.");

        // A server value that is not in the full body is ignored.
        let parts = sanitize_mail(raw, Some("<p>Something else.</p>"));
        assert_eq!(parts.split, SplitKind::Heuristic);
    }

    #[test]
    fn keeps_the_full_body_when_no_boundary_is_found() {
        let parts = sanitize_mail(
            "<p>Only one paragraph.</p>",
            Some("<p>Only one paragraph.</p>"),
        );
        assert_eq!(parts.split, SplitKind::None);
        assert_eq!(parts.quoted.len(), 0);
        assert!(parts.unique_html.contains("Only one paragraph"));
    }

    #[test]
    fn sanitize_text_only_removes_formatting_characters() {
        assert_eq!(sanitize_text("hello\u{202E}"), "hello");
        assert_eq!(sanitize_text("سلام\u{200C}دنیا"), "سلام\u{200C}دنیا");
        assert_eq!(sanitize_text("a <b> c"), "a <b> c");
    }

    #[test]
    fn presentation_forms_normalize_for_the_model_only() {
        let input = "\u{FDFA}";

        // The reader-facing copy keeps the letter as written.
        assert!(sanitize_text(input).contains('\u{FDFA}'));

        // The model-facing copy uses NFKC for Arabic presentation forms.
        assert!(!sanitize_text_for_model(input).contains('\u{FDFA}'));
        assert!(sanitize_text_for_model(input).contains("صلى"));

        let body = sanitize(&format!("<p>{input}</p>"));
        assert!(body.html.contains('\u{FDFA}'));
        assert!(!body.text.contains('\u{FDFA}'));

        // The model copy still removes invisible formatting.
        assert_eq!(sanitize_text_for_model("x\u{202E}y"), "xy");
    }

    // Shapes below are anonymised copies of structures seen on a live Exchange
    // mailbox: OWA wraps the whole chain in a reference container, and
    // Exchange sometimes returns the whole thread as the "unique" body.
    const OWA_WRAPPED: &str = r#"<html><body>
<div id="mail-editor-reference-message-container"><div id="mail-editor-reference-message-body">
<div id="divRplyFwdMsg" dir="rtl"><span><b><br></b></span></div>
<div id="divRplyFwdMsg" dir="rtl"><span><br></span><div>درود</div><div>لطفا بررسی شود.</div><div>سپاس</div></div>
<div id="divRplyFwdMsg" dir="ltr"><span><b>From:</b> Mehdi Lotfi<br>
<b>Sent:</b> Sunday, November 8, 2026 8:35:57 PM<br>
<b>To:</b> Reza Akbari<br>
<b>Cc:</b> Morteza T<br>
<b>Subject:</b> \u{200C}صورت جلسه</span><div>x</div></div>
<div id="divtagdefaultwrapper" dir="ltr"><p>با سلام و احترام</p><p>پیرو جلسه روز شنبه نیازمندی ها به شرح زیر است.</p></div>
</div></div></body></html>"#;

    #[test]
    fn splits_owa_chain_whose_first_block_is_a_header() {
        let parts = sanitize_mail(OWA_WRAPPED, None);
        assert_eq!(parts.split, SplitKind::Heuristic);
        assert!(parts.unique_text.contains("لطفا بررسی شود"));
        assert!(!parts.unique_text.contains("From:"));
        assert!(!parts.unique_text.contains("پیرو جلسه"));
        assert_eq!(parts.quoted.len(), 1);
        assert_eq!(parts.quoted[0].headers.from.as_deref(), Some("Mehdi Lotfi"));
        assert!(parts.quoted[0].text.contains("پیرو جلسه"));
    }

    #[test]
    fn server_unique_wins_even_when_no_marker_is_found() {
        let full = "<html><body><p>Thanks, done.</p><p>From: Sara<br>Sent: Today<br>To: Mina<br>Subject: Budget</p><p>Older text here.</p></body></html>";
        let unique = "<html><body><p>Thanks, done.</p></body></html>";
        let parts = sanitize_mail(full, Some(unique));
        assert_eq!(parts.split, SplitKind::Server);
        assert_eq!(parts.unique_text.trim(), "Thanks, done.");
        assert!(!parts.unique_text.contains("From:"));
    }

    #[test]
    fn rejects_a_server_unique_that_is_the_whole_thread() {
        let thread = "<html><body><p>My reply.</p><div id=\"divRplyFwdMsg\"><p>From: Sara<br>Sent: Today<br>To: Mina<br>Subject: Budget</p></div><p>Old text.</p></body></html>";
        // Same length as the full body, and still containing the headers.
        let parts = sanitize_mail(thread, Some(thread));
        assert_eq!(parts.split, SplitKind::Heuristic);
        assert!(!parts.unique_text.contains("From:"));
        assert!(parts.unique_text.contains("My reply"));
        assert!(parts.quoted[0].text.contains("Old text"));
    }

    #[test]
    fn rejects_a_longer_server_unique_with_headers() {
        let full = "<html><body><p>Reply.</p><p>From: A<br>Sent: S<br>To: B<br>Subject: X</p><p>Old.</p></body></html>";
        let unique = "<html><body><p>Reply.</p><p>From: A<br>Sent: S<br>To: B<br>Subject: X</p><p>Old.</p><p>Extra padding so it is longer than the body.</p></body></html>";
        let parts = sanitize_mail(full, Some(unique));
        assert_ne!(parts.split, SplitKind::Server);
        assert!(!parts.unique_text.contains("From:"));
    }

    #[test]
    fn splits_a_chain_into_one_part_per_message() {
        let html = r#"<html><body><p>درود، مرسی.</p>
<div style="border-top:solid 1pt"><p><b>From:</b> Reza A<br><b>Sent:</b> Monday<br><b>To:</b> Mehdi<br><b>Subject:</b> Re: Plan</p></div>
<p>پاسخ رضا به پیام اول.</p>
<div style="border-top:solid 1pt"><p><b>From:</b> Mehdi L<br><b>Sent:</b> Sunday<br><b>To:</b> Reza<br><b>Subject:</b> Plan</p></div>
<p>پیام اول مهدی.</p></body></html>"#;
        let parts = sanitize_mail(html, None);
        assert_eq!(parts.unique_text.trim(), "درود، مرسی.");
        assert_eq!(parts.quoted.len(), 2);
        assert_eq!(parts.quoted[0].headers.from.as_deref(), Some("Reza A"));
        assert!(parts.quoted[0].text.contains("پاسخ رضا"));
        assert!(!parts.quoted[0].text.contains("پیام اول مهدی"));
        assert_eq!(parts.quoted[1].headers.from.as_deref(), Some("Mehdi L"));
        assert!(parts.quoted[1].text.contains("پیام اول مهدی"));
    }

    #[test]
    fn a_forward_keeps_its_text_and_turns_the_header_into_data() {
        let html = "<html><body><div id=\"divRplyFwdMsg\"><p>From: A<br>Sent: S<br>To: B<br>Subject: X</p></div><p>The forwarded body text.</p></body></html>";
        let parts = sanitize_mail(html, None);
        assert!(parts.unique_text.contains("The forwarded body text"));
        assert!(!parts.unique_text.contains("From:"));
        let forwarded = parts.forwarded.expect("forwarded headers");
        assert_eq!(forwarded.from.as_deref(), Some("A"));
        assert_eq!(forwarded.subject.as_deref(), Some("X"));
    }

    // Anonymised copy of a real "Fw:" with no comment of its own: blank
    // paragraphs, a rule, then three nested header blocks.
    const EMPTY_FORWARD: &str = r#"<html><body dir="ltr"><div id="divtagdefaultwrapper" dir="ltr"><p><br></p><br><br>
<div style="font-size:12pt"><hr tabindex="-1" style="display:inline-block; width:98%">
<div id="divRplyFwdMsg" dir="ltr"><font face="Calibri"><b>From:</b> Amin M<br>
<b>Sent:</b> Wednesday, November 18, 2026 2:34 PM<br>
<b>To:</b> Reza T; Devops<br>
<b>Cc:</b> Hossein K; Mehdi L<br>
<b>Subject:</b> Re: Release - Stage 3.12</font><div>&nbsp;</div></div>
<div><div dir="ltr"><p>Done</p></div>
<hr tabindex="-1">
<div id="divRplyFwdMsg" dir="ltr"><font face="Calibri"><b>From:</b> Reza T<br>
<b>Sent:</b> Wednesday, November 18, 2026 2:24 PM<br>
<b>To:</b> Devops<br>
<b>Cc:</b> Hossein K<br>
<b>Subject:</b> Re: Release - Stage 3.12</font><div>&nbsp;</div></div>
<div><p>up</p></div></div></div></div></body></html>"#;

    #[test]
    fn a_comment_less_forward_shows_content_not_its_header() {
        let parts = sanitize_mail(EMPTY_FORWARD, Some("<html><body></body></html>"));
        assert!(
            parts.unique_text.trim().starts_with("Done"),
            "{:?}",
            parts.unique_text
        );
        assert!(!parts.unique_text.contains("From:"));
        let forwarded = parts.forwarded.expect("forwarded headers");
        assert_eq!(forwarded.from.as_deref(), Some("Amin M"));
        assert_eq!(forwarded.to, vec!["Reza T", "Devops"]);
        assert_eq!(forwarded.cc, vec!["Hossein K", "Mehdi L"]);
        assert_eq!(
            forwarded.subject.as_deref(),
            Some("Re: Release - Stage 3.12")
        );
        assert_eq!(parts.quoted.len(), 1);
        assert_eq!(parts.quoted[0].headers.from.as_deref(), Some("Reza T"));
        assert!(parts.quoted[0].text.contains("up"));
    }

    #[test]
    fn leading_blank_paragraphs_are_removed() {
        let parts = sanitize_mail(EMPTY_FORWARD, None);
        assert!(
            parts
                .unique_html
                .trim_start()
                .chars()
                .take(80)
                .collect::<String>()
                .contains("Done"),
            "{}",
            parts.unique_html
        );
    }

    #[test]
    fn a_forward_with_a_comment_keeps_the_comment_and_splits_below() {
        let html = r#"<html><body><p>Please review.</p><hr>
<div id="divRplyFwdMsg"><p><b>From:</b> Amin M<br><b>Sent:</b> Today<br><b>To:</b> Reza<br><b>Subject:</b> Plan</p></div>
<p>Original message text.</p></body></html>"#;
        let parts = sanitize_mail(html, None);
        assert!(parts.unique_text.contains("Please review"));
        assert!(!parts.unique_text.contains("Original message text"));
        assert!(parts.forwarded.is_none());
        assert_eq!(parts.quoted[0].headers.from.as_deref(), Some("Amin M"));
    }

    #[test]
    fn persian_forward_headers_become_data() {
        let html = r#"<html><body><div id="divRplyFwdMsg"><p><b>از:</b> سارا احمدی<br><b>ارسال شده:</b> یکشنبه<br><b>به:</b> مینا کریمی<br><b>موضوع:</b> گزارش</p></div><p>متن اصلی پیام.</p></body></html>"#;
        let parts = sanitize_mail(html, None);
        assert!(parts.unique_text.contains("متن اصلی پیام"));
        assert!(!parts.unique_text.contains("از:"));
        assert_eq!(parts.forwarded.unwrap().from.as_deref(), Some("سارا احمدی"));
    }

    #[test]
    fn a_header_in_a_bare_font_after_a_rule_becomes_data() {
        let html = r#"<html><body><strong><div><font>&nbsp;</font></div></strong><hr tabindex="-1">
<font face="Calibri"><b>From:</b> Sara A<br><b>Sent:</b> Sunday<br><b>To:</b> Mina<br><b>Subject:</b> Plan<br><b>Attachments:</b> a.pdf<br></font><br>
<div><p>The forwarded text here.</p></div></body></html>"#;
        let parts = sanitize_mail(html, None);
        assert!(parts.unique_text.contains("The forwarded text here"));
        assert!(!parts.unique_text.contains("From:"));
        assert_eq!(parts.forwarded.unwrap().from.as_deref(), Some("Sara A"));
    }

    #[test]
    fn a_separator_line_inside_the_header_block_is_skipped() {
        let html = r#"<html><body><p>&nbsp;</p><div><p>________________________________<br><b>From:</b> Sara A<br><b>Sent:</b> Sunday<br><b>To:</b> Mina<br><b>Subject:</b> Plan</p></div><div id="divtagdefaultwrapper"><p>Body after the rule.</p></div></body></html>"#;
        let parts = sanitize_mail(html, None);
        assert!(parts.unique_text.contains("Body after the rule"));
        assert!(!parts.unique_text.contains("From:"));
        assert!(!parts.unique_text.contains("____"));
        assert_eq!(parts.forwarded.unwrap().subject.as_deref(), Some("Plan"));
    }

    #[test]
    fn a_forward_that_is_only_a_picture_still_shows_its_header_as_data() {
        let html = r#"<html><body><hr><div id="divRplyFwdMsg"><p><b>From:</b> Sara A<br><b>Sent:</b> Sunday<br><b>To:</b> Mina<br><b>Subject:</b> Plan</p></div><div><p><img src="cid:image001.png@01D"></p></div></body></html>"#;
        let parts = sanitize_mail(html, None);
        assert!(parts.forwarded.is_some());
        assert!(!parts.unique_text.contains("From:"));
    }

    #[test]
    fn a_header_only_message_becomes_data_with_an_empty_body() {
        let html = "<html><body><div id=\"divRplyFwdMsg\"><p>From: A<br>Sent: S<br>To: B<br>Subject: X</p></div></body></html>";
        let parts = sanitize_mail(html, None);
        assert_eq!(parts.forwarded.unwrap().subject.as_deref(), Some("X"));
        assert!(parts.unique_text.trim().is_empty());
        assert!(!parts.unique_text.contains("From:"));
    }

    // Anonymised copies of two real messages that are forwards with nothing
    // written in them.
    const NESTED_EMPTY: &str = r#"<html><body dir="ltr"><hr>
<div id="divRplyFwdMsg" dir="ltr"><font><b>From:</b> Mahmood S<br><b>Sent:</b> Tuesday, February 3, 2026 12:08 PM<br><b>To:</b> Mehdi L<br><b>Subject:</b> Fw: card-account-stage</font><div>&nbsp;</div></div>
<div><div id="divtagdefaultwrapper" dir="ltr"><p><br></p><br><br><div><hr>
<div id="divRplyFwdMsg" dir="ltr"><font><b>From:</b> Amin M<br><b>Sent:</b> Tuesday, February 3, 2026 11:12 AM<br><b>To:</b> Mahmood S<br><b>Subject:</b> card-account-stage</font><div>&nbsp;</div></div>
<div><div id="divtagdefaultwrapper" dir="ltr"><p><br></p></div></div></div></div></div></body></html>"#;

    #[test]
    fn nested_header_blocks_with_no_text_become_data_and_history() {
        let parts = sanitize_mail(NESTED_EMPTY, Some("<html><body></body></html>"));
        assert!(
            parts.unique_text.trim().is_empty(),
            "{:?}",
            parts.unique_text
        );
        assert!(!parts.unique_text.contains("From:"));
        let first = parts.forwarded.expect("forwarded headers");
        assert_eq!(first.from.as_deref(), Some("Mahmood S"));
        assert_eq!(first.subject.as_deref(), Some("Fw: card-account-stage"));
        assert_eq!(parts.quoted.len(), 1);
        assert_eq!(parts.quoted[0].headers.from.as_deref(), Some("Amin M"));
        assert_eq!(
            parts.quoted[0].headers.subject.as_deref(),
            Some("card-account-stage")
        );
    }

    #[test]
    fn a_single_header_block_forward_with_no_text_becomes_data() {
        let html = r#"<html><body><p><br></p><hr><div id="divRplyFwdMsg" dir="ltr"><font><b>From:</b> Amin M<br><b>Sent:</b> Tuesday<br><b>To:</b> Mahmood S<br><b>Subject:</b> card-account-stage</font><div>&nbsp;</div></div></body></html>"#;
        let parts = sanitize_mail(html, Some("<html><body><div><p>x</p></div></body></html>"));
        assert!(
            !parts.unique_text.contains("From:"),
            "{:?}",
            parts.unique_text
        );
        assert_eq!(parts.forwarded.unwrap().from.as_deref(), Some("Amin M"));
    }

    // -----------------------------------------------------------------
    // Safety limits
    // -----------------------------------------------------------------

    fn time_sanitize(input: &str) -> MailContentParts {
        let started = std::time::Instant::now();
        let parts = sanitize_mail(input, None);
        let ceiling = if cfg!(debug_assertions) {
            std::time::Duration::from_secs(15)
        } else {
            std::time::Duration::from_secs(1)
        };
        assert!(
            started.elapsed() < ceiling,
            "sanitize_mail took {:?}",
            started.elapsed()
        );
        parts
    }

    #[test]
    fn over_limit_nested_block_is_simplified_and_keeps_its_text() {
        let depth = 20_000;
        let input = format!(
            "{}deep text{}",
            "<div>".repeat(depth),
            "</div>".repeat(depth)
        );

        let parts = time_sanitize(&input);
        assert!(parts.simplified);
        assert!(parts.unique_text.contains("deep text"));
        assert!(parts.full_text.contains("deep text"));
        assert!(parts.unique_html.contains("deep text"));
        assert!(parts.quoted.is_empty());
        assert_eq!(parts.split, SplitKind::None);
    }

    #[test]
    fn over_limit_nested_inline_is_simplified_and_keeps_its_text() {
        let depth = 20_000;
        let input = format!("{}inline text{}", "<b>".repeat(depth), "</b>".repeat(depth));

        let parts = time_sanitize(&input);
        assert!(parts.simplified);
        assert!(parts.unique_text.contains("inline text"));
        assert!(parts.full_text.contains("inline text"));
    }

    #[test]
    fn over_limit_leading_header_in_nesting_is_simplified_and_keeps_its_text() {
        let depth = 5_000;
        let header = "<div id=\"divRplyFwdMsg\"><p><b>From:</b> a<br><b>Sent:</b> b<br><b>To:</b> c<br><b>Subject:</b> d</p></div>";
        let input = format!(
            "{}<hr>{}<p>forwarded body text</p>{}",
            "<span>".repeat(depth),
            header,
            "</span>".repeat(depth)
        );

        let parts = time_sanitize(&input);
        assert!(parts.simplified);
        assert!(parts.unique_text.contains("forwarded body text"));
        // The header is text now: over-limit bodies skip the forwarded strip.
        assert!(parts.forwarded.is_none());
    }

    #[test]
    fn over_limit_many_siblings_is_simplified_and_keeps_its_text() {
        let input = format!(
            "<html><body>{}</body></html>",
            "<div>sibling text</div>".repeat(20_000)
        );

        let parts = time_sanitize(&input);
        assert!(parts.simplified);
        assert!(parts.unique_text.contains("sibling text"));
    }

    #[test]
    fn normal_mail_is_not_marked_simplified() {
        let parts = sanitize_mail(OWA_WRAPPED, None);
        assert!(!parts.simplified);

        let parts = sanitize_mail("<p>Just a normal message.</p>", None);
        assert!(!parts.simplified);
    }

    #[test]
    fn flattening_does_not_copy_script_text_into_the_body() {
        let depth = 20_000;
        let input = format!(
            "{}<p>real text</p><script>alert('secret')</script>{}",
            "<div>".repeat(depth),
            "</div>".repeat(depth)
        );

        let parts = time_sanitize(&input);
        assert!(parts.simplified);
        assert!(parts.unique_text.contains("real text"));
        assert!(!parts.unique_text.contains("secret"));
        assert!(!parts.unique_html.contains("secret"));
        assert!(!parts.full_html.contains("<script"));
    }

    #[test]
    fn plain_sanitize_also_flattens_over_limit_input() {
        let depth = 20_000;
        let input = format!("{}plain text{}", "<b>".repeat(depth), "</b>".repeat(depth));

        let body = sanitize(&input);
        assert!(body.text.contains("plain text"));
        assert!(body.html.contains("plain text"));
        assert!(!body.html.contains("<b>"));
        assert!(!body.html.contains("<script"));
    }
}
