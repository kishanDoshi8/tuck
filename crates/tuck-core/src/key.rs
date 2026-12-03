//! Dotted keys such as `tra.sandbox.ip`.
//!
//! A key is a list of segments joined by dots. The exact rules (allowed
//! characters, case, max length, ...) belong in docs/SPEC.md; decide them
//! there, then encode them in [`Key::parse`] and its tests.

use std::fmt;

use thiserror::Error;

/// A validated, dotted key such as `tra.sandbox.ip`.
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
    /// Returns a [`KeyError`] if `input` is not a valid key.
    pub fn parse(input: &str) -> Result<Self, KeyError> {
        todo!("validate {input:?} and split it into segments")
    }

    /// The segments in order, e.g. `["tra", "sandbox", "ip"]`.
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
    #[error("invalid character {0:?} in key")]
    InvalidChar(char),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "exercise: implement Key::parse"]
    fn splits_a_dotted_key_into_segments() {
        let key = Key::parse("tra.sandbox.ip").unwrap();
        assert_eq!(key.segments(), &["tra", "sandbox", "ip"]);
        assert_eq!(key.to_string(), "tra.sandbox.ip");
    }

    #[test]
    #[ignore = "exercise: implement Key::parse"]
    fn rejects_an_empty_key() {
        assert_eq!(Key::parse(""), Err(KeyError::Empty));
    }

    #[test]
    #[ignore = "exercise: implement Key::parse"]
    fn rejects_empty_segments() {
        assert_eq!(Key::parse("tra..ip"), Err(KeyError::EmptySegment));
        assert_eq!(Key::parse(".tra"), Err(KeyError::EmptySegment));
        assert_eq!(Key::parse("tra."), Err(KeyError::EmptySegment));
    }
}
