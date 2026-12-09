//! Search normalization shared by the FTS index and query builder.
//!
//! This is the Rust port of `scripts/owa-mock/search.mjs` (now under
//! `legacy/extension/`) with the additional Unicode compatibility fold that the
//! mock gets from JavaScript's `String.prototype.normalize("NFKC")`.
//!
//! The same function must be used before writing an FTS row and before building
//! a query expression. Callers only need [`normalize_for_search`] or
//! [`fts_expression`]; the index code calls the former internally.

use unicode_normalization::UnicodeNormalization;

/// Fold text for search: NFKC, Persian/Arabic letter unification, digit
/// normalization, removal of joiners, diacritics and bidi controls, lowercasing
/// and whitespace collapse.
pub fn normalize_for_search(input: &str) -> String {
    // NFKC folds Arabic presentation forms and compatibility characters before
    // the direct letter substitutions below.
    let folded: String = input.nfkc().collect();
    let mut output = String::with_capacity(folded.len());
    let mut previous_space = false;

    for character in folded.chars() {
        let mapped = match character {
            // Arabic yeh and alef maksura become Persian yeh.
            '\u{064A}' | '\u{0649}' => Some('\u{06CC}'),
            // Arabic kaf becomes Persian kaf.
            '\u{0643}' => Some('\u{06A9}'),
            // Zero-width characters, bidi controls and the BOM are not searchable.
            '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}' => None,
            // Arabic diacritics and tatweel add no search value.
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' => None,
            // Persian and Arabic-Indic digits to ASCII digits.
            '\u{06F0}'..='\u{06F9}' => char::from_u32('0' as u32 + (character as u32 - 0x06F0)),
            '\u{0660}'..='\u{0669}' => char::from_u32('0' as u32 + (character as u32 - 0x0660)),
            other => Some(other),
        };

        let Some(mapped) = mapped else {
            continue;
        };

        if mapped.is_whitespace() {
            if !previous_space {
                output.push(' ');
                previous_space = true;
            }
        } else {
            for lower in mapped.to_lowercase() {
                output.push(lower);
            }
            previous_space = false;
        }
    }

    output.trim().to_string()
}

/// Build an FTS5 `MATCH` expression from free text.
///
/// Terms are normalized with [`normalize_for_search`] and quoted, then combined
/// with `AND`. Returns `None` for empty or whitespace-only input. Quotes inside
/// a term are doubled so user input cannot break out of the quoted term.
pub fn fts_expression(query: &str) -> Option<String> {
    let normalized = normalize_for_search(query);
    let terms: Vec<String> = normalized
        .split_whitespace()
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect();

    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" AND "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unifies_persian_letter_variants() {
        assert_eq!(normalize_for_search("همكاري"), "همکاری");
        assert_eq!(normalize_for_search("موسى"), "موسی");
        assert_eq!(normalize_for_search("كتاب"), "کتاب");
    }

    #[test]
    fn removes_joiners_diacritics_and_bidi_controls() {
        assert_eq!(normalize_for_search("می\u{200C}خواهم"), "میخواهم");
        assert_eq!(normalize_for_search("كَتَبَ"), "کتب");
        assert_eq!(normalize_for_search("\u{202B}پروژه\u{202C}"), "پروژه");
        assert_eq!(normalize_for_search("کـــتاب"), "کتاب");
    }

    #[test]
    fn folds_digits_and_whitespace() {
        assert_eq!(normalize_for_search("۱۲۳ ٤٥٦"), "123 456");
        assert_eq!(normalize_for_search("  a\n\t b  "), "a b");
        assert_eq!(normalize_for_search("۲۰۲۶-۱۲-۰۹"), "2026-12-09");
    }

    #[test]
    fn applies_nfkc_and_lowercase() {
        assert_eq!(normalize_for_search("ﻛﺎﺭ"), "کار");
        assert_eq!(normalize_for_search("Project"), "project");
        assert_eq!(normalize_for_search("İSTANBUL"), "i\u{307}stanbul");
    }

    #[test]
    fn builds_quoted_and_expression() {
        assert_eq!(
            fts_expression("جلسه پروژه"),
            Some("\"جلسه\" AND \"پروژه\"".to_string())
        );
        assert_eq!(fts_expression("a\"b"), Some("\"a\"\"b\"".to_string()));
        assert_eq!(fts_expression("   "), None);
    }
}
