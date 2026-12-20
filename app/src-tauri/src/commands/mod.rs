//! Commands the frontend can call, grouped by area. Every command returns
//! `CommandResult`: errors reach the frontend as `{ code, message }`
//! (see `error.rs`); messages never contain values.

pub mod app;
pub mod items;
pub mod manage;
pub mod notes;
pub mod save;
pub mod settings;
pub mod vault;

use tauri::{AppHandle, Emitter};

/// Event sent to every window after items were added, changed or deleted,
/// so the management window and the popup show the vault as it is now.
const CHANGED_EVENT: &str = "vault-changed";

pub(crate) fn notify_changed(app: &AppHandle) {
    let _ = app.emit(CHANGED_EVENT, ());
}
