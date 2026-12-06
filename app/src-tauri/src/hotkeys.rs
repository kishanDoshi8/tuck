//! Global hotkeys that open the popup.

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::popup;
use crate::state::Mode;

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
