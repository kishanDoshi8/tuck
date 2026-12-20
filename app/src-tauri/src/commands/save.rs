//! Quick save: the save box's live feedback and saving the item.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, State};
use tuck_core::detect::{detect, jwt_expiry};
use tuck_core::parse::{Expiry, parse_save_input};
use tuck_core::store::Entry;
use tuck_core::suggest::{Reason, Suggestion, suggest};
use zeroize::Zeroizing;

use super::items::preview;
use crate::clipboard;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::platform::history::{self, Removed};
use crate::state::AppState;

/// The save box's first value and where it came from.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartValue {
    text: String,
    source: Source,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Source {
    /// Selected in the app the user was in, read when the save hotkey was
    /// pressed. It never touched the clipboard.
    Selection,
    Clipboard,
}

/// The save box's first value: the text selected when the save hotkey was
/// pressed, else the clipboard text. `None` if neither has text.
#[tauri::command]
pub fn start_value(state: State<'_, AppState>) -> Option<StartValue> {
    if let Some(text) = state.selection() {
        return Some(StartValue {
            text: text.to_string(),
            source: Source::Selection,
        });
    }
    clipboard::read_text().map(|text| StartValue {
        text,
        source: Source::Clipboard,
    })
}

/// Live feedback for the save box as the user types (docs/SPEC.md, "Saving").
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveCheck {
    /// The key that would be saved, if the input is valid.
    key: Option<String>,
    /// Why the input is not valid yet; `None` while it is empty.
    error: Option<String>,
    kind: &'static str,
    secret: bool,
    /// E.g. "in 2h" or "end of 2027-03-31".
    expiry: Option<String>,
    /// `[year, month, day]` of an `@date` expiry, so the frontend can supply
    /// the local UTC offset for that date (it knows the time zone rules).
    expiry_date: Option<[u16; 3]>,
    /// Aliases from `#` modifiers.
    aliases: Vec<String>,
    /// The item already saved under this key, if any.
    existing: Option<ExistingItem>,
    /// Keys to complete or correct to, towards the words the vault already
    /// uses (docs/decisions/0009).
    suggestions: Vec<SuggestionRow>,
}

/// One row of the save box's suggestion list.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionRow {
    /// The key text to put in the box (modifiers typed after it stay).
    key: String,
    /// Why: "3 items", "instead of production · 12 items", "acme.prod has it".
    note: String,
    /// `parent`, `close` or `field`, for styling.
    kind: &'static str,
}

impl From<Suggestion> for SuggestionRow {
    fn from(suggestion: Suggestion) -> Self {
        let (note, kind) = match suggestion.reason {
            Reason::Parent { items } => (count_items(items), "parent"),
            Reason::Close {
                typed,
                items,
                new_topic,
            } => {
                let instead = if new_topic {
                    format!("instead of new topic {typed}")
                } else {
                    format!("instead of {typed}")
                };
                let note = if items == 0 {
                    instead
                } else {
                    format!("{instead} · {}", count_items(items))
                };
                (note, "close")
            }
            Reason::SiblingField { sibling } => (format!("{sibling} has it"), "field"),
            Reason::TypeField => (String::from("fits this value"), "field"),
        };
        Self {
            key: suggestion.key,
            note,
            kind,
        }
    }
}

fn count_items(items: usize) -> String {
    if items == 1 {
        String::from("1 item")
    } else {
        format!("{items} items")
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExistingItem {
    key: String,
    /// `None` for secrets, which are shown masked.
    preview: Option<String>,
}

/// The save box's live feedback as the user types: the parsed key, the
/// detected type and secret flag, the expiry, an existing item with this key
/// and parent keys to complete.
#[tauri::command]
pub fn check_save(
    state: State<'_, AppState>,
    input: &str,
    value: &str,
) -> CommandResult<SaveCheck> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or_else(CommandError::locked)?;
    let abbreviations = vault.abbreviations();
    let kind = detect(value);

    let mut check = SaveCheck {
        key: None,
        error: None,
        kind: kind.filter_name(),
        secret: abbreviations.is_secret_value(value, kind),
        expiry: None,
        expiry_date: None,
        aliases: Vec::new(),
        existing: None,
        suggestions: Vec::new(),
    };
    // Shown even before a key is typed; an `@` in the input replaces it.
    check.expiry = jwt_expiry(value).map(|at| describe_token_expiry(at, SystemTime::now()));
    if input.trim().is_empty() {
        return Ok(check);
    }
    match parse_save_input(input) {
        Ok(request) => {
            check.secret = request.is_secret(value, kind, &abbreviations);
            if let Some(expiry) = request.expiry {
                check.expiry = Some(describe_expiry(expiry));
            }
            check.expiry_date = match request.expiry {
                Some(Expiry::On(date)) => {
                    Some([date.year, u16::from(date.month), u16::from(date.day)])
                }
                _ => None,
            };
            check.existing = vault.get(&request.key).map(|entry| ExistingItem {
                key: entry.key.to_string(),
                preview: (!entry.secret).then(|| preview(&entry.value)),
            });
            check.key = Some(request.key.to_string());
            check.aliases = request.aliases;
        }
        Err(error) => check.error = Some(crate::error::sentence(&error.to_string())),
    }
    check.suggestions = suggest(
        typed_key(input),
        &vault.keys(),
        &abbreviations,
        kind,
        check.secret,
    )
    .into_iter()
    .map(SuggestionRow::from)
    .collect();
    Ok(check)
}

/// Result of a save, for the status line.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOutcome {
    key: String,
    /// What happened to the clipboard copy, when the value came from it.
    clipboard_note: Option<String>,
}

/// Saves `value` under the key and modifiers in `input`. `overwrite` must be
/// set to replace an existing item (its aliases and comment are kept, and
/// `#` aliases are added to them).
/// `from_clipboard` clears the clipboard after saving. A value that came from
/// the clipboard or a selection is also removed from Win+V history (#11).
/// Async: encrypting the vault takes about half a second. The frontend
/// closes the popup after showing the outcome, so the history is changed
/// while the popup is still in front.
#[tauri::command]
pub async fn save_item(
    app: AppHandle,
    state: State<'_, AppState>,
    input: String,
    value: String,
    overwrite: bool,
    from_clipboard: bool,
    utc_offset_seconds: i32,
) -> CommandResult<SaveOutcome> {
    let value = Zeroizing::new(value);
    if value.trim().is_empty() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the value is empty",
        ));
    }
    let request = parse_save_input(&input)?;
    {
        let mut guard = state.vault()?;
        let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
        let abbreviations = vault.abbreviations();
        let kind = detect(&value);
        let mut entry = Entry::new(
            request.key.clone(),
            &value,
            kind,
            request.is_secret(&value, kind, &abbreviations),
        );
        entry.aliases.clone_from(&request.aliases);
        // An `@` typed by the user wins over the token's own `exp`.
        entry.expires_at = request
            .expiry
            .map(|expiry| expiry.resolve(SystemTime::now(), utc_offset_seconds))
            .or_else(|| jwt_expiry(&value));

        match vault.get(&request.key) {
            Some(_) if !overwrite => {
                return Err(CommandError::new(
                    ErrorCode::AlreadyExists,
                    format!("an item with the key {} already exists", request.key),
                ));
            }
            Some(old) => {
                entry.aliases = merge_aliases(&old.aliases, &request.aliases);
                entry.comment.clone_from(&old.comment);
                vault.change_and_save(|vault| vault.update(&entry))?;
            }
            None => vault.change_and_save(|vault| vault.insert(&entry))?,
        }
    }

    super::notify_changed(&app);
    let mut notes = Vec::new();
    if from_clipboard && clipboard::forget(&value) {
        notes.push("clipboard cleared");
    }
    // A selection read with Ctrl+Insert went through the clipboard too; one
    // read through UI Automation did not, and then nothing matches.
    let from_selection = state.selection().is_some_and(|text| *text == *value);
    if (from_clipboard || from_selection) && remove_from_history(value).await {
        notes.push("removed from clipboard history");
    }
    let clipboard_note = (!notes.is_empty()).then(|| notes.join(", "));
    Ok(SaveOutcome {
        key: request.key.to_string(),
        clipboard_note,
    })
}

/// Removes the saved value from Win+V history, off the async workers (it
/// waits for Windows). Failures are logged, never the value, and do not
/// fail the save: the value is in the vault either way.
async fn remove_from_history(value: Zeroizing<String>) -> bool {
    let removed = tauri::async_runtime::spawn_blocking(move || history::remove(&value)).await;
    match removed {
        Ok(Ok(Removed::Entries(count))) => {
            crate::log::info(&format!("clipboard history: removed {count} entries"));
            count > 0
        }
        Ok(Ok(Removed::HistoryOff)) => false,
        Ok(Ok(Removed::AccessDenied)) => {
            crate::log::info("clipboard history: Windows denied access");
            false
        }
        Ok(Err(error)) => {
            crate::log::error(&format!("clipboard history: {error:#}"));
            false
        }
        Err(error) => {
            crate::log::error(&format!("clipboard history: {error}"));
            false
        }
    }
}

/// The key part of save box input: without `*`/`!` and anything from `@`
/// or `#`.
fn typed_key(input: &str) -> &str {
    let before_modifiers = input.split(['@', '#']).next().unwrap_or_default();
    before_modifiers.trim().trim_matches(['*', '!']).trim()
}

/// The aliases an item already has, then the typed ones it does not have
/// yet (ignoring case), so replacing a value never loses an alias.
fn merge_aliases(old: &[String], typed: &[String]) -> Vec<String> {
    let mut aliases = old.to_vec();
    for alias in typed {
        if !aliases.iter().any(|a| a.eq_ignore_ascii_case(alias)) {
            aliases.push(alias.clone());
        }
    }
    aliases
}

fn describe_expiry(expiry: Expiry) -> String {
    match expiry {
        Expiry::After(duration) => format!("expires in {}", describe_duration(duration)),
        Expiry::On(date) => format!(
            "expires end of {:04}-{:02}-{:02}",
            date.year, date.month, date.day
        ),
    }
}

/// A JWT's `exp`, relative to `now` and rounded down to the largest unit,
/// since the token's time is arbitrary: `expires in 2h (from the token)`.
fn describe_token_expiry(at: SystemTime, now: SystemTime) -> String {
    let Ok(left) = at.duration_since(now) else {
        return String::from("token already expired");
    };
    let seconds = left.as_secs();
    for (unit, size) in [("w", 604_800), ("d", 86_400), ("h", 3_600), ("m", 60)] {
        if seconds >= size {
            return format!("expires in {}{unit} (from the token)", seconds / size);
        }
    }
    String::from("expires in under a minute (from the token)")
}

/// `7200 s` -> `2h`: the largest unit that divides the duration exactly,
/// matching how `@` durations are typed.
fn describe_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    for (unit, size) in [("w", 604_800), ("d", 86_400), ("h", 3_600), ("m", 60)] {
        if seconds >= size && seconds.is_multiple_of(size) {
            return format!("{}{unit}", seconds / size);
        }
    }
    format!("{seconds}s")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_notes_say_why() {
        let row = |reason| {
            SuggestionRow::from(Suggestion {
                key: String::from("k"),
                reason,
            })
        };
        assert_eq!(row(Reason::Parent { items: 1 }).note, "1 item");
        let close = row(Reason::Close {
            typed: "production".into(),
            items: 12,
            new_topic: false,
        });
        assert_eq!(
            (close.note.as_str(), close.kind),
            ("instead of production · 12 items", "close")
        );
        let topic = row(Reason::Close {
            typed: "postgre".into(),
            items: 0,
            new_topic: true,
        });
        assert_eq!(topic.note, "instead of new topic postgre");
        assert_eq!(
            row(Reason::SiblingField {
                sibling: "acme.prod".into()
            })
            .note,
            "acme.prod has it"
        );
    }

    #[test]
    fn typed_key_drops_modifiers() {
        assert_eq!(typed_key("*acme.staging.token @2h"), "acme.staging.token");
        assert_eq!(typed_key(" stripe.te"), "stripe.te");
        assert_eq!(typed_key("stripe.test.key #billing"), "stripe.test.key");
    }

    #[test]
    fn replacing_adds_new_aliases_to_the_old_ones() {
        let list = |items: &[&str]| items.iter().map(|a| (*a).to_string()).collect::<Vec<_>>();
        assert_eq!(
            merge_aliases(&list(&["billing db", "Pay"]), &list(&["pay", "invoices"])),
            ["billing db", "Pay", "invoices"]
        );
    }

    #[test]
    fn durations_use_the_largest_exact_unit() {
        assert_eq!(describe_duration(Duration::from_secs(7_200)), "2h");
        assert_eq!(describe_duration(Duration::from_secs(1_209_600)), "2w");
        assert_eq!(describe_duration(Duration::from_secs(5_400)), "90m");
    }

    #[test]
    fn token_expiry_rounds_down_to_the_largest_unit() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let after = |seconds| now + Duration::from_secs(seconds);
        assert_eq!(
            describe_token_expiry(after(5_400), now),
            "expires in 1h (from the token)"
        );
        assert_eq!(
            describe_token_expiry(after(3 * 86_400 + 60), now),
            "expires in 3d (from the token)"
        );
        assert_eq!(
            describe_token_expiry(after(30), now),
            "expires in under a minute (from the token)"
        );
        assert_eq!(
            describe_token_expiry(now - Duration::from_secs(1), now),
            "token already expired"
        );
    }
}
