//! Finding items and getting their values out: copy, paste, reveal.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, State};
use tuck_core::key::Key;
use tuck_core::query::{Query, parse_query};
use tuck_core::store::Entry;
use tuck_core::{close, search};
use zeroize::Zeroizing;

use crate::clipboard;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::platform::autotype;
use crate::state::AppState;

const MAX_RESULTS: usize = 50;
/// Characters of a value shown in the result list. The row shows one line,
/// so sending more would only put more of the value in the web view.
const PREVIEW_CHARS: usize = 120;

/// What the popup shows for one item. Secret values are never included.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSummary {
    key: String,
    /// Per key segment, the character positions the query matched (bolded).
    highlights: Vec<Vec<usize>>,
    kind: &'static str,
    secret: bool,
    expired: bool,
    /// First line of the value, shortened; `None` for secrets (shown masked).
    preview: Option<String>,
    /// The query this item was picked for before, when that put it on top
    /// (docs/decisions/0009): "picked for … before".
    picked_for: Option<String>,
    /// Close matches only: per key segment, the positions a looser rule
    /// matched (underlined), so the reason is visible (docs/decisions/0010).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    loose: Vec<Vec<usize>>,
    /// Close matches only: the word that matched nothing ("no match for …").
    #[serde(skip_serializing_if = "Option::is_none")]
    unmatched: Option<String>,
}

impl ItemSummary {
    fn new(entry: &Entry, highlights: Vec<Vec<usize>>, now: SystemTime) -> Self {
        Self {
            key: entry.key.to_string(),
            highlights,
            kind: entry.kind.filter_name(),
            secret: entry.secret,
            expired: entry.is_expired(now),
            preview: (!entry.secret).then(|| preview(&entry.value)),
            picked_for: None,
            loose: Vec::new(),
            unmatched: None,
        }
    }
}

/// Results for one search box input.
#[derive(Serialize)]
pub struct SearchResults {
    items: Vec<ItemSummary>,
    /// Close matches, when the main results are few (docs/SPEC.md,
    /// "Close matches"); shown below them in their own section.
    close: Vec<ItemSummary>,
    /// Filters the query turned on, for chips in the search bar: type filter
    /// names, then `secret` for `*` and `expiring` for `@`.
    filters: Vec<&'static str>,
}

/// The popup's results for `query` (docs/SPEC.md, "Searching"): keys and
/// previews only, never a secret value.
#[tauri::command]
pub fn search(state: State<'_, AppState>, query: &str) -> CommandResult<SearchResults> {
    // Locked wins over a bad query, so the popup switches to the unlock view.
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or_else(CommandError::locked)?;
    let query = parse_query(query)?;
    let abbreviations = vault.abbreviations();
    let picks = vault.picks();
    let entries = vault.entries();

    let now = SystemTime::now();
    let hits = search::search(&query, &entries, &abbreviations, &picks, now);
    let close = close::close_matches(&query, &entries, &abbreviations, &hits, now)
        .into_iter()
        .map(|found| ItemSummary {
            loose: found.loose,
            unmatched: found.left_over,
            ..ItemSummary::new(found.entry, found.highlights, now)
        })
        .collect();
    let items = hits
        .into_iter()
        .take(MAX_RESULTS)
        .map(|hit| ItemSummary {
            picked_for: hit.picked_for,
            ..ItemSummary::new(hit.entry, hit.highlights, now)
        })
        .collect();
    Ok(SearchResults {
        items,
        close,
        filters: filter_names(&query),
    })
}

pub(super) fn filter_names(query: &Query) -> Vec<&'static str> {
    let mut names: Vec<_> = query.kinds.iter().map(|kind| kind.filter_name()).collect();
    if query.secret_only {
        names.push("secret");
    }
    if query.expiring {
        names.push("expiring");
    }
    names
}

/// Copies the item's value; `close` hides the popup (Enter) or keeps it open
/// to copy several fields in a row (Ctrl+Enter). The value goes straight from
/// the vault to the clipboard without passing through the frontend. Async,
/// like every command that saves the vault (recording the use encrypts it).
/// `query` is the search box text when the item was picked from the results,
/// so search learns from it; `None` from anywhere else. Returns how many
/// seconds the value stays on the clipboard.
#[tauri::command]
pub async fn copy(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
    close: bool,
    query: Option<String>,
) -> CommandResult<u32> {
    let key = Key::parse(&key)?;
    let seconds = copy_value(&state, &key)?;
    if close {
        crate::popup::hide(&app);
    }
    record_use(&state, &key, query.as_deref());
    Ok(seconds)
}

/// Pastes the value into the window the popup was opened from. The value is
/// copied first, as Enter copies it (out of clipboard history, cleared after
/// the clear time), and stays there: some apps take the focus back but not into
/// the field that had it, and then the value is one Ctrl+V away. Opened from
/// the tray, there is no window to paste into, so it is only copied. Async
/// because it waits for the user to let go of Shift.
///
/// # Errors
/// `Unavailable` when the paste failed after the copy worked: the message
/// says the value was copied instead.
#[tauri::command]
pub async fn paste_value(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
    query: Option<String>,
) -> CommandResult<()> {
    let key = Key::parse(&key)?;
    let target = *state
        .previous_window
        .lock()
        .map_err(|_| CommandError::internal("window lock poisoned"))?;
    copy_value(&state, &key)?;
    record_use(&state, &key, query.as_deref());
    let Some(target) = target else {
        crate::popup::hide(&app);
        return Ok(());
    };
    // Focusing the target takes focus from the popup, which hides it.
    autotype::paste_into(target).map_err(|error| {
        CommandError::new(
            ErrorCode::Unavailable,
            format!("Copied instead: could not paste ({error:#}). Press Ctrl+V where it goes."),
        )
    })
}

/// The value itself, for Ctrl+R. The only command that sends a value to the
/// frontend; the popup shows it briefly and then forgets it.
#[tauri::command]
pub async fn reveal(state: State<'_, AppState>, key: String) -> CommandResult<String> {
    let key = Key::parse(&key)?;
    let value = value_of(&state, &key)?;
    Ok(value.as_str().to_string())
}

/// The first line of `value`, at most [`PREVIEW_CHARS`] characters, with `…`
/// when anything was cut.
pub(super) fn preview(value: &str) -> String {
    let first_line = value.lines().next().unwrap_or_default();
    let mut shown: String = first_line.chars().take(PREVIEW_CHARS).collect();
    if shown.len() < value.trim_end().len() {
        shown.push('…');
    }
    shown
}

fn value_of(state: &AppState, key: &Key) -> CommandResult<Zeroizing<String>> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or_else(CommandError::locked)?;
    let entry = vault.get(key).ok_or_else(|| CommandError::not_found(key))?;
    Ok(entry.value.clone())
}

/// Puts the item's value on the clipboard, cleared after the vault's clear
/// time (Settings, Security). Returns that time in seconds, for "clears in …".
fn copy_value(state: &AppState, key: &Key) -> CommandResult<u32> {
    let (value, seconds) = {
        let guard = state.vault()?;
        let vault = guard.as_ref().ok_or_else(CommandError::locked)?;
        let entry = vault.get(key).ok_or_else(|| CommandError::not_found(key))?;
        (entry.value.clone(), vault.clipboard_clear_seconds())
    };
    clipboard::copy_and_clear_later(value, Duration::from_secs(seconds.into()))?;
    Ok(seconds)
}

/// Counts a copy or paste for ranking, and with the search `query` it came
/// from, records a pick (docs/decisions/0009; filters are not part of it).
/// Best effort: the value is already on the clipboard or pasted, so a
/// failure here (the file locked by sync, or changed elsewhere) must not show
/// the user an error for a copy that worked. Logged by its code only, since
/// the message can hold the key. Only in memory: the lock watcher writes uses
/// and picks once tuck is idle, and locking and quitting write them too
/// (`AppState::save_usage`).
fn record_use(state: &AppState, key: &Key, query: Option<&str>) {
    let recorded = state.vault().and_then(|mut guard| {
        let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
        vault.mark_used(key)?;
        // A query that no longer parses records nothing; the copy worked.
        if let Some(terms) = query
            .and_then(|text| parse_query(text).ok())
            .map(|q| q.terms)
        {
            vault.record_pick(&terms, key)?;
        }
        Ok(())
    });
    if let Err(error) = recorded {
        crate::log::error(&format!("cannot record a use: {:?}", error.code));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_keeps_short_single_lines() {
        assert_eq!(preview("203.0.113.10:5432"), "203.0.113.10:5432");
    }

    #[test]
    fn preview_cuts_extra_lines_and_long_text() {
        assert_eq!(
            preview(
                "DB_HOST=192.0.2.1
DB_PORT=5432"
            ),
            "DB_HOST=192.0.2.1…"
        );
        let long = "x".repeat(PREVIEW_CHARS + 10);
        let shown = preview(&long);
        assert_eq!(shown.chars().count(), PREVIEW_CHARS + 1);
        assert!(shown.ends_with('…'));
    }
}
