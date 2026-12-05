//! The abbreviation table (docs/SPEC.md, "Abbreviation table").
//!
//! Users can edit the table, so it is a value passed to the code that needs it
//! (search, the secret-by-name rule) rather than a global. [`Default`] gives
//! the built-in rows from [`tables::ABBREVIATIONS`]; the app will load user
//! changes and build the table with [`Abbreviations::new`].
//!
//! Names match whole words inside a key segment, where words are separated by
//! `_` or `-`: `secret` is a word in `secret_key`, `key` is not a word in
//! `keyboard`. Comparison ignores ASCII case.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::key::Key;
use crate::tables::{self, AbbreviationRow};

/// One row of the table, with owned strings so it can come from user settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Abbreviation {
    /// What the user types, e.g. `pw`.
    pub shorts: Vec<String>,
    /// The words it stands for in keys, e.g. `password`.
    pub expansions: Vec<String>,
    /// A key segment containing one of these names is secret by default.
    pub secret: bool,
}

impl From<&AbbreviationRow> for Abbreviation {
    fn from(row: &AbbreviationRow) -> Self {
        Self {
            shorts: row.shorts.iter().map(|s| (*s).to_string()).collect(),
            expansions: row.expansions.iter().map(|s| (*s).to_string()).collect(),
            secret: row.secret,
        }
    }
}

/// The full table: built-in defaults or a user-edited version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Abbreviations {
    rows: Vec<Abbreviation>,
}

impl Abbreviations {
    /// A table with exactly these rows (replaces the defaults).
    pub fn new(rows: Vec<Abbreviation>) -> Self {
        Self { rows }
    }

    /// The rows, for display and editing.
    pub fn rows(&self) -> &[Abbreviation] {
        &self.rows
    }

    /// `true` if `short` is an abbreviation with an expansion that is a word
    /// in `key_segment`: `sec` matches `secret_key`, `link` matches `url`.
    pub fn expands_to(&self, short: &str, key_segment: &str) -> bool {
        self.expansion_in(short, key_segment).is_some()
    }

    /// Where an expansion of `short` appears as a word in `key_segment`, as
    /// a character range: `sec` in `aws_secret_key` gives `4..10`. Used to
    /// highlight abbreviation matches.
    pub fn expansion_in(&self, short: &str, key_segment: &str) -> Option<Range<usize>> {
        self.rows
            .iter()
            .filter(|row| row.shorts.iter().any(|s| s.eq_ignore_ascii_case(short)))
            .flat_map(|row| &row.expansions)
            .find_map(|expansion| find_word(key_segment, expansion))
    }

    /// `true` if any segment of `key` contains a name from a secret row, short
    /// or expanded: `postgres.local.password`, `aws.dev.access_key_id`,
    /// `acme.prod.db_pw`.
    pub fn is_secret_name(&self, key: &Key) -> bool {
        let secret_names = || {
            self.rows
                .iter()
                .filter(|row| row.secret)
                .flat_map(|row| row.shorts.iter().chain(&row.expansions))
        };
        key.segments()
            .iter()
            .any(|segment| secret_names().any(|name| contains_word(segment, name)))
    }
}

impl Default for Abbreviations {
    fn default() -> Self {
        Self::new(
            tables::ABBREVIATIONS
                .iter()
                .map(Abbreviation::from)
                .collect(),
        )
    }
}

/// `true` if `word` appears in `segment` bounded by the segment's start or end
/// or by `_` / `-`, ignoring ASCII case. Keys are ASCII, so byte offsets are
/// safe to slice.
fn contains_word(segment: &str, word: &str) -> bool {
    find_word(segment, word).is_some()
}

/// The range of the first whole-word occurrence of `word` in `segment`.
/// Keys are ASCII, so byte and character positions are the same.
fn find_word(segment: &str, word: &str) -> Option<Range<usize>> {
    let (segment, word) = (segment.as_bytes(), word.as_bytes());
    if word.is_empty() || word.len() > segment.len() {
        return None;
    }
    let is_separator = |b: u8| b == b'_' || b == b'-';
    (0..=segment.len() - word.len())
        .map(|start| start..start + word.len())
        .find(|range| {
            segment[range.clone()].eq_ignore_ascii_case(word)
                && (range.start == 0 || is_separator(segment[range.start - 1]))
                && (range.end == segment.len() || is_separator(segment[range.end]))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(s: &str) -> Key {
        Key::parse(s).unwrap()
    }

    #[test]
    fn expands_shorts_to_words_in_a_segment() {
        let table = Abbreviations::default();
        assert!(table.expands_to("sec", "secret_key"));
        assert!(table.expands_to("pw", "password"));
        assert!(table.expands_to("cid", "client_id"));
        assert!(table.expands_to("key", "api_key"));
        assert!(table.expands_to("link", "url"));
        assert!(table.expands_to("DB", "Database"));
    }

    #[test]
    fn expansion_must_be_a_whole_word() {
        let table = Abbreviations::default();
        assert!(!table.expands_to("key", "keyboard"));
        assert!(!table.expands_to("pw", "pwned"));
        assert!(!table.expands_to("unknown", "password"));
    }

    #[test]
    fn secret_names_follow_the_secret_rows() {
        let table = Abbreviations::default();
        for secret in [
            "stripe.test.secret_key",
            "github.work.token",
            "postgres.local.password",
            "aws.dev.access_key_id",
            "acme.prod.db_pw",
            "GitHub.work.API_Token",
        ] {
            assert!(table.is_secret_name(&key(secret)), "{secret}");
        }
        for plain in [
            "google.personal.email",
            "acme.staging.client_id",
            "keyboard.layout",
            "docs.wiki.url",
        ] {
            assert!(!table.is_secret_name(&key(plain)), "{plain}");
        }
    }

    #[test]
    fn a_user_table_replaces_the_defaults() {
        let table = Abbreviations::new(vec![Abbreviation {
            shorts: vec!["sk".to_string()],
            expansions: vec!["secret_key".to_string()],
            secret: true,
        }]);
        assert!(table.expands_to("sk", "secret_key"));
        assert!(!table.expands_to("pw", "password"));
        assert!(!table.is_secret_name(&key("github.work.token")));
    }

    #[test]
    fn expansion_in_gives_the_word_range() {
        let table = Abbreviations::default();
        assert_eq!(table.expansion_in("sec", "aws_secret_key"), Some(4..10));
        assert_eq!(table.expansion_in("link", "url"), Some(0..3));
        assert_eq!(table.expansion_in("key", "keyboard"), None);
    }
}
