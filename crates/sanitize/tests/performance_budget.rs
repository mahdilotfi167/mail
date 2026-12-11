//! Resource-budget tests for hostile mail shapes.
//!
//! The inputs here are abstract nesting and repetition budgets, not exploit
//! payloads. They prove the sanitizer returns in bounded time and keeps the
//! text when it has to flatten a body.

use std::time::{Duration, Instant};

use mail_agent_sanitize::{MailContentParts, sanitize_mail};

/// A generous ceiling, per the plan: never raise it to make a test pass.
fn ceiling() -> Duration {
    if cfg!(debug_assertions) {
        Duration::from_secs(15)
    } else {
        Duration::from_secs(1)
    }
}

/// Stays below `MAX_HTML_DEPTH` (128) and `MAX_HTML_ELEMENTS` (10,000) once the
/// parser's `html`, `head` and `body` wrappers are counted.
const DEPTH: usize = 120;
const FILLER: usize = 9_700;

fn filler() -> String {
    "<div>filler text</div>".repeat(FILLER)
}

fn assert_fast_and_full(name: &str, input: &str, needle: &str) -> MailContentParts {
    let started = Instant::now();
    let parts = sanitize_mail(input, None);
    let elapsed = started.elapsed();

    assert!(
        !parts.simplified,
        "{name} is within the limits and must not be flattened"
    );
    let preview: String = parts.unique_text.chars().take(200).collect();
    assert!(
        parts.unique_text.contains(needle),
        "{name} lost its text; unique text starts with {preview:?}"
    );
    let budget = ceiling();
    assert!(
        elapsed < budget,
        "{name} took {elapsed:?}, over the {budget:?} budget"
    );
    parts
}

#[test]
fn largest_nested_block_within_limits_finishes_in_budget() {
    let input = format!(
        "<html><body>{}nested block text{}{}</body></html>",
        "<div>".repeat(DEPTH),
        "</div>".repeat(DEPTH),
        filler()
    );
    assert_fast_and_full("nested block", &input, "nested block text");
}

#[test]
fn largest_nested_inline_within_limits_finishes_in_budget() {
    let input = format!(
        "<html><body>{}nested inline text{}{}</body></html>",
        "<b>".repeat(DEPTH),
        "</b>".repeat(DEPTH),
        filler()
    );
    assert_fast_and_full("nested inline", &input, "nested inline text");
}

#[test]
fn largest_leading_header_in_nesting_within_limits_finishes_in_budget() {
    let header = "<div id=\"divRplyFwdMsg\"><p><b>From:</b> a<br><b>Sent:</b> b<br><b>To:</b> c<br><b>Subject:</b> d</p></div>";
    let input = format!(
        "<html><body>{}<hr>{}<p>forwarded body text</p>{}{}</body></html>",
        "<span>".repeat(DEPTH),
        header,
        "</span>".repeat(DEPTH),
        filler()
    );
    let parts = assert_fast_and_full("leading header in nesting", &input, "forwarded body text");
    let forwarded = parts.forwarded.expect("structured forwarded header");
    assert_eq!(forwarded.from.as_deref(), Some("a"));
    assert_eq!(forwarded.subject.as_deref(), Some("d"));
}

#[test]
fn largest_many_siblings_within_limits_finishes_in_budget() {
    let input = format!(
        "<html><body><p>reply text</p>{}</body></html>",
        "<div>sibling text</div>".repeat(FILLER)
    );
    assert_fast_and_full("many siblings", &input, "reply text");
}

/// Scaling probe for the shapes that used to be quadratic.
///
/// The pre-fix splitter cost was depth times body size because `split_children`
/// and `split_node` called `subtree_contains` at every level. Registering the
/// marker's ancestors once, and rejecting over-limit bodies before the split,
/// removed that cost. This probe prints the timings and fails only if a run is
/// far outside its budget, so it stays a useful regression check rather than a
/// flaky timing assertion.
#[test]
#[ignore = "release-mode scaling probe; run with --release -- --ignored --nocapture"]
fn sanitize_probe_shapes_do_not_scale_quadratically() {
    let header = "<div id=\"divRplyFwdMsg\"><p><b>From:</b> a<br><b>Sent:</b> b<br><b>To:</b> c<br><b>Subject:</b> d</p></div>";

    for depth in [400usize, 800, 1_600] {
        let nested = format!(
            "<html><body>{}<p>my reply</p>{}<p>old text</p>{}</body></html>",
            "<div>".repeat(depth),
            header,
            "</div>".repeat(depth)
        );
        let lead = format!(
            "<html><body>{}<hr>{}<p>forwarded text</p>{}</body></html>",
            "<span>".repeat(depth),
            header,
            "</span>".repeat(depth)
        );

        for (name, input) in [("nested split", nested), ("leading header", lead)] {
            let started = Instant::now();
            let parts = sanitize_mail(&input, None);
            let elapsed = started.elapsed();
            assert!(parts.simplified, "{name} at depth {depth} must flatten");
            assert!(
                elapsed < Duration::from_secs(1),
                "{name} at depth {depth}: {elapsed:?}"
            );
            println!(
                "{name} depth={depth} bytes={} elapsed={elapsed:?}",
                input.len()
            );
        }
    }
}
