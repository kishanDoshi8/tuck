//! Auto-paste (docs/SPEC.md, "Retrieval and clipboard hygiene"): give focus
//! back to the window the user was in and press Ctrl+V there. The caller puts
//! the value on the clipboard first (see `clipboard::paste_into`). Also the
//! copy key press for saving a selection from apps without UI Automation
//! text (see `clipboard::copy_selection`).
//!
//! Typing the value as one synthetic keystroke per character was tried
//! first: long or multi-line values arrived garbled (dropped and repeated
//! characters) in busy apps, and real Enter presses could submit forms.
//!
//! Limits: Windows blocks synthetic input into windows of elevated (admin)
//! programs from a normal process, and some fields block pasting.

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
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_INSERT,
        VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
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

    /// Waits up to `timeout` until none of `keys` is held.
    pub fn wait_released(keys: &[VIRTUAL_KEY], timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while keys.iter().any(|&key| is_key_down(key)) {
            if Instant::now() > deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    }

    fn send(events: &[INPUT]) -> Result<()> {
        let size = i32::try_from(std::mem::size_of::<INPUT>())?;
        // SAFETY: `events` is a valid slice of initialized INPUT structs and
        // `size` is the size of one of them, as SendInput requires.
        let sent = unsafe { SendInput(events, size) };
        if usize::try_from(sent)? != events.len() {
            bail!("Windows did not accept the key presses");
        }
        Ok(())
    }

    /// Ctrl+Insert in the focused window, once Alt, Shift and Win are up
    /// (the user is still releasing the hotkey; Ctrl+Alt+Insert is not a
    /// copy). Ctrl may stay held.
    pub fn press_copy() -> Result<()> {
        if !wait_released(
            &[VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN],
            Duration::from_secs(1),
        ) {
            bail!("the hotkey's Alt, Shift or Win key was still held");
        }
        // Insert is an extended key; without the flag and its scan code some
        // apps read it as the numeric keypad's 0.
        const INSERT_SCAN: u16 = 0x52;
        let insert_down = key_event(VK_INSERT, INSERT_SCAN, KEYEVENTF_EXTENDEDKEY);
        let insert_up = key_event(
            VK_INSERT,
            INSERT_SCAN,
            KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
        );
        // Ctrl down is sent even while the user holds it, so Insert never
        // goes alone (it toggles overtype); Ctrl up only if they don't.
        let ctrl_down = key_event(VK_CONTROL, 0, KEYBD_EVENT_FLAGS(0));
        let ctrl_up = key_event(VK_CONTROL, 0, KEYEVENTF_KEYUP);
        if is_key_down(VK_CONTROL) {
            send(&[ctrl_down, insert_down, insert_up])
        } else {
            send(&[ctrl_down, insert_down, insert_up, ctrl_up])
        }
    }

    /// Ctrl+V as key events. `V` is the same virtual key on every layout.
    pub fn send_paste() -> Result<()> {
        let v = VIRTUAL_KEY(u16::from(b'V'));
        let events = [
            key_event(VK_CONTROL, 0, KEYBD_EVENT_FLAGS(0)),
            key_event(v, 0, KEYBD_EVENT_FLAGS(0)),
            key_event(v, 0, KEYEVENTF_KEYUP),
            key_event(VK_CONTROL, 0, KEYEVENTF_KEYUP),
        ];
        send(&events)
    }

    pub fn paste_into(target: TargetWindow) -> Result<()> {
        if !focus(target) {
            bail!("could not switch back to the previous window");
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while modifiers_down() {
            if Instant::now() > deadline {
                bail!("release Shift, Ctrl and Alt to paste");
            }
            thread::sleep(Duration::from_millis(10));
        }
        // Give the target window a moment to process the focus change.
        thread::sleep(Duration::from_millis(60));
        if foreground_window() != Some(target) {
            bail!("the previous window did not take focus");
        }
        send_paste()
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

/// Whether the top-level window with the raw handle `window` is the
/// foreground window. Always false on other platforms.
pub fn is_foreground(window: isize) -> bool {
    foreground_window() == Some(TargetWindow(window))
}

/// Focuses `target` and presses Ctrl+V in it.
///
/// Waits for the user to release Shift/Ctrl/Alt first: they are still
/// holding Shift from Shift+Enter, and Ctrl+Shift+V means "paste as plain
/// text" or something else entirely in many apps.
pub fn paste_into(target: TargetWindow) -> Result<()> {
    #[cfg(windows)]
    {
        imp::paste_into(target)
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        bail!("auto-paste is only implemented on Windows")
    }
}

/// Presses Ctrl+Insert, the copy shortcut that never means "stop" in a
/// terminal as Ctrl+C does, in the focused window.
///
/// # Errors
/// When the user still holds Alt, Shift or Win after a second, Windows
/// refuses the key presses, or on other platforms.
pub fn press_copy() -> Result<()> {
    #[cfg(windows)]
    {
        imp::press_copy()
    }
    #[cfg(not(windows))]
    {
        bail!("pressing copy is only implemented on Windows")
    }
}
