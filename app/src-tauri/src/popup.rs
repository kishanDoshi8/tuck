//! The popup window: showing it in find or save mode, focusing it, and
//! hiding it when the user moves on.

use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, Webview, WebviewWindow};

use crate::clipboard;
use crate::platform::{self, autotype, selection};
use crate::state::{AppState, Mode};

/// The popup window's label, from tauri.conf.json.
pub const POPUP: &str = "popup";

/// Shows the popup in `mode`. `previous` is the window to auto-paste into: the
/// one focused when the find hotkey was pressed, `None` otherwise.
pub fn show(app: &AppHandle, mode: Mode, previous: Option<autotype::TargetWindow>) {
    let state = app.state::<AppState>();
    if let Ok(mut slot) = state.previous_window.lock() {
        *slot = previous;
    }
    if let Ok(mut slot) = state.mode.lock() {
        *slot = mode;
    }
    if let Some(window) = app.get_webview_window(POPUP) {
        platform::webview::set_low_memory(&window, false);
        let _ = window.center();
        let _ = window.show();
        focus(&window);
        let _ = app.emit("popup-shown", mode);
    }
}

/// Brings the popup to the front and gives its web content keyboard focus.
/// Focusing only the window can leave the web view without focus (seen after
/// the Windows Hello dialog closed), and then no key reaches the popup.
pub fn focus(window: &WebviewWindow) {
    let _ = window.set_focus();
    let webview: &Webview = window.as_ref();
    let _ = webview.set_focus();
}

/// Hides the popup, if it is open.
pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(POPUP) {
        hide_window(&window.as_ref().window());
    }
}

/// Hotkey handler: the same hotkey again closes the popup; the other one
/// switches it to its mode. The save hotkey on a hidden popup first reads
/// the text selected in the app the user is in, for the save box.
pub fn toggle(app: &AppHandle, mode: Mode) {
    let visible = app
        .get_webview_window(POPUP)
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);
    let current = app.state::<AppState>().mode.lock().map(|m| *m).ok();
    if visible && current == Some(mode) {
        hide(app);
    } else if visible {
        // Keep the auto-paste target from when the popup first opened.
        let previous = app
            .state::<AppState>()
            .previous_window
            .lock()
            .ok()
            .and_then(|slot| *slot);
        show(app, mode, previous);
    } else if mode == Mode::Save
        && app
            .state::<AppState>()
            .read_selection
            .load(Ordering::Relaxed)
    {
        open_save_with_selection(app);
    } else {
        show(app, mode, autotype::foreground_window());
    }
}

/// Opens Save with the text selected in the app the user is in: through UI
/// Automation, else by pressing copy in the app (ADR 0008). On a thread of
/// its own, since it waits for the app and for the hotkey to be released;
/// the popup shows when it is done, as it takes focus from that app.
fn open_save_with_selection(app: &AppHandle) {
    let state = app.state::<AppState>();
    // A second press while reading would read and press copy again.
    if state.reading_selection.swap(true, Ordering::SeqCst) {
        return;
    }
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("save-selection".into())
        .spawn(move || {
            let previous = autotype::foreground_window();
            let state = worker.state::<AppState>();
            let text = match state.selection_reader.read() {
                selection::Read::Text(text) => Some(text),
                selection::Read::Unknown => clipboard::copy_selection(),
                selection::Read::Skip => None,
            };
            state.set_selection(text);
            show(&worker, Mode::Save, previous);
            state.reading_selection.store(false, Ordering::SeqCst);
        });
    if spawned.is_err() {
        state.reading_selection.store(false, Ordering::SeqCst);
        show(app, Mode::Save, autotype::foreground_window());
    }
}

/// Hides the popup window and tells the frontend, which blanks it so the
/// next opening does not show the previous contents for a moment.
pub fn hide_window(window: &tauri::Window) {
    let _ = window.hide();
    // A selection the save box never took (the popup closed while locked,
    // say) is not kept for a later opening.
    window.state::<AppState>().set_selection(None);
    let _ = window.emit(HIDDEN_EVENT, ());
    // Hidden until the next hotkey, often for hours: let WebView2 trim it.
    if let Some(webview) = window.app_handle().get_webview_window(window.label()) {
        platform::webview::set_low_memory(&webview, true);
    }
}

/// Event sent to the frontend when the popup is hidden.
const HIDDEN_EVENT: &str = "popup-hidden";

/// Hides the popup after it lost focus, unless it is still the foreground
/// window. Keyboard focus moving into the popup's own web view also counts as
/// a focus loss, and hiding then closed the popup the moment it opened. The
/// check waits briefly so Windows has finished switching the foreground.
pub fn hide_unless_still_in_front(window: &tauri::Window) {
    let window = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FOCUS_SETTLE);
        let keep_open = window.state::<AppState>().keep_open.load(Ordering::Relaxed);
        let in_front = platform::raw_handle(&window).is_some_and(autotype::is_foreground);
        if !keep_open && !in_front {
            // Logged: a popup that closes by itself is reported as a bug
            // more often than one closed by a key.
            crate::log::info("popup hidden: it lost focus");
            hide_window(&window);
        }
    });
}

/// How long to wait after a focus loss before checking the foreground window.
const FOCUS_SETTLE: Duration = Duration::from_millis(80);
