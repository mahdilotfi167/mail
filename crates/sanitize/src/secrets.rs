//! Hides secrets and passwords in text that is about to be sent to a model.
//!
//! The rule set is deliberately narrow: it covers private keys, passwords,
//! API keys and tokens, credentials embedded in URLs, payment-card numbers and
//! one-time codes. Names, addresses, phone numbers, dates, amounts, order
//! numbers and ordinary prose are left exactly as written.
//!
//! Every hidden value becomes a placeholder such as `[hidden: token]` or
//! `[hidden: token #2]`. Numbers are scoped to one [`SecretRedactor`], so the
//! same redactor must be reused for the whole outgoing request. Running the
//! same redactor twice over its own output is idempotent.
//!
//! This is a safety net, not a guarantee. It only recognizes the shapes listed
//! in this module; an unsupported secret can still be sent. The caller should
//! show the user what was hidden, explain that hidden text is not sent, and
//! avoid promising complete redaction in UI copy.

use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::OnceLock;

use regex::Regex;

/// The kinds of values this module hides.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SecretCategory {
    /// A PEM or OpenSSH private-key block.
    PrivateKey,
    /// A password or passphrase written as a labelled value.
    Password,
    /// An API key, access token, JWT, or bearer credential.
    Token,
    /// A password or sensitive value embedded in a URL.
    Credential,
    /// A payment-card number that passes the Luhn check.
    CardNumber,
    /// A one-time or verification code.
    Code,
}

impl SecretCategory {
    /// Every category, in display order.
    pub const ALL: [Self; 6] = [
        Self::PrivateKey,
        Self::Password,
        Self::Token,
        Self::Credential,
        Self::CardNumber,
        Self::Code,
    ];

    /// The label used inside a placeholder.
    pub fn label(self) -> &'static str {
        match self {
            Self::PrivateKey => "private key",
            Self::Password => "password",
            Self::Token => "token",
            Self::Credential => "credential",
            Self::CardNumber => "card number",
            Self::Code => "code",
        }
    }
}

/// How many values were hidden, per category.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RedactionCounts {
    by_category: BTreeMap<SecretCategory, usize>,
}

impl RedactionCounts {
    /// The number of hidden values in `category`.
    pub fn get(&self, category: SecretCategory) -> usize {
        self.by_category.get(&category).copied().unwrap_or(0)
    }

    /// The number of hidden values across all categories.
    pub fn total(&self) -> usize {
        self.by_category.values().sum()
    }

    /// Whether nothing was hidden.
    pub fn is_empty(&self) -> bool {
        self.by_category.is_empty()
    }

    /// Every category that has at least one hidden value.
    pub fn iter(&self) -> impl Iterator<Item = (SecretCategory, usize)> + '_ {
        self.by_category
            .iter()
            .map(|(category, count)| (*category, *count))
    }

    /// Add another result's counts to this one.
    pub fn merge(&mut self, other: &Self) {
        for (category, count) in &other.by_category {
            *self.by_category.entry(*category).or_insert(0) += *count;
        }
    }
}

/// The result of a one-shot redaction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RedactedText {
    /// The text with secrets replaced by placeholders.
    pub text: String,
    /// How many values were hidden, per category.
    pub counts: RedactionCounts,
}

/// Hides secrets in one outgoing request.
///
/// Reuse the same value for every text field of a request so placeholder
/// numbers stay stable and the model can refer to "the second token".
#[derive(Clone, Debug)]
pub struct SecretRedactor {
    enabled: bool,
    /// A hash of the original value, never the value itself, keyed by category.
    seen: HashMap<(SecretCategory, u64), String>,
    next_index: BTreeMap<SecretCategory, usize>,
    counts: RedactionCounts,
}

impl Default for SecretRedactor {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretRedactor {
    /// A redactor with hiding enabled.
    pub fn new() -> Self {
        Self {
            enabled: true,
            seen: HashMap::new(),
            next_index: BTreeMap::new(),
            counts: RedactionCounts::default(),
        }
    }

    /// A redactor that passes text through unchanged.
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            ..Self::new()
        }
    }

    /// Turn hiding on or off.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Whether hiding is on.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The counts accumulated so far.
    pub fn counts(&self) -> &RedactionCounts {
        &self.counts
    }

    /// Hide secrets in `input` and return the model-facing text.
    pub fn redact(&mut self, input: &str) -> String {
        if !self.enabled || input.is_empty() {
            return input.to_owned();
        }
        // Order matters: hide a whole PEM block before its inner text, and
        // hide a URL password before treating it as a token-like value.
        let mut text = self.private_keys(input);
        text = self.url_credentials(&text);
        text = self.bearer_tokens(&text);
        text = self.api_tokens(&text);
        text = self.passwords(&text);
        text = self.card_numbers(&text);
        self.one_time_codes(&text)
    }

    fn hide(&mut self, category: SecretCategory, value: &str) -> String {
        *self.counts.by_category.entry(category).or_insert(0) += 1;
        let key = (category, fingerprint(value));
        if let Some(placeholder) = self.seen.get(&key) {
            return placeholder.clone();
        }
        let index = {
            let next = self.next_index.entry(category).or_insert(0);
            *next += 1;
            *next
        };
        let placeholder = placeholder(category, index);
        self.seen.insert(key, placeholder.clone());
        placeholder
    }

    fn private_keys(&mut self, input: &str) -> String {
        replace_matches(private_key_regex(), input, |captures| {
            let value = captures.get(0)?;
            Some(self.hide(SecretCategory::PrivateKey, value.as_str()))
        })
    }

    fn url_credentials(&mut self, input: &str) -> String {
        let text = replace_capture(url_password_regex(), 2, input, |value| {
            (!is_placeholder(value)).then(|| self.hide(SecretCategory::Credential, value))
        });
        replace_capture(url_query_regex(), 2, &text, |value| {
            (!is_placeholder(value)).then(|| self.hide(SecretCategory::Credential, value))
        })
    }

    fn bearer_tokens(&mut self, input: &str) -> String {
        replace_capture(bearer_regex(), 2, input, |value| {
            Some(self.hide(SecretCategory::Token, value))
        })
    }

    fn api_tokens(&mut self, input: &str) -> String {
        replace_matches(token_regex(), input, |captures| {
            let value = captures.get(0)?;
            Some(self.hide(SecretCategory::Token, value.as_str()))
        })
    }

    fn passwords(&mut self, input: &str) -> String {
        let text = replace_capture(password_regex(), 2, input, |value| {
            (!is_placeholder(value)).then(|| self.hide(SecretCategory::Password, value))
        });
        let text = replace_capture(passphrase_regex(), 1, &text, |value| {
            (!is_placeholder(value)).then(|| self.hide(SecretCategory::Password, value))
        });
        replace_capture(persian_password_regex(), 1, &text, |value| {
            (!is_placeholder(value)).then(|| self.hide(SecretCategory::Password, value))
        })
    }

    fn card_numbers(&mut self, input: &str) -> String {
        replace_matches(card_regex(), input, |captures| {
            let value = captures.get(0)?;
            let before = input[..value.start()].chars().next_back();
            let after = input[value.end()..].chars().next();
            // Do not take a slice out of a longer digit run.
            if before.is_some_and(is_secret_digit) || after.is_some_and(is_secret_digit) {
                return None;
            }
            let digits: String = value
                .as_str()
                .chars()
                .filter_map(digit_value)
                .map(|digit| char::from_digit(digit, 10).unwrap_or('0'))
                .collect();
            if !(13..=19).contains(&digits.len()) || !passes_luhn(&digits) {
                return None;
            }
            Some(self.hide(SecretCategory::CardNumber, value.as_str()))
        })
    }

    fn one_time_codes(&mut self, input: &str) -> String {
        let text = replace_capture(one_time_code_regex(), 1, input, |value| {
            Some(self.hide(SecretCategory::Code, value))
        });
        replace_capture(persian_one_time_code_regex(), 1, &text, |value| {
            Some(self.hide(SecretCategory::Code, value))
        })
    }
}

/// Hide secrets in one text with a fresh redactor.
///
/// Use [`SecretRedactor`] directly when several fields belong to one request.
pub fn redact_secrets(input: &str) -> RedactedText {
    let mut redactor = SecretRedactor::new();
    let text = redactor.redact(input);
    RedactedText {
        text,
        counts: redactor.counts.clone(),
    }
}

fn placeholder(category: SecretCategory, index: usize) -> String {
    if index == 1 {
        format!("[hidden: {}]", category.label())
    } else {
        format!("[hidden: {} #{}]", category.label(), index)
    }
}

/// Replaces `group` inside every match, keeping the rest of the match intact.
///
/// `replacement` returns `None` to keep the original value.
fn replace_capture<F>(regex: &Regex, group: usize, input: &str, mut replacement: F) -> String
where
    F: FnMut(&str) -> Option<String>,
{
    replace_matches(regex, input, |captures| {
        let whole = captures.get(0)?;
        let target = captures.get(group)?;
        let mut out = String::with_capacity(whole.len());
        out.push_str(&input[whole.start()..target.start()]);
        match replacement(target.as_str()) {
            Some(value) => out.push_str(&value),
            None => out.push_str(target.as_str()),
        }
        out.push_str(&input[target.end()..whole.end()]);
        Some(out)
    })
}

/// Replaces every whole match. `replacement` returns `None` to keep the text.
fn replace_matches<'h, F>(regex: &Regex, input: &'h str, mut replacement: F) -> String
where
    F: FnMut(&regex::Captures<'h>) -> Option<String>,
{
    let mut out = String::with_capacity(input.len());
    let mut last = 0;
    for captures in regex.captures_iter(input) {
        let Some(whole) = captures.get(0) else {
            continue;
        };
        if whole.start() < last {
            continue;
        }
        out.push_str(&input[last..whole.start()]);
        match replacement(&captures) {
            Some(value) => out.push_str(&value),
            None => out.push_str(whole.as_str()),
        }
        last = whole.end();
    }
    out.push_str(&input[last..]);
    out
}

fn fingerprint(value: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn is_placeholder(value: &str) -> bool {
    value.starts_with("[hidden:")
}

fn is_secret_digit(c: char) -> bool {
    digit_value(c).is_some()
}

fn digit_value(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some(c as u32 - '0' as u32),
        '\u{06F0}'..='\u{06F9}' => Some(c as u32 - 0x06F0),
        '\u{0660}'..='\u{0669}' => Some(c as u32 - 0x0660),
        _ => None,
    }
}

fn passes_luhn(digits: &str) -> bool {
    let mut sum = 0u32;
    let mut double = false;
    for c in digits.chars().rev() {
        let Some(mut digit) = c.to_digit(10) else {
            return false;
        };
        if double {
            digit *= 2;
            if digit > 9 {
                digit -= 9;
            }
        }
        sum += digit;
        double = !double;
    }
    sum % 10 == 0
}

/// Digits from the ASCII, Persian and Arabic-Indic ranges.
const DIGITS: &str = r"0-9\x{06F0}-\x{06F9}\x{0660}-\x{0669}";
/// Zero-width non-joiner and joiner, which Persian labels sometimes contain.
const ZERO_WIDTH: &str = r"\x{200c}\x{200d}";

fn private_key_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(
            r"(?s)-----BEGIN [A-Z0-9 ]{0,80}PRIVATE KEY(?: BLOCK)?-----.*?-----END [A-Z0-9 ]{0,80}PRIVATE KEY(?: BLOCK)?-----",
        )
        .expect("private key pattern")
    })
}

fn url_password_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"(?i)\b([a-z][a-z0-9+.-]{1,15}://[^\s/?#:@]{1,256}):([^\s/?#@]{1,256})@")
            .expect("URL password pattern")
    })
}

fn url_query_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(
            r#"(?i)([?&;](?:access_token|token|key|sig|signature|x-amz-signature)=)([^&\s#"']+)"#,
        )
        .expect("URL query pattern")
    })
}

fn bearer_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"(?i)\b(Authorization\s*:\s*Bearer\s+)([A-Za-z0-9._~+/=-]{8,})")
            .expect("bearer pattern")
    })
}

fn token_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:sk-[a-z0-9_-]{16,}|ghp_[a-z0-9]{20,}|github_pat_[a-z0-9_]{20,}|xox[baprs]-[a-z0-9-]{10,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{30,}|eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,})\b",
        )
        .expect("token pattern")
    })
}

fn password_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"(?i)\b(password|passwd|pwd)\s*[:=]\s*([^\s,;]{1,256})")
            .expect("password pattern")
    })
}

fn passphrase_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"(?i)\bpassphrase\b(?:[ \t]*[:=][ \t]*|[ \t]+)([^\n]{1,256})")
            .expect("passphrase pattern")
    })
}

fn persian_password_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(&format!(
            r"(?:رمز[\s{ZERO_WIDTH}]*عبور|کلمه[\s{ZERO_WIDTH}]*عبور|گذرواژه|پسورد)\s*[:=]\s*([^\s,;]{{1,256}})"
        ))
        .expect("Persian password pattern")
    })
}

fn card_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(&format!(r"[{DIGITS}](?:[ -]?[{DIGITS}]){{12,18}}")).expect("card pattern")
    })
}

fn one_time_code_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(&format!(
            r"(?i)\b(?:code|otp|verification|passcode)\b[^\n\[\d]{{0,24}}?([{DIGITS}]{{4,8}})(?:[^\d]|$)"
        ))
        .expect("one-time code pattern")
    })
}

fn persian_one_time_code_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(&format!(
            r"(?:کد[\s{ZERO_WIDTH}]*تایید|رمز[\s{ZERO_WIDTH}]*یک[\s{ZERO_WIDTH}]*بار[\s{ZERO_WIDTH}]*مصرف)[^\n\[\d]{{0,24}}?([{DIGITS}]{{4,8}})(?:[^\d]|$)"
        ))
        .expect("Persian one-time code pattern")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_private_key_blocks() {
        let text = "before\n-----BEGIN OPENSSH PRIVATE KEY-----\nMIIEowIBAAKCAQEA\n-----END OPENSSH PRIVATE KEY-----\nafter";
        let redacted = redact_secrets(text);
        assert!(!redacted.text.contains("MIIEowIBAAKCAQEA"));
        assert!(redacted.text.contains("[hidden: private key]"));
        assert!(redacted.text.contains("before"));
        assert!(redacted.text.contains("after"));
    }

    #[test]
    fn hides_english_and_persian_passwords() {
        for (input, expected) in [
            ("password: hunter2", "password: [hidden: password]"),
            ("pwd=abc123", "pwd=[hidden: password]"),
            ("passwd: s3cret!", "passwd: [hidden: password]"),
            ("passphrase correct horse", "passphrase [hidden: password]"),
            ("رمز عبور: abc123", "رمز عبور: [hidden: password]"),
            ("کلمه عبور=abc123", "کلمه عبور=[hidden: password]"),
            ("گذرواژه: abc123", "گذرواژه: [hidden: password]"),
            ("پسورد: abc123", "پسورد: [hidden: password]"),
        ] {
            let redacted = redact_secrets(input);
            assert_eq!(redacted.text, expected, "{input}");
            assert_eq!(redacted.counts.get(SecretCategory::Password), 1, "{input}");
        }
    }

    #[test]
    fn hides_tokens_and_bearer_headers() {
        let inputs = [
            "sk-abcdefghijklmnopqrstuvwxyz",
            "sk-or-v1-abcdefghijklmnopqrstuvwxyz",
            "ghp_abcdefghijklmnopqrstuvwxyz1234",
            "github_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuvwxyz",
            "xoxb-1234567890-abcdef",
            "AKIAIOSFODNN7EXAMPLE",
            "AIzaSyA1234567890abcdefghijklmnopqrstu",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.signature123",
        ];
        for input in inputs {
            let redacted = redact_secrets(input);
            assert!(!redacted.text.contains(input), "{input}");
            assert!(redacted.text.contains("[hidden: token]"), "{input}");
        }

        let redacted = redact_secrets("Authorization: Bearer abcdefghijklmnop");
        assert_eq!(redacted.text, "Authorization: Bearer [hidden: token]");

        // RTL prose on both sides stays untouched.
        let redacted = redact_secrets("سلام sk-abcdefghijklmnopqrstuvwxyz دنیا");
        assert!(redacted.text.starts_with("سلام "));
        assert!(redacted.text.ends_with(" دنیا"));
        assert!(redacted.text.contains("[hidden: token]"));
    }

    #[test]
    fn hides_url_credentials_and_link_parameters() {
        let redacted = redact_secrets("visit https://alice:s3cret@example.test/path now");
        assert!(!redacted.text.contains("s3cret"));
        assert!(
            redacted
                .text
                .contains("https://alice:[hidden: credential]@example.test/path")
        );

        let redacted =
            redact_secrets("https://example.test/file?token=abc123&x=1&X-Amz-Signature=deadbeef");
        assert!(!redacted.text.contains("abc123"));
        assert!(!redacted.text.contains("deadbeef"));
        assert!(redacted.text.contains("https://example.test/file?"));
        assert!(redacted.text.contains("&x=1"));
        assert!(redacted.text.contains("token=[hidden: credential]"));
    }

    #[test]
    fn hides_card_numbers_that_pass_luhn() {
        for input in [
            "card 4111 1111 1111 1111 end",
            "card 4111-1111-1111-1111 end",
            "card 4111111111111111 end",
        ] {
            let redacted = redact_secrets(input);
            assert!(redacted.text.contains("[hidden: card number]"), "{input}");
            assert_eq!(
                redacted.counts.get(SecretCategory::CardNumber),
                1,
                "{input}"
            );
        }

        // Persian digits are normalized before the Luhn check.
        let redacted = redact_secrets("کارت ۴۱۱۱ ۱۱۱۱ ۱۱۱۱ ۱۱۱۱");
        assert!(redacted.text.contains("[hidden: card number]"));
    }

    #[test]
    fn hides_one_time_codes() {
        for input in [
            "Your verification code is 123456",
            "OTP: 98765432",
            "code 1234",
            "your passcode is 12345678",
            "کد تایید: ۱۲۳۴۵۶",
            "رمز یکبار مصرف 987654",
        ] {
            let redacted = redact_secrets(input);
            assert!(redacted.text.contains("[hidden: code]"), "{input}");
            assert_eq!(redacted.counts.get(SecretCategory::Code), 1, "{input}");
        }
    }

    #[test]
    fn leaves_harmless_data_alone() {
        let inputs = [
            "Git commit 3f786850e387550fdab836ed7e6dc881de23001b",
            "UUID 123e4567-e89b-12d3-a456-426614174000",
            "card 1234 5678 9012 3456 fails Luhn",
            "order number 1234567890123456",
            "IBAN DE89370400440532013000",
            "hash 0123456789abcdef0123456789abcdef01234567",
            "amount $1,234.56 on 2026-12-11",
            "call +1 555 0100 or write sara@example.test",
            "The password policy changed last week.",
            "Invoice 9876543210 is due.",
        ];
        for input in inputs {
            let redacted = redact_secrets(input);
            assert_eq!(redacted.text, input, "{input}");
            assert!(redacted.counts.is_empty(), "{input}");
        }
    }

    #[test]
    fn numbers_are_stable_and_repeated_values_reuse_their_placeholder() {
        let mut redactor = SecretRedactor::new();
        let text = redactor.redact(
            "password: first, password: second, password: first, \
             Authorization: Bearer abcdefghijklmnop, \
             Authorization: Bearer qrstuvwxyzabcdef",
        );
        assert!(text.contains("password: [hidden: password]"));
        assert!(text.contains("password: [hidden: password #2]"));
        assert!(text.contains("[hidden: token]"));
        assert!(text.contains("[hidden: token #2]"));
        assert_eq!(text.matches("[hidden: password]").count(), 2);
        assert_eq!(redactor.counts().get(SecretCategory::Password), 3);
        assert_eq!(redactor.counts().get(SecretCategory::Token), 2);
    }

    #[test]
    fn redaction_is_idempotent() {
        let inputs = [
            "password: hunter2",
            "رمز عبور: abc123",
            "https://alice:s3cret@example.test/?token=abc123",
            "card 4111 1111 1111 1111",
            "Your verification code is 123456",
            "Authorization: Bearer abcdefghijklmnop",
        ];
        for input in inputs {
            let once = redact_secrets(input);
            let twice = redact_secrets(&once.text);
            assert_eq!(twice.text, once.text, "{input}");
        }
    }

    #[test]
    fn disabling_passes_text_through() {
        let mut redactor = SecretRedactor::disabled();
        let text = "password: hunter2 and sk-abcdefghijklmnopqrstuvwxyz";
        assert_eq!(redactor.redact(text), text);
        assert!(redactor.counts().is_empty());
    }

    #[test]
    fn worst_case_input_finishes() {
        let input = "9".repeat(200_000) + " password: hidden";
        let redacted = redact_secrets(&input);
        assert!(redacted.text.contains("[hidden: password]"));
        assert_eq!(redacted.counts.total(), 1);
    }
}
