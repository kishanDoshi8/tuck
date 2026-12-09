//! Dotted keys such as `postgres.local.password`.
//!
//! A good key reads as `topic.context.field` (docs/SPEC.md, "Naming keys"),
//! e.g. `github.work.token` or `stripe.test.secret_key`.
//!
//! Key rules from the spec:
//! - segments are joined by `.` and none may be empty
//! - a segment holds ASCII letters, digits, `_` and `-`; case is kept as typed
//!   (`GitHub.work.token`) but search and uniqueness ignore case
//! - `:` `*` `!` `@` `#` `;` and spaces are reserved for the grammar and
//!   never appear in keys

use std::fmt;

use thiserror::Error;

/// A validated, dotted key such as `postgres.local.password`.
///
/// The field is private, so [`Key::parse`] is the only constructor and an
/// invalid key cannot exist.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    segments: Vec<String>,
}

impl Key {
    /// Validates `input` and splits it into segments.
    ///
    /// # Errors
    /// Returns a [`KeyError`] if `input` breaks a key rule.
    pub fn parse(input: &str) -> Result<Self, KeyError> {
        if input.is_empty() {
            return Err(KeyError::Empty);
        }

        // An empty segment covers a leading, trailing or doubled dot.
        let mut segments = Vec::new();
        for segment in input.split('.') {
            if segment.is_empty() {
                return Err(KeyError::EmptySegment);
            }
            if let Some(c) = segment.chars().find(|&c| !is_key_char(c)) {
                return Err(KeyError::InvalidChar(c));
            }
            segments.push(segment.to_string());
        }

        Ok(Key { segments })
    }

    /// The segments in order, e.g. `["postgres", "local", "password"]`.
    pub fn segments(&self) -> &[String] {
        &self.segments
    }

    /// Whether this key is `prefix` itself or below it, ignoring case:
    /// `acme.staging.token` is within `acme` and `acme.staging`, not `acm`.
    pub fn is_within(&self, prefix: &Key) -> bool {
        self.segments.len() >= prefix.segments.len()
            && self
                .segments
                .iter()
                .zip(&prefix.segments)
                .all(|(own, wanted)| own.eq_ignore_ascii_case(wanted))
    }

    /// This key with `from` at its start replaced by `to`, for renaming a
    /// whole branch (`acme.staging.token` moved from `acme` to `acme-corp`
    /// is `acme-corp.staging.token`). `None` if the key is not within `from`.
    pub fn moved(&self, from: &Key, to: &Key) -> Option<Key> {
        if !self.is_within(from) {
            return None;
        }
        let mut segments = to.segments.clone();
        segments.extend_from_slice(&self.segments[from.segments.len()..]);
        Some(Key { segments })
    }

    /// Whether two keys name the same item: keys are unique ignoring case.
    pub fn same_as(&self, other: &Key) -> bool {
        self.segments.len() == other.segments.len() && self.is_within(other)
    }
}

/// Characters allowed inside a segment: ASCII letters (either case), digits, `_`, `-`.
fn is_key_char(c: char) -> bool {
    matches!(c, 'a'..='z' | 'A'..='Z' | '0'..='9' | '_' | '-')
}

/// Formats the key in its dotted form, with case as typed.
impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.segments.join("."))
    }
}

/// Why a key was rejected.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum KeyError {
    /// Nothing was typed.
    #[error("key is empty")]
    Empty,
    /// `a..b`, `.a` or `a.`.
    #[error("key has an empty segment (two dots in a row, or a dot at the start or end)")]
    EmptySegment,
    /// A character keys cannot hold, such as a space or one the grammar uses.
    #[error("invalid character {0:?} in key (use letters, digits, '_' and '-')")]
    InvalidChar(char),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_dotted_key_into_segments() {
        let key = Key::parse("stripe.test.secret_key").unwrap();
        assert_eq!(key.segments(), &["stripe", "test", "secret_key"]);
        assert_eq!(key.to_string(), "stripe.test.secret_key");
    }

    #[test]
    fn rejects_an_empty_key() {
        assert_eq!(Key::parse(""), Err(KeyError::Empty));
    }

    #[test]
    fn rejects_empty_segments() {
        assert_eq!(Key::parse("github..token"), Err(KeyError::EmptySegment));
        assert_eq!(Key::parse(".github"), Err(KeyError::EmptySegment));
        assert_eq!(Key::parse("github."), Err(KeyError::EmptySegment));
    }

    #[test]
    fn keeps_uppercase_as_typed() {
        let key = Key::parse("GitHub.work.API_token").unwrap();
        assert_eq!(key.segments(), &["GitHub", "work", "API_token"]);
        assert_eq!(key.to_string(), "GitHub.work.API_token");
    }

    #[test]
    fn rejects_reserved_and_non_ascii_characters() {
        assert_eq!(Key::parse("aws.dev:key"), Err(KeyError::InvalidChar(':')));
        assert_eq!(Key::parse("acme.prod tax"), Err(KeyError::InvalidChar(' ')));
        assert_eq!(Key::parse("*acme.prod"), Err(KeyError::InvalidChar('*')));
        assert_eq!(Key::parse("café.wifi"), Err(KeyError::InvalidChar('é')));
    }

    #[test]
    fn within_compares_whole_segments_ignoring_case() {
        let key = Key::parse("acme.staging.token").unwrap();
        assert!(key.is_within(&Key::parse("ACME").unwrap()));
        assert!(key.is_within(&Key::parse("acme.staging.token").unwrap()));
        assert!(!key.is_within(&Key::parse("acm").unwrap()));
        assert!(!key.is_within(&Key::parse("acme.staging.token.x").unwrap()));
    }

    #[test]
    fn moved_replaces_the_prefix() {
        let key = Key::parse("acme.staging.token").unwrap();
        let from = Key::parse("acme").unwrap();
        let to = Key::parse("acme-corp.eu").unwrap();
        assert_eq!(
            key.moved(&from, &to).unwrap().to_string(),
            "acme-corp.eu.staging.token"
        );
        assert!(key.moved(&Key::parse("stripe").unwrap(), &to).is_none());
    }

    #[test]
    fn same_as_ignores_case_only() {
        let key = Key::parse("GitHub.work.token").unwrap();
        assert!(key.same_as(&Key::parse("github.WORK.token").unwrap()));
        assert!(!key.same_as(&Key::parse("github.work").unwrap()));
    }
}
