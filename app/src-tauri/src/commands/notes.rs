//! Notes in the popup (docs/SPEC.md, "Notes"). They are plain files outside
//! the vault, so these commands work while the vault is locked. Note text
//! reaches the frontend, which ADR 0005 allows: notes are not vault values.

// Tauri passes `State` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::sync::MutexGuard;
use std::time::SystemTime;

use serde::Serialize;
use tauri::State;

use crate::error::{CommandError, CommandResult};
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

#[tauri::command]
pub fn open_notes(state: State<'_, AppState>) -> CommandResult<NotesStart> {
    let _io = notes_io(&state)?;
    let dir = &state.config.notes_path;
    let note = notes::latest(dir)?
        .map(|name| notes::read(dir, &name))
        .transpose()?;
    Ok(NotesStart {
        folder: dir.display().to_string(),
        synced: notes::is_in_onedrive(dir),
        note,
    })
}

#[tauri::command]
pub fn read_note(state: State<'_, AppState>, name: &str) -> CommandResult<NoteContent> {
    let _io = notes_io(&state)?;
    notes::read(&state.config.notes_path, name)
}

/// The notes list (Ctrl+L), filtered by `filter`.
#[tauri::command]
pub fn list_notes(state: State<'_, AppState>, filter: &str) -> CommandResult<Vec<NoteSummary>> {
    let _io = notes_io(&state)?;
    notes::list(&state.config.notes_path, filter)
}

/// Moves a note to the `deleted` folder; returns its name there.
#[tauri::command]
pub fn delete_note(state: State<'_, AppState>, name: &str) -> CommandResult<String> {
    let _io = notes_io(&state)?;
    notes::delete(&state.config.notes_path, name)
}

/// Saves a note (see `notes::write`); `name` is `None` for a new note.
#[tauri::command]
pub fn write_note(
    state: State<'_, AppState>,
    name: Option<String>,
    text: String,
    format: FileFormat,
    stamp: Option<Stamp>,
    utc_offset_seconds: i32,
) -> CommandResult<WriteOutcome> {
    let _io = notes_io(&state)?;
    notes::write(
        &state.config.notes_path,
        name.as_deref(),
        &text,
        format,
        stamp,
        SystemTime::now(),
        utc_offset_seconds,
    )
}

fn notes_io<'a>(state: &'a State<'_, AppState>) -> CommandResult<MutexGuard<'a, ()>> {
    state
        .notes_io
        .lock()
        .map_err(|_| CommandError::internal("notes lock poisoned"))
}
