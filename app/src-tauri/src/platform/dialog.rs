//! The Windows file and folder dialogs, for choosing the vault file and the
//! notes folder (docs/SPEC.md, "Settings") instead of typing a path.
//!
//! The common item dialog (`IFileOpenDialog`) is a COM object that needs a
//! single-threaded apartment, so each dialog runs on a thread of its own,
//! owned by the window that asked: it stays in front of that window, which
//! cannot be used until the dialog closes.

#![allow(unsafe_code)]

use std::path::{Path, PathBuf};

use anyhow::Result;

/// What the dialog picks.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Pick {
    /// An existing file, with the filter shown in the type list: a name such
    /// as "KeePass vault" and a pattern such as `*.kdbx`.
    File {
        filter_name: &'static str,
        pattern: &'static str,
    },
    /// An existing folder.
    Folder,
}

/// Shows the dialog and waits for it. `owner` is the asking window's handle
/// (`platform::raw_handle`); `start` is the folder it opens in, when it
/// exists. Returns `None` when the user cancels.
///
/// # Errors
/// When the dialog cannot be shown, and on other platforms.
pub fn pick(
    owner: Option<isize>,
    kind: Pick,
    title: &str,
    start: Option<&Path>,
) -> Result<Option<PathBuf>> {
    let title = title.to_owned();
    let start = start.filter(|dir| dir.is_dir()).map(Path::to_path_buf);
    std::thread::Builder::new()
        .name("tuck-dialog".into())
        .spawn(move || show(owner, kind, &title, start.as_deref()))?
        .join()
        .map_err(|_| anyhow::anyhow!("the file dialog thread panicked"))?
}

#[cfg(not(windows))]
fn show(
    _owner: Option<isize>,
    _kind: Pick,
    _title: &str,
    _start: Option<&Path>,
) -> Result<Option<PathBuf>> {
    anyhow::bail!("file dialogs are only implemented on Windows")
}

#[cfg(windows)]
use imp::show;

#[cfg(windows)]
mod imp {
    use std::path::{Path, PathBuf};

    use anyhow::Result;
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
        CoInitializeEx, CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST,
        FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName,
        SIGDN_FILESYSPATH,
    };
    use windows::core::{HRESULT, HSTRING};

    use super::Pick;

    pub fn show(
        owner: Option<isize>,
        kind: Pick,
        title: &str,
        start: Option<&Path>,
    ) -> Result<Option<PathBuf>> {
        // SAFETY: initializes COM for this thread only, which is ours (see
        // `pick`); the matching CoUninitialize runs below, after every COM
        // object made here is dropped.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.ok()?;
        let result = show_initialized(owner, kind, title, start);
        // SAFETY: pairs with the successful CoInitializeEx above, on the same
        // thread; `show_initialized` has returned, so its objects are gone.
        unsafe { CoUninitialize() };
        result
    }

    fn show_initialized(
        owner: Option<isize>,
        kind: Pick,
        title: &str,
        start: Option<&Path>,
    ) -> Result<Option<PathBuf>> {
        // SAFETY: COM is initialized on this thread (see `show`). Every call
        // passes values that live until it returns (the HSTRINGs and the
        // filter, whose strings are `'static`), and the objects are released
        // when dropped. `owner` is a window handle of this app; a stale one
        // makes Show fail rather than corrupt memory.
        unsafe {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let mut options =
                dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR;
            // Kept alive until Show returns: the dialog reads the strings.
            let filter_name;
            let pattern;
            match kind {
                Pick::File {
                    filter_name: name,
                    pattern: spec,
                } => {
                    options |= FOS_FILEMUSTEXIST;
                    filter_name = HSTRING::from(name);
                    pattern = HSTRING::from(spec);
                    dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                        pszName: windows::core::PCWSTR(filter_name.as_ptr()),
                        pszSpec: windows::core::PCWSTR(pattern.as_ptr()),
                    }])?;
                }
                Pick::Folder => options |= FOS_PICKFOLDERS,
            }
            dialog.SetOptions(options)?;
            dialog.SetTitle(&HSTRING::from(title))?;
            if let Some(start) = start {
                // A folder the shell cannot parse just opens the default one.
                if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                    &HSTRING::from(start.as_os_str()),
                    None,
                ) {
                    dialog.SetFolder(&folder)?;
                }
            }
            let shown = dialog.Show(owner.map(|handle| HWND(handle as *mut core::ffi::c_void)));
            match shown {
                Ok(()) => {}
                Err(error) if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => {
                    return Ok(None);
                }
                Err(error) => return Err(error.into()),
            }
            let item = dialog.GetResult()?;
            let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string();
            // SAFETY: the shell allocated `name` with the COM allocator and
            // hands it to the caller to free; it is not used after this.
            CoTaskMemFree(Some(name.0 as *const core::ffi::c_void));
            Ok(Some(PathBuf::from(path?)))
        }
    }
}
