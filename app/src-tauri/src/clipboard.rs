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

/// After saving a value that came from the clipboard (docs/SPEC.md,
/// "Clipboard history on save"): clears the clipboard if it still holds the
/// value and removes matching entries from Win+V history. Never fails the
/// save; returns a short note for the status line.
pub fn forget(value: &str) -> String {
    if let Ok(mut clipboard) = Clipboard::new() {
        let current = clipboard.get_text().map(Zeroizing::new);
        if current.is_ok_and(|text| *text == value) {
            let _ = clipboard.clear();
        }
    }
    match history::remove(value) {
        Ok(history::Removed::Count(0) | history::Removed::HistoryOff) => {
            String::from("clipboard cleared")
        }
        Ok(history::Removed::Count(_)) => {
            String::from("clipboard cleared and removed from clipboard history")
        }
        Err(error) => format!("clipboard cleared; could not clean clipboard history: {error}"),
    }
}

#[cfg(windows)]
mod history {
    use anyhow::{Result, bail};
    use windows::ApplicationModel::DataTransfer::{
        Clipboard as WinClipboard, ClipboardHistoryItemsResultStatus, StandardDataFormats,
    };
    use zeroize::Zeroizing;

    pub enum Removed {
        Count(usize),
        HistoryOff,
    }

    /// Deletes every Win+V history entry whose text equals `value`.
    pub fn remove(value: &str) -> Result<Removed> {
        if !WinClipboard::IsHistoryEnabled()? {
            return Ok(Removed::HistoryOff);
        }
        let result = WinClipboard::GetHistoryItemsAsync()?.join()?;
        let status = result.Status()?;
        if status != ClipboardHistoryItemsResultStatus::Success {
            bail!("Windows denied access ({status:?})");
        }
        let text_format = StandardDataFormats::Text()?;
        let items = result.Items()?;
        let mut removed = 0;
        for index in 0..items.Size()? {
            let item = items.GetAt(index)?;
            let content = item.Content()?;
            if !content.Contains(&text_format)? {
                continue;
            }
            let text = Zeroizing::new(content.GetTextAsync()?.join()?.to_string_lossy());
            if *text == value && WinClipboard::DeleteItemFromHistory(&item)? {
                removed += 1;
            }
        }
        Ok(Removed::Count(removed))
    }
}

#[cfg(not(windows))]
mod history {
    use anyhow::Result;

    pub enum Removed {
        #[allow(dead_code)]
        Count(usize),
        HistoryOff,
    }

    pub fn remove(_value: &str) -> Result<Removed> {
        Ok(Removed::HistoryOff)
    }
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

    /// Copies a fake value the normal way (so Windows records it in Win+V
    /// history), then removes it again. Run by hand with history turned on:
    /// `cargo test -p tuck-app -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore = "manual: uses the real clipboard and its history"]
    fn saved_value_is_removed_from_history() {
        let value = "fake-history-check-456";
        Clipboard::new().unwrap().set_text(value).unwrap();
        // History records the copy asynchronously.
        thread::sleep(Duration::from_millis(1_500));
        match history::remove(value).unwrap() {
            history::Removed::Count(count) => assert!(count >= 1, "nothing removed"),
            history::Removed::HistoryOff => eprintln!("clipboard history is off; nothing to check"),
        }
        let _ = Clipboard::new().unwrap().clear();
    }
}
