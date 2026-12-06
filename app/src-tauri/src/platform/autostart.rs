//! Start with Windows: a value in the current user's
//! `Software\Microsoft\Windows\CurrentVersion\Run` registry key, which
//! Windows reads at sign-in. Per user, so no administrator rights.

#![allow(unsafe_code)]

use anyhow::Result;

/// Adds or removes the entry that starts this tuck executable at sign-in.
/// Dev builds never touch it, so the entry cannot end up pointing at a
/// build inside the repository.
///
/// # Errors
/// When the registry value cannot be written or deleted.
// Off Windows (and in dev builds) this always succeeds, but it shares the
// Windows signature.
#[cfg_attr(any(not(windows), debug_assertions), allow(clippy::unnecessary_wraps))]
pub fn set(enabled: bool) -> Result<()> {
    if cfg!(debug_assertions) {
        return Ok(());
    }
    #[cfg(windows)]
    {
        imp::set(enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    use anyhow::{Context, Result};
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    use windows::core::{PCWSTR, w};

    const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    /// Must equal `productName` in tauri.conf.json: the Tauri uninstaller
    /// deletes exactly this value, and leaves it alone during upgrades.
    const VALUE_NAME: PCWSTR = w!("tuck");

    pub fn set(enabled: bool) -> Result<()> {
        if !enabled {
            // SAFETY: plain Win32 call with static, NUL-terminated names.
            let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE_NAME) };
            if result == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            return result.ok().context("cannot remove tuck from startup apps");
        }

        // Quoted, because the install folder may contain spaces.
        let exe = std::env::current_exe().context("cannot find the tuck executable")?;
        let mut command: Vec<u16> = vec![u16::from(b'"')];
        command.extend(exe.as_os_str().encode_wide());
        command.extend([u16::from(b'"'), 0]);
        let bytes = u32::try_from(command.len() * 2).context("path too long")?;
        // SAFETY: `command` is a NUL-terminated UTF-16 buffer of `bytes`
        // bytes that outlives the call; the names are static wide strings.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                VALUE_NAME,
                REG_SZ.0,
                Some(command.as_ptr().cast::<c_void>()),
                bytes,
            )
        }
        .ok()
        .context("cannot add tuck to startup apps")
    }
}
