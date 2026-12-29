//! App settings that are needed before the vault is unlocked (docs/SPEC.md,
//! "Where settings live"): vault location, notes folder, hotkeys, unlock
//! preset, theme, key tips and start with Windows. Everything about the
//! data itself is stored inside the vault instead.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::lock::Preset;

const FILE_NAME: &str = "config.json";

/// The vault's file name in the default vault folder.
const DEFAULT_VAULT_NAME: &str = "vault.kdbx";

/// Ctrl+Alt+Space was tried first and is often taken (it was on the
/// maintainer's machine). See docs/SPEC.md, "Default hotkeys".
const DEFAULT_HOTKEY: &str = "Ctrl+Alt+K";
/// Three keys like the find hotkey, next to K on the home row. Letters that
/// AltGr (Ctrl+Alt) turns into characters on common layouts, such as S, L,
/// E, Q and Z, are avoided.
const DEFAULT_SAVE_HOTKEY: &str = "Ctrl+Alt+J";
/// N for notes. AltGr+N types a letter on some layouts (ń in Polish); they
/// pick another one in Settings (docs/SPEC.md, "Default hotkeys").
const DEFAULT_NOTES_HOTKEY: &str = "Ctrl+Alt+N";

/// The notes folder in the default vault folder (Documents\tuck).
const DEFAULT_NOTES_FOLDER: &str = "notes";

/// The colors of every window (docs/SPEC.md, "Management window").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Light or dark, as Windows is set, and changing with it.
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    /// The theme for `AppHandle::set_theme`, where `None` follows Windows.
    /// The frontend's `prefers-color-scheme` follows it, and so do the title
    /// bars and windows opened later.
    pub fn for_windows(self) -> Option<tauri::Theme> {
        match self {
            Self::System => None,
            Self::Light => Some(tauri::Theme::Light),
            Self::Dark => Some(tauri::Theme::Dark),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub vault_path: PathBuf,
    /// Opens the popup to find an item.
    pub hotkey: String,
    /// Opens the popup to save the selected text or the clipboard.
    pub save_hotkey: String,
    /// Opens the popup on notes.
    pub notes_hotkey: String,
    /// Where notes are kept, as plain files (docs/decisions/0005-plaintext-notes.md).
    pub notes_path: PathBuf,
    /// When the vault locks again (docs/decisions/0002-unlock-policy.md).
    pub unlock_preset: Preset,
    /// Shows the key tips box in the save popup.
    pub show_key_tips: bool,
    /// The save hotkey takes the text selected in the app the user is in,
    /// before the clipboard (docs/decisions/0008-save-from-selection.md).
    pub read_selection: bool,
    /// Formats Markdown in notes as it is typed (headings, lists,
    /// checkboxes); off shows the plain text.
    pub notes_formatting: bool,
    /// Starts tuck when the user signs in to Windows, once a vault exists.
    pub start_with_windows: bool,
    /// Enter in Search pastes into the window the popup came from and
    /// Shift+Enter copies, instead of the other way round.
    pub enter_pastes: bool,
    /// Light, dark or the same as Windows.
    pub theme: Theme,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            // Empty until `resolve_paths`: the default folder is only
            // known at runtime.
            vault_path: PathBuf::new(),
            hotkey: DEFAULT_HOTKEY.to_string(),
            save_hotkey: DEFAULT_SAVE_HOTKEY.to_string(),
            notes_hotkey: DEFAULT_NOTES_HOTKEY.to_string(),
            // Empty until `resolve_paths`, like the vault path.
            notes_path: PathBuf::new(),
            unlock_preset: Preset::default(),
            show_key_tips: true,
            read_selection: true,
            notes_formatting: true,
            start_with_windows: true,
            enter_pastes: false,
            theme: Theme::default(),
        }
    }
}

impl Config {
    /// Reads `config.json` from `config_dir`, or writes one with defaults
    /// (vault in `vault_dir`) so the user has a file to edit. Settings missing
    /// from an existing file, such as ones added in a newer version, are
    /// written into it with their defaults so the user can see them.
    ///
    /// # Errors
    /// When the file cannot be read, written or parsed (a mistake made by
    /// hand); the app then starts with the defaults and says so.
    pub fn load_or_create(config_dir: &Path, vault_dir: &Path) -> Result<Self> {
        let path = file_path(config_dir);
        if path.exists() {
            let text = fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            let mut config: Self = serde_json::from_str(&text)
                .with_context(|| format!("invalid settings in {}", path.display()))?;
            config.resolve_paths(vault_dir);
            if let Some(completed) = add_missing_settings(&text, &config)? {
                fs::write(&path, completed)
                    .with_context(|| format!("cannot write {}", path.display()))?;
            }
            return Ok(config);
        }

        let config = Self::defaults(vault_dir);
        fs::create_dir_all(config_dir)?;
        fs::write(&path, serde_json::to_string_pretty(&config)?)
            .with_context(|| format!("cannot write {}", path.display()))?;
        Ok(config)
    }
}

impl Config {
    /// The default settings, with the vault in `vault_dir`.
    pub fn defaults(vault_dir: &Path) -> Self {
        let mut config = Self::default();
        config.resolve_paths(vault_dir);
        config
    }

    /// A missing or relative `vault_path` (a hand-edited config.json) would
    /// otherwise be read relative to whatever folder tuck was started from,
    /// which differs between a shortcut, sign-in and a terminal. It is taken
    /// relative to the default vault folder instead.
    /// The same goes for `notes_path`.
    fn resolve_paths(&mut self, vault_dir: &Path) {
        resolve(&mut self.vault_path, vault_dir, DEFAULT_VAULT_NAME);
        resolve(&mut self.notes_path, vault_dir, DEFAULT_NOTES_FOLDER);
    }
}

/// `path` made absolute against `dir`, or `dir/default` when it is empty.
fn resolve(path: &mut PathBuf, dir: &Path, default: &str) {
    if path.as_os_str().is_empty() {
        *path = dir.join(default);
    } else if path.is_relative() {
        *path = dir.join(&*path);
    }
}

/// Where `config.json` lives in `config_dir`.
pub fn file_path(config_dir: &Path) -> PathBuf {
    config_dir.join(FILE_NAME)
}

/// Changes one setting in the file at `path`, keeping everything else in it
/// as it is.
///
/// # Errors
/// When the file cannot be read, parsed or written.
pub fn set_setting(path: &Path, name: &str, value: serde_json::Value) -> Result<()> {
    let text =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut file: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&text)
        .with_context(|| format!("invalid settings in {}", path.display()))?;
    file.insert(name.to_string(), value);
    fs::write(path, serde_json::to_string_pretty(&file)?)
        .with_context(|| format!("cannot write {}", path.display()))
}

/// The file's text with every setting of `config` it lacks added, or `None`
/// if nothing is missing. Settings already in the file, including unknown
/// ones, are kept as they are.
fn add_missing_settings(text: &str, config: &Config) -> Result<Option<String>> {
    let mut file: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text)?;
    let serde_json::Value::Object(all) = serde_json::to_value(config)? else {
        return Ok(None);
    };
    let mut added = false;
    for (name, value) in all {
        if !file.contains_key(&name) {
            file.insert(name, value);
            added = true;
        }
    }
    Ok(added
        .then(|| serde_json::to_string_pretty(&file))
        .transpose()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_settings_are_added_with_defaults() {
        let text = r#"{ "hotkey": "Ctrl+Alt+K", "unknown": 1 }"#;
        let config: Config = serde_json::from_str(text).unwrap();
        let completed = add_missing_settings(text, &config).unwrap().unwrap();
        let file: serde_json::Value = serde_json::from_str(&completed).unwrap();
        assert_eq!(file["save_hotkey"], DEFAULT_SAVE_HOTKEY);
        assert_eq!(file["notes_hotkey"], DEFAULT_NOTES_HOTKEY);
        assert_eq!(file["unlock_preset"], "balanced");
        assert_eq!(file["unknown"], 1);
    }

    #[test]
    fn the_theme_follows_windows_unless_chosen() {
        let theme = |text: &str| serde_json::from_str::<Config>(text).unwrap().theme;
        assert_eq!(theme("{}").for_windows(), None);
        assert_eq!(theme(r#"{ "theme": "system" }"#).for_windows(), None);
        assert_eq!(
            theme(r#"{ "theme": "light" }"#).for_windows(),
            Some(tauri::Theme::Light)
        );
        assert_eq!(
            theme(r#"{ "theme": "dark" }"#).for_windows(),
            Some(tauri::Theme::Dark)
        );
    }

    #[test]
    fn missing_or_relative_vault_paths_use_the_vault_folder() {
        let dir = std::env::temp_dir().join("tuck-config-vault-folder");
        let mut config: Config = serde_json::from_str("{}").unwrap();
        config.resolve_paths(&dir);
        assert_eq!(config.vault_path, dir.join(DEFAULT_VAULT_NAME));
        assert_eq!(config.notes_path, dir.join(DEFAULT_NOTES_FOLDER));

        let mut config: Config = serde_json::from_str(r#"{ "vault_path": "work.kdbx" }"#).unwrap();
        config.resolve_paths(&dir);
        assert_eq!(config.vault_path, dir.join("work.kdbx"));

        let absolute = dir.join("elsewhere").join(DEFAULT_VAULT_NAME);
        let mut config = Config {
            vault_path: absolute.clone(),
            ..Config::default()
        };
        config.resolve_paths(&dir);
        assert_eq!(config.vault_path, absolute);
    }

    #[test]
    fn a_complete_file_is_left_alone() {
        let text = serde_json::to_string(&Config::default()).unwrap();
        assert!(
            add_missing_settings(&text, &Config::default())
                .unwrap()
                .is_none()
        );
    }
}
