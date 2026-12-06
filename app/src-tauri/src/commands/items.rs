//! Finding items and getting their values out: copy, paste, reveal.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::time::SystemTime;

use serde::Serialize;
use tauri::{AppHandle, State};
use tuck_core::key::Key;
use tuck_core::search::match_positions;
use zeroize::Zeroizing;

use crate::clipboard;
use crate::error::{CommandError, CommandResult, ErrorCode};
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
}

#[tauri::command]
pub fn search(state: State<'_, AppState>, query: &str) -> CommandResult<Vec<ItemSummary>> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or_else(CommandError::locked)?;
    let abbreviations = vault.abbreviations()?;
    let query = query.trim();

    let mut found: Vec<_> = vault
        .entries()
        .into_iter()
        .filter_map(|entry| {
            let highlights = match_positions(query, &entry.key, &abbreviations)?;
            Some((entry, highlights))
        })
        .collect();
    // Placeholder ranking until search scoring exists in tuck-core: most
    // recently used first, then alphabetical.
    found.sort_by(|(a, _), (b, _)| {
        b.last_used_at
            .cmp(&a.last_used_at)
            .then_with(|| a.key.to_string().cmp(&b.key.to_string()))
    });

    let now = SystemTime::now();
    Ok(found
        .into_iter()
        .take(MAX_RESULTS)
        .map(|(entry, highlights)| ItemSummary {
            key: entry.key.to_string(),
            highlights,
            kind: entry.kind.filter_name(),
            secret: entry.secret,
            expired: entry.expires_at.is_some_and(|at| at <= now),
            preview: (!entry.secret).then(|| preview(&entry.value)),
        })
        .collect())
}

/// Copies the item's value; `close` hides the popup (Enter) or keeps it open
/// to copy several fields in a row (Ctrl+Enter). The value goes straight from
/// the vault to the clipboard without passing through the frontend.
#[tauri::command]
pub fn copy(
    app: AppHandle,
    state: State<'_, AppState>,
    key: &str,
    close: bool,
) -> CommandResult<()> {
    let key = Key::parse(key)?;
    let value = value_of(&state, &key)?;
    clipboard::copy_and_clear_later(value)?;
    if close {
        crate::popup::hide(&app);
    }
    record_use(&state, &key)
}

/// Types the value into the window the popup was opened from (Shift+Enter).
/// Never touches the clipboard. Async because it waits for the user to let
/// go of Shift.
#[tauri::command]
pub async fn paste_value(state: State<'_, AppState>, key: String) -> CommandResult<()> {
    let key = Key::parse(&key)?;
    let target = state
        .previous_window
        .lock()
        .map_err(|_| CommandError::internal("window lock poisoned"))?
        .ok_or_else(|| {
            CommandError::new(
                ErrorCode::Unavailable,
                "pasting works when the popup is opened with the hotkey",
            )
        })?;
    let value = value_of(&state, &key)?;
    // Focusing the target takes focus from the popup, which hides it.
    clipboard::paste_into(target, value)?;
    record_use(&state, &key)
}

/// The value itself, for Ctrl+R. The only command that sends a value to the
/// frontend; the popup shows it briefly and then forgets it.
#[tauri::command]
pub fn reveal(state: State<'_, AppState>, key: &str) -> CommandResult<String> {
    let key = Key::parse(key)?;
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
    let entry = vault
        .get(key)
        .ok_or_else(|| CommandError::new(ErrorCode::NotFound, format!("no item named {key}")))?;
    Ok(entry.value.clone())
}

fn record_use(state: &AppState, key: &Key) -> CommandResult<()> {
    let mut guard = state.vault()?;
    let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
    vault.mark_used(key)?;
    vault.save()?;
    Ok(())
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
