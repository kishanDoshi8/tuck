//! The abbreviation table (docs/SPEC.md, "Abbreviation table").
//!
//! Users can edit the table, so it is a value passed to the code that needs it
//! (search, the secret-by-name rule) rather than a global. [`Default`] gives
//! the built-in rows from [`tables::ABBREVIATIONS`].
//!
//! The vault stores only the user's changes ([`AbbreviationSettings`],
//! docs/decisions/0011): built-in rows turned off, by id, and the user's own
//! rows. The table in use is built from them with
//! [`Abbreviations::from_settings`], so built-in rows added in a later version
//! still arrive for users who edited the table.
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

/// Most rows of the user's own: the table is read on every keystroke.
pub const MAX_OWN_ROWS: usize = 200;

/// Longest short form or expansion, in characters.
pub const MAX_WORD_LEN: usize = 32;

/// The stored form's version; a newer one is unreadable to this version.
const SETTINGS_VERSION: u32 = 1;

/// The user's changes to the table, as stored in the vault
/// (docs/decisions/0011).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbbreviationSettings {
    /// Built-in rows turned off, by [`tables::AbbreviationRow::id`]. Unknown
    /// ids (a row a later version removed) are kept and ignored.
    #[serde(default)]
    pub off: Vec<String>,
    /// The built-in rows there were when the table was last saved; any other
    /// built-in row is new to the user and marked so in Settings.
    #[serde(default)]
    pub known: Vec<String>,
    /// The user's own rows, in their order, after the built-in ones.
    #[serde(default)]
    pub rows: Vec<Abbreviation>,
}

/// The JSON in the vault: the settings with a version, so a newer form is
/// recognised as unreadable instead of being misread.
#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    #[serde(flatten)]
    settings: AbbreviationSettings,
}

impl AbbreviationSettings {
    /// The settings as saved from Settings now: `off` and `rows` as edited,
    /// every current built-in row known (so none is marked new any more).
    /// Words are lowercased and trimmed, and empty words dropped.
    pub fn saved(off: Vec<String>, rows: Vec<Abbreviation>) -> Self {
        Self {
            off,
            known: built_in_ids(),
            rows: rows.into_iter().map(normalized).collect(),
        }
    }

    /// Whether the built-in row `id` arrived after the table was last saved.
    pub fn is_new(&self, id: &str) -> bool {
        !self.known.iter().any(|known| known == id)
    }

    /// Whether the built-in row `id` is turned off.
    pub fn is_off(&self, id: &str) -> bool {
        self.off.iter().any(|off| off == id)
    }

    /// What is wrong with the user's rows, if anything: one problem per row
    /// at most, the first found. Empty when the table can be saved.
    pub fn problems(&self) -> Vec<RowProblem> {
        let mut problems = Vec::new();
        // Short forms already taken, and by which row, for the message.
        let mut taken: Vec<(String, String)> = tables::ABBREVIATIONS
            .iter()
            .filter(|row| !self.is_off(row.id))
            .flat_map(|row| {
                row.shorts.iter().map(|short| {
                    (
                        (*short).to_string(),
                        format!("the built-in row for {}", row.id),
                    )
                })
            })
            .collect();
        for (index, row) in self.rows.iter().enumerate() {
            let problem = if index >= MAX_OWN_ROWS {
                Some(format!("at most {MAX_OWN_ROWS} rows of your own"))
            } else {
                row_problem(row, &taken)
            };
            if let Some(message) = problem {
                problems.push(RowProblem {
                    row: index,
                    message,
                });
            }
            let name = format!("row {}", index + 1);
            taken.extend(row.shorts.iter().map(|short| (short.clone(), name.clone())));
        }
        problems
    }

    /// The JSON stored in the vault.
    ///
    /// # Errors
    ///
    /// If serializing fails (it does not for these types).
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(&Stored {
            version: SETTINGS_VERSION,
            settings: self.clone(),
        })
    }

    /// The settings from the JSON stored in the vault.
    ///
    /// # Errors
    ///
    /// If the JSON is not a stored table, or is of a newer version.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let stored: Stored = serde_json::from_str(json)?;
        if stored.version != SETTINGS_VERSION {
            return Err(serde::de::Error::custom(format!(
                "abbreviation table version {} is not supported",
                stored.version
            )));
        }
        Ok(stored.settings)
    }
}

impl Default for AbbreviationSettings {
    /// No changes: every built-in row on, none new.
    fn default() -> Self {
        Self::saved(Vec::new(), Vec::new())
    }
}

/// Why one of the user's rows cannot be saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RowProblem {
    /// Index into [`AbbreviationSettings::rows`].
    pub row: usize,
    /// Plain words for the user, such as "`pw` is already in row 2".
    pub message: String,
}

fn built_in_ids() -> Vec<String> {
    tables::ABBREVIATIONS
        .iter()
        .map(|row| row.id.to_string())
        .collect()
}

fn normalized(row: Abbreviation) -> Abbreviation {
    let clean = |words: Vec<String>| {
        let mut out: Vec<String> = Vec::new();
        for word in words {
            let word = word.trim().to_ascii_lowercase();
            if !word.is_empty() && !out.contains(&word) {
                out.push(word);
            }
        }
        out
    };
    Abbreviation {
        shorts: clean(row.shorts),
        expansions: clean(row.expansions),
        secret: row.secret,
    }
}

/// The first rule `row` breaks (docs/decisions/0011, "Rules for a row").
/// `taken` holds short forms of the rows before it, with their row's name.
fn row_problem(row: &Abbreviation, taken: &[(String, String)]) -> Option<String> {
    if row.shorts.is_empty() {
        return Some("add a short form, such as stg".into());
    }
    if row.expansions.is_empty() {
        return Some("add the word it stands for, such as staging".into());
    }
    for word in row.shorts.iter().chain(&row.expansions) {
        if word.len() > MAX_WORD_LEN {
            return Some(format!("“{word}” is longer than {MAX_WORD_LEN} characters"));
        }
        // As in keys, so a word can be found in a key segment.
        let fits = word
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
        if !fits {
            return Some(format!("“{word}”: use letters, digits, _ and - only"));
        }
    }
    for short in &row.shorts {
        if let Some((_, owner)) = taken.iter().find(|(taken, _)| taken == short) {
            return Some(format!("“{short}” is already in {owner}"));
        }
    }
    None
}

impl Abbreviations {
    /// The table in use: the built-in rows not turned off, in their order,
    /// then the user's rows.
    pub fn from_settings(settings: &AbbreviationSettings) -> Self {
        let built_in = tables::ABBREVIATIONS
            .iter()
            .filter(|row| !settings.is_off(row.id))
            .map(Abbreviation::from);
        Self::new(built_in.chain(settings.rows.iter().cloned()).collect())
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
        assert!(table.expansion_in("sec", "secret_key").is_some());
        assert!(table.expansion_in("pw", "password").is_some());
        assert!(table.expansion_in("cid", "client_id").is_some());
        assert!(table.expansion_in("key", "api_key").is_some());
        assert!(table.expansion_in("link", "url").is_some());
        assert!(table.expansion_in("DB", "Database").is_some());
    }

    #[test]
    fn expansion_must_be_a_whole_word() {
        let table = Abbreviations::default();
        assert!(!table.expansion_in("key", "keyboard").is_some());
        assert!(!table.expansion_in("pw", "pwned").is_some());
        assert!(!table.expansion_in("unknown", "password").is_some());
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
        assert!(table.expansion_in("sk", "secret_key").is_some());
        assert!(!table.expansion_in("pw", "password").is_some());
        assert!(!table.is_secret_name(&key("github.work.token")));
    }

    #[test]
    fn expansion_in_gives_the_word_range() {
        let table = Abbreviations::default();
        assert_eq!(table.expansion_in("sec", "aws_secret_key"), Some(4..10));
        assert_eq!(table.expansion_in("link", "url"), Some(0..3));
        assert_eq!(table.expansion_in("key", "keyboard"), None);
    }

    fn own(shorts: &[&str], expansions: &[&str], secret: bool) -> Abbreviation {
        Abbreviation {
            shorts: shorts.iter().map(|s| (*s).to_string()).collect(),
            expansions: expansions.iter().map(|s| (*s).to_string()).collect(),
            secret,
        }
    }

    #[test]
    fn settings_add_own_rows_after_the_built_in_ones() {
        let settings = AbbreviationSettings::saved(
            vec!["email".into()],
            vec![own(&["stg"], &["staging"], false)],
        );
        let table = Abbreviations::from_settings(&settings);
        assert_eq!(table.expansion_in("stg", "acme_staging"), Some(5..12));
        // Built-in rows still work, except the one turned off.
        assert_eq!(table.expansion_in("pw", "password"), Some(0..8));
        assert_eq!(table.expansion_in("em", "email"), None);
        assert_eq!(table.rows().last().unwrap().shorts, ["stg"]);
        // No changes give the built-in table.
        assert_eq!(
            Abbreviations::from_settings(&AbbreviationSettings::default()),
            Abbreviations::default()
        );
    }

    #[test]
    fn own_secret_rows_mark_names_secret() {
        let settings =
            AbbreviationSettings::saved(vec![], vec![own(&["pp"], &["passphrase"], true)]);
        let table = Abbreviations::from_settings(&settings);
        assert!(table.is_secret_name(&key("gpg.work.passphrase")));
        // Turning the password row off stops `password` marking items secret.
        let settings = AbbreviationSettings::saved(vec!["password".into()], vec![]);
        let table = Abbreviations::from_settings(&settings);
        assert!(!table.is_secret_name(&key("postgres.local.password")));
    }

    #[test]
    fn saving_lowercases_trims_and_drops_empty_words() {
        let settings = AbbreviationSettings::saved(
            vec![],
            vec![own(&[" STG ", "", "stg"], &["Staging"], false)],
        );
        assert_eq!(settings.rows[0], own(&["stg"], &["staging"], false));
    }

    #[test]
    fn rows_must_follow_the_rules() {
        let problems = |rows: Vec<Abbreviation>, off: Vec<String>| {
            AbbreviationSettings::saved(off, rows)
                .problems()
                .into_iter()
                .map(|p| (p.row, p.message))
                .collect::<Vec<_>>()
        };
        let found = problems(
            vec![
                own(&["stg"], &["staging"], false),
                own(&[], &["production"], false),
                own(&["prd"], &[], false),
                own(&["p w"], &["password"], false),
                own(&["stg"], &["stage"], false),
                own(&["pw"], &["passwort"], true),
                own(&["x"], &[&"a".repeat(33)], false),
            ],
            vec![],
        );
        assert_eq!(found.len(), 6);
        assert_eq!(found[0], (1, "add a short form, such as stg".into()));
        assert_eq!(found[1].0, 2);
        assert!(found[2].1.contains("letters, digits"));
        assert_eq!(found[3], (4, "“stg” is already in row 1".into()));
        assert_eq!(
            found[4],
            (5, "“pw” is already in the built-in row for password".into())
        );
        assert!(found[5].1.contains("longer than 32"));
        // A built-in row turned off frees its short forms.
        assert!(
            problems(
                vec![own(&["pw"], &["passwort"], true)],
                vec!["password".into()]
            )
            .is_empty()
        );
        let many = vec![own(&["a"], &["b"], false); MAX_OWN_ROWS + 1];
        let found = problems(many, vec![]);
        // Duplicates aside, the row past the limit is refused.
        assert!(
            found
                .iter()
                .any(|(row, m)| *row == MAX_OWN_ROWS && m.contains("at most"))
        );
    }

    #[test]
    fn stored_form_round_trips_and_marks_new_rows() {
        let settings = AbbreviationSettings::saved(
            vec!["email".into(), "gone".into()],
            vec![own(&["stg"], &["staging"], false)],
        );
        let json = settings.to_json().unwrap();
        assert!(json.contains("\"version\":1"));
        let read = AbbreviationSettings::from_json(&json).unwrap();
        assert_eq!(read, settings);
        assert!(!read.is_new("password"));
        // A table saved before a built-in row existed shows it as new.
        let older =
            AbbreviationSettings::from_json(r#"{"version":1,"known":["password"]}"#).unwrap();
        assert!(older.is_new("token"));
        assert!(!older.is_new("password"));
        // Newer or broken forms are unreadable.
        assert!(AbbreviationSettings::from_json(r#"{"version":2}"#).is_err());
        assert!(AbbreviationSettings::from_json("[]").is_err());
    }
}
