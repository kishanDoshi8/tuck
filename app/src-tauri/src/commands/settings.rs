//! The settings page. Fields of config.json are checked, applied to the
//! running app where they can be, and written with `config::set_setting`,
//! which keeps the rest of the file as it is. The abbreviation table and the
//! search history are about the data, so they live in the vault.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State, Window};
use tuck_core::abbrev::{Abbreviation, AbbreviationSettings, RowProblem};
use tuck_core::store::{StoreError, Vault};
use tuck_core::tables;

use crate::config::{Theme, set_setting};
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::hotkeys;
use crate::lock::Preset;
use crate::platform::dialog::{self, Pick};
use crate::state::{AppState, Mode};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    hotkey: String,
    save_hotkey: String,
    notes_hotkey: String,
    hotkey_error: Option<String>,
    /// Problems found at startup (see `AppState::warnings`).
    warnings: Vec<String>,
    unlock_preset: Preset,
    show_key_tips: bool,
    read_selection: bool,
    notes_formatting: bool,
    enter_pastes: bool,
    theme: Theme,
    start_with_windows: bool,
    /// The vault path in config.json, used from the next start.
    vault_path: String,
    /// The notes folder, in use at once.
    notes_path: String,
    /// The vault open now; differs from `vault_path` until a restart.
    running_vault_path: String,
    /// Windows Hello is set up, so presets with quick unlock can use it.
    hello_available: bool,
    /// Seconds a copied value stays on the clipboard, from the vault; `None`
    /// while it is locked.
    clipboard_clear_seconds: Option<u32>,
    /// The choices for it.
    clipboard_clear_choices: &'static [u32],
    /// Days after expiry when expired items are deleted; `None` when off,
    /// and while the vault is locked.
    delete_expired_days: Option<u32>,
    /// The choices for it.
    delete_expired_choices: &'static [u32],
}

/// Everything the settings page shows, as in use now.
#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> CommandResult<Settings> {
    let hotkeys = state.hotkeys()?.clone();
    let next_vault_path = state
        .next_vault_path
        .lock()
        .map_err(|_| CommandError::internal("settings lock poisoned"))?
        .clone();
    // Read both vault settings under one lock, released before building the
    // reply: a second `state.vault()` inside the struct expression would wait
    // on the first guard, still alive as a temporary, and hang forever.
    let (clipboard_clear_seconds, delete_expired_days) = {
        let vault = state.vault()?;
        match vault.as_ref() {
            Some(vault) => (
                Some(vault.clipboard_clear_seconds()),
                vault.delete_expired_after_days(),
            ),
            None => (None, None),
        }
    };
    Ok(Settings {
        hotkey_error: hotkeys.error(),
        hotkey: hotkeys.find,
        save_hotkey: hotkeys.save,
        notes_hotkey: hotkeys.notes,
        warnings: state.warnings(),
        unlock_preset: *state
            .preset
            .lock()
            .map_err(|_| CommandError::internal("settings lock poisoned"))?,
        show_key_tips: state.show_key_tips.load(Ordering::Relaxed),
        read_selection: state.read_selection.load(Ordering::Relaxed),
        notes_formatting: state.notes_formatting.load(Ordering::Relaxed),
        enter_pastes: state.enter_pastes.load(Ordering::Relaxed),
        theme: *state
            .theme
            .lock()
            .map_err(|_| CommandError::internal("settings lock poisoned"))?,
        start_with_windows: state.start_with_windows.load(Ordering::Relaxed),
        vault_path: next_vault_path.display().to_string(),
        notes_path: state.notes_path()?.display().to_string(),
        running_vault_path: state.vault_path()?.display().to_string(),
        hello_available: state.hello_available,
        clipboard_clear_seconds,
        clipboard_clear_choices: tables::CLIPBOARD_CLEAR_CHOICES,
        delete_expired_days,
        delete_expired_choices: tables::DELETE_EXPIRED_CHOICES,
    })
}

/// Changes a hotkey at once (see `hotkeys::replace`) and saves it.
#[tauri::command]
pub fn set_hotkey(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: Mode,
    hotkey: &str,
) -> CommandResult<()> {
    let hotkey = hotkey.trim();
    let old = state.hotkeys()?.get(mode).to_string();
    hotkeys::replace(&app, mode, hotkey)
        .map_err(|message| CommandError::new(ErrorCode::Unavailable, message))?;
    let name = match mode {
        Mode::Find => "hotkey",
        Mode::Save => "save_hotkey",
        Mode::Notes => "notes_hotkey",
    };
    // Not saved, not changed: a hotkey that works now but is gone after a
    // restart would be a surprise. The old one was released a moment ago,
    // so taking it back normally works.
    if let Err(error) = set_setting(&state.config_path, name, hotkey.into()) {
        let _ = hotkeys::replace(&app, mode, &old);
        return Err(error.into());
    }
    Ok(())
}

/// While the settings page records a hotkey, the current ones are off so
/// they reach the recorder instead of opening the popup.
#[tauri::command]
pub fn suspend_hotkeys(app: AppHandle, suspended: bool) {
    hotkeys::suspend(&app, suspended);
}

/// Changes the unlock preset at once: the lock watcher reads it every few
/// seconds. A preset without quick unlock also forgets the kept password.
#[tauri::command]
pub fn set_unlock_preset(state: State<'_, AppState>, preset: Preset) -> CommandResult<()> {
    set_setting(
        &state.config_path,
        "unlock_preset",
        serde_json::to_value(preset).map_err(|e| CommandError::internal(e.to_string()))?,
    )?;
    *state
        .preset
        .lock()
        .map_err(|_| CommandError::internal("settings lock poisoned"))? = preset;
    if !preset.policy().quick_unlock {
        state.forget_quick_unlock();
    }
    Ok(())
}

/// Shows or hides the key tips in the save popup (Settings, or "Hide tips"
/// in the popup), at once and in config.json.
#[tauri::command]
pub fn set_show_key_tips(state: State<'_, AppState>, show: bool) -> CommandResult<()> {
    set_setting(&state.config_path, "show_key_tips", show.into())?;
    state.show_key_tips.store(show, Ordering::Relaxed);
    Ok(())
}

/// Turns reading the selected text with the save hotkey on or off, at once
/// and in config.json.
#[tauri::command]
pub fn set_read_selection(state: State<'_, AppState>, on: bool) -> CommandResult<()> {
    set_setting(&state.config_path, "read_selection", on.into())?;
    state.read_selection.store(on, Ordering::Relaxed);
    Ok(())
}

/// Turns Markdown formatting in notes on or off (Settings, or the button in
/// the notes header), at once and in config.json.
#[tauri::command]
pub fn set_notes_formatting(state: State<'_, AppState>, on: bool) -> CommandResult<()> {
    set_setting(&state.config_path, "notes_formatting", on.into())?;
    state.notes_formatting.store(on, Ordering::Relaxed);
    Ok(())
}

/// Swaps Enter and Shift+Enter in Search (Enter pastes, Shift+Enter copies),
/// at once and in config.json.
#[tauri::command]
pub fn set_enter_pastes(state: State<'_, AppState>, on: bool) -> CommandResult<()> {
    set_setting(&state.config_path, "enter_pastes", on.into())?;
    state.enter_pastes.store(on, Ordering::Relaxed);
    Ok(())
}

/// Makes every window light, dark or the same as Windows, at once and in
/// config.json.
#[tauri::command]
pub fn set_theme(app: AppHandle, state: State<'_, AppState>, theme: Theme) -> CommandResult<()> {
    set_setting(
        &state.config_path,
        "theme",
        serde_json::to_value(theme).map_err(|e| CommandError::internal(e.to_string()))?,
    )?;
    *state
        .theme
        .lock()
        .map_err(|_| CommandError::internal("settings lock poisoned"))? = theme;
    app.set_theme(theme.for_windows());
    Ok(())
}

/// "Forget search history": drops every pick (docs/decisions/0009) and saves
/// at once, without a backup, as a usage save does. Backups made earlier
/// still hold the old history until they rotate out.
#[tauri::command]
pub async fn forget_search_history(state: State<'_, AppState>) -> CommandResult<()> {
    let mut guard = state.vault()?;
    let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
    vault.forget_picks()?;
    vault.save_usage()?;
    Ok(())
}

/// Sets how long a copied value stays on the clipboard. Stored in the vault
/// (it is about the data, so it travels with the file), with a full save.
/// Copies already made keep the time they were made with.
#[tauri::command]
pub async fn set_clipboard_clear(state: State<'_, AppState>, seconds: u32) -> CommandResult<()> {
    let mut guard = state.vault()?;
    let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
    vault.change_and_save(|vault| {
        if vault.set_clipboard_clear_seconds(seconds) {
            Ok(())
        } else {
            Err(CommandError::new(
                ErrorCode::InvalidInput,
                format!("{seconds} seconds is not one of the choices"),
            ))
        }
    })
}

/// How many items automatic deletion with `days` would delete now, shown
/// before the setting is turned on.
#[tauri::command]
pub fn expired_count(state: State<'_, AppState>, days: u32) -> CommandResult<usize> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or_else(CommandError::locked)?;
    Ok(vault.expired_for(days, SystemTime::now()).len())
}

/// Turns automatic deletion of expired items on (`days` after each item's
/// expiry) or off (`None`). Turning it on deletes what is due at once, so
/// the count Settings showed is what goes; it can be undone like a delete.
/// Returns how many items were deleted.
#[tauri::command]
pub async fn set_delete_expired(
    app: AppHandle,
    state: State<'_, AppState>,
    days: Option<u32>,
) -> CommandResult<usize> {
    {
        let mut guard = state.vault()?;
        let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
        vault.change_and_save(|vault| {
            if vault.set_delete_expired_after_days(days) {
                Ok(())
            } else {
                Err(CommandError::new(
                    ErrorCode::InvalidInput,
                    "that number of days is not one of the choices",
                ))
            }
        })?;
    }
    let deleted = state.delete_expired(SystemTime::now());
    super::notify_changed(&app);
    Ok(deleted)
}

/// A built-in row of the abbreviation table, as Settings shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltInRow {
    id: &'static str,
    shorts: Vec<&'static str>,
    expansions: Vec<&'static str>,
    secret: bool,
    on: bool,
    /// Added in a version newer than the table's last save.
    new: bool,
}

/// The abbreviation table for Settings (docs/decisions/0011): the built-in
/// rows with their on/off state, then the user's own.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AbbreviationTable {
    built_in: Vec<BuiltInRow>,
    rows: Vec<Abbreviation>,
    /// The stored table could not be read, so the built-in one is in use;
    /// saving replaces it.
    unreadable: bool,
}

/// The abbreviation table as stored, for editing.
#[tauri::command]
pub fn abbreviation_table(state: State<'_, AppState>) -> CommandResult<AbbreviationTable> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or_else(CommandError::locked)?;
    let (settings, unreadable) = match vault.abbreviation_settings() {
        Ok(stored) => (stored.unwrap_or_default(), false),
        Err(_) => (AbbreviationSettings::default(), true),
    };
    let built_in = tables::ABBREVIATIONS
        .iter()
        .map(|row| BuiltInRow {
            id: row.id,
            shorts: row.shorts.to_vec(),
            expansions: row.expansions.to_vec(),
            secret: row.secret,
            on: !settings.is_off(row.id),
            new: settings.is_new(row.id),
        })
        .collect();
    Ok(AbbreviationTable {
        built_in,
        rows: settings.rows,
        unreadable,
    })
}

/// The table as edited in Settings.
#[derive(Deserialize)]
pub struct AbbreviationEdit {
    /// Built-in rows turned off, by id.
    off: Vec<String>,
    rows: Vec<Abbreviation>,
}

/// Saves the abbreviation table if every row follows the rules, and returns
/// the problems otherwise (nothing is saved then). A full save with a
/// backup, like any edit: the table is part of the vault's data. Search,
/// close matches, suggestions and the secret-by-name rule use it at once.
#[tauri::command]
pub async fn save_abbreviations(
    state: State<'_, AppState>,
    table: AbbreviationEdit,
) -> CommandResult<Vec<RowProblem>> {
    let settings = AbbreviationSettings::saved(table.off, table.rows);
    let problems = settings.problems();
    if !problems.is_empty() {
        return Ok(problems);
    }
    let mut guard = state.vault()?;
    let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
    vault.change_and_save(|vault| -> CommandResult<()> {
        vault.set_abbreviation_settings(&settings)?;
        Ok(())
    })?;
    Ok(Vec::new())
}

/// Turns starting with Windows on or off at once. If Windows refuses (the
/// Store build's startup task turned off in Windows settings, a policy), the
/// setting is left as it was and the reason is shown on the page.
#[tauri::command]
pub fn set_start_with_windows(state: State<'_, AppState>, enabled: bool) -> CommandResult<()> {
    let before = state.start_with_windows.swap(enabled, Ordering::Relaxed);
    if let Err(error) = state.sync_start_with_windows() {
        state.start_with_windows.store(before, Ordering::Relaxed);
        // Put the entry back as it was; the original error is the one to show.
        let _ = state.sync_start_with_windows();
        return Err(CommandError::new(
            ErrorCode::Unavailable,
            format!("{error:#}"),
        ));
    }
    set_setting(&state.config_path, "start_with_windows", enabled.into())?;
    Ok(())
}

/// Opens the folder with tuck's log in File Explorer, for bug reports.
#[tauri::command]
pub fn open_log_folder() -> CommandResult<()> {
    let dir = crate::log::dir()
        .ok_or_else(|| CommandError::new(ErrorCode::Unavailable, "logging is not running"))?;
    // The MSIX build writes the log into its package folder; Explorer runs
    // outside the package and must be given that real location.
    let dir = crate::platform::package::real_path(&dir);
    if !cfg!(windows) {
        return Err(CommandError::new(
            ErrorCode::Unavailable,
            format!("the log is in {}", dir.display()),
        ));
    }
    // Explorer reports odd exit codes even on success, so only a failure to
    // start it counts.
    std::process::Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map_err(|e| CommandError::internal(format!("cannot open File Explorer: {e}")))?;
    Ok(())
}

/// Sets the vault used from the next start. Switching while the app runs
/// would mean locking, and the open window's state belongs to the old vault,
/// so the page offers a restart instead.
#[tauri::command]
pub fn set_vault_path(state: State<'_, AppState>, path: &str) -> CommandResult<()> {
    let path = check_vault_path(path.trim())?;
    set_setting(
        &state.config_path,
        "vault_path",
        path.display().to_string().into(),
    )?;
    *state
        .next_vault_path
        .lock()
        .map_err(|_| CommandError::internal("settings lock poisoned"))? = path;
    Ok(())
}

/// Shows the Windows dialog for an existing vault file, opened in the folder
/// of the vault in use. Returns the file picked, or `None` when canceled. It
/// changes nothing: the page then calls `set_vault_path`, which checks it.
#[tauri::command]
pub async fn pick_vault_file(
    window: Window,
    state: State<'_, AppState>,
) -> CommandResult<Option<String>> {
    let start = state.vault_path()?.parent().map(Path::to_path_buf);
    let kind = Pick::File {
        filter_name: "KeePass vault (*.kdbx)",
        pattern: "*.kdbx",
    };
    show_dialog(&window, kind, "Choose the vault file", start).await
}

/// What a folder is picked for, which sets the dialog's title and the folder
/// it opens in.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FolderPurpose {
    /// The notes folder: opens in the one in use.
    Notes,
    /// Where to move the vault: opens in the vault's folder.
    MoveVault,
}

/// Shows the Windows folder dialog. Returns the folder picked, or `None`
/// when canceled. It changes nothing by itself.
#[tauri::command]
pub async fn pick_folder(
    window: Window,
    state: State<'_, AppState>,
    purpose: FolderPurpose,
) -> CommandResult<Option<String>> {
    let (title, start) = match purpose {
        FolderPurpose::Notes => ("Choose the notes folder", Some(state.notes_path()?)),
        FolderPurpose::MoveVault => (
            "Move the vault to this folder",
            state.vault_path()?.parent().map(Path::to_path_buf),
        ),
    };
    show_dialog(&window, Pick::Folder, title, start).await
}

/// Runs the dialog off the async workers: it blocks until the user closes it.
async fn show_dialog(
    window: &Window,
    kind: Pick,
    title: &'static str,
    start: Option<PathBuf>,
) -> CommandResult<Option<String>> {
    let owner = crate::platform::raw_handle(window);
    let picked = tauri::async_runtime::spawn_blocking(move || {
        dialog::pick(owner, kind, title, start.as_deref())
    })
    .await
    .map_err(|e| CommandError::internal(format!("the file dialog failed: {e}")))?
    .map_err(|e| CommandError::new(ErrorCode::Unavailable, format!("{e:#}")))?;
    Ok(picked.map(|path| path.display().to_string()))
}

/// Where the vault is after `move_vault`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovedVault {
    path: String,
    /// Old files that could not be deleted (held by sync or antivirus),
    /// for the user to delete.
    left: Vec<String>,
}

/// Moves the open vault and its backups into `folder` and uses it there at
/// once (docs/SPEC.md, "Settings"). Nothing is deleted until every file is
/// copied and checked; config.json then points to the new place.
#[tauri::command]
pub async fn move_vault(state: State<'_, AppState>, folder: String) -> CommandResult<MovedVault> {
    let invalid = |message: &str| CommandError::new(ErrorCode::InvalidInput, message);
    let folder = PathBuf::from(folder.trim());
    if !folder.is_absolute() || !folder.is_dir() {
        return Err(invalid("pick a folder that exists"));
    }
    let running = state.vault_path()?;
    let next = state
        .next_vault_path
        .lock()
        .map_err(|_| CommandError::internal("settings lock poisoned"))?
        .clone();
    if next != running {
        return Err(invalid(
            "another vault file is chosen for the next start; restart tuck or choose this one again first",
        ));
    }
    let old_folder = running
        .parent()
        .ok_or_else(|| CommandError::internal("the vault path has no folder"))?
        .to_path_buf();
    if same_folder(&old_folder, &folder) {
        return Err(invalid("the vault is already in that folder"));
    }

    let mut guard = state.vault()?;
    let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
    let left = vault.move_to(&folder)?;
    let moved = vault.path().to_path_buf();
    if let Err(error) = set_setting(
        &state.config_path,
        "vault_path",
        moved.display().to_string().into(),
    ) {
        // The next start would look in the old folder: put the files back.
        return Err(match vault.move_to(&old_folder) {
            Ok(_) => error.into(),
            Err(_) => CommandError::internal(format!(
                "the vault was moved to {}, but the settings file could not be updated ({error:#}); choose that file in Settings",
                moved.display(),
            )),
        });
    }
    drop(guard);
    for slot in [&state.vault_path, &state.next_vault_path] {
        *slot
            .lock()
            .map_err(|_| CommandError::internal("settings lock poisoned"))? = moved.clone();
    }
    crate::log::info("vault moved");
    Ok(MovedVault {
        path: moved.display().to_string(),
        left: left.iter().map(|path| path.display().to_string()).collect(),
    })
}

/// Compares the folders as Windows resolves them (case, `..`, links), and
/// as typed when one cannot be resolved.
fn same_folder(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Changes the notes folder at once (docs/SPEC.md, "Notes"). Notes already
/// written stay where they are; the page says so. The folder itself is
/// created at the first save, but its parent must exist, so a typo is caught.
#[tauri::command]
pub fn set_notes_path(
    state: State<'_, AppState>,
    windows: State<'_, crate::note_window::NoteWindows>,
    path: &str,
) -> CommandResult<()> {
    let path = PathBuf::from(path.trim());
    let invalid = |message: &str| CommandError::new(ErrorCode::InvalidInput, message);
    // A note window saves to the folder in use, by name: moving the folder
    // under it would write its note into the new folder.
    if windows.any()? {
        return Err(invalid("close the note windows first"));
    }
    if !path.is_absolute() {
        return Err(invalid(
            "use a full path, like C:\\Users\\you\\Documents\\tuck\\notes",
        ));
    }
    if !path.parent().is_some_and(Path::is_dir) {
        return Err(invalid("the folder that holds it does not exist"));
    }
    if path.exists() && !path.is_dir() {
        return Err(invalid("that is a file, not a folder"));
    }
    set_setting(
        &state.config_path,
        "notes_path",
        path.display().to_string().into(),
    )?;
    *state
        .notes_path
        .lock()
        .map_err(|_| CommandError::internal("settings lock poisoned"))? = path;
    Ok(())
}

/// Restarts tuck, for settings that apply at start (the vault path). The
/// new copy waits for this one to exit (`platform::instance`); Tauri's own
/// restart does not, so the new copy found this one still running and quit.
///
/// Refused in a dev build (`tauri dev`): the dev command stops the frontend
/// dev server when this copy exits, so the new copy would show a "can't
/// reach this page" window, and it keeps the single running slot, so the
/// next `tauri dev` hands over to it and quits.
#[tauri::command]
pub fn restart(app: AppHandle) -> CommandResult<()> {
    if tauri::is_dev() {
        return Err(CommandError::new(
            ErrorCode::Unavailable,
            "a dev build cannot restart itself: quit tuck from the tray and run npm run tauri dev again",
        ));
    }
    let exe = std::env::current_exe()
        .map_err(|e| CommandError::internal(format!("cannot find the tuck executable: {e}")))?;
    std::process::Command::new(exe)
        .arg(crate::platform::instance::RESTARTED_ARG)
        .spawn()
        .map_err(|e| CommandError::internal(format!("cannot start tuck again: {e}")))?;
    app.exit(0);
    Ok(())
}

/// A full path to a `.kdbx` file in a folder that exists. The file itself
/// may be missing: tuck then offers to create a vault there. A file that is
/// there must be a KDBX 4 vault, so a wrong pick is caught now, not at the
/// next start.
fn check_vault_path(text: &str) -> CommandResult<PathBuf> {
    let invalid = |message: &str| CommandError::new(ErrorCode::InvalidInput, message);
    let path = PathBuf::from(text);
    if !path.is_absolute() {
        return Err(invalid("use a full path, like C:\\Users\\you\\vault.kdbx"));
    }
    let is_kdbx = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("kdbx"));
    if !is_kdbx {
        return Err(invalid("the vault file must end in .kdbx"));
    }
    if !path.parent().is_some_and(Path::is_dir) {
        return Err(invalid("that folder does not exist"));
    }
    if path.exists() {
        match Vault::check_file(&path) {
            Ok(()) => {}
            Err(error @ StoreError::UnsupportedFormat) => return Err(error.into()),
            Err(StoreError::Io(error)) => {
                return Err(CommandError::internal(format!(
                    "cannot read that file: {error}"
                )));
            }
            Err(_) => return Err(invalid("that file is not a KeePass vault")),
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_paths_must_be_full_kdbx_paths_in_existing_folders() {
        let dir = std::env::temp_dir();
        assert!(check_vault_path(&dir.join("vault.kdbx").display().to_string()).is_ok());
        assert!(check_vault_path(&dir.join("vault.KDBX").display().to_string()).is_ok());
        assert!(check_vault_path("vault.kdbx").is_err());
        assert!(check_vault_path(&dir.join("vault.txt").display().to_string()).is_err());
        let missing = dir.join("tuck-no-such-folder").join("vault.kdbx");
        assert!(check_vault_path(&missing.display().to_string()).is_err());
    }

    #[test]
    fn an_existing_vault_path_must_be_a_vault() {
        let dir = std::env::temp_dir().join(format!("tuck-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = dir.join("not-a-vault.kdbx");
        std::fs::write(&text, "just text").unwrap();
        let error = check_vault_path(&text.display().to_string()).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(
            error.message.contains("not a KeePass vault"),
            "{}",
            error.message
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_folder_sees_through_dots() {
        let dir = std::env::temp_dir().join(format!("tuck-same-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        assert!(same_folder(&dir, &dir.join("sub").join("..")));
        assert!(!same_folder(&dir, &dir.join("sub")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
