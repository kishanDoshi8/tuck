//! Dotted keys such as `postgres.local.password`.
//!
//! A good key reads as `topic.context.field` (docs/SPEC.md, "Naming keys"),
//! e.g. `github.work.token` or `stripe.test.secret_key`.
//!
//! Key rules from the spec:
//! - segments are joined by `.` and none may be empty
//! - a segment holds lowercase letters, digits, `_` and `-`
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
        // check for empty input
        if input.is_empty() {
            return Err(KeyError::Empty);
        }
        // check for empty segments (two dots in a row, or a dot at the start or end)
        if input.starts_with('.') || input.ends_with('.') || input.contains("..") {
            return Err(KeyError::EmptySegment);
        }
        // check for invalid characters
        for c in input.chars() {
            if !c.is_ascii_lowercase() && !c.is_ascii_digit() && c != '_' && c != '-' && c != '.' {
                return Err(KeyError::InvalidChar(c));
            }
        }

        let segments: Vec<String> = input.split('.').map(|s: &str| s.to_string()).collect();
        Ok(Key { segments })
    }

    /// The segments in order, e.g. `["postgres", "local", "password"]`.
    pub fn segments(&self) -> &[String] {
        &self.segments
    }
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
    #[error("invalid character {0:?} in key (use lowercase letters, digits, '_' and '-')")]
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
    fn rejects_uppercase_and_reserved_characters() {
        assert_eq!(Key::parse("GitHub.token"), Err(KeyError::InvalidChar('G')));
        assert_eq!(Key::parse("aws.dev:key"), Err(KeyError::InvalidChar(':')));
        assert_eq!(Key::parse("acme.prod tax"), Err(KeyError::InvalidChar(' ')));
    }
}
