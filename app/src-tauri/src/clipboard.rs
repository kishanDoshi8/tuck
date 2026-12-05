//! Clipboard hygiene (docs/SPEC.md, "Retrieval and clipboard hygiene").

use std::thread;
use std::time::Duration;

use anyhow::Result;
use arboard::Clipboard;
use zeroize::Zeroizing;

/// Prototype value; the spec stores this setting in the vault.
pub const CLEAR_AFTER: Duration = Duration::from_secs(30);

/// Copies `value` so Windows keeps it out of Win+V history, cloud clipboard
/// sync and clipboard managers, then clears it after [`CLEAR_AFTER`] unless
/// the user has copied something else in the meantime.
pub fn copy_and_clear_later(value: Zeroizing<String>) -> Result<()> {
    let mut clipboard = Clipboard::new()?;
    set_excluded(&mut clipboard, &value)?;

    thread::spawn(move || {
        thread::sleep(CLEAR_AFTER);
        let Ok(mut clipboard) = Clipboard::new() else {
            return;
        };
        let current = clipboard.get_text().map(Zeroizing::new);
        if current.is_ok_and(|text| *text == *value) {
            let _ = clipboard.clear();
        }
    });
    Ok(())
}

/// The clipboard's text, if it holds any (for the save box).
pub fn read_text() -> Option<String> {
    Clipboard::new()
        .ok()?
        .get_text()
        .ok()
        .filter(|text| !text.is_empty())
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
