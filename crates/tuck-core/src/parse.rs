//! The save box: what you type after pressing the save hotkey.
//!
//! Input is a key plus optional modifiers, for example:
//! - `tra.sandbox.ip`         plain key
//! - `db.prod.password*`      force secret on
//! - `docs.wiki.url!`         force secret off
//! - `tra.sandbox.ip@2h`      expire after 2 hours
//!
//! Where modifiers may appear, their order, and the allowed expiry units are
//! spec decisions: settle them in docs/SPEC.md and keep the tests in sync.

use std::time::Duration;

use thiserror::Error;

use crate::key::{Key, KeyError};

/// The result of parsing the save box input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveRequest {
    pub key: Key,
    /// `Some(true)` for `*`, `Some(false)` for `!`, `None` if neither was
    /// typed (the type detector then decides).
    pub secret: Option<bool>,
    /// From `@2h` style modifiers. `None` means the entry never expires.
    pub expires_in: Option<Duration>,
}

/// Why the save box input was rejected.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ParseError {
    /// The key part was invalid. `#[from]` lets `?` convert a `KeyError`
    /// into a `ParseError` automatically.
    #[error(transparent)]
    Key(#[from] KeyError),
    #[error("invalid expiry {0:?}, expected something like @30m, @2h or @7d")]
    InvalidExpiry(String),
}

/// Parses the text typed into the save box.
///
/// # Errors
/// Returns a [`ParseError`] if the key or a modifier is invalid.
pub fn parse_save_input(input: &str) -> Result<SaveRequest, ParseError> {
    todo!("split {input:?} into a key and modifiers")
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(60 * 60);

    #[test]
    #[ignore = "exercise: implement parse_save_input (needs Key::parse)"]
    fn plain_key_has_no_modifiers() {
        let request = parse_save_input("tra.sandbox.ip").unwrap();
        assert_eq!(request.key.to_string(), "tra.sandbox.ip");
        assert_eq!(request.secret, None);
        assert_eq!(request.expires_in, None);
    }

    #[test]
    #[ignore = "exercise: implement parse_save_input (needs Key::parse)"]
    fn star_and_bang_set_the_secret_flag() {
        let on = parse_save_input("db.prod.password*").unwrap();
        assert_eq!(on.secret, Some(true));
        assert_eq!(on.key.to_string(), "db.prod.password");

        let off = parse_save_input("docs.wiki.url!").unwrap();
        assert_eq!(off.secret, Some(false));
    }

    #[test]
    #[ignore = "exercise: implement parse_save_input (needs Key::parse)"]
    fn at_sets_the_expiry() {
        let request = parse_save_input("tra.sandbox.ip@2h").unwrap();
        assert_eq!(request.expires_in, Some(2 * HOUR));

        assert!(matches!(
            parse_save_input("tra.sandbox.ip@soon"),
            Err(ParseError::InvalidExpiry(_))
        ));
    }
}
