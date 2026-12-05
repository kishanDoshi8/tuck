//! Commands the popup can call. They return `String` errors because Tauri
//! sends errors to the frontend as JSON; messages never contain values.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

use serde::Serialize;
use tauri::{AppHandle, State};
use tuck_core::key::Key;
use tuck_core::search::match_positions;
use tuck_core::store::Vault;
use zeroize::Zeroizing;

use crate::autotype::{self, TargetWindow};
use crate::clipboard;
use crate::config::Config;

const MAX_RESULTS: usize = 50;
/// Characters of a value shown in the result list. The row shows one line,
/// so sending more would only put more of the value in the web view.
const PREVIEW_CHARS: usize = 120;

pub struct AppState {
    pub config: Config,
    /// Why the global hotkey could not be registered, if it could not.
    pub hotkey_error: Option<String>,
    pub vault: Mutex<Option<Vault>>,
    /// The window that had focus when the hotkey opened the popup, for
    /// auto-type. `None` when the popup was opened from the tray.
    pub previous_window: Mutex<Option<TargetWindow>>,
}

impl AppState {
    pub fn vault(&self) -> Result<MutexGuard<'_, Option<Vault>>, String> {
        self.vault
            .lock()
            .map_err(|_| String::from("internal error: vault lock poisoned"))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `noVault`, `locked` or `unlocked`.
    state: &'static str,
    vault_path: String,
    hotkey: String,
    hotkey_error: Option<String>,
}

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
pub fn status(state: State<'_, AppState>) -> Result<Status, String> {
    let unlocked = state.vault()?.is_some();
    let state_name = if unlocked {
        "unlocked"
    } else if state.config.vault_path.exists() {
        "locked"
    } else {
        "noVault"
    };
    Ok(Status {
        state: state_name,
        vault_path: state.config.vault_path.display().to_string(),
        hotkey: state.config.hotkey.clone(),
        hotkey_error: state.hotkey_error.clone(),
    })
}

// Async so the Argon2 key derivation (about half a second) runs off the UI
// thread.
#[tauri::command]
pub async fn create_vault(state: State<'_, AppState>, password: String) -> Result<(), String> {
    let password = Zeroizing::new(password);
    if password.is_empty() {
        return Err(String::from("the master password must not be empty"));
    }
    let vault = Vault::create(&state.config.vault_path, &password).map_err(|e| e.to_string())?;
    *state.vault()? = Some(vault);
    Ok(())
}

#[tauri::command]
pub async fn unlock(state: State<'_, AppState>, password: String) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let vault = Vault::open(&state.config.vault_path, &password).map_err(|e| e.to_string())?;
    *state.vault()? = Some(vault);
    Ok(())
}

#[tauri::command]
pub fn lock(state: State<'_, AppState>) -> Result<(), String> {
    *state.vault()? = None;
    Ok(())
}

#[tauri::command]
pub fn search(state: State<'_, AppState>, query: &str) -> Result<Vec<ItemSummary>, String> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or("the vault is locked")?;
    let abbreviations = vault.abbreviations().map_err(|e| e.to_string())?;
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
) -> Result<(), String> {
    let key = Key::parse(key).map_err(|e| e.to_string())?;
    let value = value_of(&state, &key)?;
    clipboard::copy_and_clear_later(value).map_err(|e| e.to_string())?;
    if close {
        crate::hide_popup(&app);
    }
    record_use(&state, &key)
}

/// Types the value into the window the popup was opened from (Shift+Enter).
/// Never touches the clipboard. Async because it waits for the user to let
/// go of Shift.
#[tauri::command]
pub async fn type_value(state: State<'_, AppState>, key: String) -> Result<(), String> {
    let key = Key::parse(&key).map_err(|e| e.to_string())?;
    let target = state
        .previous_window
        .lock()
        .map_err(|_| String::from("internal error: window lock poisoned"))?
        .ok_or("auto-type works when the popup is opened with the hotkey")?;
    let value = value_of(&state, &key)?;
    // Focusing the target takes focus from the popup, which hides it.
    autotype::type_into(target, &value).map_err(|e| e.to_string())?;
    record_use(&state, &key)
}

/// The value itself, for Ctrl+R. The only command that sends a value to the
/// frontend; the popup shows it briefly and then forgets it.
#[tauri::command]
pub fn reveal(state: State<'_, AppState>, key: &str) -> Result<String, String> {
    let key = Key::parse(key).map_err(|e| e.to_string())?;
    let value = value_of(&state, &key)?;
    Ok(value.as_str().to_string())
}

/// The first line of `value`, at most [`PREVIEW_CHARS`] characters, with `…`
/// when anything was cut.
fn preview(value: &str) -> String {
    let first_line = value.lines().next().unwrap_or_default();
    let mut shown: String = first_line.chars().take(PREVIEW_CHARS).collect();
    if shown.len() < value.trim_end().len() {
        shown.push('…');
    }
    shown
}

fn value_of(state: &AppState, key: &Key) -> Result<Zeroizing<String>, String> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or("the vault is locked")?;
    let entry = vault
        .get(key)
        .ok_or_else(|| format!("no item named {key}"))?;
    Ok(entry.value.clone())
}

fn record_use(state: &AppState, key: &Key) -> Result<(), String> {
    let mut guard = state.vault()?;
    let vault = guard.as_mut().ok_or("the vault is locked")?;
    vault.mark_used(key).map_err(|e| e.to_string())?;
    vault.save().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn hide(app: AppHandle) {
    crate::hide_popup(&app);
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
