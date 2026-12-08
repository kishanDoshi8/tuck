//! Popup state and app settings.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, Mode};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `noVault`, `locked` or `unlocked`.
    state: &'static str,
    vault_path: String,
    hotkey: String,
    save_hotkey: String,
    notes_hotkey: String,
    hotkey_error: Option<String>,
    /// Problems found at startup (see `AppState::warnings`).
    warnings: Vec<String>,
    mode: Mode,
    show_key_tips: bool,
    /// Windows Hello can unlock instead of the master password.
    quick_unlock: bool,
}

/// Whether the vault is open, the hotkeys and other things every window
/// shows. Asking does not count as using the vault: note windows ask each
/// time they get the focus, which must not delay the idle lock.
#[tauri::command]
pub fn status(state: State<'_, AppState>) -> CommandResult<Status> {
    let unlocked = state
        .vault
        .lock()
        .map_err(|_| CommandError::internal("vault lock poisoned"))?
        .is_some();
    let hotkeys = state.hotkeys()?.clone();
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
        hotkey_error: hotkeys.error(),
        hotkey: hotkeys.find,
        save_hotkey: hotkeys.save,
        notes_hotkey: hotkeys.notes,
        warnings: state.warnings(),
        mode: state.mode.lock().map_or(Mode::Find, |mode| *mode),
        show_key_tips: state.show_key_tips.load(Ordering::Relaxed),
        quick_unlock: !unlocked && state.has_quick_unlock(),
    })
}

/// The popup switched views by itself (Ctrl+Tab or a click on the view
/// strip). Recorded so the hotkey of the view now showing closes the popup,
/// and another view's hotkey switches to it (docs/SPEC.md, "Popup views").
#[tauri::command]
pub fn set_view(state: State<'_, AppState>, view: Mode) {
    if let Ok(mut slot) = state.mode.lock() {
        *slot = view;
    }
}

/// Turns off the key tips in the save popup and remembers it in config.json.
#[tauri::command]
pub fn hide_key_tips(state: State<'_, AppState>) -> CommandResult<()> {
    state.show_key_tips.store(false, Ordering::Relaxed);
    crate::config::set_setting(&state.config_path, "show_key_tips", false.into())?;
    Ok(())
}

#[tauri::command]
pub fn hide(app: AppHandle) {
    crate::popup::hide(&app);
}
