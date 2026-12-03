//! The save box: what you type after pressing the save hotkey.
//!
//! Input is a key plus optional modifiers (docs/SPEC.md, "Inline modifiers"):
//! - `stripe.test.secret_key`              plain key
//! - `*acme.prod.tax_id`, `acme.prod.tax_id*`   mark as secret
//! - `!shop.test.order_ref`                mark as not secret (overrides detection)
//! - `acme.staging.access_token @2h`       expires after a duration (`m`, `h`, `d`, `w`)
//! - `acme.prod.cert @2027-03-31`          expires on a date
//!
//! Rules: `*` and `!` go directly before or after the key, never inside it,
//! and using both is an error. `@...` comes after the key, separated by a
//! space. `#tag` is planned for a later version.

use std::time::Duration;

use thiserror::Error;

use crate::key::{Key, KeyError};

/// The result of parsing the save box input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveRequest {
    pub key: Key,
    /// `Some(true)` for `*`, `Some(false)` for `!`, `None` if neither was
    /// typed (type detection and the key name then decide).
    pub secret: Option<bool>,
    /// From an `@` modifier. `None` means the item never expires.
    pub expiry: Option<Expiry>,
}

/// When an item expires. An enum whose variants carry data: like a sealed
/// interface with two record implementations in Java/C#.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expiry {
    /// `@30m`, `@2h`, `@7d`, `@1w`
    After(Duration),
    /// `@2027-03-31`
    On(Date),
}

/// A calendar date from an `@YYYY-MM-DD` modifier.
///
/// Deliberately tiny so the core needs no date crate yet; revisit (and ask)
/// if date handling grows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

/// Why the save box input was rejected.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ParseError {
    /// The key part was invalid. `#[from]` lets `?` convert a `KeyError`
    /// into a `ParseError` automatically.
    #[error(transparent)]
    Key(#[from] KeyError),
    #[error("use either * (secret) or ! (not secret), not both")]
    ConflictingSecretModifiers,
    #[error("invalid expiry {0:?}, expected something like @30m, @2h, @7d, @1w or @2027-03-31")]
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
        let request = parse_save_input("stripe.test.secret_key").unwrap();
        assert_eq!(request.key.to_string(), "stripe.test.secret_key");
        assert_eq!(request.secret, None);
        assert_eq!(request.expiry, None);
    }

    #[test]
    #[ignore = "exercise: implement parse_save_input (needs Key::parse)"]
    fn star_and_bang_work_before_or_after_the_key() {
        for input in ["*acme.prod.tax_id", "acme.prod.tax_id*"] {
            let request = parse_save_input(input).unwrap();
            assert_eq!(request.secret, Some(true), "input: {input}");
            assert_eq!(request.key.to_string(), "acme.prod.tax_id");
        }

        let request = parse_save_input("!shop.test.order_ref").unwrap();
        assert_eq!(request.secret, Some(false));
    }

    #[test]
    #[ignore = "exercise: implement parse_save_input (needs Key::parse)"]
    fn star_and_bang_together_are_rejected() {
        assert_eq!(
            parse_save_input("*acme.prod.tax_id!"),
            Err(ParseError::ConflictingSecretModifiers)
        );
    }

    #[test]
    #[ignore = "exercise: implement parse_save_input (needs Key::parse)"]
    fn at_sets_a_duration_or_a_date() {
        let request = parse_save_input("acme.staging.access_token @2h").unwrap();
        assert_eq!(request.expiry, Some(Expiry::After(2 * HOUR)));

        let request = parse_save_input("acme.prod.cert @2027-03-31").unwrap();
        let date = Date {
            year: 2027,
            month: 3,
            day: 31,
        };
        assert_eq!(request.expiry, Some(Expiry::On(date)));

        assert!(matches!(
            parse_save_input("acme.staging.access_token @soon"),
            Err(ParseError::InvalidExpiry(_))
        ));
    }
}
