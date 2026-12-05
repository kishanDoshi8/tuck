//! App settings that are needed before the vault is unlocked (docs/SPEC.md,
//! "Where settings live"): vault location, hotkeys and unlock preset. Everything about the
//! data itself is stored inside the vault instead.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::lock::Preset;

const FILE_NAME: &str = "config.json";

/// Prototype default; the final defaults are still an open question in the
/// spec. Ctrl+Alt+Space was tried first and is often taken (it was on the
/// maintainer's machine).
const DEFAULT_HOTKEY: &str = "Ctrl+Alt+K";
/// Three keys like the find hotkey, next to K on the home row. Letters that
/// AltGr (Ctrl+Alt) turns into characters on common layouts, such as S, L,
/// E, Q and Z, are avoided.
const DEFAULT_SAVE_HOTKEY: &str = "Ctrl+Alt+J";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub vault_path: PathBuf,
    /// Opens the popup to find an item.
    pub hotkey: String,
    /// Opens the popup to save the clipboard.
    pub save_hotkey: String,
    /// When the vault locks again (docs/decisions/0002-unlock-policy.md).
    pub unlock_preset: Preset,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            vault_path: PathBuf::from("vault.kdbx"),
            hotkey: DEFAULT_HOTKEY.to_string(),
            save_hotkey: DEFAULT_SAVE_HOTKEY.to_string(),
            unlock_preset: Preset::default(),
        }
    }
}

impl Config {
    /// Reads `config.json` from `config_dir`, or writes one with defaults
    /// (vault in `data_dir`) so the user has a file to edit.
    pub fn load_or_create(config_dir: &Path, data_dir: &Path) -> Result<Self> {
        let path = config_dir.join(FILE_NAME);
        if path.exists() {
            let text = fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            return serde_json::from_str(&text)
                .with_context(|| format!("invalid settings in {}", path.display()));
        }

        let config = Self {
            vault_path: data_dir.join("vault.kdbx"),
            ..Self::default()
        };
        fs::create_dir_all(config_dir)?;
        fs::write(&path, serde_json::to_string_pretty(&config)?)
            .with_context(|| format!("cannot write {}", path.display()))?;
        Ok(config)
    }
}
