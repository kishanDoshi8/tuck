//! One running copy of tuck per Windows session. Two copies would fight
//! over the hotkeys and show two tray icons, so a second start only asks the
//! running copy to open its popup, then exits.
//!
//! A named event does both jobs: whoever creates it first is the running
//! copy and waits on it; a later start finds it exists and signals it.
//!
//! A restart starts the new copy before the old one has exited, so the new
//! copy is started with [`RESTARTED_ARG`] and waits for the old one to let go
//! of the event instead of signalling it.

#![allow(unsafe_code)]

/// Passed to the new copy by a restart (`commands::settings::restart`).
pub const RESTARTED_ARG: &str = "--restarted";

/// Held by the running copy for its whole lifetime.
pub struct FirstInstance {
    /// The event as a plain number so it can move to the listening thread;
    /// `None` if it could not be created (tuck then runs unguarded rather
    /// than not at all).
    #[cfg_attr(not(windows), allow(dead_code))]
    event: Option<isize>,
}

/// Claims the single running slot. Returns `None` if tuck is already
/// running; that copy has then been asked to open its popup. With
/// `restarted`, first waits a few seconds for the copy that started this
/// one to exit.
// Off Windows this always succeeds, but it shares the Windows signature.
#[cfg_attr(not(windows), allow(clippy::unnecessary_wraps))]
pub fn claim(restarted: bool) -> Option<FirstInstance> {
    #[cfg(windows)]
    {
        imp::claim(restarted)
    }
    #[cfg(not(windows))]
    {
        let _ = restarted;
        Some(FirstInstance { event: None })
    }
}

impl FirstInstance {
    /// Calls `on_activate` on a background thread each time tuck is started
    /// again while this copy runs.
    pub fn listen(self, on_activate: impl Fn() + Send + 'static) {
        #[cfg(windows)]
        {
            if let Some(event) = self.event {
                imp::listen(event, Box::new(on_activate));
            }
        }
        #[cfg(not(windows))]
        {
            let _ = on_activate;
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::thread;
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
    };
    use windows::Win32::System::Threading::{
        CreateEventW, INFINITE, SetEvent, WaitForSingleObject,
    };
    use windows::core::{PCWSTR, w};

    use super::FirstInstance;

    /// `Local\` scopes the name to this Windows session (this signed-in
    /// user). Dev builds use their own name so `tauri dev` can run next to
    /// an installed copy.
    const NAME: PCWSTR = if cfg!(debug_assertions) {
        w!("Local\\dev.tuck.app.dev.activate")
    } else {
        w!("Local\\dev.tuck.app.activate")
    };

    /// How long a restarted copy waits for the old one to exit: it only has
    /// to unregister its hotkeys and close its windows.
    const RESTART_WAIT: Duration = Duration::from_secs(10);

    pub fn claim(restarted: bool) -> Option<FirstInstance> {
        let deadline = Instant::now() + RESTART_WAIT;
        loop {
            // SAFETY: plain Win32 call with a static, NUL-terminated name and
            // default security; the result is checked before use.
            let created = unsafe { CreateEventW(None, false, false, NAME) };
            let Ok(event) = created else {
                return Some(FirstInstance { event: None });
            };
            // SAFETY: reads this thread's last error, set by CreateEventW above.
            if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
                return Some(FirstInstance {
                    event: Some(event.0 as isize),
                });
            }
            if restarted && Instant::now() < deadline {
                // Our handle keeps the event alive too, so close it before
                // waiting for the old copy to close its own.
                // SAFETY: `event` is a valid handle owned here and closed once.
                unsafe {
                    let _ = CloseHandle(event);
                }
                thread::sleep(Duration::from_millis(100));
                continue;
            }
            // SAFETY: `event` is a valid handle owned here and closed once.
            unsafe {
                let _ = SetEvent(event);
                let _ = CloseHandle(event);
            }
            return None;
        }
    }

    pub fn listen(event: isize, on_activate: Box<dyn Fn() + Send>) {
        thread::spawn(move || {
            // Never closed: the open handle is what marks this copy as the
            // running one, for as long as the process lives.
            let event = HANDLE(event as *mut c_void);
            loop {
                // SAFETY: `event` is a valid auto-reset event handle owned by
                // this process for its whole lifetime.
                if unsafe { WaitForSingleObject(event, INFINITE) } != WAIT_OBJECT_0 {
                    break;
                }
                on_activate();
            }
        });
    }
}
