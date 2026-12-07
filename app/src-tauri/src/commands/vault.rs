//! Creating, unlocking and locking the vault.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::sync::atomic::Ordering;
use std::time::SystemTime;

use tauri::{AppHandle, State};
use tuck_core::store::{StoreError, Vault};
use zeroize::Zeroizing;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::lock;
use crate::platform::hello::{self, Outcome};
use crate::state::AppState;

// Async so the Argon2 key derivation (about half a second) runs off the UI
// thread.
#[tauri::command]
pub async fn create_vault(state: State<'_, AppState>, password: String) -> CommandResult<()> {
    let password = Zeroizing::new(password);
    if password.is_empty() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the master password must not be empty",
        ));
    }
    if let Some(folder) = state.config.vault_path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| {
            CommandError::internal(format!("cannot create {}: {e}", folder.display()))
        })?;
    }
    let epoch = state.lock_epoch();
    let vault = Vault::create(&state.config.vault_path, &password)?;
    let now = SystemTime::now();
    state.remember_for_quick_unlock(&password, now);
    state.set_unlocked(vault, now, epoch)?;
    // Start with Windows waits for a vault to exist (see the setting).
    // Logged inside; a refused startup entry must not fail vault creation.
    let _ = state.sync_start_with_windows();
    Ok(())
}

#[tauri::command]
pub async fn unlock(state: State<'_, AppState>, password: String) -> CommandResult<()> {
    let password = Zeroizing::new(password);
    let epoch = state.lock_epoch();
    let vault = Vault::open(&state.config.vault_path, &password)?;
    let now = SystemTime::now();
    state.remember_for_quick_unlock(&password, now);
    state.set_unlocked(vault, now, epoch)
}

/// Unlocks with Windows Hello instead of the master password, using the
/// password kept since the last password unlock. Returns `false` when the
/// prompt was canceled.
#[tauri::command]
pub async fn unlock_with_hello(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
) -> CommandResult<bool> {
    if !state.has_quick_unlock() {
        return Err(password_needed());
    }
    let epoch = state.lock_epoch();
    // The form also mounts while the popup is hidden (the vault locked in the
    // background, e.g. on Win+L); a prompt then would appear out of nowhere,
    // right after the user signs back in to Windows.
    if !window.is_visible().unwrap_or(false) {
        return Ok(false);
    }
    let handle = crate::platform::raw_handle(&window.as_ref().window()).ok_or_else(|| {
        CommandError::new(
            ErrorCode::Unavailable,
            "Windows Hello needs the popup window",
        )
    })?;
    state.keep_open.store(true, Ordering::Relaxed);
    let outcome = hello::verify(handle, "Unlock tuck");
    state.keep_open.store(false, Ordering::Relaxed);
    crate::popup::focus(&window);
    match outcome? {
        Outcome::Verified => {}
        Outcome::Canceled => return Ok(false),
        Outcome::Unavailable(why) => {
            return Err(CommandError::new(
                ErrorCode::Unavailable,
                format!("Windows Hello: {why}"),
            ));
        }
    }

    // The password age may have run out while the prompt was open.
    let (password, entered_at) = state.quick_unlock_password()?.ok_or_else(password_needed)?;
    match Vault::open(&state.config.vault_path, &password) {
        Ok(vault) => state.set_unlocked(vault, entered_at, epoch).map(|()| true),
        Err(StoreError::WrongPassword) => {
            // The master password was changed elsewhere.
            state.forget_quick_unlock();
            Err(CommandError::new(
                ErrorCode::WrongPassword,
                "the master password has changed; type it to unlock",
            ))
        }
        Err(error) => Err(error.into()),
    }
}

/// Locks by hand (the popup's and the management window's lock button);
/// every window is told, so none keeps showing items.
#[tauri::command]
pub fn lock(app: AppHandle) {
    lock::lock_now(&app, lock::Reason::Manual);
}

/// Quick unlock is not possible (yet, or any more).
fn password_needed() -> CommandError {
    CommandError::new(ErrorCode::Unavailable, "type the master password to unlock")
}
