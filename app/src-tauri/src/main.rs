//! tuck desktop app (prototype): a background process with a tray icon and a
//! global hotkey that opens a search popup. Values never cross to the web
//! frontend; it receives keys and metadata, and Rust does the copying.

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod commands;
mod config;

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::commands::AppState;
use crate::config::Config;

const POPUP: &str = "popup";
pub(crate) fn show_popup(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(POPUP) {
        let _ = window.center();
        let _ = window.show();
        let _ = window.set_focus();
        let _ = app.emit("popup-shown", ());
    }
}

pub(crate) fn hide_popup(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(POPUP) {
        let _ = window.hide();
    }
}

fn toggle_popup(app: &AppHandle) {
    let visible = app
        .get_webview_window(POPUP)
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);
    if visible {
        hide_popup(app);
    } else {
        show_popup(app);
    }
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "Lock", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &lock, &quit])?;

    let mut tray = TrayIconBuilder::new()
        .tooltip("tuck")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_popup(app),
            "lock" => {
                if let Ok(mut vault) = app.state::<AppState>().vault.lock() {
                    *vault = None;
                }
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
                show_popup(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn main() -> anyhow::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let paths = app.path();
            let config = Config::load_or_create(&paths.app_config_dir()?, &paths.app_data_dir()?)?;

            // Another program may own the hotkey. Keep running (the tray still
            // opens the popup) and tell the user instead of failing to start.
            let hotkey_error = app
                .global_shortcut()
                .on_shortcut(config.hotkey.as_str(), |app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        toggle_popup(app);
                    }
                })
                .err()
                .map(|e| format!("{} is not available: {e}", config.hotkey));

            let show_now = hotkey_error.is_some();
            app.manage(AppState {
                config,
                hotkey_error,
                vault: Mutex::new(None),
            });
            setup_tray(app.handle())?;
            if show_now {
                show_popup(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // A popup, not a window: clicking elsewhere dismisses it.
            WindowEvent::Focused(false) => {
                let _ = window.hide();
            }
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
            commands::hide
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}
