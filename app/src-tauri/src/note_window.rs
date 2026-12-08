//! Pinned notes (docs/SPEC.md, "Notes", Pinning): a note opened in its own
//! window, an ordinary desktop window that shows in Alt+Tab and the taskbar,
//! so it can be reached without the hotkey. One window per note.
//!
//! Like the management window, a note window is created when pinned and
//! destroyed when closed. Closing it unpins the note; the frontend saves the
//! note and calls `unpin` before the window goes. Pinned notes are kept in
//! `pinned-notes.json` next to config.json, with each window's size and
//! position, and reopen when tuck starts.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::popup;
use crate::state::AppState;

/// Note windows are labeled `note-1`, `note-2`, ... The frontend reads the
/// label to know which UI to show, and capabilities/notes.json matches it.
const PREFIX: &str = "note-";

/// Event telling the popup the pinned notes changed (the notes list marks them).
const PINS_CHANGED: &str = "notes-pins-changed";

/// The file in the config folder that lists the pinned notes.
const FILE_NAME: &str = "pinned-notes.json";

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

/// What `Pins::reserve` found.
enum Reserved {
    /// The note is pinned already, in this window.
    Open(String),
    /// A label for a new window.
    New(String),
}

/// Where a note window was, in physical pixels, as Windows reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Geometry {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

/// A pinned note as `pinned-notes.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SavedPin {
    note: String,
    /// `None` until the window was first left: it opens centred.
    #[serde(default)]
    geometry: Option<Geometry>,
}

/// The open note windows and the saved list, managed by Tauri next to
/// `AppState`.
///
/// The two lists change apart on purpose. Quitting tuck destroys every
/// window, which removes it from `open`; the saved list only changes when the
/// user pins or unpins a note, or leaves a moved window, so quitting keeps
/// the notes pinned for the next start.
pub struct Pins {
    open: Mutex<Vec<Pin>>,
    saved: Mutex<Vec<SavedPin>>,
    file: PathBuf,
    /// Labels are never reused, so a late event for a closed window cannot
    /// reach a new one.
    next: AtomicU32,
}

impl Pins {
    /// The pinned notes saved in `config_dir`. A missing or unreadable file
    /// means none: pins are a convenience, never a reason not to start.
    pub fn load(config_dir: &Path) -> Self {
        let file = config_dir.join(FILE_NAME);
        let saved = fs::read_to_string(&file)
            .ok()
            .map(|text| parse(&text))
            .unwrap_or_default();
        Self {
            open: Mutex::new(Vec::new()),
            saved: Mutex::new(saved),
            file,
            next: AtomicU32::new(0),
        }
    }

    fn open(&self) -> CommandResult<MutexGuard<'_, Vec<Pin>>> {
        self.open
            .lock()
            .map_err(|_| CommandError::internal("pins lock poisoned"))
    }

    fn saved(&self) -> CommandResult<MutexGuard<'_, Vec<SavedPin>>> {
        self.saved
            .lock()
            .map_err(|_| CommandError::internal("pins lock poisoned"))
    }

    /// Writes the saved list. A failure is logged, not shown: the note
    /// itself is saved, only its reopening at the next start is at stake.
    fn store(&self, saved: &[SavedPin]) {
        let written = serde_json::to_string_pretty(saved)
            .map_err(|error| error.to_string())
            .and_then(|text| fs::write(&self.file, text).map_err(|error| error.to_string()));
        if let Err(error) = written {
            crate::log::error(&format!("cannot save the pinned notes: {error}"));
        }
    }

    /// Adds `note` to the saved list, if it is not there yet.
    fn remember(&self, note: &str) -> CommandResult<()> {
        let mut saved = self.saved()?;
        if !saved.iter().any(|pin| pin.note == note) {
            saved.push(SavedPin {
                note: note.to_string(),
                geometry: None,
            });
            self.store(&saved);
        }
        Ok(())
    }

    /// Finds the window of `note`, or reserves a label for a new one. One
    /// lock for both, so two quick pins of the same note cannot open two
    /// windows on one file. The reservation is recorded before the window
    /// exists, so its first command finds it.
    fn reserve(&self, note: Option<&str>) -> CommandResult<Reserved> {
        let mut open = self.open()?;
        if let Some(name) = note
            && let Some(pin) = open.iter().find(|pin| pin.note.as_deref() == Some(name))
        {
            return Ok(Reserved::Open(pin.label.clone()));
        }
        let label = format!("{PREFIX}{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        open.push(Pin {
            label: label.clone(),
            note: note.map(str::to_string),
        });
        Ok(Reserved::New(label))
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

    /// A new note in the window `label` got its file at its first save: it
    /// is now pinned under that name, and reopens at the next start.
    ///
    /// # Errors
    /// Only when the lock is poisoned (a bug).
    pub fn named(&self, label: &str, note: &str) -> CommandResult<()> {
        if let Some(pin) = self.open()?.iter_mut().find(|pin| pin.label == label) {
            pin.note.get_or_insert_with(|| note.to_string());
        }
        self.remember(note)
    }

    /// The user closed the window `label` (Ctrl+P, its button, its X): its
    /// note no longer reopens at start. The window is destroyed next.
    ///
    /// # Errors
    /// Only when the lock is poisoned (a bug).
    pub fn unpin(&self, label: &str) -> CommandResult<()> {
        let Some(note) = self.note_of(label).ok().flatten() else {
            return Ok(());
        };
        let mut saved = self.saved()?;
        saved.retain(|pin| pin.note != note);
        self.store(&saved);
        Ok(())
    }

    /// Records where the window is, when it is left: Windows moves and
    /// resizes windows in many small steps, so saving at each would write
    /// the file dozens of times a second. A minimized or maximized window
    /// keeps the place it had before.
    pub fn left(&self, window: &WebviewWindow) {
        if window.is_minimized().unwrap_or(true) || window.is_maximized().unwrap_or(true) {
            return;
        }
        let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) else {
            return;
        };
        let Some(note) = self.note_of(window.label()).ok().flatten() else {
            return;
        };
        let Ok(mut saved) = self.saved() else {
            return;
        };
        let geometry = Geometry {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
        };
        if let Some(pin) = saved.iter_mut().find(|pin| pin.note == note)
            && pin.geometry != Some(geometry)
        {
            pin.geometry = Some(geometry);
            self.store(&saved);
        }
    }
}

/// The saved list in `text`; an entry that is not a note file name, or
/// repeats one, is left out, and a damaged file counts as empty.
fn parse(text: &str) -> Vec<SavedPin> {
    let all: Vec<SavedPin> = serde_json::from_str(text).unwrap_or_default();
    let mut kept: Vec<SavedPin> = Vec::new();
    for pin in all {
        if tuck_core::notes::is_note_name(&pin.note) && !kept.iter().any(|k| k.note == pin.note) {
            kept.push(pin);
        }
    }
    kept
}

/// Whether a window at `geometry` can be reached: the middle of its top edge
/// (where the title bar is) is on one of `monitors` (x, y, width, height).
/// A monitor unplugged since tuck last ran leaves its windows off screen.
fn on_screen(geometry: Geometry, monitors: &[(i32, i32, u32, u32)]) -> bool {
    let x = i64::from(geometry.x) + i64::from(geometry.width) / 2;
    let y = i64::from(geometry.y) + 16;
    monitors.iter().any(|&(left, top, width, height)| {
        let (left, top) = (i64::from(left), i64::from(top));
        x >= left && x < left + i64::from(width) && y >= top && y < top + i64::from(height)
    })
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
pub fn pin(app: &AppHandle, note: Option<&str>) -> CommandResult<()> {
    if let Some(name) = &note
        && !tuck_core::notes::is_note_name(name)
    {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            format!("{name:?} is not a note file name"),
        ));
    }
    let pins = app.state::<Pins>();
    popup::hide(app);
    let label = match pins.reserve(note)? {
        Reserved::Open(label) => {
            if let Some(window) = app.get_webview_window(&label) {
                window.unminimize().map_err(window_error)?;
                window.show().map_err(window_error)?;
                window.set_focus().map_err(window_error)?;
            }
            return Ok(());
        }
        Reserved::New(label) => label,
    };
    if let Some(name) = note {
        pins.remember(name)?;
    }
    open_window(app, &label, None, true)
}

/// Reopens the notes pinned when tuck last ran, where they were, without
/// taking the focus. A note whose file is gone is dropped from the list.
pub fn restore(app: &AppHandle) {
    let pins = app.state::<Pins>();
    let Ok(dir) = app.state::<AppState>().notes_path() else {
        return;
    };
    let Ok(mut saved) = pins.saved() else {
        return;
    };
    let before = saved.len();
    saved.retain(|pin| dir.join(&pin.note).is_file());
    if saved.len() != before {
        pins.store(&saved);
    }
    let reopen = saved.clone();
    drop(saved);
    for pin in reopen {
        let opened = match pins.reserve(Some(&pin.note)) {
            Ok(Reserved::New(label)) => open_window(app, &label, pin.geometry, false),
            Ok(Reserved::Open(_)) => Ok(()),
            Err(error) => Err(error),
        };
        if let Err(error) = opened {
            crate::log::error(&format!("cannot reopen a pinned note: {}", error.message));
        }
    }
}

/// Creates the note window `label` (see `Pins::reserve`), at `geometry`
/// when it is on screen, else centred.
fn open_window(
    app: &AppHandle,
    label: &str,
    geometry: Option<Geometry>,
    focused: bool,
) -> CommandResult<()> {
    // Hidden until placed, so it does not appear centred and then jump.
    let built = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title("tuck note")
        .inner_size(520.0, 600.0)
        .min_inner_size(320.0, 240.0)
        .center()
        .focused(focused)
        .visible(false)
        .build();
    let window = match built {
        Ok(window) => window,
        Err(error) => {
            closed(app, label);
            return Err(window_error(error));
        }
    };
    if let Some(geometry) = geometry {
        let monitors: Vec<(i32, i32, u32, u32)> = window
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .map(|m| {
                let (position, size) = (m.position(), m.size());
                (position.x, position.y, size.width, size.height)
            })
            .collect();
        if on_screen(geometry, &monitors) {
            let _ = window.set_size(PhysicalSize::new(geometry.width, geometry.height));
            let _ = window.set_position(PhysicalPosition::new(geometry.x, geometry.y));
        }
    }
    window.show().map_err(window_error)?;
    if focused {
        window.set_focus().map_err(window_error)?;
    }
    let _ = app.emit(PINS_CHANGED, ());
    Ok(())
}

/// The window `label` was destroyed, by the user or by quitting: it is no
/// longer open. The saved list is left as it is (see `Pins`).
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_list_skips_bad_and_repeated_names() {
        let text = r#"[
            {"note": "2026-12-08-143205.md", "geometry": {"x": 10, "y": 20, "width": 520, "height": 600}},
            {"note": "../outside.md"},
            {"note": "2026-12-08-143205.md"},
            {"note": "2026-12-09-090000.md"}
        ]"#;
        let pins = parse(text);
        assert_eq!(pins.len(), 2);
        assert_eq!(
            pins[0].geometry,
            Some(Geometry {
                x: 10,
                y: 20,
                width: 520,
                height: 600
            })
        );
        assert_eq!(pins[1].note, "2026-12-09-090000.md");
        assert_eq!(pins[1].geometry, None);
        assert!(parse("not json").is_empty());
    }

    #[test]
    fn a_window_off_every_monitor_is_not_placed_there() {
        let monitors = [(0, 0, 1920, 1080), (1920, 0, 2560, 1440)];
        let at = |x, y| Geometry {
            x,
            y,
            width: 520,
            height: 600,
        };
        assert!(on_screen(at(100, 100), &monitors));
        assert!(on_screen(at(2500, 50), &monitors), "on the second monitor");
        assert!(!on_screen(at(5000, 100), &monitors), "the monitor is gone");
        assert!(
            !on_screen(at(100, -400), &monitors),
            "title bar above the screen"
        );
        assert!(!on_screen(at(100, 100), &[]));
    }
}
