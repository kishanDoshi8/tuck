//! Creating, unlocking and locking the vault.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::sync::atomic::Ordering;
use std::time::SystemTime;

use tauri::State;
use tuck_core::store::{StoreError, Vault};
use zeroize::Zeroizing;

use crate::platform::hello::{self, Outcome};
use crate::state::AppState;

// Async so the Argon2 key derivation (about half a second) runs off the UI
// thread.
#[tauri::command]
pub async fn create_vault(state: State<'_, AppState>, password: String) -> Result<(), String> {
    let password = Zeroizing::new(password);
    if password.is_empty() {
        return Err(String::from("the master password must not be empty"));
    }
    let vault = Vault::create(&state.config.vault_path, &password).map_err(|e| e.to_string())?;
    let now = SystemTime::now();
    state.remember_for_quick_unlock(&password, now);
    state.set_unlocked(vault, now)
}

#[tauri::command]
pub async fn unlock(state: State<'_, AppState>, password: String) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let vault = Vault::open(&state.config.vault_path, &password).map_err(|e| e.to_string())?;
    let now = SystemTime::now();
    state.remember_for_quick_unlock(&password, now);
    state.set_unlocked(vault, now)
}

/// Unlocks with Windows Hello instead of the master password, using the
/// password kept since the last password unlock. Returns `false` when the
/// prompt was canceled.
#[tauri::command]
pub async fn unlock_with_hello(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
) -> Result<bool, String> {
    if !state.has_quick_unlock() {
        return Err(String::from("type the master password to unlock"));
    }
    // The form also mounts while the popup is hidden (the vault locked in the
    // background, e.g. on Win+L); a prompt then would appear out of nowhere,
    // right after the user signs back in to Windows.
    if !window.is_visible().unwrap_or(false) {
        return Ok(false);
    }
    let handle = crate::platform::raw_handle(&window.as_ref().window())
        .ok_or("Windows Hello needs the popup window")?;
    state.keep_open.store(true, Ordering::Relaxed);
    let outcome = hello::verify(handle, "Unlock tuck");
    state.keep_open.store(false, Ordering::Relaxed);
    crate::popup::focus(&window);
    match outcome.map_err(|e| e.to_string())? {
        Outcome::Verified => {}
        Outcome::Canceled => return Ok(false),
        Outcome::Unavailable(why) => return Err(format!("Windows Hello: {why}")),
    }

    // The password age may have run out while the prompt was open.
    let (password, entered_at) = state
        .quick_unlock_password()?
        .ok_or("type the master password to unlock")?;
    match Vault::open(&state.config.vault_path, &password) {
        Ok(vault) => state.set_unlocked(vault, entered_at).map(|()| true),
        Err(StoreError::WrongPassword) => {
            // The master password was changed elsewhere.
            state.forget_quick_unlock();
            Err(String::from(
                "the master password has changed; type it to unlock",
            ))
        }
        Err(error) => Err(error.to_string()),
    }
}

#[tauri::command]
pub fn lock(state: State<'_, AppState>) {
    state.lock_vault();
}
