use std::borrow::Cow;

/// Whether `c` is removed from mail text before display or model use.
///
/// The policy follows the platform plan: remove bidi overrides (U+202A to
/// U+202E), zero-width space (U+200B), word joiner (U+2060), BOM/ZWNBSP
/// (U+FEFF), Unicode tag characters (U+E0000 to U+E007F), and control
/// characters other than tab, newline, and carriage return.
///
/// ZWNJ (U+200C), ZWJ (U+200D), LRM (U+200E), RLM (U+200F), and the bidi
/// isolates (U+2066 to U+2069) are kept because Persian and mixed-direction
/// text needs them.
pub fn is_unsafe_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{202A}'..='\u{202E}'
            | '\u{200B}'
            | '\u{2060}'
            | '\u{FEFF}'
            | '\u{E0000}'..='\u{E007F}'
    ) || (c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
}

/// Removes unsafe formatting characters from `input`.
///
/// Returns a borrowed value when nothing needs to change.
pub fn strip_unsafe_format_chars(input: &str) -> Cow<'_, str> {
    if !input.chars().any(is_unsafe_format_char) {
        return Cow::Borrowed(input);
    }

    Cow::Owned(
        input
            .chars()
            .filter(|c| !is_unsafe_format_char(*c))
            .collect(),
    )
}

/// Whether `c` is an Arabic presentation form that NFKC can turn back into
/// ordinary letters.
///
/// PDF extraction commonly leaves presentation forms (U+FB50 to U+FDFF and
/// U+FE70 to U+FEFF) behind. They are normalized only in the model-facing copy,
/// never in the HTML shown to the reader.
pub fn is_arabic_presentation_form(c: char) -> bool {
    matches!(c, '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

/// NFKC-normalizes runs of Arabic presentation forms, leaving all other text
/// exactly as written.
///
/// Returns a borrowed value when there is nothing to normalize.
pub fn normalize_arabic_presentation_forms(input: &str) -> Cow<'_, str> {
    use unicode_normalization::UnicodeNormalization;

    if !input.chars().any(is_arabic_presentation_form) {
        return Cow::Borrowed(input);
    }

    let mut out = String::with_capacity(input.len());
    let mut run = String::new();

    for ch in input.chars() {
        if is_arabic_presentation_form(ch) {
            run.push(ch);
        } else {
            if !run.is_empty() {
                out.extend(run.nfkc());
                run.clear();
            }
            out.push(ch);
        }
    }
    if !run.is_empty() {
        out.extend(run.nfkc());
    }

    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_the_policy_set() {
        for c in [
            '\u{202A}',
            '\u{202B}',
            '\u{202C}',
            '\u{202D}',
            '\u{202E}',
            '\u{200B}',
            '\u{2060}',
            '\u{FEFF}',
            '\u{E0000}',
            '\u{E0041}',
            '\u{E007F}',
            '\u{0000}',
            '\u{0007}',
        ] {
            assert!(is_unsafe_format_char(c), "{c:?} should be removed");
        }
    }

    #[test]
    fn keeps_persian_and_whitespace_characters() {
        for c in [
            '\u{200C}', '\u{200D}', '\u{200E}', '\u{200F}', '\u{2066}', '\u{2067}', '\u{2068}',
            '\u{2069}', '\u{061C}', '\t', '\n', '\r', 'س', 'A',
        ] {
            assert!(!is_unsafe_format_char(c), "{c:?} should be kept");
        }
    }

    #[test]
    fn normalizes_arabic_presentation_forms_only_when_present() {
        assert!(matches!(
            normalize_arabic_presentation_forms("سلام"),
            Cow::Borrowed(_)
        ));

        let normalized = normalize_arabic_presentation_forms("\u{FDFA}");
        assert!(!normalized.contains('\u{FDFA}'));
        assert!(normalized.contains("صلى"));

        // Other compatibility characters are outside the policy range and must
        // stay exactly as written.
        assert_eq!(normalize_arabic_presentation_forms("\u{FB01}"), "\u{FB01}");
    }
}
