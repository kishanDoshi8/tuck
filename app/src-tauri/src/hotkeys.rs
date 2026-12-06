//! Global hotkeys that open the popup.

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::popup;
use crate::state::{AppState, Mode};

/// Registers `hotkey` to open the popup in `mode`. Another program may own
/// it; then the app keeps running (the tray still works) and reports why.
pub fn register(app: &AppHandle, hotkey: &str, mode: Mode) -> Option<String> {
    app.global_shortcut()
        .on_shortcut(hotkey, move |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                popup::toggle(app, mode);
            }
        })
        .err()
        .map(|e| format!("{hotkey} is not available: {e}"))
}

/// Switches the hotkey for `mode` to `new` while the app runs. The new one is
/// registered before the old one is released, so a hotkey that Windows or
/// another app owns is reported at once and the old one keeps working.
///
/// # Errors
/// A message for people when `new` is not a valid hotkey, is the other
/// mode's hotkey, or cannot be registered.
pub fn replace(app: &AppHandle, mode: Mode, new: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut hotkeys = state.hotkeys().map_err(|e| e.message)?;
    let old = hotkeys.get(mode).to_string();
    let other = match mode {
        Mode::Find => &hotkeys.save,
        Mode::Save => &hotkeys.find,
    };
    let parsed: Shortcut = new
        .parse()
        .map_err(|_| format!("{new} is not a hotkey tuck understands"))?;
    if same_shortcut(&parsed, other) {
        return Err(format!("{new} is already the other tuck hotkey"));
    }
    if same_shortcut(&parsed, &old) {
        return Ok(());
    }
    if let Some(error) = register(app, new, mode) {
        return Err(error);
    }
    // It may never have been registered (taken at startup); nothing to undo.
    let _ = app.global_shortcut().unregister(old.as_str());
    match mode {
        Mode::Find => hotkeys.find = new.to_string(),
        Mode::Save => hotkeys.save = new.to_string(),
    }
    hotkeys.error = None;
    Ok(())
}

/// Turns both hotkeys off while the settings page records a new one;
/// otherwise pressing the current hotkey there would open the popup instead
/// of reaching the recorder. `false` registers them again.
pub fn suspend(app: &AppHandle, suspended: bool) {
    let state = app.state::<AppState>();
    let Ok(hotkeys) = state.hotkeys() else {
        return;
    };
    for mode in [Mode::Find, Mode::Save] {
        let hotkey = hotkeys.get(mode);
        if suspended {
            let _ = app.global_shortcut().unregister(hotkey);
        } else if !app.global_shortcut().is_registered(hotkey) {
            let _ = register(app, hotkey, mode);
        }
    }
}

/// Whether `text` names the same key combination as `shortcut`, so
/// `ctrl+alt+k` and `Ctrl+Alt+K` count as one.
fn same_shortcut(shortcut: &Shortcut, text: &str) -> bool {
    text.parse::<Shortcut>()
        .is_ok_and(|other| other == *shortcut)
}
