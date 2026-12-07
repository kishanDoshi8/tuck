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

use crate::detect::ValueKind;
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
        key.segments()
            .iter()
            .any(|segment| self.is_secret_word(segment))
    }

    /// `true` if a value of this kind is secret by default, or names a secret
    /// inside it: a dotenv line `DB_PASSWORD=...`, a JSON field
    /// `"clientSecret"`, a command with `--token=...`, `PGPASSWORD=... psql` or
    /// `mysql -p...`. Such values hold a secret among other text, so the whole
    /// value is masked (docs/SPEC.md, "Type detection").
    pub fn is_secret_value(&self, value: &str, kind: ValueKind) -> bool {
        if kind.is_secret_by_default() {
            return true;
        }
        match kind {
            ValueKind::EnvLines => value.lines().any(|line| {
                let line = line.trim();
                let line = line.strip_prefix("export ").unwrap_or(line);
                line.split_once('=')
                    .is_some_and(|(name, _)| self.is_secret_field(name.trim()))
            }),
            ValueKind::Json => serde_json::from_str::<serde_json::Value>(value.trim())
                .is_ok_and(|json| self.json_names_a_secret(&json)),
            ValueKind::Command => self.command_names_a_secret(value),
            _ => false,
        }
    }

    /// `true` if `name` contains a name from a secret row as a whole word.
    /// camelCase is split first, so `clientSecret` counts like `client_secret`.
    fn is_secret_word(&self, name: &str) -> bool {
        let name = split_camel_case(name);
        self.rows
            .iter()
            .filter(|row| row.secret)
            .flat_map(|row| row.shorts.iter().chain(&row.expansions))
            .any(|word| contains_word(&name, word))
    }

    /// Like [`Self::is_secret_word`], for a field name inside a value. Such
    /// names are often run together (`PGPASSWORD`, `GHTOKEN`), so a name that
    /// ends with a long secret word also counts; short words like `key` would
    /// catch `HOTKEY` and `MONKEY`, so they must stand alone.
    fn is_secret_field(&self, name: &str) -> bool {
        const MIN_SUFFIX_LEN: usize = 5;
        let lower = name.to_ascii_lowercase();
        self.is_secret_word(name)
            || self
                .rows
                .iter()
                .filter(|row| row.secret)
                .flat_map(|row| &row.expansions)
                .any(|word| word.len() >= MIN_SUFFIX_LEN && lower.ends_with(word.as_str()))
    }

    fn json_names_a_secret(&self, json: &serde_json::Value) -> bool {
        match json {
            serde_json::Value::Object(map) => map
                .iter()
                .any(|(name, inner)| self.is_secret_field(name) || self.json_names_a_secret(inner)),
            serde_json::Value::Array(items) => {
                items.iter().any(|inner| self.json_names_a_secret(inner))
            }
            _ => false,
        }
    }

    fn command_names_a_secret(&self, command: &str) -> bool {
        let words: Vec<&str> = command.split_whitespace().collect();
        let program = words
            .iter()
            .find(|word| !is_env_assignment(word))
            .copied()
            .unwrap_or_default();
        let takes_attached_password =
            tables::PASSWORD_SHORT_FLAG_BINARIES.contains(&program.to_ascii_lowercase().as_str());
        words.iter().any(|word| {
            if let Some(flag) = word.strip_prefix("--") {
                let name = flag.split('=').next().unwrap_or_default();
                return self.is_secret_field(name);
            }
            if is_env_assignment(word) {
                let name = word.split('=').next().unwrap_or_default();
                return self.is_secret_field(name);
            }
            takes_attached_password && word.len() > 2 && word.starts_with("-p")
        })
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

/// `NAME=value` before a command, as in `PGPASSWORD=x psql`.
fn is_env_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// `clientSecret` becomes `client_Secret`, so its words can be matched like
/// a key segment's. Runs of capitals (`DB_PASSWORD`, `APIKey`) stay whole.
fn split_camel_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    let mut previous_lower = false;
    for c in name.chars() {
        if c.is_ascii_uppercase() && previous_lower {
            out.push('_');
        }
        previous_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        out.push(c);
    }
    out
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
    fn values_naming_a_secret_are_secret() {
        let table = Abbreviations::default();
        let secret = [
            (
                ValueKind::EnvLines,
                "HOST=example.com\nDB_PASSWORD=fake-password-123",
            ),
            (ValueKind::EnvLines, "export GITHUB_TOKEN=fake-token-123"),
            (
                ValueKind::Json,
                r#"{"host":"example.com","clientSecret":"fake-secret"}"#,
            ),
            (ValueKind::Json, r#"[{"auth":{"api_key":"fake-key-123"}}]"#),
            (
                ValueKind::Command,
                "curl --token=fake-token-123 https://example.com",
            ),
            (
                ValueKind::Command,
                "vault login --password fake-password-123",
            ),
            (
                ValueKind::Command,
                "PGPASSWORD=fake-password-123 psql -h 192.0.2.10",
            ),
            (
                ValueKind::Command,
                "mysql -u app -pfake-password-123 -h 192.0.2.10",
            ),
            (ValueKind::Jwt, "anything"),
        ];
        for (kind, value) in secret {
            assert!(table.is_secret_value(value, kind), "{value}");
        }
        let plain = [
            (ValueKind::EnvLines, "HOST=example.com\nPORT=5432"),
            (ValueKind::Json, r#"{"host":"example.com","keyboard":"us"}"#),
            (ValueKind::Command, "ssh -p 2222 dev@192.0.2.10"),
            (ValueKind::Command, "docker run --name web nginx"),
            (
                ValueKind::Text,
                "DB_PASSWORD=fake-password-123 is in the wiki",
            ),
        ];
        for (kind, value) in plain {
            assert!(!table.is_secret_value(value, kind), "{value}");
        }
    }

    #[test]
    fn camel_case_is_split_into_words() {
        assert_eq!(split_camel_case("clientSecret"), "client_Secret");
        assert_eq!(split_camel_case("DB_PASSWORD"), "DB_PASSWORD");
        assert_eq!(split_camel_case("apiKey2"), "api_Key2");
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
