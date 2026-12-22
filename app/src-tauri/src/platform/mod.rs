//! Operating system integration: auto-paste key presses, file dialogs, the text selected
//! in other apps, session lock notifications, Windows Hello, start with
//! Windows, opening web links, how tuck was started, the single-instance check, MSIX package
//! detection and the web view's memory level. All `unsafe` code in the app
//! lives in this module; each file that needs it opts in with
//! `#![allow(unsafe_code)]` and explains every block with a SAFETY note.
//!
//! The functions here have no-op or error fallbacks on other platforms, so
//! the rest of the app compiles everywhere.

pub mod autostart;
pub mod autotype;
pub mod dialog;
pub mod hello;
pub mod history;
pub mod instance;
pub mod launch;
pub mod open;
pub mod package;
pub mod selection;
pub mod session;
pub mod webview;

/// The native window handle as a plain number, for Win32 calls. `None` on
/// other platforms.
pub fn raw_handle(window: &tauri::Window) -> Option<isize> {
    #[cfg(windows)]
    {
        window.hwnd().ok().map(|handle| handle.0 as isize)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        None
    }
}
