//! Whether tuck runs from an MSIX package (the Microsoft Store build) or
//! from the NSIS installer. A packaged app is installed by Windows, starts at
//! sign-in through a startup task declared in its manifest instead of the
//! `Run` registry key, and sees its `AppData` writes redirected to a private
//! per-package folder.

#![allow(unsafe_code)]

/// The package family name (`Name_PublisherHash`) when tuck runs from an
/// MSIX package, `None` for the NSIS install, dev builds and other platforms.
pub fn family_name() -> Option<String> {
    #[cfg(windows)]
    {
        imp::family_name()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Where a path inside the user's `AppData` really is on disk. A packaged
/// app's own reads and writes there are redirected to
/// `%LOCALAPPDATA%\Packages\<family>\LocalCache\...`, but other programs
/// (File Explorer) see the real disk, so a folder shown to the user must be
/// translated. Unpackaged, or for a path outside `AppData`, it is returned
/// unchanged.
pub fn real_path(path: &std::path::Path) -> std::path::PathBuf {
    match (family_name(), std::env::var_os("LOCALAPPDATA")) {
        (Some(family), Some(local)) => {
            let local = std::path::PathBuf::from(local);
            let roaming = std::env::var_os("APPDATA").map(std::path::PathBuf::from);
            redirect(path, &family, &local, roaming.as_deref())
        }
        _ => path.to_path_buf(),
    }
}

/// The redirection rule of [`real_path`], kept apart so it can be tested
/// without a package. `Local` and `Roaming` both land under `LocalCache`.
fn redirect(
    path: &std::path::Path,
    family: &str,
    local: &std::path::Path,
    roaming: Option<&std::path::Path>,
) -> std::path::PathBuf {
    let cache = local.join("Packages").join(family).join("LocalCache");
    if let Ok(rest) = path.strip_prefix(local) {
        // Already a real per-package path: leave it.
        if rest.starts_with("Packages") {
            return path.to_path_buf();
        }
        return cache.join("Local").join(rest);
    }
    if let Some(rest) = roaming.and_then(|roaming| path.strip_prefix(roaming).ok()) {
        return cache.join("Roaming").join(rest);
    }
    path.to_path_buf()
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;
    use windows::core::PWSTR;

    pub fn family_name() -> Option<String> {
        // Family names are at most 64 characters (PACKAGE_FAMILY_NAME_MAX_LENGTH);
        // the extra room is for the NUL.
        let mut buffer = [0u16; 128];
        let mut len = u32::try_from(buffer.len()).ok()?;
        // SAFETY: `buffer` is writable and `len` holds its length in
        // characters; Windows writes at most that many, including the NUL.
        // Unpackaged processes get APPMODEL_ERROR_NO_PACKAGE and nothing is
        // written.
        let result =
            unsafe { GetCurrentPackageFamilyName(&raw mut len, Some(PWSTR(buffer.as_mut_ptr()))) };
        if result.is_err() {
            return None;
        }
        // `len` counts the NUL.
        let chars = usize::try_from(len).ok()?.saturating_sub(1);
        String::from_utf16(buffer.get(..chars)?).ok()
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    const FAMILY: &str = "tuck_1a2b3c4d5e6f7";

    fn local() -> PathBuf {
        Path::new("C:\\Users\\fake").join("AppData").join("Local")
    }

    fn roaming() -> PathBuf {
        Path::new("C:\\Users\\fake").join("AppData").join("Roaming")
    }

    fn cache() -> PathBuf {
        local().join("Packages").join(FAMILY).join("LocalCache")
    }

    #[test]
    fn local_app_data_goes_to_the_package_cache() {
        let logs = local().join("dev.tuck.app").join("logs");
        assert_eq!(
            redirect(&logs, FAMILY, &local(), Some(&roaming())),
            cache().join("Local").join("dev.tuck.app").join("logs")
        );
    }

    #[test]
    fn roaming_app_data_goes_to_the_package_cache() {
        let config = roaming().join("dev.tuck.app");
        assert_eq!(
            redirect(&config, FAMILY, &local(), Some(&roaming())),
            cache().join("Roaming").join("dev.tuck.app")
        );
    }

    #[test]
    fn other_paths_are_unchanged() {
        let vault = Path::new("C:\\Users\\fake").join("Documents").join("tuck");
        assert_eq!(redirect(&vault, FAMILY, &local(), Some(&roaming())), vault);
        let already = cache().join("Local").join("dev.tuck.app");
        assert_eq!(
            redirect(&already, FAMILY, &local(), Some(&roaming())),
            already
        );
    }
}
