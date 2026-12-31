//! Opening a web link from a note in the default browser (docs/SPEC.md,
//! "Notes", Links), and a note's image in the default image viewer (Images).
//! tuck makes no connection itself: the link or file is handed to Windows,
//! which starts the program registered for it.

#![allow(unsafe_code)]

use std::ffi::OsStr;
use std::path::Path;

use anyhow::Result;

/// Opens `link` with the program Windows has for it. The caller checks the
/// link first (`tuck_core::notes::web_link`), so only web links get here.
///
/// # Errors
/// When Windows cannot open it, and on other platforms.
pub fn web_link(link: &str) -> Result<()> {
    imp::open(OsStr::new(link))
}

/// Opens the file at `path` with the program Windows has for its type. The
/// caller passes only images from the notes' attachments folder
/// (`notes::image_path`), whose names allow image extensions alone.
///
/// # Errors
/// When Windows cannot open it, and on other platforms.
pub fn file(path: &Path) -> Result<()> {
    imp::open(path.as_os_str())
}

#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;

    use anyhow::{Result, bail};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};

    pub fn open(target: &OsStr) -> Result<()> {
        let file = HSTRING::from(target);
        // SAFETY: every string is a valid, NUL-terminated wide string that
        // outlives the call (`file` is held above, `w!` is static); null
        // parameters and directory are allowed, and no owner window is passed.
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &file,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // Values above 32 mean success; the rest are error codes.
        let code = result.0 as isize;
        if code <= 32 {
            bail!("Windows could not open it (error {code})");
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use std::ffi::OsStr;

    use anyhow::{Result, bail};

    pub fn open(_target: &OsStr) -> Result<()> {
        bail!("opening links and files is only implemented on Windows")
    }
}
