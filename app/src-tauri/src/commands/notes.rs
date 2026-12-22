//! Notes in the popup (docs/SPEC.md, "Notes"). They are plain files outside
//! the vault, so these commands work while the vault is locked. Note text
//! reaches the frontend, which ADR 0005 allows: notes are not vault values.

// Tauri passes `State` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::sync::MutexGuard;
use std::time::SystemTime;

use serde::Serialize;
use tauri::{AppHandle, State, Window};

use tuck_core::notes::secret_in_paste;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::note_window::{self, Pins};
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
}

/// The popup's notes view opens on the last edited note that is not pinned:
/// a pinned note is edited in its own window only, so two places never save
/// the same file.
#[tauri::command]
pub fn open_notes(state: State<'_, AppState>, pins: State<'_, Pins>) -> CommandResult<NotesStart> {
    let _io = notes_io(&state)?;
    let dir = state.notes_path()?;
    let note = notes::latest(&dir, &pins.notes()?)?;
    start(&dir, note.as_deref())
}

/// What a note window shows: its pinned note, or a new note.
#[tauri::command]
pub fn open_pinned_note(
    window: Window,
    state: State<'_, AppState>,
    pins: State<'_, Pins>,
) -> CommandResult<NotesStart> {
    let note = pins.note_of(window.label())?;
    let _io = notes_io(&state)?;
    start(&state.notes_path()?, note.as_deref())
}

/// Pins a note (`None`: a new one), opening it in its own window or bringing
/// its window to the front. Async because creating a window from a
/// synchronous command deadlocks on Windows.
#[tauri::command]
pub async fn pin_note(app: AppHandle, name: Option<String>) -> CommandResult<()> {
    note_window::pin(&app, name.as_deref())
}

/// The user closes a note window: its note no longer reopens at start. The
/// frontend saves the note first and destroys the window after.
#[tauri::command]
pub fn unpin_note(window: Window, pins: State<'_, Pins>) -> CommandResult<()> {
    pins.unpin(window.label())
}

fn start(dir: &std::path::Path, note: Option<&str>) -> CommandResult<NotesStart> {
    Ok(NotesStart {
        folder: dir.display().to_string(),
        synced: notes::is_in_onedrive(dir),
        note: note.map(|name| notes::read(dir, name)).transpose()?,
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
    pins: State<'_, Pins>,
    filter: &str,
) -> CommandResult<Vec<NoteSummary>> {
    let _io = notes_io(&state)?;
    notes::list(&state.notes_path()?, filter, &pins.notes()?)
}

/// Moves a note to the `deleted` folder; returns its name there. A pinned
/// note is refused: its window would save it back.
#[tauri::command]
pub fn delete_note(
    state: State<'_, AppState>,
    pins: State<'_, Pins>,
    name: &str,
) -> CommandResult<String> {
    if pins.notes()?.iter().any(|pinned| pinned == name) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the note is pinned: close its window first",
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
/// note in a note window keeps its window: the window now pins that file.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn write_note(
    window: Window,
    state: State<'_, AppState>,
    pins: State<'_, Pins>,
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
        pins.named(window.label(), saved)?;
    }
    Ok(outcome)
}

fn notes_io<'a>(state: &'a State<'_, AppState>) -> CommandResult<MutexGuard<'a, ()>> {
    state
        .notes_io
        .lock()
        .map_err(|_| CommandError::internal("notes lock poisoned"))
}
