//! Pinned notes (docs/SPEC.md, "Notes", Pinning): a note opened in its own
//! window, an ordinary desktop window that shows in Alt+Tab and the taskbar,
//! so it can be reached without the hotkey. One window per note.
//!
//! Like the management window, a note window is created when pinned and
//! destroyed when closed. Closing it unpins the note; the frontend saves the
//! note before the window goes.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::popup;

/// Note windows are labeled `note-1`, `note-2`, ... The frontend reads the
/// label to know which UI to show, and capabilities/notes.json matches it.
const PREFIX: &str = "note-";

/// Event telling the popup the pinned notes changed (the notes list marks them).
const PINS_CHANGED: &str = "notes-pins-changed";

/// Whether `label` is a note window's.
pub fn is_note_window(label: &str) -> bool {
    label.starts_with(PREFIX)
}

/// One open note window.
struct Pin {
    label: String,
    /// The note's file name; `None` for a new note until its first save.
    note: Option<String>,
}

/// The open note windows, managed by Tauri next to `AppState`.
#[derive(Default)]
pub struct Pins {
    open: Mutex<Vec<Pin>>,
    /// Labels are never reused, so a late event for a closed window cannot
    /// reach a new one.
    next: AtomicU32,
}

impl Pins {
    fn open(&self) -> CommandResult<std::sync::MutexGuard<'_, Vec<Pin>>> {
        self.open
            .lock()
            .map_err(|_| CommandError::internal("pins lock poisoned"))
    }

    /// The file names of the pinned notes.
    ///
    /// # Errors
    /// Only when the lock is poisoned (a bug).
    pub fn notes(&self) -> CommandResult<Vec<String>> {
        Ok(self
            .open()?
            .iter()
            .filter_map(|pin| pin.note.clone())
            .collect())
    }

    /// Whether any note window is open, saved or not.
    ///
    /// # Errors
    /// Only when the lock is poisoned (a bug).
    pub fn any(&self) -> CommandResult<bool> {
        Ok(!self.open()?.is_empty())
    }

    /// The note shown in the window `label`: `Ok(None)` for a new note.
    ///
    /// # Errors
    /// `NotFound` when `label` is not an open note window.
    pub fn note_of(&self, label: &str) -> CommandResult<Option<String>> {
        self.open()?
            .iter()
            .find(|pin| pin.label == label)
            .map(|pin| pin.note.clone())
            .ok_or_else(|| CommandError::new(ErrorCode::NotFound, "this note is not pinned"))
    }

    /// A new note in the window `label` got its file at its first save.
    ///
    /// # Errors
    /// Only when the lock is poisoned (a bug).
    pub fn named(&self, label: &str, note: &str) -> CommandResult<()> {
        if let Some(pin) = self.open()?.iter_mut().find(|pin| pin.label == label) {
            pin.note.get_or_insert_with(|| note.to_string());
        }
        Ok(())
    }
}

/// Pins `note` (`None`: a new, empty note): opens it in its own window, or
/// brings its window to the front when it is already pinned. The popup hides,
/// as when the user moves on to another window.
///
/// On Windows a window must not be created from a synchronous command (it
/// deadlocks the event loop), so the command calling this is async.
///
/// # Errors
/// `InvalidInput` when `note` is not a note file name; when the window cannot
/// be created.
pub fn pin(app: &AppHandle, note: Option<String>) -> CommandResult<()> {
    if let Some(name) = &note
        && !tuck_core::notes::is_note_name(name)
    {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            format!("{name:?} is not a note file name"),
        ));
    }
    let pins = app.state::<Pins>();
    let existing = match &note {
        Some(name) => pins
            .open()?
            .iter()
            .find(|pin| pin.note.as_deref() == Some(name.as_str()))
            .map(|pin| pin.label.clone()),
        None => None,
    };
    popup::hide(app);
    if let Some(window) = existing.and_then(|label| app.get_webview_window(&label)) {
        window.unminimize().map_err(window_error)?;
        window.show().map_err(window_error)?;
        window.set_focus().map_err(window_error)?;
        return Ok(());
    }
    let label = format!("{PREFIX}{}", pins.next.fetch_add(1, Ordering::Relaxed) + 1);
    // Recorded before the window exists, so its first command finds it.
    pins.open()?.push(Pin {
        label: label.clone(),
        note,
    });
    let built = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title("tuck note")
        .inner_size(520.0, 600.0)
        .min_inner_size(320.0, 240.0)
        .center()
        .focused(true)
        .build();
    if let Err(error) = built {
        closed(app, &label);
        return Err(window_error(error));
    }
    let _ = app.emit(PINS_CHANGED, ());
    Ok(())
}

/// The window `label` was destroyed: its note is no longer pinned.
pub fn closed(app: &AppHandle, label: &str) {
    if let Ok(mut open) = app.state::<Pins>().open() {
        open.retain(|pin| pin.label != label);
    }
    let _ = app.emit(PINS_CHANGED, ());
}

#[allow(clippy::needless_pass_by_value)] // used with map_err
fn window_error(error: tauri::Error) -> CommandError {
    CommandError::internal(format!("cannot open the note window: {error}"))
}
