//! Popup state and app settings.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::error::CommandResult;
use crate::state::{AppState, Mode};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `noVault`, `locked` or `unlocked`.
    state: &'static str,
    vault_path: String,
    hotkey: String,
    save_hotkey: String,
    hotkey_error: Option<String>,
    mode: Mode,
    show_key_tips: bool,
    /// Windows Hello can unlock instead of the master password.
    quick_unlock: bool,
}

#[tauri::command]
pub fn status(state: State<'_, AppState>) -> CommandResult<Status> {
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
        save_hotkey: state.config.save_hotkey.clone(),
        hotkey_error: state.hotkey_error.clone(),
        mode: state.mode.lock().map_or(Mode::Find, |mode| *mode),
        show_key_tips: state.show_key_tips.load(Ordering::Relaxed),
        quick_unlock: !unlocked && state.has_quick_unlock(),
    })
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
