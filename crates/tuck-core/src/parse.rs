//! The save box: what you type after pressing the save hotkey.
//!
//! Input is a key plus optional modifiers (docs/SPEC.md, "Inline modifiers"):
//! - `stripe.test.secret_key`              plain key
//! - `*acme.prod.tax_id`, `acme.prod.tax_id*`   mark as secret
//! - `!shop.test.order_ref`                mark as not secret (overrides detection)
//! - `acme.staging.access_token @2h`       expires after a duration (`m`, `h`, `d`, `w`)
//! - `acme.prod.cert @2027-03-31`          expires on a date
//! - `stripe.test.secret_key #billing`     adds an alias (one or more)
//!
//! Rules: `*` and `!` go before or after the key, never inside it, and using
//! both is an error. `@...` and `#...` come after the key, in any order.
//! Spaces around modifiers are optional (`key@2h` == `key @2h`); a space
//! inside the key is an error.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use thiserror::Error;

use crate::abbrev::Abbreviations;
use crate::detect::ValueKind;
use crate::key::{Key, KeyError};

/// The result of parsing the save box input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveRequest {
    /// The key, without the modifiers.
    pub key: Key,
    /// `Some(true)` for `*`, `Some(false)` for `!`, `None` if neither was
    /// typed (type detection and the key name then decide).
    pub secret: Option<bool>,
    /// From an `@` modifier. `None` means the item never expires.
    pub expiry: Option<Expiry>,
    /// From `#` modifiers, in the order typed, without repeats (ignoring
    /// case). Each is shaped like a key (`billing`, `acme.vat`).
    pub aliases: Vec<String>,
}

/// When an item expires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expiry {
    /// `@30m`, `@2h`, `@7d`, `@1w`
    After(Duration),
    /// `@2027-03-31`
    On(Date),
}

/// A calendar date from an `@YYYY-MM-DD` modifier.
///
/// Kept minimal so the core needs no date crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    /// The year, e.g. 2027.
    pub year: u16,
    /// 1 to 12.
    pub month: u8,
    /// 1 to 31.
    pub day: u8,
}

impl SaveRequest {
    /// Whether the saved item will be secret (docs/SPEC.md, "Type detection",
    /// Priority): a typed `*` or `!` wins; otherwise the value (its type, or a
    /// secret-named field inside it) or a secret-named key segment makes it
    /// secret.
    pub fn is_secret(&self, value: &str, kind: ValueKind, abbreviations: &Abbreviations) -> bool {
        self.secret.unwrap_or_else(|| {
            abbreviations.is_secret_value(value, kind) || abbreviations.is_secret_name(&self.key)
        })
    }
}

/// The latest moment tuck stores: the end of 9999-12-31 UTC, as seconds since
/// 1970. Later times cannot be written to a KDBX file (its date type stops
/// there), so every expiry is clamped to it instead of overflowing.
pub const LATEST_TIME_SECONDS: u64 = 253_402_300_799;

/// The longest `@` duration accepted: 100 years. Anything longer is almost
/// certainly a typo, and keeps `resolve` far from the end of time.
const LONGEST_DURATION_SECONDS: u64 = 100 * 366 * 24 * 60 * 60;

impl Expiry {
    /// The moment the item expires (docs/SPEC.md, "Expiry values").
    ///
    /// A duration counts from `now`, the time of saving. A date means the end
    /// of that day in local time, so the result is the last second of the day
    /// shifted by `utc_offset_seconds`: the caller's offset from UTC in effect
    /// on that date (e.g. `-18_000` for UTC-5). The core does not read the
    /// OS time zone; the app looks it up, tests and the CLI pass `0`.
    ///
    /// Never later than [`LATEST_TIME_SECONDS`].
    pub fn resolve(self, now: SystemTime, utc_offset_seconds: i32) -> SystemTime {
        let latest = UNIX_EPOCH + Duration::from_secs(LATEST_TIME_SECONDS);
        match self {
            Expiry::After(duration) => now
                .checked_add(duration)
                .map_or(latest, |at| at.min(latest)),
            Expiry::On(date) => {
                let end_of_day = days_from_civil(date) * 86_400 + 86_399;
                let utc = end_of_day - i64::from(utc_offset_seconds);
                u64::try_from(utc).map_or(UNIX_EPOCH, |s| UNIX_EPOCH + Duration::from_secs(s))
            }
        }
    }
}

/// Why the save box input was rejected.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ParseError {
    /// The key part was invalid.
    #[error(transparent)]
    Key(#[from] KeyError),
    /// Both `*` and `!` were typed.
    #[error("use either * (secret) or ! (not secret), not both")]
    ConflictingSecretModifiers,
    /// An `@` that is neither a duration nor a date.
    #[error("invalid expiry {0:?}, expected something like @30m, @2h, @7d, @1w or @2027-03-31")]
    InvalidExpiry(String),
    /// A `#` alias that is not shaped like a key.
    #[error(
        "invalid alias {0:?}, expected something like #billing: letters, digits, _, - and dots"
    )]
    InvalidAlias(String),
}

/// Parses the text typed into the save box.
///
/// # Errors
/// Returns a [`ParseError`] if the key or a modifier is invalid.
pub fn parse_save_input(input: &str) -> Result<SaveRequest, ParseError> {
    // `@` and `#` can never appear in a key, so the key ends at the first of
    // them and each one starts a modifier. Splitting on them (not on a space)
    // makes the space optional.
    let (input, modifiers) = match input.find(['@', '#']) {
        Some(at) => input.split_at(at),
        None => (input, ""),
    };
    let mut expiry = None;
    let mut aliases: Vec<String> = Vec::new();
    for modifier in split_modifiers(modifiers) {
        if let Some(text) = modifier.strip_prefix('@') {
            if expiry.is_some() {
                return Err(ParseError::InvalidExpiry(text.trim().to_string()));
            }
            expiry = Some(parse_expiry(text.trim())?);
        } else if let Some(text) = modifier.strip_prefix('#') {
            let alias = parse_alias(text.trim())?;
            if !aliases.iter().any(|a| a.eq_ignore_ascii_case(&alias)) {
                aliases.push(alias);
            }
        }
    }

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
        aliases,
    })
}

/// `@2h #billing#pay` -> `@2h `, `#billing`, `#pay`: each piece starts at an
/// `@` or a `#`.
fn split_modifiers(text: &str) -> Vec<&str> {
    let starts: Vec<usize> = text.match_indices(['@', '#']).map(|(at, _)| at).collect();
    let mut pieces = Vec::new();
    for (index, &start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(text.len());
        pieces.push(&text[start..end]);
    }
    pieces
}

/// The text after `#`: an alias shaped like a key, so it searches like one
/// and can never hold the save box's own modifiers. Case is kept, like keys.
fn parse_alias(text: &str) -> Result<String, ParseError> {
    match Key::parse(text) {
        Ok(_) => Ok(text.to_string()),
        Err(_) => Err(ParseError::InvalidAlias(text.to_string())),
    }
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
/// Also used on its own by the management window's expiry field.
///
/// # Errors
///
/// [`ParseError::InvalidExpiry`] if `text` is neither.
pub fn parse_expiry(text: &str) -> Result<Expiry, ParseError> {
    if let Some(duration) = parse_duration(text) {
        return Ok(Expiry::After(duration));
    }
    if let Some(date) = parse_date(text) {
        return Ok(Expiry::On(date));
    }
    Err(ParseError::InvalidExpiry(text.to_string()))
}

/// `30m`, `2h`, `7d`, `1w`. Returns `None` for anything else, including zero
/// and amounts over 100 years.
fn parse_duration(text: &str) -> Option<Duration> {
    let unit = text.chars().last()?;
    // `len_utf8` keeps the slice on a char boundary if the unit is multi-byte.
    let number = &text[..text.len() - unit.len_utf8()];

    let seconds_per_unit: u64 = match unit {
        'm' => 60,
        'h' => 60 * 60,
        'd' => 24 * 60 * 60,
        'w' => 7 * 24 * 60 * 60,
        _ => return None,
    };

    // `parse::<u64>` accepts a leading `+`; only plain digits are valid here.
    if !is_digits(number) {
        return None;
    }
    let amount: u64 = number.parse().ok()?;
    if amount == 0 {
        return None;
    }

    // An amount that overflows is invalid input, not a panic.
    let seconds = amount.checked_mul(seconds_per_unit)?;
    (seconds <= LONGEST_DURATION_SECONDS).then(|| Duration::from_secs(seconds))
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
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

/// Days since 1970-01-01, negative before it (Howard Hinnant's
/// `days_from_civil`, which counts years from March so February's leap day
/// falls at the end of a year).
fn days_from_civil(date: Date) -> i64 {
    let month = i64::from(date.month);
    let year = i64::from(date.year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_from_march + 2) / 5 + i64::from(date.day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date `days` after 1970-01-01, the inverse of `days_from_civil`
/// (Howard Hinnant's `civil_from_days`). `None` outside years 0 to 65535.
/// Also used by the app's log and the CLI, so the date sum lives in one place.
pub fn civil_from_days(days: i64) -> Option<Date> {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Some(Date {
        year: u16::try_from(year).ok()?,
        month: u8::try_from(month).ok()?,
        day: u8::try_from(day).ok()?,
    })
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
    fn hash_adds_aliases_in_any_order_with_the_expiry() {
        for input in [
            "stripe.test.secret_key #billing #pay",
            "stripe.test.secret_key#billing#pay",
            "stripe.test.secret_key #billing @2h #pay",
            "*stripe.test.secret_key @2h #billing #pay #Billing",
            "stripe.test.secret_key* # billing #pay",
        ] {
            let request = parse_save_input(input).unwrap();
            assert_eq!(request.key.to_string(), "stripe.test.secret_key", "{input}");
            assert_eq!(request.aliases, ["billing", "pay"], "{input}");
        }
        let request = parse_save_input("acme.prod.tax_id #acme.vat @1w").unwrap();
        assert_eq!(request.aliases, ["acme.vat"]);
        assert_eq!(request.expiry, Some(Expiry::After(7 * 24 * HOUR)));
        assert!(
            parse_save_input("acme.prod.tax_id")
                .unwrap()
                .aliases
                .is_empty()
        );
    }

    #[test]
    fn rejects_bad_aliases() {
        for alias in ["#", "#billing db", "#pay*", "#a..b", "#caf\u{e9}"] {
            let input = format!("stripe.test.secret_key {alias}");
            assert!(
                matches!(parse_save_input(&input), Err(ParseError::InvalidAlias(_))),
                "should reject {input:?}"
            );
        }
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
            "@5300w",              // over 100 years
            "@36700d",             // over 100 years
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

    fn date(year: u16, month: u8, day: u8) -> Date {
        Date { year, month, day }
    }

    #[test]
    fn civil_from_days_inverts_days_from_civil() {
        for days in [-1, 0, 59, 60, 365, 11_016, 20_795, 24_472] {
            let date = civil_from_days(days).unwrap();
            assert_eq!(days_from_civil(date), days, "{date:?}");
        }
        assert_eq!(civil_from_days(0), Some(date(1970, 1, 1)));
        assert_eq!(civil_from_days(11_016), Some(date(2000, 2, 29)));
    }

    #[test]
    fn days_from_civil_known_dates() {
        assert_eq!(days_from_civil(date(1970, 1, 1)), 0);
        assert_eq!(days_from_civil(date(1969, 12, 31)), -1);
        assert_eq!(days_from_civil(date(2000, 3, 1)), 11_017);
        assert_eq!(days_from_civil(date(2028, 2, 29)), 21_243);
    }

    #[test]
    fn resolve_duration_counts_from_now() {
        let now = UNIX_EPOCH + Duration::from_secs(1_000);
        let expiry = Expiry::After(Duration::from_secs(7_200));
        assert_eq!(
            expiry.resolve(now, 0),
            UNIX_EPOCH + Duration::from_secs(8_200)
        );
    }

    #[test]
    fn longest_duration_is_accepted() {
        let request = parse_save_input("acme.prod.cert @36600d").unwrap();
        assert_eq!(
            request.expiry,
            Some(Expiry::After(Duration::from_secs(36_600 * 86_400)))
        );
    }

    #[test]
    fn resolve_never_passes_the_latest_time() {
        let latest = UNIX_EPOCH + Duration::from_secs(LATEST_TIME_SECONDS);
        let near_end = latest - Duration::from_secs(60);
        let expiry = Expiry::After(Duration::from_secs(3_600));
        assert_eq!(expiry.resolve(near_end, 0), latest);
        let huge = Expiry::After(Duration::from_secs(u64::MAX));
        assert_eq!(huge.resolve(UNIX_EPOCH, 0), latest);
        let last_day = Expiry::On(date(9999, 12, 31));
        assert_eq!(last_day.resolve(UNIX_EPOCH, 0), latest);
    }

    #[test]
    fn resolve_date_is_end_of_day_local() {
        let expiry = Expiry::On(date(1970, 1, 2));
        let end_utc = UNIX_EPOCH + Duration::from_secs(2 * 86_400 - 1);
        assert_eq!(expiry.resolve(UNIX_EPOCH, 0), end_utc);
        // UTC-5: local midnight comes five hours after UTC midnight.
        assert_eq!(
            expiry.resolve(UNIX_EPOCH, -5 * 3_600),
            end_utc + Duration::from_secs(5 * 3_600)
        );
        // UTC+2: two hours earlier.
        assert_eq!(
            expiry.resolve(UNIX_EPOCH, 2 * 3_600),
            end_utc - Duration::from_secs(2 * 3_600)
        );
    }

    fn secret_for(input: &str, kind: ValueKind) -> bool {
        parse_save_input(input)
            .unwrap()
            .is_secret("", kind, &Abbreviations::default())
    }

    #[test]
    fn secret_named_fields_in_the_value_make_it_secret() {
        let request = parse_save_input("acme.staging.config").unwrap();
        let value = "HOST=example.com\nAPI_TOKEN=fake-token-123";
        assert!(request.is_secret(value, ValueKind::EnvLines, &Abbreviations::default()));
        let marked = parse_save_input("!acme.staging.config").unwrap();
        assert!(!marked.is_secret(value, ValueKind::EnvLines, &Abbreviations::default()));
    }

    #[test]
    fn secret_comes_from_type_or_key_name() {
        assert!(secret_for("stripe.test.api", ValueKind::Jwt));
        assert!(secret_for("postgres.local.password", ValueKind::Text));
        assert!(!secret_for("postgres.local.host", ValueKind::Ip));
    }

    #[test]
    fn markers_override_secret_detection() {
        assert!(secret_for("*postgres.local.host", ValueKind::Ip));
        assert!(!secret_for("!postgres.local.password", ValueKind::Text));
    }
}
