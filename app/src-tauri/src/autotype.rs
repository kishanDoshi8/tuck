//! Auto-type (docs/SPEC.md, "Retrieval and clipboard hygiene"): give focus
//! back to the window the user was in and type the value as keystrokes, so it
//! never touches the clipboard.
//!
//! This is the only module in the workspace allowed to use `unsafe`: Win32
//! calls are `unsafe` in Rust because the compiler cannot check them. Each
//! call has a SAFETY note.
//!
//! Limits: Windows blocks synthetic input into windows of elevated (admin)
//! programs from a normal process, and keystrokes are visible to anything
//! that watches the keyboard, like typing by hand.

#![allow(unsafe_code)]

use anyhow::{Result, bail};

/// A window to return to, stored as a plain number because Win32 window
/// handles are raw pointers, which cannot be shared between threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct TargetWindow(isize);

#[cfg(windows)]
mod imp {
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
        KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_RETURN,
        VK_SHIFT, VK_TAB,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

    fn hwnd(target: TargetWindow) -> HWND {
        HWND(target.0 as *mut core::ffi::c_void)
    }

    pub fn foreground_window() -> Option<TargetWindow> {
        // SAFETY: no arguments; returns a null handle when no window is
        // focused, which is checked below.
        let window = unsafe { GetForegroundWindow() };
        (!window.is_invalid()).then_some(TargetWindow(window.0 as isize))
    }

    pub fn focus(target: TargetWindow) -> bool {
        // SAFETY: a stale or invalid handle makes the call fail (returns
        // false); it cannot corrupt memory.
        unsafe { SetForegroundWindow(hwnd(target)) }.as_bool()
    }

    pub fn is_key_down(key: VIRTUAL_KEY) -> bool {
        // SAFETY: plain query of the keyboard state for one virtual key.
        let state = unsafe { GetAsyncKeyState(i32::from(key.0)) };
        state < 0
    }

    pub fn modifiers_down() -> bool {
        [VK_SHIFT, VK_CONTROL, VK_MENU].into_iter().any(is_key_down)
    }

    fn key_event(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    /// Key down and up events for `text`. Characters are sent as Unicode
    /// (independent of keyboard layout); newline and tab as real keys so
    /// editors and forms react to them as usual.
    fn events_for(text: &str) -> Vec<INPUT> {
        let mut events = Vec::new();
        for c in text.chars() {
            match c {
                '\r' => {}
                '\n' | '\t' => {
                    let vk = if c == '\n' { VK_RETURN } else { VK_TAB };
                    events.push(key_event(vk, 0, KEYBD_EVENT_FLAGS(0)));
                    events.push(key_event(vk, 0, KEYEVENTF_KEYUP));
                }
                _ => {
                    let mut units = [0u16; 2];
                    for unit in c.encode_utf16(&mut units).iter().copied() {
                        events.push(key_event(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE));
                        events.push(key_event(
                            VIRTUAL_KEY(0),
                            unit,
                            KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        ));
                    }
                }
            }
        }
        events
    }

    pub fn send_text(text: &str) -> Result<()> {
        let events = events_for(text);
        if events.is_empty() {
            return Ok(());
        }
        let size = i32::try_from(std::mem::size_of::<INPUT>())?;
        // SAFETY: `events` is a valid slice of initialized INPUT structs and
        // `size` is the size of one of them, as SendInput requires.
        let sent = unsafe { SendInput(&events, size) };
        if usize::try_from(sent)? != events.len() {
            bail!("Windows accepted only part of the typed input");
        }
        Ok(())
    }

    pub fn type_into(target: TargetWindow, text: &str) -> Result<()> {
        if !focus(target) {
            bail!("could not switch back to the previous window");
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while modifiers_down() {
            if Instant::now() > deadline {
                bail!("release Shift, Ctrl and Alt to auto-type");
            }
            thread::sleep(Duration::from_millis(10));
        }
        // Give the target window a moment to process the focus change.
        thread::sleep(Duration::from_millis(60));
        if foreground_window() != Some(target) {
            bail!("the previous window did not take focus");
        }
        send_text(text)
    }
}

/// The window that has keyboard focus right now (call before showing the
/// popup).
pub fn foreground_window() -> Option<TargetWindow> {
    #[cfg(windows)]
    {
        imp::foreground_window()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Focuses `target` and types `text` into it.
///
/// Waits for the user to release Shift/Ctrl/Alt first: they are still
/// holding Shift from Shift+Enter, and a held modifier would turn typed
/// characters into shortcuts.
pub fn type_into(target: TargetWindow, text: &str) -> Result<()> {
    #[cfg(windows)]
    {
        imp::type_into(target, text)
    }
    #[cfg(not(windows))]
    {
        let _ = (target, text);
        bail!("auto-type is only implemented on Windows")
    }
}
