//! Note windows (docs/SPEC.md, "Notes", Note windows): a note opened in its
//! own window, an ordinary desktop window that shows in Alt+Tab and the
//! taskbar, so it can be reached without the hotkey. One window per note.
//! A window can be pinned: it then stays on top of other apps.
//!
//! Like the management window, a note window is created when opened and
//! destroyed when closed. The frontend saves the note and calls `forget`
//! before the window goes. The open notes are kept in `pinned-notes.json`
//! next to config.json, with each window's size, position and whether it is
//! pinned, and reopen when tuck starts.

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

/// Event telling the popup a note window opened or closed (the notes list
/// marks the notes open in one).
const WINDOWS_CHANGED: &str = "note-windows-changed";

/// Event telling a note window it was unpinned by being maximized.
const UNPINNED: &str = "note-unpinned";

/// The file in the config folder that lists the notes open in a window. The
/// name is from before 0.9.0, when every note window was called pinned.
const FILE_NAME: &str = "pinned-notes.json";

/// Whether `label` is a note window's.
pub fn is_note_window(label: &str) -> bool {
    label.starts_with(PREFIX)
}

/// One open note window.
struct OpenNote {
    label: String,
    /// The note's file name; `None` for a new note until its first save.
    note: Option<String>,
    /// The window stays on top of other apps.
    pinned: bool,
}

/// What `NoteWindows::reserve` found.
enum Reserved {
    /// The note has a window already, this one.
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

/// A note open in a window, as `pinned-notes.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SavedNote {
    note: String,
    /// `None` until the window was first left: it opens centred.
    #[serde(default)]
    geometry: Option<Geometry>,
    /// On top of other apps. Missing in files from before 0.9.0, whose notes
    /// come back as ordinary windows.
    #[serde(default)]
    pinned: bool,
}

/// The open note windows and the saved list, managed by Tauri next to
/// `AppState`.
///
/// The two lists change apart on purpose. Quitting tuck destroys every
/// window, which removes it from `open`; the saved list only changes when the
/// user opens, closes, pins or unpins a window, or leaves a moved one, so
/// quitting keeps the windows for the next start.
pub struct NoteWindows {
    open: Mutex<Vec<OpenNote>>,
    saved: Mutex<Vec<SavedNote>>,
    file: PathBuf,
    /// Labels are never reused, so a late event for a closed window cannot
    /// reach a new one.
    next: AtomicU32,
}

impl NoteWindows {
    /// The note windows saved in `config_dir`. A missing or unreadable file
    /// means none: they are a convenience, never a reason not to start.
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

    fn open(&self) -> CommandResult<MutexGuard<'_, Vec<OpenNote>>> {
        self.open
            .lock()
            .map_err(|_| CommandError::internal("note windows lock poisoned"))
    }

    fn saved(&self) -> CommandResult<MutexGuard<'_, Vec<SavedNote>>> {
        self.saved
            .lock()
            .map_err(|_| CommandError::internal("note windows lock poisoned"))
    }

    /// Writes the saved list. A failure is logged, not shown: the note
    /// itself is saved, only its reopening at the next start is at stake.
    fn store(&self, saved: &[SavedNote]) {
        let written = serde_json::to_string_pretty(saved)
            .map_err(|error| error.to_string())
            .and_then(|text| fs::write(&self.file, text).map_err(|error| error.to_string()));
        if let Err(error) = written {
            crate::log::error(&format!("cannot save the list of note windows: {error}"));
        }
    }

    /// Adds `note` to the saved list, if it is not there yet.
    fn remember(&self, note: &str, pinned: bool) -> CommandResult<()> {
        let mut saved = self.saved()?;
        if !saved.iter().any(|entry| entry.note == note) {
            saved.push(SavedNote {
                note: note.to_string(),
                geometry: None,
                pinned,
            });
            self.store(&saved);
        }
        Ok(())
    }

    /// Finds the window of `note`, or reserves a label for a new one. One
    /// lock for both, so opening the same note twice quickly cannot give two
    /// windows on one file. The reservation is recorded before the window
    /// exists, so its first command finds it.
    fn reserve(&self, note: Option<&str>, pinned: bool) -> CommandResult<Reserved> {
        let mut open = self.open()?;
        if let Some(name) = note
            && let Some(entry) = open
                .iter()
                .find(|entry| entry.note.as_deref() == Some(name))
        {
            return Ok(Reserved::Open(entry.label.clone()));
        }
        let label = format!("{PREFIX}{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        open.push(OpenNote {
            label: label.clone(),
            note: note.map(str::to_string),
            pinned,
        });
        Ok(Reserved::New(label))
    }

    /// The file names of the notes open in a window.
    ///
    /// # Errors
    /// Only when the lock is poisoned (a bug).
    pub fn notes(&self) -> CommandResult<Vec<String>> {
        Ok(self
            .open()?
            .iter()
            .filter_map(|entry| entry.note.clone())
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
            .find(|entry| entry.label == label)
            .map(|entry| entry.note.clone())
            .ok_or_else(|| CommandError::new(ErrorCode::NotFound, "this window has no note"))
    }

    /// Whether the window `label` is pinned on top of other apps.
    ///
    /// # Errors
    /// Only when the lock is poisoned (a bug).
    pub fn is_pinned(&self, label: &str) -> CommandResult<bool> {
        Ok(self
            .open()?
            .iter()
            .any(|window| window.label == label && window.pinned))
    }

    /// Records whether the window `label` is pinned, for the next start too.
    /// A new note without a file yet is recorded at its first save.
    fn record_pinned(&self, label: &str, pinned: bool) -> CommandResult<()> {
        let note = {
            let mut open = self.open()?;
            let Some(window) = open.iter_mut().find(|window| window.label == label) else {
                return Ok(());
            };
            window.pinned = pinned;
            window.note.clone()
        };
        let mut saved = self.saved()?;
        if let Some(entry) = saved.iter_mut().find(|s| Some(&s.note) == note.as_ref())
            && entry.pinned != pinned
        {
            entry.pinned = pinned;
            self.store(&saved);
        }
        Ok(())
    }

    /// A new note in the window `label` got its file at its first save: the
    /// window now reopens with it at the next start.
    ///
    /// # Errors
    /// Only when the lock is poisoned (a bug).
    pub fn named(&self, label: &str, note: &str) -> CommandResult<()> {
        let mut pinned = false;
        if let Some(window) = self.open()?.iter_mut().find(|window| window.label == label) {
            window.note.get_or_insert_with(|| note.to_string());
            pinned = window.pinned;
        }
        self.remember(note, pinned)
    }

    /// The user closed the window `label` (Ctrl+W, its X): its note no
    /// longer reopens at start. The window is destroyed next.
    ///
    /// # Errors
    /// Only when the lock is poisoned (a bug).
    pub fn forget(&self, label: &str) -> CommandResult<()> {
        let Some(note) = self.note_of(label).ok().flatten() else {
            return Ok(());
        };
        let mut saved = self.saved()?;
        saved.retain(|entry| entry.note != note);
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
        if let Some(entry) = saved.iter_mut().find(|entry| entry.note == note)
            && entry.geometry != Some(geometry)
        {
            entry.geometry = Some(geometry);
            self.store(&saved);
        }
    }
}

/// The saved list in `text`; an entry that is not a note file name, or
/// repeats one, is left out, and a damaged file counts as empty.
fn parse(text: &str) -> Vec<SavedNote> {
    let all: Vec<SavedNote> = serde_json::from_str(text).unwrap_or_default();
    let mut kept: Vec<SavedNote> = Vec::new();
    for entry in all {
        if tuck_core::notes::is_note_name(&entry.note) && !kept.iter().any(|k| k.note == entry.note)
        {
            kept.push(entry);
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

/// Opens `note` (`None`: a new, empty note) in its own window, unpinned, or
/// brings its window to the front when it has one. The popup hides,
/// as when the user moves on to another window.
///
/// On Windows a window must not be created from a synchronous command (it
/// deadlocks the event loop), so the command calling this is async.
///
/// # Errors
/// `InvalidInput` when `note` is not a note file name; when the window cannot
/// be created.
pub fn open(app: &AppHandle, note: Option<&str>) -> CommandResult<()> {
    if let Some(name) = &note
        && !tuck_core::notes::is_note_name(name)
    {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            format!("{name:?} is not a note file name"),
        ));
    }
    let windows = app.state::<NoteWindows>();
    popup::hide(app);
    let label = match windows.reserve(note, false)? {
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
        windows.remember(name, false)?;
    }
    open_window(app, &label, None, false, true)
}

/// Reopens the note windows from when tuck last ran, where they were and
/// pinned if they were, without taking the focus. A note whose file is gone is dropped from the list.
pub fn restore(app: &AppHandle) {
    let windows = app.state::<NoteWindows>();
    let Ok(dir) = app.state::<AppState>().notes_path() else {
        return;
    };
    let Ok(mut saved) = windows.saved() else {
        return;
    };
    let before = saved.len();
    saved.retain(|entry| dir.join(&entry.note).is_file());
    if saved.len() != before {
        windows.store(&saved);
    }
    let reopen = saved.clone();
    drop(saved);
    for entry in reopen {
        let opened = match windows.reserve(Some(&entry.note), entry.pinned) {
            Ok(Reserved::New(label)) => {
                open_window(app, &label, entry.geometry, entry.pinned, false)
            }
            Ok(Reserved::Open(_)) => Ok(()),
            Err(error) => Err(error),
        };
        if let Err(error) = opened {
            crate::log::error(&format!("cannot reopen a note window: {}", error.message));
        }
    }
}

/// Pins the note window on top of other apps, or makes it an ordinary window
/// again. It keeps its place, and no window gains or loses the focus.
///
/// # Errors
/// `NotFound` when `window` is not an open note window; when Windows refuses.
pub fn set_pinned(window: &WebviewWindow, pinned: bool) -> CommandResult<()> {
    let windows = window.state::<NoteWindows>();
    // Only note windows: the popup is always on top by itself.
    windows.note_of(window.label())?;
    // A maximized window on top would hide every other app.
    if pinned && window.is_maximized().map_err(window_error)? {
        window.unmaximize().map_err(window_error)?;
    }
    // Unpinning is recorded first: it can resize a window that is being
    // maximized, which would come back here through `resized`.
    if !pinned {
        windows.record_pinned(window.label(), false)?;
    }
    window.set_always_on_top(pinned).map_err(window_error)?;
    if pinned {
        windows.record_pinned(window.label(), true)?;
    }
    Ok(())
}

/// The note window changed size: maximizing a pinned one unpins it (see
/// `set_pinned`).
pub fn resized(window: &WebviewWindow) {
    let pinned = window
        .state::<NoteWindows>()
        .is_pinned(window.label())
        .unwrap_or(false);
    if !pinned || !window.is_maximized().unwrap_or(false) {
        return;
    }
    match set_pinned(window, false) {
        Ok(()) => {
            let _ = window.emit_to(window.label(), UNPINNED, ());
        }
        Err(error) => crate::log::error(&format!("cannot unpin a note: {}", error.message)),
    }
}

/// Creates the note window `label` (see `NoteWindows::reserve`), at `geometry`
/// when it is on screen, else centred.
fn open_window(
    app: &AppHandle,
    label: &str,
    geometry: Option<Geometry>,
    pinned: bool,
    focused: bool,
) -> CommandResult<()> {
    // Hidden until placed, so it does not appear centred and then jump.
    let built = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title("tuck note")
        .inner_size(520.0, 600.0)
        .min_inner_size(240.0, 160.0)
        .always_on_top(pinned)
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
    let _ = app.emit(WINDOWS_CHANGED, ());
    Ok(())
}

/// The window `label` was destroyed, by the user or by quitting: it is no
/// longer open. The saved list is left as it is (see `NoteWindows`).
pub fn closed(app: &AppHandle, label: &str) {
    if let Ok(mut open) = app.state::<NoteWindows>().open() {
        open.retain(|entry| entry.label != label);
    }
    let _ = app.emit(WINDOWS_CHANGED, ());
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
            {"note": "2026-12-09-090000.md", "pinned": true}
        ]"#;
        let notes = parse(text);
        assert_eq!(notes.len(), 2);
        assert_eq!(
            notes[0].geometry,
            Some(Geometry {
                x: 10,
                y: 20,
                width: 520,
                height: 600
            })
        );
        assert_eq!(notes[1].note, "2026-12-09-090000.md");
        assert_eq!(notes[1].geometry, None);
        assert!(
            !notes[0].pinned,
            "from before 0.9.0: it comes back as an ordinary window"
        );
        assert!(notes[1].pinned);
        assert!(parse("not json").is_empty());
    }

    /// The state in a fresh temp folder, and the folder.
    fn windows(name: &str) -> (NoteWindows, PathBuf) {
        let dir = std::env::temp_dir().join(format!("tuck-windows-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        (NoteWindows::load(&dir), dir)
    }

    fn reserve(windows: &NoteWindows, note: Option<&str>) -> String {
        match windows.reserve(note, false).unwrap() {
            Reserved::New(label) => label,
            Reserved::Open(label) => panic!("{label} is open already"),
        }
    }

    /// The notes that reopen at the next start, and whether each is pinned.
    fn next_start(dir: &Path) -> Vec<(String, bool)> {
        let saved = NoteWindows::load(dir).saved.into_inner().unwrap();
        saved.into_iter().map(|s| (s.note, s.pinned)).collect()
    }

    #[test]
    fn pinning_is_kept_for_the_next_start_until_the_window_closes() {
        let note = "2026-12-08-143205.md";
        let (windows, dir) = windows("pinning");
        let label = reserve(&windows, Some(note));
        windows.remember(note, false).unwrap();
        assert!(!windows.is_pinned(&label).unwrap());
        windows.record_pinned(&label, true).unwrap();
        assert!(windows.is_pinned(&label).unwrap());
        assert_eq!(next_start(&dir), [(note.to_string(), true)]);
        // Unpinning keeps the window; only closing it ends the reopening.
        windows.record_pinned(&label, false).unwrap();
        assert_eq!(next_start(&dir), [(note.to_string(), false)]);
        windows.forget(&label).unwrap();
        assert!(next_start(&dir).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_note_pinned_before_its_first_save_is_saved_as_pinned() {
        let note = "2026-12-08-143205.md";
        let (windows, dir) = windows("new-note");
        let label = reserve(&windows, None);
        windows.record_pinned(&label, true).unwrap();
        assert!(next_start(&dir).is_empty(), "no file yet");
        windows.named(&label, note).unwrap();
        assert_eq!(next_start(&dir), [(note.to_string(), true)]);
        fs::remove_dir_all(&dir).unwrap();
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
