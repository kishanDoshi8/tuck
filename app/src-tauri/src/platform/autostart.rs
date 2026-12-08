//! Start with Windows. The NSIS install uses a value in the current user's
//! `Software\Microsoft\Windows\CurrentVersion\Run` registry key, which
//! Windows reads at sign-in (per user, so no administrator rights). The MSIX
//! package cannot: its registry writes are redirected into the package, and a
//! packaged executable cannot be started by path. It uses the startup task
//! declared in its manifest (`app/msix/AppxManifest.xml`) instead, which
//! Windows removes with the package. The registry value passes `--sign-in`,
//! so a start at sign-in leaves the popup closed (see `launch`); the startup
//! task is recognised by how the package was activated.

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
        if super::package::family_name().is_some() {
            imp::set_startup_task(enabled)
        } else {
            imp::set(enabled)
        }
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

    use anyhow::{Context, Result, bail};
    use windows::ApplicationModel::{StartupTask, StartupTaskState};
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    use windows::core::{HSTRING, PCWSTR, w};

    const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    /// Must equal `productName` in tauri.conf.json: the Tauri uninstaller
    /// deletes exactly this value, and leaves it alone during upgrades.
    const VALUE_NAME: PCWSTR = w!("tuck");
    /// Must equal the `TaskId` of the `desktop:StartupTask` extension in
    /// `app/msix/AppxManifest.xml`.
    const STARTUP_TASK_ID: &str = "tuckStartup";

    /// The packaged equivalent of [`set`]. A task the user turned off in
    /// Task Manager or Settings stays off: Windows does not let an app turn
    /// it back on, so that is reported instead of retried.
    pub fn set_startup_task(enabled: bool) -> Result<()> {
        let task = StartupTask::GetAsync(&HSTRING::from(STARTUP_TASK_ID))
            .and_then(|operation| operation.join())
            .context("cannot find tuck's startup task in the package")?;
        if !enabled {
            return task
                .Disable()
                .context("cannot remove tuck from startup apps");
        }
        let state = match task.State().context("cannot read tuck's startup task")? {
            StartupTaskState::Disabled => task
                .RequestEnableAsync()
                .and_then(|operation| operation.join())
                .context("cannot add tuck to startup apps")?,
            state => state,
        };
        match state {
            StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy => Ok(()),
            StartupTaskState::DisabledByUser => bail!(
                "tuck is turned off in Windows startup apps; turn it on in Settings, Apps, Startup"
            ),
            StartupTaskState::DisabledByPolicy => {
                bail!("starting tuck with Windows is turned off by policy")
            }
            _ => bail!("cannot add tuck to startup apps"),
        }
    }

    pub fn set(enabled: bool) -> Result<()> {
        if !enabled {
            // SAFETY: plain Win32 call with static, NUL-terminated names.
            let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE_NAME) };
            if result == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            return result.ok().context("cannot remove tuck from startup apps");
        }

        // Quoted, because the install folder may contain spaces. The
        // argument keeps the popup closed at sign-in (see `launch`).
        let exe = std::env::current_exe().context("cannot find the tuck executable")?;
        let mut command: Vec<u16> = vec![u16::from(b'"')];
        command.extend(exe.as_os_str().encode_wide());
        command.push(u16::from(b'"'));
        command.extend(format!(" {}", crate::platform::launch::SIGN_IN_ARG).encode_utf16());
        command.push(0);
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
