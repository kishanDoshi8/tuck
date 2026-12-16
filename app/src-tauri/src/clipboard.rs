//! Clipboard hygiene (docs/SPEC.md, "Retrieval and clipboard hygiene").

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use arboard::Clipboard;
use zeroize::Zeroizing;

use crate::platform::autotype::{self, TargetWindow};
use crate::platform::selection;

/// How long a copied value stays on the clipboard. A setting for it is
/// planned (docs/SPEC.md, Later).
pub const CLEAR_AFTER: Duration = Duration::from_secs(30);

/// Auto-pastes that have not yet put back the previous clipboard text. The
/// text they put back can be a value tuck copied earlier, so a clear that
/// comes due meanwhile waits for them instead of seeing the pasted value,
/// skipping, and leaving the restored value on the clipboard for good.
static PASTES_IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

/// Values tuck put on the clipboard that may still be there, by fingerprint
/// only (the values themselves stay with the threads that clear them). Used
/// to clear the clipboard when tuck quits, and so a paste never puts back a
/// value an earlier paste left.
static PLACED: Mutex<Vec<Placed>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, PartialEq, Eq)]
struct Placed {
    fingerprint: u64,
    /// A copy has its own clear timer; a paste's value is only removed by
    /// its restore.
    pasted: bool,
}

impl Placed {
    fn new(value: &str, pasted: bool) -> Self {
        Self {
            fingerprint: fingerprint(value),
            pasted,
        }
    }

    fn add(self) {
        if let Ok(mut placed) = PLACED.lock() {
            placed.push(self);
        }
    }

    fn remove(self) {
        if let Ok(mut placed) = PLACED.lock()
            && let Some(index) = placed.iter().position(|p| *p == self)
        {
            placed.remove(index);
        }
    }
}

fn fingerprint(value: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// Whether `text` is a value tuck placed, optionally only pasted ones.
fn is_placed(text: &str, only_pasted: bool) -> bool {
    let wanted = fingerprint(text);
    PLACED.lock().is_ok_and(|placed| {
        placed
            .iter()
            .any(|p| p.fingerprint == wanted && (p.pasted || !only_pasted))
    })
}

/// When tuck quits: clears the clipboard if it still holds a value tuck put
/// there, since the timers that would have cleared it stop with the process.
pub fn clear_on_exit() {
    let Ok(mut clipboard) = Clipboard::new() else {
        return;
    };
    let current = clipboard.get_text().map(Zeroizing::new);
    if current.is_ok_and(|text| is_placed(&text, false)) {
        let _ = clipboard.clear();
    }
}

/// Copies `value` so Windows keeps it out of Win+V history, cloud clipboard
/// sync and clipboard managers, then clears it after [`CLEAR_AFTER`] unless
/// the user has copied something else in the meantime.
pub fn copy_and_clear_later(value: Zeroizing<String>) -> Result<()> {
    let mut clipboard = Clipboard::new()?;
    set_excluded(&mut clipboard, &value)?;
    let placed = Placed::new(&value, false);
    placed.add();

    thread::spawn(move || {
        thread::sleep(CLEAR_AFTER);
        // Bounded, in case a paste thread never finishes.
        for _ in 0..20 {
            if PASTES_IN_FLIGHT.load(Ordering::SeqCst) == 0 {
                break;
            }
            thread::sleep(Duration::from_millis(250));
        }
        if let Ok(mut clipboard) = Clipboard::new() {
            let current = clipboard.get_text().map(Zeroizing::new);
            if current.is_ok_and(|text| *text == *value) {
                let _ = clipboard.clear();
            }
        }
        placed.remove();
    });
    Ok(())
}

/// Copies note text (a code block's copy button): kept out of Win+V
/// history, cloud clipboard sync and clipboard managers like every copy, but
/// not cleared later, since it is the user's own text, not a vault value.
///
/// # Errors
/// When the clipboard is unavailable.
pub fn copy_excluded(text: &str) -> Result<()> {
    let mut clipboard = Clipboard::new()?;
    set_excluded(&mut clipboard, text)
}

/// How long the value stays on the clipboard after Ctrl+V is sent. The
/// target app reads the clipboard when it handles the key press, normally
/// within milliseconds; the margin covers a slow or busy app.
const RESTORE_AFTER: Duration = Duration::from_millis(1_500);

/// Pastes `value` into `target`: puts it on the clipboard (excluded from
/// history and cloud sync), presses Ctrl+V there, and shortly after puts
/// back the text that was on the clipboard before, or clears it.
///
/// # Errors
/// When the clipboard is unavailable or the target window cannot be
/// focused; the clipboard is restored either way.
pub fn paste_into(target: TargetWindow, value: Zeroizing<String>) -> Result<()> {
    let mut clipboard = Clipboard::new()?;
    // Two pastes in quick succession: the second would save the first's
    // value as "previous" and put it back for good, with no timer left to
    // clear it. A value from an earlier paste is cleared instead. (A copied
    // value is restored; its own timer still clears it.)
    let previous = clipboard
        .get_text()
        .ok()
        .map(Zeroizing::new)
        .filter(|text| !is_placed(text, true));
    set_excluded(&mut clipboard, &value)?;
    drop(clipboard);
    let placed = Placed::new(&value, true);
    placed.add();
    PASTES_IN_FLIGHT.fetch_add(1, Ordering::SeqCst);

    let pasted = autotype::paste_into(target);

    thread::spawn(move || {
        thread::sleep(RESTORE_AFTER);
        restore(&value, previous);
        placed.remove();
        PASTES_IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    });
    pasted
}

/// Puts `previous` back (or clears the clipboard) if it still holds the
/// pasted `value`.
fn restore(value: &str, previous: Option<Zeroizing<String>>) {
    let Ok(mut clipboard) = Clipboard::new() else {
        return;
    };
    let current = clipboard.get_text().map(Zeroizing::new);
    if !current.is_ok_and(|text| *text == value) {
        return;
    }
    // Restored with the exclusion too: history already has its own copy
    // from when the user copied it.
    let _ = match previous {
        Some(text) => set_excluded(&mut clipboard, &text),
        None => clipboard.clear().map_err(Into::into),
    };
}

/// The clipboard's text, if it holds any (for the save box).
pub fn read_text() -> Option<String> {
    Clipboard::new()
        .ok()?
        .get_text()
        .ok()
        .filter(|text| !text.is_empty())
}

/// How long an app may take to put its selection on the clipboard after the
/// copy key press. Most do it at once; the wait also delays the popup when
/// nothing is selected, so it is short.
const COPY_WAIT: Duration = Duration::from_millis(200);

/// The selected text of the focused app, by pressing Ctrl+Insert in it, for
/// apps whose selection UI Automation cannot read (ADR 0008). The clipboard
/// text from before is put back at once, excluded from history; the copy
/// itself is the app's, so clipboard history may keep it, as with any copy.
///
/// Does nothing when the clipboard holds something other than text (an
/// image, files), which putting back text would lose. `None` when nothing
/// was copied.
pub fn copy_selection() -> Option<Zeroizing<String>> {
    if !selection::clipboard_is_text_or_empty() {
        crate::log::info("no copy for the save box: the clipboard holds more than text");
        return None;
    }
    let previous = Clipboard::new().ok()?.get_text().ok().map(Zeroizing::new);
    let before = selection::clipboard_sequence();
    if let Err(error) = autotype::press_copy() {
        crate::log::info(&format!("no copy for the save box: {error:#}"));
        return None;
    }
    let deadline = Instant::now() + COPY_WAIT;
    while selection::clipboard_sequence() == before {
        if Instant::now() > deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(10));
    }
    // Some apps empty the clipboard first and write it a moment later.
    thread::sleep(Duration::from_millis(30));
    let mut clipboard = Clipboard::new().ok()?;
    let copied = clipboard.get_text().ok().map(Zeroizing::new);
    let _ = match previous {
        Some(text) => set_excluded(&mut clipboard, &text),
        None => clipboard.clear().map_err(Into::into),
    };
    selection::clean(&copied?)
}

/// After saving a value that came from the clipboard: clears the clipboard
/// if it still holds the value. Win+V history may keep its own copy;
/// removing it is planned for v2 (docs/SPEC.md, "Clipboard history on save").
/// Returns whether the clipboard was cleared.
pub fn forget(value: &str) -> bool {
    let Ok(mut clipboard) = Clipboard::new() else {
        return false;
    };
    let current = clipboard.get_text().map(Zeroizing::new);
    current.is_ok_and(|text| *text == value) && clipboard.clear().is_ok()
}

#[cfg(windows)]
fn set_excluded(clipboard: &mut Clipboard, value: &str) -> Result<()> {
    use arboard::SetExtWindows;
    // One flag covers history and cloud; arboard advises against adding the
    // other two on top of it.
    clipboard.set().exclude_from_monitoring().text(value)?;
    Ok(())
}

#[cfg(not(windows))]
fn set_excluded(clipboard: &mut Clipboard, value: &str) -> Result<()> {
    clipboard.set_text(value)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placed_values_are_tracked_by_kind() {
        let copied = Placed::new("fake-copied-value-123", false);
        let pasted = Placed::new("fake-pasted-value-123", true);
        copied.add();
        pasted.add();
        assert!(is_placed("fake-copied-value-123", false));
        assert!(!is_placed("fake-copied-value-123", true));
        assert!(is_placed("fake-pasted-value-123", true));
        assert!(!is_placed("fake-other-value-123", false));
        copied.remove();
        pasted.remove();
        assert!(!is_placed("fake-copied-value-123", false));
        assert!(!is_placed("fake-pasted-value-123", false));
    }

    /// Touches the real clipboard, so it only runs on request:
    /// `cargo test -p tuck-app -- --ignored`.
    #[test]
    #[ignore = "manual: overwrites the system clipboard"]
    fn excluded_copy_can_be_pasted() {
        let mut clipboard = Clipboard::new().unwrap();
        set_excluded(&mut clipboard, "fake-clipboard-check-123").unwrap();
        assert_eq!(clipboard.get_text().unwrap(), "fake-clipboard-check-123");
    }
}
