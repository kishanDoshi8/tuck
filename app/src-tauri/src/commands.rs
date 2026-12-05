//! Commands the popup can call. They return `String` errors because Tauri
//! sends errors to the frontend as JSON; messages never contain values.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

use serde::Serialize;
use tauri::{AppHandle, State};
use tuck_core::key::Key;
use tuck_core::search::matches;
use tuck_core::store::Vault;
use zeroize::Zeroizing;

use crate::clipboard;
use crate::config::Config;

const MAX_RESULTS: usize = 50;

pub struct AppState {
    pub config: Config,
    /// Why the global hotkey could not be registered, if it could not.
    pub hotkey_error: Option<String>,
    pub vault: Mutex<Option<Vault>>,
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

/// What the popup shows for one item. Deliberately no value.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSummary {
    key: String,
    kind: &'static str,
    secret: bool,
    expired: bool,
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
        .filter(|entry| query.is_empty() || matches(query, &entry.key, &abbreviations))
        .collect();
    // Placeholder ranking until search scoring exists in tuck-core: most
    // recently used first, then alphabetical.
    found.sort_by(|a, b| {
        b.last_used_at
            .cmp(&a.last_used_at)
            .then_with(|| a.key.to_string().cmp(&b.key.to_string()))
    });

    let now = SystemTime::now();
    Ok(found
        .into_iter()
        .take(MAX_RESULTS)
        .map(|entry| ItemSummary {
            key: entry.key.to_string(),
            kind: entry.kind.filter_name(),
            secret: entry.secret,
            expired: entry.expires_at.is_some_and(|at| at <= now),
        })
        .collect())
}

/// Copies the item's value and hides the popup. The value goes straight from
/// the vault to the clipboard without passing through the frontend.
#[tauri::command]
pub fn copy(app: AppHandle, state: State<'_, AppState>, key: &str) -> Result<(), String> {
    let key = Key::parse(key).map_err(|e| e.to_string())?;
    let mut guard = state.vault()?;
    let vault = guard.as_mut().ok_or("the vault is locked")?;
    let entry = vault
        .get(&key)
        .ok_or_else(|| format!("no item named {key}"))?;

    clipboard::copy_and_clear_later(entry.value.clone()).map_err(|e| e.to_string())?;
    crate::hide_popup(&app);

    vault.mark_used(&key).map_err(|e| e.to_string())?;
    vault.save().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn hide(app: AppHandle) {
    crate::hide_popup(&app);
}
