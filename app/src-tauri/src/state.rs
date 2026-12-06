//! What the app keeps between commands: settings, the open vault, lock
//! timing and the quick-unlock password. Lock order: `vault` before
//! `activity`.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tuck_core::store::Vault;
use zeroize::Zeroizing;

use crate::config::Config;
use crate::lock::Activity;
use crate::platform::autotype::TargetWindow;
use crate::platform::hello::{self, ProtectedPassword};

/// Shared state for all commands, managed by Tauri.
pub struct AppState {
    /// Settings as read at startup.
    pub config: Config,
    /// Where `config` was read from, for settings changed in the popup.
    pub config_path: PathBuf,
    /// Whether Windows Hello was set up when the app started.
    pub hello_available: bool,
    /// The master password for Windows Hello quick unlock; `None` until a
    /// password unlock, and after the password age runs out.
    pub quick_unlock: Mutex<Option<QuickUnlock>>,
    /// Set while a system dialog (Windows Hello) has focus, so losing focus
    /// does not hide the popup.
    pub keep_open: AtomicBool,
    /// `config.show_key_tips`, which the popup can turn off.
    pub show_key_tips: AtomicBool,
    /// Why the global hotkey could not be registered, if it could not.
    pub hotkey_error: Option<String>,
    pub vault: Mutex<Option<Vault>>,
    /// When the open vault was unlocked and last used; `None` while locked.
    /// Lock order: `vault` before `activity`.
    pub activity: Mutex<Option<Activity>>,
    /// The window that had focus when the hotkey opened the popup, for
    /// auto-paste. `None` when the popup was opened from the tray.
    pub previous_window: Mutex<Option<TargetWindow>>,
    /// What the popup is open for.
    pub mode: Mutex<Mode>,
}

/// The master password kept for quick unlock, and when it was typed.
pub struct QuickUnlock {
    password: ProtectedPassword,
    entered_at: SystemTime,
}

/// What the popup is open for: finding an item or saving the clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Find,
    Save,
}

impl AppState {
    /// State at startup: vault locked, popup in find mode.
    pub fn new(config: Config, config_path: PathBuf, hotkey_error: Option<String>) -> Self {
        Self {
            show_key_tips: AtomicBool::new(config.show_key_tips),
            keep_open: AtomicBool::new(false),
            hello_available: hello::is_available().unwrap_or(false),
            quick_unlock: Mutex::new(None),
            config,
            config_path,
            hotkey_error,
            vault: Mutex::new(None),
            activity: Mutex::new(None),
            previous_window: Mutex::new(None),
            mode: Mutex::new(Mode::Find),
        }
    }

    /// The vault, for a command acting on the user's behalf: counts as use
    /// for the idle lock.
    pub fn vault(&self) -> Result<MutexGuard<'_, Option<Vault>>, String> {
        let guard = self
            .vault
            .lock()
            .map_err(|_| String::from("internal error: vault lock poisoned"))?;
        if let Ok(mut activity) = self.activity.lock()
            && let Some(activity) = activity.as_mut()
        {
            activity.last_used = SystemTime::now();
        }
        Ok(guard)
    }

    /// Keeps a freshly unlocked or created vault open. `password_entered_at`
    /// is now for a password unlock, or the original time for a Hello one.
    pub fn set_unlocked(
        &self,
        vault: Vault,
        password_entered_at: SystemTime,
    ) -> Result<(), String> {
        let mut guard = self.vault()?;
        *guard = Some(vault);
        if let Ok(mut activity) = self.activity.lock() {
            *activity = Some(Activity::new(password_entered_at, SystemTime::now()));
        }
        Ok(())
    }

    /// After a password unlock: keeps the password for Windows Hello, if the
    /// preset allows quick unlock and Hello is set up.
    pub fn remember_for_quick_unlock(&self, password: &str, entered_at: SystemTime) {
        if !(self.config.unlock_preset.policy().quick_unlock && self.hello_available) {
            return;
        }
        // Without it, the next unlock simply asks for the password again.
        let Ok(password) = ProtectedPassword::new(password) else {
            return;
        };
        if let Ok(mut slot) = self.quick_unlock.lock() {
            *slot = Some(QuickUnlock {
                password,
                entered_at,
            });
        }
    }

    pub fn forget_quick_unlock(&self) {
        if let Ok(mut slot) = self.quick_unlock.lock() {
            *slot = None;
        }
    }

    /// Forgets the quick-unlock password once it is `max_age` old, so the
    /// master password has to be typed again (ADR 0002).
    pub fn expire_quick_unlock(&self, now: SystemTime, max_age: Duration) {
        if let Ok(mut slot) = self.quick_unlock.lock()
            && slot.as_ref().is_some_and(|quick| {
                now.duration_since(quick.entered_at).unwrap_or_default() >= max_age
            })
        {
            *slot = None;
        }
    }

    pub fn has_quick_unlock(&self) -> bool {
        self.quick_unlock.lock().is_ok_and(|slot| slot.is_some())
    }

    /// The kept master password and when it was typed, if quick unlock is
    /// still possible.
    pub fn quick_unlock_password(&self) -> Result<Option<(Zeroizing<String>, SystemTime)>, String> {
        let slot = self
            .quick_unlock
            .lock()
            .map_err(|_| String::from("internal error: quick unlock lock poisoned"))?;
        let Some(quick) = slot.as_ref() else {
            return Ok(None);
        };
        let password = quick.password.reveal().map_err(|e| e.to_string())?;
        Ok(Some((password, quick.entered_at)))
    }

    /// Closes the vault; the key and decrypted entries are dropped.
    pub fn lock_vault(&self) {
        if let Ok(mut vault) = self.vault.lock() {
            *vault = None;
        }
        if let Ok(mut activity) = self.activity.lock() {
            *activity = None;
        }
    }

    /// When the open vault was unlocked and last used, without counting
    /// this call as use.
    pub fn activity(&self) -> Option<Activity> {
        self.activity.lock().ok().and_then(|activity| *activity)
    }
}
