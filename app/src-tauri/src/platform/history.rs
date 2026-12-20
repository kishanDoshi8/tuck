//! Removing a saved value from Windows clipboard history (Win+V), issue #11
//! (docs/SPEC.md, "Clipboard history on save").
//!
//! Values tuck copies never reach the history (`clipboard::set_excluded`),
//! but a value the user copied before saving it does, and so does a
//! selection read with Ctrl+Insert. After such a save, the history entries
//! whose text is the saved value are deleted with the WinRT clipboard API.
//!
//! That API refuses multithreaded (MTA) callers, which Rust and Tauri
//! threads are, so each removal runs on a thread of its own initialized as
//! single-threaded (STA) with `RoInitialize`. Entries are compared as UTF-16
//! without making strings of them, so the text of other history entries is
//! never copied into tuck's memory beyond what Windows hands over.

#![allow(unsafe_code)]

use anyhow::Result;

/// How many of the newest history entries are looked at. Windows keeps 25;
/// the value was copied moments before the save, so it is near the top.
#[cfg_attr(not(windows), allow(dead_code))]
const MAX_ENTRIES: u32 = 25;

/// What happened to the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Removed {
    /// This many entries held the value and were deleted (0 if none did).
    Entries(usize),
    /// Clipboard history is turned off, so there is nothing to remove.
    HistoryOff,
    /// Windows refused to show the history to tuck.
    AccessDenied,
}

/// Deletes the clipboard history entries whose text is `value` (ignoring
/// line breaks at the end, which apps add or drop when copying). Waits for
/// Windows; takes milliseconds.
///
/// # Errors
/// When the clipboard API fails, and on other platforms.
pub fn remove(value: &str) -> Result<Removed> {
    let value: Vec<u16> = value.encode_utf16().collect();
    let value = zeroize::Zeroizing::new(value);
    let wide = value.clone();
    std::thread::Builder::new()
        .name("tuck-history".into())
        .spawn(move || imp_remove(&wide))?
        .join()
        .map_err(|_| anyhow::anyhow!("the clipboard history thread panicked"))?
}

/// Whether a history entry holds the saved value: the same text once line
/// breaks at the end of either are dropped. An empty value matches nothing.
#[cfg_attr(not(windows), allow(dead_code))]
fn same_text(entry: &[u16], value: &[u16]) -> bool {
    let value = trim_line_ends(value);
    !value.is_empty() && trim_line_ends(entry) == value
}

fn trim_line_ends(text: &[u16]) -> &[u16] {
    let mut end = text.len();
    while end > 0 && matches!(text[end - 1], 0x0A | 0x0D) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(not(windows))]
fn imp_remove(_value: &[u16]) -> Result<Removed> {
    anyhow::bail!("clipboard history is only on Windows")
}

#[cfg(windows)]
use imp::remove as imp_remove;

#[cfg(windows)]
mod imp {
    use anyhow::Result;
    use windows::ApplicationModel::DataTransfer::{
        Clipboard, ClipboardHistoryItemsResultStatus, StandardDataFormats,
    };
    use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize};

    use super::{MAX_ENTRIES, Removed, same_text};

    pub fn remove(value: &[u16]) -> Result<Removed> {
        // SAFETY: initializes the Windows Runtime for this thread only, which
        // is ours (see `super::remove`); the matching RoUninitialize runs
        // below, after every WinRT object made here is dropped.
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }?;
        let result = remove_initialized(value);
        // SAFETY: pairs with the successful RoInitialize above, on the same
        // thread; `remove_initialized` has returned, so its objects are gone.
        unsafe { RoUninitialize() };
        result
    }

    fn remove_initialized(value: &[u16]) -> Result<Removed> {
        if !Clipboard::IsHistoryEnabled()? {
            return Ok(Removed::HistoryOff);
        }
        let history = Clipboard::GetHistoryItemsAsync()?.join()?;
        match history.Status()? {
            ClipboardHistoryItemsResultStatus::Success => {}
            ClipboardHistoryItemsResultStatus::ClipboardHistoryDisabled => {
                return Ok(Removed::HistoryOff);
            }
            _ => return Ok(Removed::AccessDenied),
        }
        let items = history.Items()?;
        let text_format = StandardDataFormats::Text()?;
        let mut deleted = 0;
        for index in 0..items.Size()?.min(MAX_ENTRIES) {
            let item = items.GetAt(index)?;
            let content = item.Content()?;
            if !content.Contains(&text_format)? {
                continue;
            }
            let text = content.GetTextAsync()?.join()?;
            if same_text(&text, value) && Clipboard::DeleteItemFromHistory(&item)? {
                deleted += 1;
            }
        }
        Ok(Removed::Entries(deleted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn same_text_ignores_line_breaks_at_the_end() {
        assert!(same_text(
            &wide("fake-password-123"),
            &wide("fake-password-123")
        ));
        assert!(same_text(
            &wide("fake-password-123\r\n"),
            &wide("fake-password-123")
        ));
        assert!(same_text(
            &wide("fake-password-123"),
            &wide("fake-password-123\n")
        ));
        assert!(!same_text(
            &wide("fake-password-1234"),
            &wide("fake-password-123")
        ));
        assert!(!same_text(
            &wide(" fake-password-123"),
            &wide("fake-password-123")
        ));
        assert!(!same_text(&wide("\r\n"), &wide("\n")));
    }

    /// Copy `fake-history-value-123` yourself first (Ctrl+C in any app), so it
    /// is in Win+V history; then run this and check Win+V.
    #[test]
    #[ignore = "manual: needs Windows clipboard history with a value copied by hand"]
    fn removes_a_copied_value_from_history() {
        let removed = remove("fake-history-value-123").unwrap();
        println!("{removed:?}");
        assert_eq!(removed, Removed::Entries(1));
    }
}
