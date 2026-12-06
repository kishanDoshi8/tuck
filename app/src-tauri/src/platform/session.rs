//! Notices when Windows locks (Win+L, lock screen), so the unlock policy can
//! lock the vault too (docs/decisions/0002-unlock-policy.md).
//!
//! Windows announces session changes only as a window message
//! (`WM_WTSSESSION_CHANGE`) to windows that registered for it. This module
//! runs a hidden message-only window on its own thread for that.

#![allow(unsafe_code)]

use anyhow::Result;

/// Calls `on_lock` (on a background thread) each time the Windows session
/// locks. Does nothing on other platforms.
///
/// # Errors
/// When the hidden window cannot be created or registered for session
/// notifications.
// Off Windows these always succeed, but they share the Windows signature.
#[cfg_attr(not(windows), allow(clippy::unnecessary_wraps))]
pub fn on_session_lock(on_lock: impl Fn() + Send + 'static) -> Result<()> {
    #[cfg(windows)]
    {
        imp::on_session_lock(Box::new(on_lock))
    }
    #[cfg(not(windows))]
    {
        let _ = on_lock;
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use std::cell::RefCell;
    use std::sync::mpsc;
    use std::thread;

    use anyhow::{Context, Result, anyhow};
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::RemoteDesktop::{
        NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
        RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_WTSSESSION_CHANGE, WNDCLASSW,
        WTS_SESSION_LOCK,
    };
    use windows::core::w;

    type Callback = Box<dyn Fn() + Send>;

    thread_local! {
        // The window procedure is a plain function Windows calls on this
        // thread; it finds the callback here.
        static ON_LOCK: RefCell<Option<Callback>> = const { RefCell::new(None) };
    }

    pub fn on_session_lock(on_lock: Callback) -> Result<()> {
        // The window must be created on the thread that runs its message
        // loop; the channel reports whether setting it up worked.
        let (ready, started) = mpsc::channel();
        thread::spawn(move || {
            ON_LOCK.with(|slot| *slot.borrow_mut() = Some(on_lock));
            match create_window() {
                Ok(()) => {
                    let _ = ready.send(Ok(()));
                    run_message_loop();
                }
                Err(error) => {
                    let _ = ready.send(Err(error));
                }
            }
        });
        started
            .recv()
            .map_err(|_| anyhow!("the session watcher thread stopped"))?
    }

    fn create_window() -> Result<()> {
        // SAFETY: a null module name asks for the handle of this program's
        // own executable, which stays valid while the program runs.
        let module = unsafe { GetModuleHandleW(None) }.context("no module handle")?;
        let instance = HINSTANCE(module.0);
        let class_name = w!("tuck-session-watcher");
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class_name,
            ..Default::default()
        };
        // SAFETY: `class` is fully initialized and its strings are static.
        if unsafe { RegisterClassW(&raw const class) } == 0 {
            return Err(anyhow!("cannot register the session watcher window class"));
        }
        // SAFETY: the class was registered above; HWND_MESSAGE makes an
        // invisible message-only window, owned by this thread.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("tuck session watcher"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(instance),
                None,
            )
        }
        .context("cannot create the session watcher window")?;
        // SAFETY: `window` is a valid window owned by this thread. The
        // registration lasts as long as the window, which lives until the
        // program exits.
        unsafe { WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) }
            .context("cannot register for session notifications")
    }

    fn run_message_loop() {
        let mut message = MSG::default();
        // SAFETY: `message` is a valid MSG to write into; GetMessageW returns
        // 0 on WM_QUIT and -1 on error, both of which end the loop.
        while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
            // SAFETY: `message` was just filled in by GetMessageW.
            unsafe { DispatchMessageW(&raw const message) };
        }
    }

    unsafe extern "system" fn window_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == WM_WTSSESSION_CHANGE && wparam.0 == WTS_SESSION_LOCK as usize {
            ON_LOCK.with(|slot| {
                if let Some(on_lock) = slot.borrow().as_ref() {
                    on_lock();
                }
            });
            return LRESULT(0);
        }
        // SAFETY: passes the message Windows gave us on to the default
        // handler unchanged.
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates the hidden window and registers it; locking is checked by
    /// hand (Win+L with the app running).
    #[test]
    #[ignore = "manual: creates a window and registers for session notifications"]
    fn watcher_starts() {
        on_session_lock(|| {}).unwrap();
    }
}
