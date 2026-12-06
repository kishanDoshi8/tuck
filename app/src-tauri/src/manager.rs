//! The management window: a normal desktop window for browsing and editing
//! items and changing settings (docs/SPEC.md, "Management window").
//!
//! Unlike the popup it is created when first opened and destroyed when
//! closed, so no revealed value or unsaved edit lingers in a hidden window.

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// The window's label, which the frontend reads to know which UI to show.
pub const MANAGE: &str = "manage";

/// Event telling an open management window to select an item.
const SELECT_EVENT: &str = "manage-select";

/// Opens the management window, or brings it to the front, with the item
/// `select` selected when given.
///
/// On Windows a window must not be created from a synchronous command (it
/// deadlocks the event loop), so commands that call this are async.
///
/// # Errors
/// When the window cannot be created.
pub fn open(app: &AppHandle, select: Option<&str>) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(MANAGE) {
        window.unminimize()?;
        window.show()?;
        window.set_focus()?;
        if let Some(key) = select {
            window.emit(SELECT_EVENT, key)?;
        }
        return Ok(());
    }
    // A new window has no listener yet, so the selection goes in the URL.
    // Keys only hold letters, digits, `_`, `-` and `.`, which need no
    // escaping in a query string.
    let path = match select {
        Some(key) => format!("index.html?select={key}"),
        None => String::from("index.html"),
    };
    WebviewWindowBuilder::new(app, MANAGE, WebviewUrl::App(path.into()))
        .title("tuck")
        .inner_size(1000.0, 660.0)
        .min_inner_size(720.0, 460.0)
        .center()
        .focused(true)
        .build()?;
    Ok(())
}
