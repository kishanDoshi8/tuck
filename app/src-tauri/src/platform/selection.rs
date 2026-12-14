//! The text selected in the app the user is in, read through UI Automation
//! (docs/decisions/0008-save-from-selection.md). The save hotkey uses it as
//! the value, so a value can be saved without copying it first.
//!
//! UI Automation asks the focused control for its selection: no clipboard,
//! no key presses, so the value never reaches clipboard history. Apps whose
//! controls do not expose a text pattern (some Electron, Java and custom
//! drawn apps), elevated windows and password fields give nothing, and the
//! save box falls back to the clipboard.

#![allow(unsafe_code)]

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use zeroize::Zeroizing;

/// How long to wait for the focused app. UI Automation calls go to the app
/// itself, and one that is busy would otherwise delay the popup.
const TIMEOUT: Duration = Duration::from_millis(150);

/// The selected text in the focused window, if it has a non-empty one
/// (call before showing the popup, which takes focus). `None` on other
/// platforms, on a timeout and whenever the app does not expose it.
pub fn selected_text() -> Option<Zeroizing<String>> {
    let (sender, receiver) = mpsc::channel();
    // A thread of its own: COM is set up per thread, and on a timeout the
    // call can finish in the background without holding up the hotkey.
    thread::Builder::new()
        .name("selection".into())
        .spawn(move || {
            let _ = sender.send(read());
        })
        .ok()?;
    let text = receiver.recv_timeout(TIMEOUT).ok().flatten()?;
    clean(&text)
}

/// Drops line breaks at the end, which browsers add when a whole line or
/// paragraph is selected by triple-click, and refuses blank text.
fn clean(text: &str) -> Option<Zeroizing<String>> {
    let trimmed = text.trim_end_matches(['\r', '\n']);
    if trimmed.trim().is_empty() {
        return None;
    }
    Some(Zeroizing::new(trimmed.to_string()))
}

#[cfg(windows)]
fn read() -> Option<Zeroizing<String>> {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

    // SAFETY: initializes COM for this new thread only; the matching
    // CoUninitialize runs below, after every COM object of the call has
    // been dropped inside `imp::selection`.
    let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    if !initialized {
        return None;
    }
    let text = imp::selection();
    // SAFETY: pairs with the successful CoInitializeEx above, on the same
    // thread.
    unsafe { CoUninitialize() };
    text
}

#[cfg(not(windows))]
fn read() -> Option<Zeroizing<String>> {
    None
}

#[cfg(windows)]
mod imp {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
    };
    use zeroize::Zeroizing;

    /// Longer selections are ignored rather than cut short, so a value is
    /// never saved truncated without notice. In UTF-16 units, as UI
    /// Automation counts.
    const MAX_LEN: i32 = 100_000;

    /// The focused element's selected text. Several selected ranges (some
    /// editors allow more than one) are joined with line breaks.
    pub fn selection() -> Option<Zeroizing<String>> {
        // SAFETY: COM is initialized on this thread (see `read`); the
        // created object is released when it goes out of scope.
        let automation: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok()?;
        // SAFETY: plain COM method calls on live interfaces; each returns
        // an error (mapped to `None`) instead of a dangling result.
        let ranges = unsafe {
            let element = automation.GetFocusedElement().ok()?;
            let pattern: IUIAutomationTextPattern =
                element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            pattern.GetSelection().ok()?
        };
        // SAFETY: as above.
        let count = unsafe { ranges.Length() }.ok()?;
        let mut text = Zeroizing::new(String::new());
        for index in 0..count {
            // SAFETY: `index` is within the array's length; as above.
            let part = unsafe {
                let range = ranges.GetElement(index).ok()?;
                // One unit more than allowed, to tell a selection that is
                // exactly at the limit from a longer one.
                range.GetText(MAX_LEN + 1).ok()?
            };
            let part = Zeroizing::new(part.to_string());
            if part.is_empty() {
                continue;
            }
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&part);
            if text.encode_utf16().count() > usize::try_from(MAX_LEN).ok()? {
                return None;
            }
        }
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trailing_line_breaks_are_dropped() {
        let text = clean("203.0.113.7\r\n");
        assert_eq!(text.as_deref().map(String::as_str), Some("203.0.113.7"));
    }

    #[test]
    fn inner_and_leading_text_is_kept() {
        let text = clean("  line one\nline two");
        assert_eq!(
            text.as_deref().map(String::as_str),
            Some("  line one\nline two")
        );
    }

    #[test]
    fn blank_selection_is_none() {
        assert!(clean(" \r\n").is_none());
        assert!(clean("").is_none());
    }

    #[test]
    #[ignore = "manual: select text in another app within 3 seconds (Windows)"]
    fn reads_the_selection_of_the_focused_app() {
        thread::sleep(Duration::from_secs(3));
        let text = selected_text();
        println!("selected: {:?}", text.as_deref());
        assert!(text.is_some());
    }
}
