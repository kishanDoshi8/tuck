//! tuck desktop app: a background process with a tray icon and
//! global hotkeys that open the popup to find, to save or on notes.
//! Secret values never reach the web frontend unless revealed; copying and
//! auto-paste happen in Rust.

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod commands;
mod config;
mod error;
mod hotkeys;
mod lock;
mod log;
mod manager;
mod note_window;
mod notes;
mod platform;
mod popup;
mod state;
mod tray;

use tauri::{Manager, RunEvent, Window, WindowEvent};

use crate::config::Config;
use crate::state::{AppState, Mode};

fn main() -> anyhow::Result<()> {
    // A second start only brings up the running copy's popup.
    let restarted = std::env::args().any(|arg| arg == platform::instance::RESTARTED_ARG);
    let Some(first) = platform::instance::claim(restarted) else {
        return Ok(());
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            let paths = app.path();
            if let Ok(dir) = paths.app_log_dir() {
                log::init(&dir);
            }
            log::info(&format!("tuck {} started", app.package_info().version));
            let config_dir = paths.app_config_dir()?;
            // New vaults go to Documents\tuck: a user file that is easy to
            // back up, and outside the app data folder that the
            // uninstaller's "delete app data" option removes.
            let vault_dir = paths
                .document_dir()
                .map(|documents| documents.join("tuck"))
                .or_else(|_| paths.app_data_dir())?;
            // A mistake in config.json (which users may edit) must not stop
            // tuck from starting with no window to say why: run with the
            // defaults and show the problem. The file is left as it is.
            let (config, config_error) = match Config::load_or_create(&config_dir, &vault_dir) {
                Ok(config) => (config, None),
                Err(error) => (
                    Config::defaults(&vault_dir),
                    Some(format!(
                        "config.json has an error, so default settings are in use until it is fixed and tuck restarts: {error:#}"
                    )),
                ),
            };

            app.handle().set_theme(config.theme.for_windows());

            let errors: Vec<(Mode, String)> = [
                (Mode::Find, &config.hotkey),
                (Mode::Save, &config.save_hotkey),
                (Mode::Notes, &config.notes_hotkey),
            ]
            .into_iter()
            .filter_map(|(mode, hotkey)| {
                hotkeys::register(app.handle(), hotkey, mode).map(|error| (mode, error))
            })
            .collect();
            for (_, error) in &errors {
                log::error(error);
            }

            let has_hotkey_error = !errors.is_empty();
            let config_path = config::file_path(&config_dir);
            app.manage(AppState::new(config, config_path, errors));
            app.manage(note_window::NoteWindows::load(&config_dir));
            if let Some(error) = config_error {
                app.state::<AppState>().warn(error);
            }
            // Also repairs the entry if tuck was moved or reinstalled elsewhere.
            // Logged inside; the settings page shows it when the user changes it.
            let _ = app.state::<AppState>().sync_start_with_windows();
            tray::setup(app.handle())?;
            lock::start(app.handle());
            // Started by the user (the first run, the Start menu, a restart
            // from Settings): show the popup, so starting visibly does
            // something: the create or unlock form, or Search. Windows
            // starting tuck at sign-in leaves it in the tray, unless there
            // is a problem to show.
            let show_now = !platform::launch::started_at_sign_in()
                || has_hotkey_error
                || !app.state::<AppState>().warnings().is_empty();
            let handle = app.handle().clone();
            first.listen(move || popup::show(&handle, Mode::Find, None));
            // The note windows from when tuck last ran come back, also at sign-in,
            // like sticky notes; they do not take the focus.
            note_window::restore(app.handle());
            if show_now {
                popup::show(app.handle(), Mode::Find, None);
            }
            Ok(())
        })
        .on_window_event(on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::app::status,
            commands::vault::create_vault,
            commands::vault::unlock,
            commands::vault::change_password,
            commands::vault::lock,
            commands::items::search,
            commands::items::copy,
            commands::items::paste_value,
            commands::app::set_view,
            commands::vault::unlock_with_hello,
            commands::items::reveal,
            commands::app::hide,
            commands::save::start_value,
            commands::save::check_save,
            commands::save::save_item,
            commands::manage::open_manager,
            commands::manage::list_items,
            commands::manage::get_item,
            commands::manage::branch_items,
            commands::manage::update_item,
            commands::manage::rename_branch,
            commands::manage::delete_item,
            commands::manage::undoable_delete,
            commands::manage::undo_delete,
            commands::settings::get_settings,
            commands::settings::set_hotkey,
            commands::settings::suspend_hotkeys,
            commands::settings::set_unlock_preset,
            commands::settings::set_show_key_tips,
            commands::settings::set_read_selection,
            commands::settings::set_notes_formatting,
            commands::settings::set_enter_pastes,
            commands::settings::set_theme,
            commands::settings::forget_search_history,
            commands::settings::abbreviation_table,
            commands::settings::set_clipboard_clear,
            commands::settings::save_abbreviations,
            commands::settings::set_vault_path,
            commands::settings::expired_count,
            commands::settings::set_delete_expired,
            commands::settings::pick_vault_file,
            commands::settings::pick_folder,
            commands::settings::move_vault,
            commands::settings::set_notes_path,
            commands::settings::set_start_with_windows,
            commands::settings::open_log_folder,
            commands::settings::restart,
            commands::notes::open_notes,
            commands::notes::open_window_note,
            commands::notes::open_note_window,
            commands::notes::forget_note_window,
            commands::notes::set_note_pinned,
            commands::notes::read_note,
            commands::notes::write_note,
            commands::notes::list_notes,
            commands::notes::delete_note,
            commands::notes::check_paste,
            commands::notes::copy_text,
            commands::notes::open_link,
            commands::notes::save_note_image,
            commands::notes::read_note_image,
            commands::notes::open_note_image
        ])
        .build(tauri::generate_context!())?
        .run(|app, event| {
            // Quit from the tray, a restart, or Windows ending the session:
            // the clear timers die with the process, so clear now.
            if let RunEvent::Exit = event {
                clipboard::clear_on_exit();
                app.state::<AppState>().save_usage();
            }
        });
    Ok(())
}

/// What each kind of window does when it loses focus or closes.
fn on_window_event(window: &Window, event: &WindowEvent) {
    // Note windows are ordinary windows; closing one ends its reopening at
    // start (the frontend saves the note first, see NotesView).
    if note_window::is_note_window(window.label()) {
        match event {
            WindowEvent::Destroyed => note_window::closed(window.app_handle(), window.label()),
            // Maximizing a pinned note unpins it.
            WindowEvent::Resized(_) => {
                if let Some(window) = window.get_webview_window(window.label()) {
                    note_window::resized(&window);
                }
            }
            // Where the window is, for the next start.
            WindowEvent::Focused(false) => {
                if let Some(window) = window.get_webview_window(window.label()) {
                    window.state::<note_window::NoteWindows>().left(&window);
                }
            }
            _ => {}
        }
        return;
    }
    // The management window is an ordinary window too: it closes for real
    // and stays open when it loses focus. If it closes while the settings
    // page records a hotkey, turn the hotkeys back on.
    if window.label() != popup::POPUP {
        if let WindowEvent::Destroyed = event {
            hotkeys::suspend(window.app_handle(), false);
        }
        return;
    }
    match event {
        // A popup, not a window: clicking elsewhere dismisses it.
        WindowEvent::Focused(false) => popup::hide_unless_still_in_front(window),
        // Closing (Alt+F4) only hides; quitting is in the tray menu.
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            popup::hide_window(window);
        }
        _ => {}
    }
}
