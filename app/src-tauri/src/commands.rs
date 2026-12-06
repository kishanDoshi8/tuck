//! Commands the popup can call. They return `String` errors because Tauri
//! sends errors to the frontend as JSON; messages never contain values.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, State};
use tuck_core::detect::detect;
use tuck_core::key::Key;
use tuck_core::parse::{Expiry, parse_save_input};
use tuck_core::search::match_positions;
use tuck_core::store::{Entry, StoreError, Vault};
use zeroize::Zeroizing;

use crate::clipboard;
use crate::config::Config;
use crate::lock::Activity;
use crate::platform::autotype::TargetWindow;
use crate::platform::hello::{self, Outcome, ProtectedPassword};

const MAX_RESULTS: usize = 50;
/// Characters of a value shown in the result list. The row shows one line,
/// so sending more would only put more of the value in the web view.
const PREVIEW_CHARS: usize = 120;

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
    fn set_unlocked(&self, vault: Vault, password_entered_at: SystemTime) -> Result<(), String> {
        let mut guard = self.vault()?;
        *guard = Some(vault);
        if let Ok(mut activity) = self.activity.lock() {
            *activity = Some(Activity::new(password_entered_at, SystemTime::now()));
        }
        Ok(())
    }

    /// After a password unlock: keeps the password for Windows Hello, if the
    /// preset allows quick unlock and Hello is set up.
    fn remember_for_quick_unlock(&self, password: &str, entered_at: SystemTime) {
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

    fn forget_quick_unlock(&self) {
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

    fn has_quick_unlock(&self) -> bool {
        self.quick_unlock.lock().is_ok_and(|slot| slot.is_some())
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `noVault`, `locked` or `unlocked`.
    state: &'static str,
    vault_path: String,
    hotkey: String,
    save_hotkey: String,
    hotkey_error: Option<String>,
    mode: Mode,
    show_key_tips: bool,
    /// Windows Hello can unlock instead of the master password.
    quick_unlock: bool,
}

/// What the popup shows for one item. Secret values are never included.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSummary {
    key: String,
    /// Per key segment, the character positions the query matched (bolded).
    highlights: Vec<Vec<usize>>,
    kind: &'static str,
    secret: bool,
    expired: bool,
    /// First line of the value, shortened; `None` for secrets (shown masked).
    preview: Option<String>,
}

#[tauri::command]
pub fn status(state: State<'_, AppState>) -> Result<Status, String> {
    let unlocked = state.vault()?.is_some();
    let state_name = if unlocked {
        "unlocked"
    } else if state.config.vault_path.exists() {
        "locked"
    } else {
        "noVault"
    };
    Ok(Status {
        state: state_name,
        vault_path: state.config.vault_path.display().to_string(),
        hotkey: state.config.hotkey.clone(),
        save_hotkey: state.config.save_hotkey.clone(),
        hotkey_error: state.hotkey_error.clone(),
        mode: state.mode.lock().map_or(Mode::Find, |mode| *mode),
        show_key_tips: state.show_key_tips.load(Ordering::Relaxed),
        quick_unlock: !unlocked && state.has_quick_unlock(),
    })
}

/// Turns off the key tips in the save popup and remembers it in config.json.
#[tauri::command]
pub fn hide_key_tips(state: State<'_, AppState>) -> Result<(), String> {
    state.show_key_tips.store(false, Ordering::Relaxed);
    crate::config::set_setting(&state.config_path, "show_key_tips", false.into())
        .map_err(|e| e.to_string())
}

// Async so the Argon2 key derivation (about half a second) runs off the UI
// thread.
#[tauri::command]
pub async fn create_vault(state: State<'_, AppState>, password: String) -> Result<(), String> {
    let password = Zeroizing::new(password);
    if password.is_empty() {
        return Err(String::from("the master password must not be empty"));
    }
    let vault = Vault::create(&state.config.vault_path, &password).map_err(|e| e.to_string())?;
    let now = SystemTime::now();
    state.remember_for_quick_unlock(&password, now);
    state.set_unlocked(vault, now)
}

#[tauri::command]
pub async fn unlock(state: State<'_, AppState>, password: String) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let vault = Vault::open(&state.config.vault_path, &password).map_err(|e| e.to_string())?;
    let now = SystemTime::now();
    state.remember_for_quick_unlock(&password, now);
    state.set_unlocked(vault, now)
}

/// Unlocks with Windows Hello instead of the master password, using the
/// password kept since the last password unlock. Returns `false` when the
/// prompt was canceled.
#[tauri::command]
pub async fn unlock_with_hello(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
) -> Result<bool, String> {
    if !state.has_quick_unlock() {
        return Err(String::from("type the master password to unlock"));
    }
    // The form also mounts while the popup is hidden (the vault locked in the
    // background, e.g. on Win+L); a prompt then would appear out of nowhere,
    // right after the user signs back in to Windows.
    if !window.is_visible().unwrap_or(false) {
        return Ok(false);
    }
    let handle = crate::platform::raw_handle(&window.as_ref().window())
        .ok_or("Windows Hello needs the popup window")?;
    state.keep_open.store(true, Ordering::Relaxed);
    let outcome = hello::verify(handle, "Unlock tuck");
    state.keep_open.store(false, Ordering::Relaxed);
    crate::focus_popup(&window);
    match outcome.map_err(|e| e.to_string())? {
        Outcome::Verified => {}
        Outcome::Canceled => return Ok(false),
        Outcome::Unavailable(why) => return Err(format!("Windows Hello: {why}")),
    }

    let (password, entered_at) = {
        let slot = state
            .quick_unlock
            .lock()
            .map_err(|_| String::from("internal error: quick unlock lock poisoned"))?;
        // The password age may have run out while the prompt was open.
        let quick = slot.as_ref().ok_or("type the master password to unlock")?;
        (
            quick.password.reveal().map_err(|e| e.to_string())?,
            quick.entered_at,
        )
    };
    match Vault::open(&state.config.vault_path, &password) {
        Ok(vault) => state.set_unlocked(vault, entered_at).map(|()| true),
        Err(StoreError::WrongPassword) => {
            // The master password was changed elsewhere.
            state.forget_quick_unlock();
            Err(String::from(
                "the master password has changed; type it to unlock",
            ))
        }
        Err(error) => Err(error.to_string()),
    }
}

#[tauri::command]
pub fn lock(state: State<'_, AppState>) {
    state.lock_vault();
}

#[tauri::command]
pub fn search(state: State<'_, AppState>, query: &str) -> Result<Vec<ItemSummary>, String> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or("the vault is locked")?;
    let abbreviations = vault.abbreviations().map_err(|e| e.to_string())?;
    let query = query.trim();

    let mut found: Vec<_> = vault
        .entries()
        .into_iter()
        .filter_map(|entry| {
            let highlights = match_positions(query, &entry.key, &abbreviations)?;
            Some((entry, highlights))
        })
        .collect();
    // Placeholder ranking until search scoring exists in tuck-core: most
    // recently used first, then alphabetical.
    found.sort_by(|(a, _), (b, _)| {
        b.last_used_at
            .cmp(&a.last_used_at)
            .then_with(|| a.key.to_string().cmp(&b.key.to_string()))
    });

    let now = SystemTime::now();
    Ok(found
        .into_iter()
        .take(MAX_RESULTS)
        .map(|(entry, highlights)| ItemSummary {
            key: entry.key.to_string(),
            highlights,
            kind: entry.kind.filter_name(),
            secret: entry.secret,
            expired: entry.expires_at.is_some_and(|at| at <= now),
            preview: (!entry.secret).then(|| preview(&entry.value)),
        })
        .collect())
}

/// Copies the item's value; `close` hides the popup (Enter) or keeps it open
/// to copy several fields in a row (Ctrl+Enter). The value goes straight from
/// the vault to the clipboard without passing through the frontend.
#[tauri::command]
pub fn copy(
    app: AppHandle,
    state: State<'_, AppState>,
    key: &str,
    close: bool,
) -> Result<(), String> {
    let key = Key::parse(key).map_err(|e| e.to_string())?;
    let value = value_of(&state, &key)?;
    clipboard::copy_and_clear_later(value).map_err(|e| e.to_string())?;
    if close {
        crate::hide_popup(&app);
    }
    record_use(&state, &key)
}

/// Types the value into the window the popup was opened from (Shift+Enter).
/// Never touches the clipboard. Async because it waits for the user to let
/// go of Shift.
#[tauri::command]
pub async fn paste_value(state: State<'_, AppState>, key: String) -> Result<(), String> {
    let key = Key::parse(&key).map_err(|e| e.to_string())?;
    let target = state
        .previous_window
        .lock()
        .map_err(|_| String::from("internal error: window lock poisoned"))?
        .ok_or("pasting works when the popup is opened with the hotkey")?;
    let value = value_of(&state, &key)?;
    // Focusing the target takes focus from the popup, which hides it.
    clipboard::paste_into(target, value).map_err(|e| e.to_string())?;
    record_use(&state, &key)
}

/// The value itself, for Ctrl+R. The only command that sends a value to the
/// frontend; the popup shows it briefly and then forgets it.
#[tauri::command]
pub fn reveal(state: State<'_, AppState>, key: &str) -> Result<String, String> {
    let key = Key::parse(key).map_err(|e| e.to_string())?;
    let value = value_of(&state, &key)?;
    Ok(value.as_str().to_string())
}

/// The first line of `value`, at most [`PREVIEW_CHARS`] characters, with `…`
/// when anything was cut.
fn preview(value: &str) -> String {
    let first_line = value.lines().next().unwrap_or_default();
    let mut shown: String = first_line.chars().take(PREVIEW_CHARS).collect();
    if shown.len() < value.trim_end().len() {
        shown.push('…');
    }
    shown
}

fn value_of(state: &AppState, key: &Key) -> Result<Zeroizing<String>, String> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or("the vault is locked")?;
    let entry = vault
        .get(key)
        .ok_or_else(|| format!("no item named {key}"))?;
    Ok(entry.value.clone())
}

fn record_use(state: &AppState, key: &Key) -> Result<(), String> {
    let mut guard = state.vault()?;
    let vault = guard.as_mut().ok_or("the vault is locked")?;
    vault.mark_used(key).map_err(|e| e.to_string())?;
    vault.save().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn hide(app: AppHandle) {
    crate::hide_popup(&app);
}

/// How many parent keys the save box suggests.
const MAX_SUGGESTIONS: usize = 5;

/// The clipboard text, for the save box. `None` if it holds no text.
#[tauri::command]
pub fn clipboard_text() -> Option<String> {
    clipboard::read_text()
}

/// Live feedback for the save box as the user types (docs/SPEC.md, "Saving").
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveCheck {
    /// The key that would be saved, if the input is valid.
    key: Option<String>,
    /// Why the input is not valid yet; `None` while it is empty.
    error: Option<String>,
    kind: &'static str,
    secret: bool,
    /// E.g. "in 2h" or "end of 2027-03-31".
    expiry: Option<String>,
    /// `[year, month, day]` of an `@date` expiry, so the frontend can supply
    /// the local UTC offset for that date (it knows the time zone rules).
    expiry_date: Option<[u16; 3]>,
    /// The item already saved under this key, if any.
    existing: Option<ExistingItem>,
    /// Existing parent keys that continue what was typed, e.g. `stripe.test.`.
    suggestions: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExistingItem {
    key: String,
    /// `None` for secrets, which are shown masked.
    preview: Option<String>,
}

#[tauri::command]
pub fn check_save(
    state: State<'_, AppState>,
    input: &str,
    value: &str,
) -> Result<SaveCheck, String> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or("the vault is locked")?;
    let abbreviations = vault.abbreviations().map_err(|e| e.to_string())?;
    let kind = detect(value);
    let suggestions = parent_suggestions(&vault.keys(), typed_key(input));

    let mut check = SaveCheck {
        key: None,
        error: None,
        kind: kind.filter_name(),
        secret: kind.is_secret_by_default(),
        expiry: None,
        expiry_date: None,
        existing: None,
        suggestions,
    };
    if input.trim().is_empty() {
        return Ok(check);
    }
    match parse_save_input(input) {
        Ok(request) => {
            check.secret = request.is_secret(kind, &abbreviations);
            check.expiry = request.expiry.map(describe_expiry);
            check.expiry_date = match request.expiry {
                Some(Expiry::On(date)) => {
                    Some([date.year, u16::from(date.month), u16::from(date.day)])
                }
                _ => None,
            };
            check.existing = vault.get(&request.key).map(|entry| ExistingItem {
                key: entry.key.to_string(),
                preview: (!entry.secret).then(|| preview(&entry.value)),
            });
            check.key = Some(request.key.to_string());
        }
        Err(error) => check.error = Some(error.to_string()),
    }
    Ok(check)
}

/// Result of a save, for the status line.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOutcome {
    key: String,
    /// What happened to the clipboard copy, when the value came from it.
    clipboard_note: Option<String>,
}

/// Saves `value` under the key and modifiers in `input`. `overwrite` must be
/// set to replace an existing item (its aliases and note are kept).
/// `from_clipboard` clears the clipboard after saving. Async: encrypting the vault takes about half a second. The
/// frontend closes the popup after showing the outcome.
#[tauri::command]
pub async fn save_item(
    state: State<'_, AppState>,
    input: String,
    value: String,
    overwrite: bool,
    from_clipboard: bool,
    utc_offset_seconds: i32,
) -> Result<SaveOutcome, String> {
    let value = Zeroizing::new(value);
    if value.trim().is_empty() {
        return Err(String::from("the value is empty"));
    }
    let request = parse_save_input(&input).map_err(|e| e.to_string())?;
    {
        let mut guard = state.vault()?;
        let vault = guard.as_mut().ok_or("the vault is locked")?;
        let abbreviations = vault.abbreviations().map_err(|e| e.to_string())?;
        let kind = detect(&value);
        let mut entry = Entry::new(
            request.key.clone(),
            &value,
            kind,
            request.is_secret(kind, &abbreviations),
        );
        entry.expires_at = request
            .expiry
            .map(|expiry| expiry.resolve(SystemTime::now(), utc_offset_seconds));

        match vault.get(&request.key) {
            Some(_) if !overwrite => {
                return Err(format!("{} already exists", request.key));
            }
            Some(old) => {
                entry.aliases.clone_from(&old.aliases);
                entry.note.clone_from(&old.note);
                vault.update(&entry).map_err(|e| e.to_string())?;
            }
            None => vault.insert(&entry).map_err(|e| e.to_string())?,
        }
        vault.save().map_err(|e| e.to_string())?;
    }

    let clipboard_note =
        (from_clipboard && clipboard::forget(&value)).then(|| String::from("clipboard cleared"));
    Ok(SaveOutcome {
        key: request.key.to_string(),
        clipboard_note,
    })
}

/// The key part of save box input: without `*`/`!` and anything from `@`.
fn typed_key(input: &str) -> &str {
    let before_expiry = input.split('@').next().unwrap_or_default();
    before_expiry.trim().trim_matches(['*', '!']).trim()
}

/// Parent keys (`stripe.`, `stripe.test.`) of existing items that start with
/// `typed` and are longer than it, shortest first.
fn parent_suggestions(keys: &[Key], typed: &str) -> Vec<String> {
    if typed.is_empty() {
        return Vec::new();
    }
    let mut parents: Vec<String> = Vec::new();
    for key in keys {
        let segments = key.segments();
        for depth in 1..segments.len() {
            let parent = format!("{}.", segments[..depth].join("."));
            let continues = parent.len() > typed.len()
                && parent
                    .get(..typed.len())
                    .is_some_and(|start| start.eq_ignore_ascii_case(typed));
            if continues && !parents.iter().any(|p| p.eq_ignore_ascii_case(&parent)) {
                parents.push(parent);
            }
        }
    }
    parents.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
    parents.truncate(MAX_SUGGESTIONS);
    parents
}

fn describe_expiry(expiry: Expiry) -> String {
    match expiry {
        Expiry::After(duration) => format!("in {}", describe_duration(duration)),
        Expiry::On(date) => format!("end of {:04}-{:02}-{:02}", date.year, date.month, date.day),
    }
}

/// `7200 s` -> `2h`: the largest unit that divides the duration exactly,
/// matching how `@` durations are typed.
fn describe_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    for (unit, size) in [("w", 604_800), ("d", 86_400), ("h", 3_600), ("m", 60)] {
        if seconds >= size && seconds.is_multiple_of(size) {
            return format!("{}{unit}", seconds / size);
        }
    }
    format!("{seconds}s")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_keeps_short_single_lines() {
        assert_eq!(preview("203.0.113.10:5432"), "203.0.113.10:5432");
    }

    #[test]
    fn preview_cuts_extra_lines_and_long_text() {
        assert_eq!(
            preview(
                "DB_HOST=192.0.2.1
DB_PORT=5432"
            ),
            "DB_HOST=192.0.2.1…"
        );
        let long = "x".repeat(PREVIEW_CHARS + 10);
        let shown = preview(&long);
        assert_eq!(shown.chars().count(), PREVIEW_CHARS + 1);
        assert!(shown.ends_with('…'));
    }

    fn keys(list: &[&str]) -> Vec<Key> {
        list.iter().map(|k| Key::parse(k).unwrap()).collect()
    }

    #[test]
    fn typed_key_drops_modifiers() {
        assert_eq!(typed_key("*acme.staging.token @2h"), "acme.staging.token");
        assert_eq!(typed_key(" stripe.te"), "stripe.te");
    }

    #[test]
    fn suggestions_are_parents_that_continue_the_input() {
        let existing = keys(&[
            "stripe.test.secret_key",
            "stripe.live.secret_key",
            "github.work.token",
        ]);
        assert_eq!(
            parent_suggestions(&existing, "str"),
            ["stripe.", "stripe.live.", "stripe.test."]
        );
        assert_eq!(parent_suggestions(&existing, "Stripe.T"), ["stripe.test."]);
        assert!(parent_suggestions(&existing, "stripe.test.").is_empty());
        assert!(parent_suggestions(&existing, "").is_empty());
    }

    #[test]
    fn durations_use_the_largest_exact_unit() {
        assert_eq!(describe_duration(Duration::from_secs(7_200)), "2h");
        assert_eq!(describe_duration(Duration::from_secs(1_209_600)), "2w");
        assert_eq!(describe_duration(Duration::from_secs(5_400)), "90m");
    }
}
