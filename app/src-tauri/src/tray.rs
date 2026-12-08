//! The tray icon and its menu: find, save clipboard, notes, manage, lock, quit.

use tauri::AppHandle;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use crate::lock;
use crate::manager;
use crate::popup;
use crate::state::Mode;

/// Adds the tray icon.
///
/// # Errors
/// When the menu or icon cannot be created.
pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Find", true, None::<&str>)?;
    let save = MenuItem::with_id(app, "save", "Save clipboard", true, None::<&str>)?;
    let notes = MenuItem::with_id(app, "notes", "Notes", true, None::<&str>)?;
    let manage = MenuItem::with_id(app, "manage", "Manage…", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "Lock", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &save, &notes, &manage, &lock, &quit])?;

    let mut tray = TrayIconBuilder::new()
        .tooltip("tuck")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => popup::show(app, Mode::Find, None),
            "save" => popup::show(app, Mode::Save, None),
            "notes" => popup::show(app, Mode::Notes, None),
            "manage" => {
                if let Err(error) = manager::open(app, None) {
                    crate::log::error(&format!("cannot open the management window: {error}"));
                }
            }
            "lock" => {
                lock::lock_now(app, lock::Reason::Manual);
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
                popup::show(tray.app_handle(), Mode::Find, None);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
