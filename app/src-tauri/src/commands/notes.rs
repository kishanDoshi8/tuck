//! Notes in the popup (docs/SPEC.md, "Notes"). They are plain files outside
//! the vault, so these commands work while the vault is locked. Note text
//! reaches the frontend, which ADR 0005 allows: notes are not vault values.

// Tauri passes `State` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::sync::MutexGuard;
use std::time::SystemTime;

use serde::Serialize;
use tauri::{AppHandle, State, WebviewWindow, Window};

use tuck_core::notes::secret_in_paste;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::note_window::{self, NoteWindows};
use crate::notes::{self, FileFormat, NoteContent, NoteSummary, Stamp, WriteOutcome};
use crate::state::AppState;

/// What the notes view needs when the popup opens on it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotesStart {
    folder: String,
    /// The folder is in OneDrive, so notes are uploaded as plain text.
    synced: bool,
    /// The last edited note; `None` when there are no notes yet.
    note: Option<NoteContent>,
    /// The note window is pinned on top of other apps; never the popup.
    pinned: bool,
}

/// The popup's notes view opens on the last edited note that is not open
/// in a window: such a note is edited there only, so two places never save
/// the same file.
#[tauri::command]
pub fn open_notes(
    state: State<'_, AppState>,
    windows: State<'_, NoteWindows>,
) -> CommandResult<NotesStart> {
    let _io = notes_io(&state)?;
    let dir = state.notes_path()?;
    let note = notes::latest(&dir, &windows.notes()?)?;
    start(&dir, note.as_deref(), false)
}

/// What a note window shows: its note, or a new one.
#[tauri::command]
pub fn open_window_note(
    window: Window,
    state: State<'_, AppState>,
    windows: State<'_, NoteWindows>,
) -> CommandResult<NotesStart> {
    let note = windows.note_of(window.label())?;
    let _io = notes_io(&state)?;
    start(
        &state.notes_path()?,
        note.as_deref(),
        windows.is_pinned(window.label())?,
    )
}

/// Opens a note (`None`: a new one) in its own window, or brings its window
/// to the front. Async because creating a window from a
/// synchronous command deadlocks on Windows.
#[tauri::command]
pub async fn open_note_window(app: AppHandle, name: Option<String>) -> CommandResult<()> {
    note_window::open(&app, name.as_deref())
}

/// The user closes a note window: its note no longer reopens at start. The
/// frontend saves the note first and destroys the window after.
#[tauri::command]
pub fn forget_note_window(window: Window, windows: State<'_, NoteWindows>) -> CommandResult<()> {
    windows.forget(window.label())
}

/// Pins the calling note window on top of other apps, or unpins it. A
/// synchronous command, so it runs on the main thread like the window events
/// and a maximized window is restored before the pin is recorded.
#[tauri::command]
pub fn set_note_pinned(window: WebviewWindow, pinned: bool) -> CommandResult<()> {
    note_window::set_pinned(&window, pinned)
}

fn start(dir: &std::path::Path, note: Option<&str>, pinned: bool) -> CommandResult<NotesStart> {
    Ok(NotesStart {
        folder: dir.display().to_string(),
        synced: notes::is_in_onedrive(dir),
        note: note.map(|name| notes::read(dir, name)).transpose()?,
        pinned,
    })
}

/// Opens the note `name` from the notes list.
#[tauri::command]
pub fn read_note(state: State<'_, AppState>, name: &str) -> CommandResult<NoteContent> {
    let _io = notes_io(&state)?;
    notes::read(&state.notes_path()?, name)
}

/// The notes list (Ctrl+L), filtered by `filter`.
#[tauri::command]
pub fn list_notes(
    state: State<'_, AppState>,
    windows: State<'_, NoteWindows>,
    filter: &str,
) -> CommandResult<Vec<NoteSummary>> {
    let _io = notes_io(&state)?;
    notes::list(&state.notes_path()?, filter, &windows.notes()?)
}

/// Moves a note to the `deleted` folder; returns its name there. A note
/// open in a window is refused: the window would save it back.
#[tauri::command]
pub fn delete_note(
    state: State<'_, AppState>,
    windows: State<'_, NoteWindows>,
    name: &str,
) -> CommandResult<String> {
    if windows.notes()?.iter().any(|open| open == name) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the note is open in a window: close it first",
        ));
    }
    let _io = notes_io(&state)?;
    notes::delete(&state.notes_path()?, name)
}

/// Copies a note's code block (the copy button on its bar). Works while the
/// vault is locked: note text is not a vault value.
#[tauri::command]
pub fn copy_text(text: &str) -> CommandResult<()> {
    crate::clipboard::copy_excluded(text)?;
    Ok(())
}

/// Opens a web link from a note in the default browser (Ctrl+click on a
/// link). Only `http` and `https` links with a host are opened, so a note
/// cannot start a program or open a file (`tuck_core::notes::web_link`).
#[tauri::command]
pub fn open_link(link: &str) -> CommandResult<()> {
    let link = tuck_core::notes::web_link(link).ok_or_else(|| {
        CommandError::new(ErrorCode::InvalidInput, "only web links (http, https) open")
    })?;
    crate::platform::open::web_link(link)
        .map_err(|e| CommandError::new(ErrorCode::Unavailable, format!("{e:#}")))
}

/// Saves an image pasted into a note in the attachments folder and returns
/// its file name (docs/SPEC.md, "Notes", Images; ADR 0014). The request body
/// is the image's bytes, so they are not sent as JSON; the `utc-offset`
/// header carries the local time's offset in seconds, for the name.
/// Works while the vault is locked, like every note.
#[tauri::command]
pub fn save_note_image(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> CommandResult<String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the image must be sent as bytes",
        ));
    };
    let utc_offset_seconds = request
        .headers()
        .get("utc-offset")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<i32>().ok())
        .unwrap_or(0);
    let _io = notes_io(&state)?;
    notes::save_image(
        &state.notes_path()?,
        bytes,
        SystemTime::now(),
        utc_offset_seconds,
    )
}

/// The bytes of an image in the attachments folder, to show in a note. Sent
/// as a raw response, which the page turns into a `blob:` URL.
#[tauri::command]
pub fn read_note_image(
    state: State<'_, AppState>,
    name: &str,
) -> CommandResult<tauri::ipc::Response> {
    let bytes = notes::read_image(&state.notes_path()?, name)?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Opens an image of a note in the default image viewer (Ctrl+click).
#[tauri::command]
pub fn open_note_image(state: State<'_, AppState>, name: &str) -> CommandResult<()> {
    let path = notes::image_path(&state.notes_path()?, name)?;
    crate::platform::open::file(&path)
        .map_err(|e| CommandError::new(ErrorCode::Unavailable, format!("{e:#}")))
}

/// A secret found in pasted text (see `check_paste`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastedSecret {
    /// The part to move into the vault: the paste trimmed, or one line of it.
    value: String,
    kind: &'static str,
}

/// The secrets nudge (docs/SPEC.md, "Notes"): whether text pasted into a
/// note is a secret, so the note can offer to move it into the vault. Uses
/// the vault's abbreviation table when it is unlocked, else the built-in one.
/// Does not count as using the vault, so pasting does not delay the idle lock.
#[tauri::command]
pub fn check_paste(state: State<'_, AppState>, text: &str) -> Option<PastedSecret> {
    let from_vault = state
        .vault
        .lock()
        .ok()
        .and_then(|vault| vault.as_ref().map(tuck_core::store::Vault::abbreviations));
    let abbreviations = from_vault.unwrap_or_default();
    secret_in_paste(text, &abbreviations).map(|found| PastedSecret {
        value: found.value.to_string(),
        kind: found.kind.filter_name(),
    })
}

/// Saves a note (see `notes::write`); `name` is `None` for a new note. A new
/// note in a note window keeps its window: it reopens with that file.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn write_note(
    window: Window,
    state: State<'_, AppState>,
    windows: State<'_, NoteWindows>,
    name: Option<String>,
    text: String,
    format: FileFormat,
    stamp: Option<Stamp>,
    utc_offset_seconds: i32,
) -> CommandResult<WriteOutcome> {
    let _io = notes_io(&state)?;
    let outcome = notes::write(
        &state.notes_path()?,
        name.as_deref(),
        &text,
        format,
        stamp,
        SystemTime::now(),
        utc_offset_seconds,
    )?;
    if let Some(saved) = outcome.name()
        && name.is_none()
        && note_window::is_note_window(window.label())
    {
        windows.named(window.label(), saved)?;
    }
    Ok(outcome)
}

fn notes_io<'a>(state: &'a State<'_, AppState>) -> CommandResult<MutexGuard<'a, ()>> {
    state
        .notes_io
        .lock()
        .map_err(|_| CommandError::internal("notes lock poisoned"))
}
