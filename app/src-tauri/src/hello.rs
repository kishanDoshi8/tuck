//! Windows Hello (fingerprint, face or PIN) for quick unlock
//! (docs/decisions/0002-unlock-policy.md).
//!
//! A desktop app must tie the Hello prompt to its own window, which needs
//! the `IUserConsentVerifierInterop` COM interface. Like `autotype` and
//! `session`, this module is allowed `unsafe` for that call; it has a
//! SAFETY note.
//!
//! Status: experiment. It only asks Hello and reports the answer; nothing
//! is unlocked with it yet.

#![allow(unsafe_code)]

use anyhow::Result;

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

#[cfg(windows)]
mod imp {
    use anyhow::Result;
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
    use windows::core::{HSTRING, factory};
    use windows_future::IAsyncOperation;

    use super::Outcome;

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

    /// Asks Windows whether Hello is set up; prints the answer.
    #[test]
    #[ignore = "manual: depends on this machine's Windows Hello setup"]
    fn availability_can_be_checked() {
        println!("Windows Hello available: {}", is_available().unwrap());
    }
}
