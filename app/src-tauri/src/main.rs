//! tuck desktop app (prototype): a background process with a tray icon and
//! two global hotkeys, one opening the popup to find and one to save.
//! Secret values never reach the web frontend unless revealed; copying and
//! auto-paste happen in Rust.

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autotype;
mod clipboard;
mod commands;
mod config;
mod hello;
mod lock;
mod session;

use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Webview, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::commands::{AppState, Mode};
use crate::config::Config;

const POPUP: &str = "popup";

/// Shows the popup in `mode`. `previous` is the window to auto-paste into: the
/// one focused when the find hotkey was pressed, `None` otherwise.
pub(crate) fn show_popup(app: &AppHandle, mode: Mode, previous: Option<autotype::TargetWindow>) {
    let state = app.state::<AppState>();
    if let Ok(mut slot) = state.previous_window.lock() {
        *slot = previous;
    }
    if let Ok(mut slot) = state.mode.lock() {
        *slot = mode;
    }
    if let Some(window) = app.get_webview_window(POPUP) {
        let _ = window.center();
        let _ = window.show();
        focus_popup(&window);
        let _ = app.emit("popup-shown", mode);
    }
}

/// Brings the popup to the front and gives its web content keyboard focus.
/// Focusing only the window can leave the web view without focus (seen after
/// the Windows Hello dialog closed), and then no key reaches the popup.
pub(crate) fn focus_popup(window: &WebviewWindow) {
    let _ = window.set_focus();
    let webview: &Webview = window.as_ref();
    let _ = webview.set_focus();
}

pub(crate) fn hide_popup(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(POPUP) {
        let _ = window.hide();
    }
}

/// Hotkey handler: the same hotkey again closes the popup; the other one
/// switches it to its mode.
fn toggle_popup(app: &AppHandle, mode: Mode) {
    let visible = app
        .get_webview_window(POPUP)
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);
    let current = app.state::<AppState>().mode.lock().map(|m| *m).ok();
    if visible && current == Some(mode) {
        hide_popup(app);
    } else if visible {
        // Keep the auto-paste target from when the popup first opened.
        let previous = app
            .state::<AppState>()
            .previous_window
            .lock()
            .ok()
            .and_then(|slot| *slot);
        show_popup(app, mode, previous);
    } else {
        show_popup(app, mode, autotype::foreground_window());
    }
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Find", true, None::<&str>)?;
    let save = MenuItem::with_id(app, "save", "Save clipboard", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "Lock", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &save, &lock, &quit])?;

    let mut tray = TrayIconBuilder::new()
        .tooltip("tuck")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_popup(app, Mode::Find, None),
            "save" => show_popup(app, Mode::Save, None),
            "lock" => {
                app.state::<AppState>().lock_vault();
                let _ = app.emit(lock::LOCKED_EVENT, ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_popup(tray.app_handle(), Mode::Find, None);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Registers `hotkey` to open the popup in `mode`. Another program may own
/// it; then the app keeps running (the tray still works) and reports why.
fn register_hotkey(app: &AppHandle, hotkey: &str, mode: Mode) -> Option<String> {
    app.global_shortcut()
        .on_shortcut(hotkey, move |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                toggle_popup(app, mode);
            }
        })
        .err()
        .map(|e| format!("{hotkey} is not available: {e}"))
}

/// Hides the popup after it lost focus, unless it is still the foreground
/// window. Keyboard focus moving into the popup's own web view also counts as
/// a focus loss, and hiding then closed the popup the moment it opened. The
/// check waits briefly so Windows has finished switching the foreground.
fn hide_unless_still_in_front(window: &tauri::Window) {
    let window = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FOCUS_SETTLE);
        let keep_open = window
            .state::<AppState>()
            .keep_open
            .load(std::sync::atomic::Ordering::Relaxed);
        let in_front = raw_handle(&window).is_some_and(autotype::is_foreground);
        if !keep_open && !in_front {
            let _ = window.hide();
        }
    });
}

/// The native window handle as a plain number, for Win32 calls. `None` on
/// other platforms.
pub(crate) fn raw_handle(window: &tauri::Window) -> Option<isize> {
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

/// How long to wait after a focus loss before checking the foreground window.
const FOCUS_SETTLE: std::time::Duration = std::time::Duration::from_millis(80);

fn main() -> anyhow::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let paths = app.path();
            let config_dir = paths.app_config_dir()?;
            let config = Config::load_or_create(&config_dir, &paths.app_data_dir()?)?;

            let errors: Vec<String> = [
                register_hotkey(app.handle(), &config.hotkey, Mode::Find),
                register_hotkey(app.handle(), &config.save_hotkey, Mode::Save),
            ]
            .into_iter()
            .flatten()
            .collect();
            let hotkey_error = (!errors.is_empty()).then(|| errors.join("; "));

            let policy = config.unlock_preset.policy();
            let show_now = hotkey_error.is_some();
            app.manage(AppState {
                config_path: config::file_path(&config_dir),
                show_key_tips: AtomicBool::new(config.show_key_tips),
                keep_open: AtomicBool::new(false),
                hello_available: hello::is_available().unwrap_or(false),
                quick_unlock: Mutex::new(None),
                config,
                hotkey_error,
                vault: Mutex::new(None),
                activity: Mutex::new(None),
                previous_window: Mutex::new(None),
                mode: Mutex::new(Mode::Find),
            });
            setup_tray(app.handle())?;
            lock::start_watcher(app.handle().clone(), policy);
            if policy.lock_with_windows {
                let handle = app.handle().clone();
                // Not fatal: the vault still locks after sleep and by hand.
                if let Err(error) = session::on_session_lock(move || {
                    handle.state::<AppState>().lock_vault();
                    let _ = handle.emit(lock::LOCKED_EVENT, lock::Reason::WindowsLock);
                }) {
                    eprintln!("tuck: cannot watch for Windows lock: {error:#}");
                }
            }
            if show_now {
                show_popup(app.handle(), Mode::Find, None);
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // A popup, not a window: clicking elsewhere dismisses it.
            WindowEvent::Focused(false) => hide_unless_still_in_front(window),
            // Closing (Alt+F4) only hides; quitting is in the tray menu.
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::status,
            commands::create_vault,
            commands::unlock,
            commands::lock,
            commands::search,
            commands::copy,
            commands::paste_value,
            commands::hide_key_tips,
            commands::unlock_with_hello,
            commands::reveal,
            commands::hide,
            commands::clipboard_text,
            commands::check_save,
            commands::save_item
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}
