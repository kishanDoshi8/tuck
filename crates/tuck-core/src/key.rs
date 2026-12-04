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
/// The field is private, so the only way to get a `Key` is through
/// [`Key::parse`]: an invalid key can never exist. (Same idea as a Java
/// class with a private constructor and a static factory method.)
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

        // Split first, then validate each segment. An empty segment is exactly
        // the "two dots in a row, or a dot at the start or end" case.
        let mut segments = Vec::new();
        for segment in input.split('.') {
            if segment.is_empty() {
                return Err(KeyError::EmptySegment);
            }
            // `find` returns the first char failing the check: Some(c) or None.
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
}

/// Characters allowed inside a segment: ASCII letters (either case), digits, `_`, `-`.
/// `matches!` checks a value against a pattern, like a `switch` that returns a bool.
fn is_key_char(c: char) -> bool {
    matches!(c, 'a'..='z' | 'A'..='Z' | '0'..='9' | '_' | '-')
}

/// Lets you write `println!("{key}")` and `key.to_string()`.
/// (Like overriding `toString()` in Java / `ToString()` in C#.)
impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.segments.join("."))
    }
}

/// Why a key was rejected. Add or change variants as your rules evolve.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum KeyError {
    #[error("key is empty")]
    Empty,
    #[error("key has an empty segment (two dots in a row, or a dot at the start or end)")]
    EmptySegment,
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
}
