//! What the app keeps between commands: settings, the open vault, lock
//! timing and the quick-unlock password. Lock order: `vault` before
//! `activity` and before `vault_path`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use tuck_core::store::Vault;
use zeroize::Zeroizing;

use crate::config::{Config, Theme};
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::lock::{Activity, Policy, Preset};
use crate::log;
use crate::platform::autotype::TargetWindow;
use crate::platform::hello::{self, ProtectedPassword};
use crate::platform::{autostart, selection};

/// Shared state for all commands, managed by Tauri.
pub struct AppState {
    /// The vault in use, from config.json at startup. Choosing another vault
    /// in Settings takes effect at the next start (`next_vault_path`);
    /// moving the vault changes this at once. The other settings are kept in
    /// the fields below, which Settings updates.
    pub vault_path: Mutex<PathBuf>,
    /// Where config.json is, for settings changed while tuck runs.
    pub config_path: PathBuf,
    /// Whether Windows Hello was set up when the app started.
    pub hello_available: bool,
    /// The master password for Windows Hello quick unlock; `None` until a
    /// password unlock, and after the password age runs out.
    pub quick_unlock: Mutex<Option<QuickUnlock>>,
    /// Set while a system dialog (Windows Hello) has focus, so losing focus
    /// does not hide the popup.
    pub keep_open: AtomicBool,
    /// Set while the save hotkey reads the selection, before the popup
    /// shows, so a second press does not start another read.
    pub reading_selection: AtomicBool,
    /// `config.show_key_tips`, which the popup can turn off.
    pub show_key_tips: AtomicBool,
    /// `config.read_selection`: the save hotkey takes the selected text in
    /// the app the user is in. Settings can change it.
    pub read_selection: AtomicBool,
    /// `config.notes_formatting`, which Settings and the notes header change.
    pub notes_formatting: AtomicBool,
    /// `config.start_with_windows`, which the settings page can change.
    pub start_with_windows: AtomicBool,
    /// `config.enter_pastes`: Enter pastes and Shift+Enter copies in Search.
    pub enter_pastes: AtomicBool,
    /// `config.theme`: light, dark or the same as Windows.
    pub theme: Mutex<Theme>,
    /// The hotkeys in use, which the settings page can change while the app
    /// runs.
    pub hotkeys: Mutex<Hotkeys>,
    /// The unlock preset in use; the settings page can change it.
    pub preset: Mutex<Preset>,
    /// The vault path in config.json. It takes effect at the next start, so
    /// it can differ from `vault_path`, the vault in use.
    pub next_vault_path: Mutex<PathBuf>,
    /// The open vault; `None` while locked. Commands acting for the user go
    /// through `vault()`, which counts as use for the idle lock.
    pub vault: Mutex<Option<Vault>>,
    /// When the open vault was unlocked and last used; `None` while locked.
    /// Lock order: `vault` before `activity`.
    pub activity: Mutex<Option<Activity>>,
    /// The window that had focus when the hotkey opened the popup, for
    /// auto-paste. `None` when the popup was opened from the tray.
    pub previous_window: Mutex<Option<TargetWindow>>,
    /// The text selected in the other app when the save hotkey opened the
    /// popup. Dropped when the popup hides.
    pub selection: Mutex<Option<Zeroizing<String>>>,
    /// Reads that selection through UI Automation, on a thread set up at
    /// startup so the hotkey does not wait for it.
    pub selection_reader: selection::Reader,
    /// What the popup is open for.
    pub mode: Mutex<Mode>,
    /// The notes folder; the settings page can change it while the app runs.
    pub notes_path: Mutex<PathBuf>,
    /// Held while a note file is read or written, so saves of one note never
    /// overlap (closing the popup saves while the next opening reads).
    pub notes_io: Mutex<()>,
    /// Problems the user should know about, found at startup (an unreadable
    /// config.json, locking with Windows not working). Shown in the popup
    /// and the settings page.
    warnings: Mutex<Vec<String>>,
    /// Counts locks, so an unlock that was still deriving its key when the
    /// vault locked (Win+L in that half second) is not kept.
    lock_epoch: AtomicU64,
}

/// The global hotkeys in use, as written in config.json (`Ctrl+Alt+K`).
#[derive(Debug, Clone)]
pub struct Hotkeys {
    pub find: String,
    pub save: String,
    pub notes: String,
    /// Why a hotkey could not be registered at startup, for each one that
    /// could not. Kept per hotkey, so fixing one in Settings does not hide
    /// the problem with another.
    pub errors: Vec<(Mode, String)>,
}

impl Hotkeys {
    /// The hotkey for `mode`.
    pub fn get(&self, mode: Mode) -> &str {
        match mode {
            Mode::Find => &self.find,
            Mode::Save => &self.save,
            Mode::Notes => &self.notes,
        }
    }

    /// The startup problems still unsolved, for the popup and Settings.
    pub fn error(&self) -> Option<String> {
        let messages: Vec<&str> = self
            .errors
            .iter()
            .map(|(_, error)| error.as_str())
            .collect();
        (!messages.is_empty()).then(|| messages.join("; "))
    }

    /// Sets the hotkey for `mode`.
    pub fn set(&mut self, mode: Mode, hotkey: String) {
        match mode {
            Mode::Find => self.find = hotkey,
            Mode::Save => self.save = hotkey,
            Mode::Notes => self.notes = hotkey,
        }
    }
}

/// The master password kept for quick unlock, and when it was typed.
pub struct QuickUnlock {
    password: ProtectedPassword,
    entered_at: SystemTime,
}

/// The popup's views (docs/SPEC.md, "Popup views"): finding an item, saving
/// a value, or notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Find,
    Save,
    Notes,
}

impl Mode {
    /// Every view, in the order of the view strip.
    pub const ALL: [Mode; 3] = [Mode::Find, Mode::Save, Mode::Notes];
}

impl AppState {
    /// State at startup: vault locked, popup in find mode.
    pub fn new(config: Config, config_path: PathBuf, hotkey_errors: Vec<(Mode, String)>) -> Self {
        Self {
            show_key_tips: AtomicBool::new(config.show_key_tips),
            read_selection: AtomicBool::new(config.read_selection),
            notes_formatting: AtomicBool::new(config.notes_formatting),
            enter_pastes: AtomicBool::new(config.enter_pastes),
            theme: Mutex::new(config.theme),
            start_with_windows: AtomicBool::new(config.start_with_windows),
            hotkeys: Mutex::new(Hotkeys {
                find: config.hotkey.clone(),
                save: config.save_hotkey.clone(),
                notes: config.notes_hotkey.clone(),
                errors: hotkey_errors,
            }),
            preset: Mutex::new(config.unlock_preset),
            next_vault_path: Mutex::new(config.vault_path.clone()),
            notes_path: Mutex::new(config.notes_path.clone()),
            keep_open: AtomicBool::new(false),
            reading_selection: AtomicBool::new(false),
            hello_available: hello::is_available().unwrap_or(false),
            quick_unlock: Mutex::new(None),
            vault_path: Mutex::new(config.vault_path),
            config_path,
            vault: Mutex::new(None),
            activity: Mutex::new(None),
            previous_window: Mutex::new(None),
            selection: Mutex::new(None),
            selection_reader: selection::Reader::start(),
            mode: Mutex::new(Mode::Find),
            notes_io: Mutex::new(()),
            warnings: Mutex::new(Vec::new()),
            lock_epoch: AtomicU64::new(0),
        }
    }

    /// Adds a problem to show the user; also logged.
    pub fn warn(&self, message: String) {
        log::error(&message);
        if let Ok(mut warnings) = self.warnings.lock() {
            warnings.push(message);
        }
    }

    /// The problems found so far.
    pub fn warnings(&self) -> Vec<String> {
        self.warnings.lock().map(|w| w.clone()).unwrap_or_default()
    }

    /// Read before an unlock starts; pass it to [`AppState::set_unlocked`].
    pub fn lock_epoch(&self) -> u64 {
        self.lock_epoch.load(Ordering::SeqCst)
    }

    /// Makes the Windows startup entry match the setting. It is only added
    /// once the vault exists, so a fresh install that was never set up does
    /// not start at every sign-in. Failures are logged and returned.
    ///
    /// # Errors
    /// When Windows refuses the change (see `autostart::set`).
    pub fn sync_start_with_windows(&self) -> anyhow::Result<()> {
        let wanted = self.start_with_windows.load(Ordering::Relaxed)
            && self.vault_path().is_ok_and(|path| path.exists());
        autostart::set(wanted).inspect_err(|error| log::error(&format!("{error:#}")))
    }

    /// The rules of the unlock preset in use. A poisoned lock (a thread
    /// panicked while holding it) falls back to the strictest rules.
    pub fn policy(&self) -> Policy {
        self.preset
            .lock()
            .map_or_else(|_| Preset::Strict.policy(), |preset| preset.policy())
    }

    /// Keeps the selected text for the save box, or drops the one kept.
    pub fn set_selection(&self, text: Option<Zeroizing<String>>) {
        if let Ok(mut slot) = self.selection.lock() {
            *slot = text;
        }
    }

    /// The kept selected text. Not taken: the save box may ask twice in
    /// one opening (React runs effects twice in development), and the
    /// second answer would be the clipboard. Hiding the popup drops it.
    pub fn selection(&self) -> Option<Zeroizing<String>> {
        self.selection.lock().ok().and_then(|slot| slot.clone())
    }

    /// The vault file in use.
    pub fn vault_path(&self) -> CommandResult<PathBuf> {
        self.vault_path
            .lock()
            .map(|path| path.clone())
            .map_err(|_| CommandError::internal("settings lock poisoned"))
    }

    /// The notes folder in use.
    pub fn notes_path(&self) -> CommandResult<PathBuf> {
        self.notes_path
            .lock()
            .map(|path| path.clone())
            .map_err(|_| CommandError::internal("settings lock poisoned"))
    }

    /// The hotkeys in use.
    pub fn hotkeys(&self) -> CommandResult<MutexGuard<'_, Hotkeys>> {
        self.hotkeys
            .lock()
            .map_err(|_| CommandError::internal("hotkey lock poisoned"))
    }

    /// The vault, for a command acting on the user's behalf: counts as use
    /// for the idle lock.
    pub fn vault(&self) -> CommandResult<MutexGuard<'_, Option<Vault>>> {
        let guard = self
            .vault
            .lock()
            .map_err(|_| CommandError::internal("vault lock poisoned"))?;
        if let Ok(mut activity) = self.activity.lock()
            && let Some(activity) = activity.as_mut()
        {
            activity.last_used = SystemTime::now();
        }
        Ok(guard)
    }

    /// Keeps a freshly unlocked or created vault open. `password_entered_at`
    /// is now for a password unlock, or the original time for a Hello one.
    /// `epoch` is [`AppState::lock_epoch`] from before the unlock started; if
    /// the vault locked since then, the unlock is dropped.
    pub fn set_unlocked(
        &self,
        vault: Vault,
        password_entered_at: SystemTime,
        epoch: u64,
    ) -> CommandResult<()> {
        let mut guard = self.vault()?;
        if self.lock_epoch() != epoch {
            return Err(CommandError::new(
                ErrorCode::Locked,
                "the vault locked while unlocking; unlock again",
            ));
        }
        *guard = Some(vault);
        if let Ok(mut activity) = self.activity.lock() {
            *activity = Some(Activity::new(password_entered_at, SystemTime::now()));
        }
        Ok(())
    }

    /// After a password unlock: keeps the password for Windows Hello, if the
    /// preset allows quick unlock and Hello is set up.
    pub fn remember_for_quick_unlock(&self, password: &str, entered_at: SystemTime) {
        if !(self.policy().quick_unlock && self.hello_available) {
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

    /// Forgets the kept master password: the next unlock needs it typed
    /// (a preset without quick unlock, or the password changed).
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

    /// Whether Windows Hello can unlock now, with the kept password.
    pub fn has_quick_unlock(&self) -> bool {
        self.quick_unlock.lock().is_ok_and(|slot| slot.is_some())
    }

    /// The kept master password and when it was typed, if quick unlock is
    /// still possible.
    pub fn quick_unlock_password(&self) -> CommandResult<Option<(Zeroizing<String>, SystemTime)>> {
        let slot = self
            .quick_unlock
            .lock()
            .map_err(|_| CommandError::internal("quick unlock lock poisoned"))?;
        let Some(quick) = slot.as_ref() else {
            return Ok(None);
        };
        let password = quick.password.reveal()?;
        Ok(Some((password, quick.entered_at)))
    }

    /// Closes the vault; the key and decrypted entries are dropped. Uses
    /// not saved yet are saved first.
    pub fn lock_vault(&self) {
        self.lock_epoch.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut vault) = self.vault.lock() {
            save_usage_of(vault.as_mut());
            *vault = None;
        }
        if let Ok(mut activity) = self.activity.lock() {
            *activity = None;
        }
    }

    /// Saves the uses recorded since the last save (last used, use count),
    /// if any, without counting as use for the idle lock.
    pub fn save_usage(&self) {
        if let Ok(mut vault) = self.vault.lock() {
            save_usage_of(vault.as_mut());
        }
    }

    /// Deletes the expired items that automatic deletion says are due
    /// (docs/SPEC.md, "Expiry behavior"), if the vault is unlocked and the
    /// setting is on. Returns how many were deleted. A failed save is logged
    /// and tried again at the next check; the items stay until then.
    pub fn delete_expired(&self, now: SystemTime) -> usize {
        let Ok(mut vault) = self.vault.lock() else {
            return 0;
        };
        let Some(vault) = vault.as_mut() else {
            return 0;
        };
        match vault.delete_expired_and_save(now) {
            Ok(keys) => {
                if !keys.is_empty() {
                    // The count only: key names are not logged.
                    log::info(&format!("deleted {} expired items", keys.len()));
                }
                keys.len()
            }
            Err(error) => {
                log::error(&format!("cannot delete expired items: {error}"));
                0
            }
        }
    }

    /// When the open vault was unlocked and last used, without counting
    /// this call as use.
    pub fn activity(&self) -> Option<Activity> {
        self.activity.lock().ok().and_then(|activity| *activity)
    }
}

/// Uses only rank search results, so a failed save is logged, not shown; the
/// next save tries again.
fn save_usage_of(vault: Option<&mut Vault>) {
    if let Some(vault) = vault
        && vault.has_unsaved_usage()
        && let Err(error) = vault.save_usage()
    {
        log::error(&format!("cannot save item use: {error}"));
    }
}
