//! The save box: what you type after pressing the save hotkey.
//!
//! Input is a key plus optional modifiers (docs/SPEC.md, "Inline modifiers"):
//! - `stripe.test.secret_key`              plain key
//! - `*acme.prod.tax_id`, `acme.prod.tax_id*`   mark as secret
//! - `!shop.test.order_ref`                mark as not secret (overrides detection)
//! - `acme.staging.access_token @2h`       expires after a duration (`m`, `h`, `d`, `w`)
//! - `acme.prod.cert @2027-03-31`          expires on a date
//!
//! Rules: `*` and `!` go before or after the key, never inside it, and using
//! both is an error. `@...` comes after the key. Spaces around modifiers are
//! optional (`key@2h` == `key @2h`); a space inside the key is an error.
//! `#tag` is planned for a later version.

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
    // `@` can never appear in a key, so everything after it is the expiry.
    // Splitting on `@` (not on a space) makes the space optional.
    let (input, expiry) = match input.split_once('@') {
        Some((before, after)) => (before, Some(parse_expiry(after.trim())?)),
        None => (input, None),
    };

    let input = input.trim();
    let (input, has_star) = strip_marker(input, '*');
    let (input, has_bang) = strip_marker(input, '!');

    let secret = match (has_star, has_bang) {
        (true, true) => return Err(ParseError::ConflictingSecretModifiers),
        (true, false) => Some(true),
        (false, true) => Some(false),
        (false, false) => None,
    };

    Ok(SaveRequest {
        key: Key::parse(input)?,
        secret,
        expiry,
    })
}

/// Removes `marker` from the start or end of `input`, plus any spaces next
/// to it, and reports whether it was there.
fn strip_marker(input: &str, marker: char) -> (&str, bool) {
    if let Some(rest) = input.strip_prefix(marker) {
        (rest.trim(), true)
    } else if let Some(rest) = input.strip_suffix(marker) {
        (rest.trim(), true)
    } else {
        (input, false)
    }
}

/// Parses the text after `@`: a duration (`2h`) or a date (`2027-03-31`).
fn parse_expiry(text: &str) -> Result<Expiry, ParseError> {
    if let Some(duration) = parse_duration(text) {
        return Ok(Expiry::After(duration));
    }
    if let Some(date) = parse_date(text) {
        return Ok(Expiry::On(date));
    }
    Err(ParseError::InvalidExpiry(text.to_string()))
}

/// `30m`, `2h`, `7d`, `1w`. Returns `None` for anything else, including zero
/// and amounts too large to represent.
///
/// The helpers return `Option` and use `?` on it: on an `Option`, `?` means
/// "if this is `None`, return `None` now". `parse_expiry` turns the final
/// `None` into a proper error.
fn parse_duration(text: &str) -> Option<Duration> {
    let unit = text.chars().last()?;
    // Slice off the last char. `len_utf8` keeps this safe even if a user
    // types a multi-byte character there.
    let number = &text[..text.len() - unit.len_utf8()];

    let seconds_per_unit: u64 = match unit {
        'm' => 60,
        'h' => 60 * 60,
        'd' => 24 * 60 * 60,
        'w' => 7 * 24 * 60 * 60,
        _ => return None,
    };

    // `"+2".parse::<u64>()` succeeds, so check for plain digits first.
    if !is_digits(number) {
        return None;
    }
    let amount: u64 = number.parse().ok()?;
    if amount == 0 {
        return None;
    }

    // `checked_mul` returns None on overflow instead of panicking.
    let seconds = amount.checked_mul(seconds_per_unit)?;
    Some(Duration::from_secs(seconds))
}

/// `YYYY-MM-DD`, and the day must exist in that month.
fn parse_date(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None; // more than three parts
    }
    if year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return None;
    }
    if !(is_digits(year) && is_digits(month) && is_digits(day)) {
        return None;
    }

    let date = Date {
        year: year.parse().ok()?,
        month: month.parse().ok()?,
        day: day.parse().ok()?,
    };
    let month_ok = (1..=12).contains(&date.month);
    if month_ok && (1..=days_in_month(date.year, date.month)).contains(&date.day) {
        Some(date)
    } else {
        None
    }
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn is_leap_year(year: u16) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(60 * 60);

    #[test]
    fn plain_key_has_no_modifiers() {
        let request = parse_save_input("stripe.test.secret_key").unwrap();
        assert_eq!(request.key.to_string(), "stripe.test.secret_key");
        assert_eq!(request.secret, None);
        assert_eq!(request.expiry, None);
    }

    #[test]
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
    fn star_and_bang_together_are_rejected() {
        assert_eq!(
            parse_save_input("*acme.prod.tax_id!"),
            Err(ParseError::ConflictingSecretModifiers)
        );
    }

    #[test]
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

    #[test]
    fn spaces_around_modifiers_are_optional() {
        for input in [
            "acme.staging.access_token@2h",
            "acme.staging.access_token @2h",
            "acme.staging.access_token @ 2h",
            "  acme.staging.access_token @2h  ",
        ] {
            let request = parse_save_input(input).unwrap();
            assert_eq!(request.key.to_string(), "acme.staging.access_token");
            assert_eq!(
                request.expiry,
                Some(Expiry::After(2 * HOUR)),
                "input: {input:?}"
            );
        }

        for input in [
            "* acme.prod.tax_id",
            "acme.prod.tax_id *",
            "acme.prod.tax_id*@1w",
        ] {
            let request = parse_save_input(input).unwrap();
            assert_eq!(
                request.key.to_string(),
                "acme.prod.tax_id",
                "input: {input:?}"
            );
            assert_eq!(request.secret, Some(true));
        }
    }

    #[test]
    fn space_inside_the_key_is_still_an_error() {
        assert_eq!(
            parse_save_input("acme.prod tax_id @2h"),
            Err(ParseError::Key(KeyError::InvalidChar(' ')))
        );
    }

    #[test]
    fn all_duration_units_work() {
        let cases = [
            ("30m", 30 * 60),
            ("2h", 2 * 3600),
            ("7d", 7 * 86_400),
            ("1w", 604_800),
        ];
        for (text, seconds) in cases {
            let request = parse_save_input(&format!("aws.dev.session_token @{text}")).unwrap();
            assert_eq!(
                request.expiry,
                Some(Expiry::After(Duration::from_secs(seconds)))
            );
        }
    }

    #[test]
    fn leap_day_is_a_valid_date() {
        let request = parse_save_input("acme.prod.cert @2028-02-29").unwrap();
        let date = Date {
            year: 2028,
            month: 2,
            day: 29,
        };
        assert_eq!(request.expiry, Some(Expiry::On(date)));
    }

    #[test]
    fn rejects_bad_expiries() {
        let bad = [
            "@",                   // nothing after @
            "@2x",                 // unknown unit
            "@h",                  // no number
            "@0h",                 // zero
            "@+2h",                // sign
            "@99999999999999999w", // overflows u64 seconds
            "@2027-02-30",         // no such day
            "@2027-13-01",         // no such month
            "@27-03-31",           // two-digit year
            "@2027-3-31",          // one-digit month
            "@2h @3h",             // two expiries
        ];
        for expiry in bad {
            let input = format!("acme.prod.cert {expiry}");
            assert!(
                matches!(parse_save_input(&input), Err(ParseError::InvalidExpiry(_))),
                "should reject {input:?}"
            );
        }
    }
}
