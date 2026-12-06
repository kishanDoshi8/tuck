//! Windows Hello (fingerprint, face or PIN) for quick unlock
//! (docs/decisions/0002-unlock-policy.md).
//!
//! A desktop app must tie the Hello prompt to its own window, which needs
//! the `IUserConsentVerifierInterop` COM interface. Between a password
//! unlock and a Hello unlock, the master password is kept encrypted with
//! `CryptProtectMemory` (this process only), so memory dumps and the page
//! file do not hold it in plain text.

#![allow(unsafe_code)]

use anyhow::Result;
use zeroize::Zeroizing;

/// What Windows Hello answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Outcome {
    Verified,
    Canceled,
    /// Hello is not set up, disabled by policy, busy, or out of retries.
    Unavailable(&'static str),
}

/// Whether Windows Hello is set up and usable for this user.
///
/// # Errors
/// When Windows cannot be asked.
// Off Windows these always succeed, but they share the Windows signature.
#[cfg_attr(not(windows), allow(clippy::unnecessary_wraps))]
pub fn is_available() -> Result<bool> {
    #[cfg(windows)]
    {
        imp::is_available()
    }
    #[cfg(not(windows))]
    {
        Ok(false)
    }
}

/// Shows the Windows Hello prompt over `window` (a raw window handle) with
/// `message`, and waits for the answer.
///
/// # Errors
/// When the prompt cannot be shown.
// Off Windows these always succeed, but they share the Windows signature.
#[cfg_attr(not(windows), allow(clippy::unnecessary_wraps))]
pub fn verify(window: isize, message: &str) -> Result<Outcome> {
    #[cfg(windows)]
    {
        imp::verify(window, message)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, message);
        Ok(Outcome::Unavailable("Windows Hello exists only on Windows"))
    }
}

/// The master password, encrypted in memory so only this process can
/// decrypt it. Kept for Windows Hello quick unlock.
pub struct ProtectedPassword {
    /// Padded to the encryption block size.
    bytes: Zeroizing<Vec<u8>>,
    len: usize,
}

impl std::fmt::Debug for ProtectedPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProtectedPassword(..)")
    }
}

impl ProtectedPassword {
    /// Encrypts `password` in memory.
    ///
    /// # Errors
    /// When Windows cannot encrypt it, or on other platforms.
    pub fn new(password: &str) -> Result<Self> {
        let len = password.len();
        let padded = len.div_ceil(BLOCK_SIZE).max(1) * BLOCK_SIZE;
        let mut bytes = Zeroizing::new(vec![0u8; padded]);
        bytes[..len].copy_from_slice(password.as_bytes());
        protect(&mut bytes)?;
        Ok(Self { bytes, len })
    }

    /// Decrypts a copy of the password.
    ///
    /// # Errors
    /// When Windows cannot decrypt it.
    pub fn reveal(&self) -> Result<Zeroizing<String>> {
        let mut copy = self.bytes.clone();
        unprotect(&mut copy)?;
        let text = std::str::from_utf8(&copy[..self.len])?;
        Ok(Zeroizing::new(text.to_string()))
    }
}

/// `CRYPTPROTECTMEMORY_BLOCK_SIZE`.
const BLOCK_SIZE: usize = 16;

#[cfg(windows)]
use imp::{protect, unprotect};

#[cfg(not(windows))]
fn protect(_bytes: &mut [u8]) -> Result<()> {
    anyhow::bail!("quick unlock is only implemented on Windows")
}

#[cfg(not(windows))]
fn unprotect(_bytes: &mut [u8]) -> Result<()> {
    anyhow::bail!("quick unlock is only implemented on Windows")
}

#[cfg(windows)]
mod imp {
    use anyhow::Result;
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Security::Cryptography::{
        CRYPTPROTECTMEMORY_SAME_PROCESS, CryptProtectMemory, CryptUnprotectMemory,
    };
    use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
    use windows::core::{HSTRING, factory};
    use windows_future::IAsyncOperation;

    use super::Outcome;

    pub fn protect(bytes: &mut [u8]) -> Result<()> {
        let len = u32::try_from(bytes.len())?;
        // SAFETY: `bytes` is a valid, writable buffer of `len` bytes, and its
        // length is a multiple of the block size (ProtectedPassword::new).
        unsafe {
            CryptProtectMemory(
                bytes.as_mut_ptr().cast(),
                len,
                CRYPTPROTECTMEMORY_SAME_PROCESS,
            )
        }?;
        Ok(())
    }

    pub fn unprotect(bytes: &mut [u8]) -> Result<()> {
        let len = u32::try_from(bytes.len())?;
        // SAFETY: as in `protect`; the buffer holds data it encrypted.
        unsafe {
            CryptUnprotectMemory(
                bytes.as_mut_ptr().cast(),
                len,
                CRYPTPROTECTMEMORY_SAME_PROCESS,
            )
        }?;
        Ok(())
    }

    pub fn is_available() -> Result<bool> {
        let availability = UserConsentVerifier::CheckAvailabilityAsync()?.join()?;
        Ok(availability == UserConsentVerifierAvailability::Available)
    }

    pub fn verify(window: isize, message: &str) -> Result<Outcome> {
        let interop = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        // SAFETY: `window` is the popup's handle, valid while the app runs; a
        // stale handle makes the call fail rather than corrupt memory. The
        // requested type matches the documented result of this method.
        let operation: IAsyncOperation<UserConsentVerificationResult> = unsafe {
            interop.RequestVerificationForWindowAsync(
                HWND(window as *mut core::ffi::c_void),
                &HSTRING::from(message),
            )
        }?;
        Ok(match operation.join()? {
            UserConsentVerificationResult::Verified => Outcome::Verified,
            UserConsentVerificationResult::Canceled => Outcome::Canceled,
            UserConsentVerificationResult::DeviceNotPresent => {
                Outcome::Unavailable("no Windows Hello device")
            }
            UserConsentVerificationResult::NotConfiguredForUser => {
                Outcome::Unavailable("Windows Hello is not set up")
            }
            UserConsentVerificationResult::DisabledByPolicy => {
                Outcome::Unavailable("Windows Hello is disabled by policy")
            }
            UserConsentVerificationResult::DeviceBusy => {
                Outcome::Unavailable("the Windows Hello device is busy")
            }
            UserConsentVerificationResult::RetriesExhausted => {
                Outcome::Unavailable("too many failed attempts")
            }
            _ => Outcome::Unavailable("unknown Windows Hello answer"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn protected_password_round_trips() {
        for password in [
            "",
            "fake-password-123",
            "fake-pässword-with-ünïcode-and-more-than-32-bytes",
        ] {
            let protected = ProtectedPassword::new(password).unwrap();
            if !password.is_empty() {
                assert_ne!(&protected.bytes[..password.len()], password.as_bytes());
            }
            assert_eq!(protected.reveal().unwrap().as_str(), password);
        }
    }

    /// Asks Windows whether Hello is set up; prints the answer.
    #[test]
    #[ignore = "manual: depends on this machine's Windows Hello setup"]
    fn availability_can_be_checked() {
        println!("Windows Hello available: {}", is_available().unwrap());
    }
}
