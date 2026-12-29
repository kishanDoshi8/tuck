//! The encrypted vault (docs/SPEC.md, "Data model" and "Security model").
//!
//! One KeePass KDBX 4 file, read and written with the `keepass` crate; no
//! custom crypto (docs/decisions/0001-use-kdbx.md). New vaults use Argon2id
//! and ChaCha20.
//!
//! - Items live in a group named [`GROUP_NAME`] at the top of the file. Each is
//!   one KDBX entry: title = key, password = value (protected), Notes = comment,
//!   type, secret flag and aliases in custom fields, expiry in the native
//!   expiry field, last use in the native access time and usage count.
//! - Entries outside that group, and titles that are not valid keys, are left
//!   alone and survive a save, so the file can be shared with KeePassXC.
//! - Settings that belong to the data (the abbreviation table) and the search
//!   history (picks, docs/decisions/0009) are stored in the file's custom
//!   data, encrypted with everything else.
//! - [`Vault::save`] writes a temp file and renames it over the vault, keeps
//!   [`BACKUP_COUNT`] rolling backups, and refuses to overwrite a file that
//!   changed on disk since it was opened.
//!
//! This is the only module in `tuck-core` that touches the filesystem.

use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use keepass::config::{DatabaseConfig, KdfConfig, OuterCipherConfig};
use keepass::db::merge::MergeError;
use keepass::db::{
    CustomDataItem, CustomDataValue, DatabaseOpenError, DatabaseSaveError, EntryId, GroupId,
    History, Times, fields,
};
use keepass::error::DatabaseKeyError;
use keepass::{Database, DatabaseKey, DatabaseVersion};
use zeroize::Zeroizing;

use crate::abbrev::{AbbreviationSettings, Abbreviations};
use crate::detect::{ValueKind, detect};
use crate::key::Key;
use crate::parse::LATEST_TIME_SECONDS;
use crate::picks::Picks;
use crate::tables;

mod merge;

pub use merge::Merged;

/// Name of the KDBX group that holds tuck's items.
pub const GROUP_NAME: &str = "tuck";

/// How many old versions of the vault file [`Vault::save`] keeps next to it.
pub const BACKUP_COUNT: usize = 5;

const FIELD_TYPE: &str = "tuck.type";
const FIELD_SECRET: &str = "tuck.secret";
const FIELD_ALIASES: &str = "tuck.aliases";
const SETTING_ABBREVIATIONS: &str = "tuck.abbreviations";
const SETTING_PICKS: &str = "tuck.picks";
const SETTING_CLIPBOARD_CLEAR: &str = "tuck.clipboard_clear_seconds";
const SETTING_DELETE_EXPIRED: &str = "tuck.delete_expired_after_days";

/// Stored when automatic deletion is off. A missing value would mean "never
/// set", and merging would bring back the days from the other PC. Versions
/// that removed the value instead also read this as off.
const DELETE_EXPIRED_OFF: &str = "off";

const DAY_SECONDS: u64 = 24 * 60 * 60;

/// Argon2id cost for new vaults.
#[derive(Debug, Clone, Copy)]
struct KdfParams {
    iterations: u64,
    /// In bytes, as KDBX stores it.
    memory: u64,
    parallelism: u32,
}

/// Earlier versions kept per item when the file sets no limit: KeePass's
/// default.
const DEFAULT_HISTORY_ITEMS: isize = 10;

/// Close to KeePassXC's defaults for new databases: 64 MiB makes each
/// password guess expensive on GPUs while unlocking stays under a second on a
/// typical laptop.
const KDF_DEFAULT: KdfParams = KdfParams {
    iterations: 10,
    memory: 64 * 1024 * 1024,
    parallelism: 2,
};

/// Errors from opening, changing or saving a vault. Messages may contain keys
/// and paths, never values or passwords.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The master password does not open this file (or its header was altered).
    #[error("wrong master password, or the vault file was modified")]
    WrongPassword,
    /// [`Vault::create`] would overwrite an existing file.
    #[error("a file already exists at {}", .0.display())]
    AlreadyExists(PathBuf),
    /// The file was changed (or deleted) by something else since it was
    /// opened or last saved; saving would lose those changes.
    #[error(
        "the vault file changed on disk since it was opened, so this change was not saved; lock and unlock to load the file, then make the change again"
    )]
    ChangedOnDisk,
    /// An item with this key exists already (keys are unique ignoring case).
    #[error("an item with the key {0} already exists")]
    Duplicate(String),
    /// No item with this key.
    #[error("no item has the key {0}")]
    NotFound(String),
    /// [`Vault::undo_delete`] with no delete to undo: none since the vault
    /// was opened, or something was saved after it.
    #[error("there is no delete to undo")]
    NothingToUndo,
    /// The in-memory database lost a group or entry it just had. A bug.
    #[error("vault structure is inconsistent")]
    Inconsistent,
    /// The file is a KeePass database in a format tuck cannot save
    /// (KDBX 3.1 or older). KeePassXC or KeePass can convert it to KDBX 4.
    #[error(
        "this vault uses an older KeePass format (KDBX 3); open it in KeePassXC and save it as KDBX 4 to use it with tuck"
    )]
    UnsupportedFormat,
    /// The file is not a readable KDBX database.
    #[error("cannot read vault: {0}")]
    Open(#[source] DatabaseOpenError),
    /// Encrypting or serializing the database failed.
    #[error("cannot write vault: {0}")]
    Save(#[from] DatabaseSaveError),
    /// The file on disk is not a version of the open vault (another root
    /// group), so there is nothing to merge.
    #[error("the file on disk is a different vault")]
    DifferentVault,
    /// Merging failed. The message holds only IDs and times.
    #[error("cannot merge the vault with the file on disk: {0}")]
    Merge(#[from] MergeError),
    /// Settings stored in the vault are not valid JSON for their type. The
    /// parser's message is left out: it quotes the stored text, which is made
    /// of key names, and errors may be logged.
    #[error("invalid settings in vault")]
    Settings(#[from] serde_json::Error),
    /// Reading, writing or renaming a file failed.
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl From<DatabaseOpenError> for StoreError {
    fn from(error: DatabaseOpenError) -> Self {
        match error {
            DatabaseOpenError::Key(DatabaseKeyError::IncorrectKey) => Self::WrongPassword,
            other => Self::Open(other),
        }
    }
}

/// One saved item: exactly one value under one dotted key.
///
/// `Debug` is written by hand instead of derived so that `{:?}` can never
/// print the value: a derived `Debug` would leak secrets into logs and panic
/// messages.
#[derive(Clone)]
pub struct Entry {
    /// Unique, ignoring case.
    pub key: Key,
    /// Stored exactly as saved. Wiped from memory when dropped.
    pub value: Zeroizing<String>,
    /// Detected type, or the user's override.
    pub kind: ValueKind,
    /// Masked in the UI.
    pub secret: bool,
    /// Past this time the item is expired (dimmed), never deleted automatically.
    pub expires_at: Option<SystemTime>,
    /// Extra names search should match, e.g. `db`, `pg`.
    pub aliases: Vec<String>,
    /// Free text, searchable.
    pub comment: Option<String>,
    /// When the item was first saved.
    pub created_at: SystemTime,
    /// When the item was last changed.
    pub updated_at: SystemTime,
    /// When the value was last copied or typed; `None` if never.
    pub last_used_at: Option<SystemTime>,
    /// How many times the value was copied or typed.
    pub use_count: u32,
    /// The KDBX entry UUID, which survives renames: set when read from the
    /// vault, `None` for an item not saved yet. Ignored when writing.
    pub id: Option<String>,
}

impl Entry {
    /// A new item with no expiry, aliases or comment, created now.
    pub fn new(key: Key, value: &str, kind: ValueKind, secret: bool) -> Self {
        let now = now();
        Self {
            key,
            value: Zeroizing::new(value.to_string()),
            kind,
            secret,
            expires_at: None,
            aliases: Vec::new(),
            comment: None,
            created_at: now,
            updated_at: now,
            last_used_at: None,
            use_count: 0,
            id: None,
        }
    }

    /// Whether the item's expiry has passed at `now`. Expired items are kept
    /// and shown dimmed, never deleted (docs/SPEC.md, "Saving", Expiry behavior).
    pub fn is_expired(&self, now: SystemTime) -> bool {
        self.expires_at.is_some_and(|at| at <= now)
    }
}

impl fmt::Debug for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Entry")
            .field("key", &self.key)
            .field("value", &"<redacted>")
            .field("kind", &self.kind)
            .field("secret", &self.secret)
            .field("expires_at", &self.expires_at)
            .field("aliases", &self.aliases)
            .field("comment", &self.comment)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .field("last_used_at", &self.last_used_at)
            .finish()
    }
}

/// An open, decrypted vault. Changes stay in memory until [`Vault::save`].
pub struct Vault {
    path: PathBuf,
    db: Database,
    /// Kept so `save` can re-encrypt without asking again. Wiped on drop by
    /// `DatabaseKey` itself.
    key: DatabaseKey,
    /// Hash of the file bytes as last read or written (`None`: no file yet),
    /// used to notice edits by other programs. Not a security check.
    file_fingerprint: Option<u64>,
    /// Uses recorded by [`Vault::mark_used`] that are not in the file yet.
    unsaved_usage: bool,
    /// What the last [`Vault::delete_and_save`] or
    /// [`Vault::delete_expired_and_save`] deleted, kept until the next save.
    undo: Option<UndoDelete>,
}

/// What [`Vault::undo_delete`] puts back. Lives only in memory, like the open
/// vault, and goes with it.
struct UndoDelete {
    /// In the order they were deleted, with the IDs of their entries.
    keys: Vec<Key>,
    ids: Vec<EntryId>,
    expired: bool,
    /// A version of the vault with only the deleted items (see
    /// [`merge::only_items`]). A database, not copies of the entries, because
    /// their attachments and custom icons are stored beside them.
    db: Database,
}

/// The items [`Vault::undo_delete`] would bring back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Undoable<'a> {
    /// In the order they were deleted; never empty.
    pub keys: &'a [Key],
    /// Deleted automatically because they had expired, rather than by hand.
    pub expired: bool,
}

impl fmt::Debug for Vault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Vault")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl Vault {
    /// Creates a new, empty vault file at `path`, encrypted with
    /// `master_password`.
    ///
    /// # Errors
    ///
    /// [`StoreError::AlreadyExists`] if `path` exists; I/O or encryption
    /// errors while writing.
    pub fn create(path: &Path, master_password: &str) -> Result<Self, StoreError> {
        Self::create_with(path, master_password, KDF_DEFAULT)
    }

    fn create_with(path: &Path, master_password: &str, kdf: KdfParams) -> Result<Self, StoreError> {
        if path.exists() {
            return Err(StoreError::AlreadyExists(path.to_path_buf()));
        }
        let mut db = Database::with_config(new_vault_config(kdf));
        db.root_mut().name = String::from("Root");
        db.root_mut().add_group().name = String::from(GROUP_NAME);

        let mut vault = Self {
            path: path.to_path_buf(),
            db,
            key: DatabaseKey::new().with_password(master_password),
            file_fingerprint: None,
            unsaved_usage: false,
            undo: None,
        };
        vault.save()?;
        Ok(vault)
    }

    /// Opens and decrypts the vault file at `path`.
    ///
    /// # Errors
    ///
    /// [`StoreError::WrongPassword`] if the password does not match;
    /// [`StoreError::UnsupportedFormat`] for KDBX 3.1 and older, which tuck
    /// could read but not save; [`StoreError::Open`] if the file is not a
    /// KDBX database; I/O errors.
    pub fn open(path: &Path, master_password: &str) -> Result<Self, StoreError> {
        let bytes = fs::read(path)?;
        let key = DatabaseKey::new().with_password(master_password);
        let db = parse_database(&bytes, &key)?;
        Ok(Self {
            path: path.to_path_buf(),
            db,
            key,
            file_fingerprint: Some(fingerprint(&bytes)),
            unsaved_usage: false,
            undo: None,
        })
    }

    /// Keys of all items, in file order. Entries whose title is not a valid
    /// key, or repeats an earlier key in another case (both possible in a
    /// file edited in KeePassXC), are skipped: every lookup finds the first
    /// one, so the others could never be opened or changed.
    pub fn keys(&self) -> Vec<Key> {
        let Some(group) = self.group_id().and_then(|id| self.db.group(id)) else {
            return Vec::new();
        };
        let mut keys: Vec<Key> = Vec::new();
        for entry in group.entries() {
            if let Some(key) = entry.get_title().and_then(|title| Key::parse(title).ok())
                && !keys.iter().any(|seen| seen.same_as(&key))
            {
                keys.push(key);
            }
        }
        keys
    }

    /// All items, with values, skipping the same entries as [`Vault::keys`].
    /// Prefer [`Vault::keys`] and [`Vault::get`] when values are not needed,
    /// so fewer secrets are copied around.
    pub fn entries(&self) -> Vec<Entry> {
        let Some(group) = self.group_id().and_then(|id| self.db.group(id)) else {
            return Vec::new();
        };
        let mut entries: Vec<Entry> = Vec::new();
        // Runs on every keystroke in search: a set, not a scan of the list so
        // far. Keys are ASCII and compared ignoring case (see Key::same_as).
        let mut seen = HashSet::new();
        for found in group.entries() {
            if let Some(entry) = read_entry(&found)
                && seen.insert(entry.key.to_string().to_ascii_lowercase())
            {
                entries.push(entry);
            }
        }
        entries
    }

    /// The item saved under `key` (ignoring case), if any.
    pub fn get(&self, key: &Key) -> Option<Entry> {
        let id = self.find(key)?;
        let found = self.db.entry(id)?;
        read_entry(&found)
    }

    /// Adds a new item.
    ///
    /// # Errors
    ///
    /// [`StoreError::Duplicate`] if an item with the same key (ignoring case)
    /// exists.
    pub fn insert(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.find(&entry.key).is_some() {
            return Err(StoreError::Duplicate(entry.key.to_string()));
        }
        let group_id = self.group_id_or_create();
        let mut group = self
            .db
            .group_mut(group_id)
            .ok_or(StoreError::Inconsistent)?;
        let mut target = group.add_entry();
        write_entry(&mut target, entry);
        Ok(())
    }

    /// Replaces the item with the same key (ignoring case; the stored key
    /// takes `entry.key`'s spelling). Keeps the original creation time and
    /// sets the modification time to now. The previous version goes into the
    /// entry's KDBX history, as in KeePass apps.
    ///
    /// # Errors
    ///
    /// [`StoreError::NotFound`] if no item has this key.
    pub fn update(&mut self, entry: &Entry) -> Result<(), StoreError> {
        self.update_renamed(&entry.key, entry)
    }

    /// Like [`Vault::update`], for an edit that may also rename the item: the
    /// item `old` takes `entry`'s key and contents in one step, so the edit
    /// files one version in the history, not one for the rename and one for
    /// the rest. The KDBX entry is changed in place rather than removed and
    /// added again, so it keeps its identity, history and usage count (what
    /// KeePass apps use to merge and sort). A rename that only changes case
    /// is allowed.
    ///
    /// # Errors
    ///
    /// [`StoreError::NotFound`] if no item has the key `old`;
    /// [`StoreError::Duplicate`] if another item already has `entry`'s key.
    pub fn update_renamed(&mut self, old: &Key, entry: &Entry) -> Result<(), StoreError> {
        if !old.same_as(&entry.key) && self.find(&entry.key).is_some() {
            return Err(StoreError::Duplicate(entry.key.to_string()));
        }
        self.keep_history(old)?;
        let mut target = self.entry_mut(old)?;
        let created = target.times.creation;
        write_entry(&mut target, entry);
        target.times.creation = created;
        target.times.last_modification = Some(Times::now());
        Ok(())
    }

    /// Deletes the item. It is recorded as deleted in the file, so a KeePass
    /// merge does not bring it back.
    ///
    /// # Errors
    ///
    /// [`StoreError::NotFound`] if no item has this key.
    pub fn remove(&mut self, key: &Key) -> Result<(), StoreError> {
        let mut target = self.entry_mut(key)?;
        let id = target.id().to_string();
        target.track_changes().remove();
        // A deleted item's picks could only point at nothing. Undo keeps its
        // own copy of them.
        let mut picks = self.picks();
        if !picks.is_empty() {
            picks.forget_item(&id);
            self.store_picks(&picks)?;
        }
        Ok(())
    }

    /// Deletes the item and saves, keeping it so [`Vault::undo_delete`] can
    /// bring it back until the next save.
    ///
    /// # Errors
    ///
    /// As for [`Vault::remove`] and [`Vault::save`]; nothing changes then.
    pub fn delete_and_save(&mut self, key: &Key) -> Result<(), StoreError> {
        self.delete_all_and_save(vec![key.clone()], false)
    }

    fn delete_all_and_save(&mut self, keys: Vec<Key>, expired: bool) -> Result<(), StoreError> {
        let ids = keys
            .iter()
            .map(|key| {
                self.find(key)
                    .ok_or_else(|| StoreError::NotFound(key.to_string()))
            })
            .collect::<Result<Vec<EntryId>, StoreError>>()?;
        let deleted = merge::only_items(&self.db, &ids)?;
        self.change_and_save(|vault| keys.iter().try_for_each(|key| vault.remove(key)))?;
        self.undo = Some(UndoDelete {
            keys,
            ids,
            expired,
            db: deleted,
        });
        Ok(())
    }

    /// The items [`Vault::undo_delete`] would bring back, if any.
    pub fn undoable_delete(&self) -> Option<Undoable<'_>> {
        self.undo.as_ref().map(|undo| Undoable {
            keys: &undo.keys,
            expired: undo.expired,
        })
    }

    /// How many days after its expiry an item is deleted automatically, or
    /// `None` when that is off (the default). One of
    /// [`tables::DELETE_EXPIRED_CHOICES`]; anything else stored (edited by
    /// hand) reads as off, so a bad value never deletes anything.
    pub fn delete_expired_after_days(&self) -> Option<u32> {
        self.setting(SETTING_DELETE_EXPIRED)?
            .parse()
            .ok()
            .filter(|days| tables::DELETE_EXPIRED_CHOICES.contains(days))
    }

    /// Turns automatic deletion of expired items on (`Some(days)`) or off
    /// (saved with the next [`Vault::save`]). Returns `false`, changing
    /// nothing, if `days` is not one of [`tables::DELETE_EXPIRED_CHOICES`].
    pub fn set_delete_expired_after_days(&mut self, days: Option<u32>) -> bool {
        let value = match days {
            None => DELETE_EXPIRED_OFF.to_string(),
            Some(days) if tables::DELETE_EXPIRED_CHOICES.contains(&days) => days.to_string(),
            Some(_) => return false,
        };
        self.store_setting(SETTING_DELETE_EXPIRED, value);
        true
    }

    fn setting(&self, name: &str) -> Option<&str> {
        setting(&self.db, name)
    }

    /// Stores a setting in the vault's custom data. When merging, the later
    /// one wins, so it is dated after the value it replaces: a PC with a fast
    /// clock can have written that one ahead of now.
    fn store_setting(&mut self, name: &str, value: String) {
        let settings = &mut self.db.meta.custom_data;
        let replaced = settings
            .get(name)
            .and_then(|item| item.last_modification_time)
            .map(|time| time + Duration::from_secs(1));
        settings.insert(
            name.to_string(),
            CustomDataItem {
                value: Some(CustomDataValue::String(value)),
                last_modification_time: replaced.max(Some(Times::now())),
            },
        );
    }

    /// When an item that expires at `expires_at` is deleted automatically,
    /// with deletion `days` after expiry.
    pub fn deleted_at(expires_at: SystemTime, days: u32) -> SystemTime {
        expires_at + Duration::from_secs(u64::from(days) * DAY_SECONDS)
    }

    /// The items whose expiry is at least `days` days before `now`: what
    /// automatic deletion with that setting would delete now. For showing
    /// the count before the setting is turned on.
    pub fn expired_for(&self, days: u32, now: SystemTime) -> Vec<Key> {
        self.entries()
            .into_iter()
            .filter(|entry| {
                entry
                    .expires_at
                    .is_some_and(|at| Self::deleted_at(at, days) <= now)
            })
            .map(|entry| entry.key)
            .collect()
    }

    /// Deletes the items [`Vault::expired_for`] finds with the days set in
    /// [`Vault::delete_expired_after_days`], all in one save, and keeps
    /// them so [`Vault::undo_delete`] can bring them back until the next save.
    /// Returns the keys deleted: none when the setting is off or nothing is
    /// due, and then nothing is saved.
    ///
    /// # Errors
    ///
    /// Save errors; nothing changes then.
    pub fn delete_expired_and_save(&mut self, now: SystemTime) -> Result<Vec<Key>, StoreError> {
        let Some(days) = self.delete_expired_after_days() else {
            return Ok(Vec::new());
        };
        let keys = self.expired_for(days, now);
        if keys.is_empty() {
            return Ok(keys);
        }
        self.delete_all_and_save(keys.clone(), true)?;
        Ok(keys)
    }

    /// Undoes the last [`Vault::delete_and_save`] or
    /// [`Vault::delete_expired_and_save`] and saves: the deleted items come
    /// back with their history, attachments and picks, and everything else
    /// stays as it is now. They are dated after the deletion, so merging with
    /// a PC that saw it does not delete them again. Only possible until the
    /// next save. Returns the first item's key, which differs from the one
    /// deleted if another PC's item has taken that since.
    ///
    /// # Errors
    ///
    /// [`StoreError::NothingToUndo`]; merge and save errors, after which the
    /// vault and the undo stay as they were.
    pub fn undo_delete(&mut self) -> Result<Key, StoreError> {
        let undo = self.undo.as_ref().ok_or(StoreError::NothingToUndo)?;
        // Never empty: both deletes make it with at least one item.
        let (Some(key), Some(&id)) = (undo.keys.first(), undo.ids.first()) else {
            return Err(StoreError::NothingToUndo);
        };
        let restored = merge::restore(&self.db, &undo.db)?;
        let key = merge::key_of(&restored, id).unwrap_or_else(|| key.clone());
        let current = std::mem::replace(&mut self.db, restored);
        // A successful save also ends the undo.
        if let Err(error) = self.save() {
            self.db = current;
            return Err(error);
        }
        Ok(key)
    }

    /// Renames every item whose key is `from` or starts with it, replacing
    /// that start with `to` (docs/SPEC.md, "Management window": renaming
    /// `acme` to `acme-corp` renames all its children). Nothing changes if any
    /// new key would collide with an item outside the branch. Returns how many
    /// items were renamed.
    ///
    /// # Errors
    ///
    /// [`StoreError::NotFound`] if no key is within `from`;
    /// [`StoreError::Duplicate`] for the first new key that collides.
    pub fn rename_branch(&mut self, from: &Key, to: &Key) -> Result<usize, StoreError> {
        let Some(group) = self.group_id().and_then(|id| self.db.group(id)) else {
            return Err(StoreError::NotFound(from.to_string()));
        };
        let mut moving: Vec<(EntryId, Key)> = Vec::new();
        let mut staying: Vec<Key> = Vec::new();
        for entry in group.entries() {
            let Some(key) = entry.get_title().and_then(|title| Key::parse(title).ok()) else {
                continue;
            };
            match key.moved(from, to) {
                Some(new_key) => moving.push((entry.id(), new_key)),
                None => staying.push(key),
            }
        }
        if moving.is_empty() {
            return Err(StoreError::NotFound(from.to_string()));
        }
        // Replacing a prefix never maps two keys to one, so only keys outside
        // the branch can collide.
        if let Some((_, taken)) = moving
            .iter()
            .find(|(_, new_key)| staying.iter().any(|key| key.same_as(new_key)))
        {
            return Err(StoreError::Duplicate(taken.to_string()));
        }
        for (id, new_key) in &moving {
            // As for one item: the old key stays in the history.
            self.keep_history_of(*id)?;
            let mut target = self.db.entry_mut(*id).ok_or(StoreError::Inconsistent)?;
            set_title(&mut target, new_key);
        }
        Ok(moving.len())
    }

    /// Records that the item's value was just copied or typed (for ranking).
    /// Only in memory: every save writes it, and [`Vault::has_unsaved_usage`]
    /// says when one is due. Each save runs the key derivation again (about
    /// half a second and 64 MiB), too much for every copy.
    ///
    /// # Errors
    ///
    /// [`StoreError::NotFound`] if no item has this key.
    pub fn mark_used(&mut self, key: &Key) -> Result<(), StoreError> {
        let mut target = self.entry_mut(key)?;
        target.times.last_access = Some(Times::now());
        target.times.usage_count = Some(target.times.usage_count.unwrap_or(0).saturating_add(1));
        self.unsaved_usage = true;
        Ok(())
    }

    /// Whether uses recorded by [`Vault::mark_used`] are not saved yet.
    pub fn has_unsaved_usage(&self) -> bool {
        self.unsaved_usage
    }

    /// The user's changes to the abbreviation table (docs/decisions/0011):
    /// `Ok(None)` if none were ever saved.
    ///
    /// # Errors
    ///
    /// [`StoreError::Settings`] if the stored table cannot be read (written
    /// by a newer version, or edited by hand). Search and save use
    /// [`Vault::abbreviations`], which falls back to the built-in table.
    pub fn abbreviation_settings(&self) -> Result<Option<AbbreviationSettings>, StoreError> {
        match self.setting(SETTING_ABBREVIATIONS) {
            Some(json) => Ok(Some(AbbreviationSettings::from_json(json)?)),
            None => Ok(None),
        }
    }

    /// The abbreviation table in use: the built-in rows with the user's
    /// changes. A stored table that cannot be read is ignored, never an
    /// error: it must not stop search or save (Settings says so instead).
    pub fn abbreviations(&self) -> Abbreviations {
        match self.abbreviation_settings() {
            Ok(Some(settings)) => Abbreviations::from_settings(&settings),
            _ => Abbreviations::default(),
        }
    }

    /// Stores the user's changes to the abbreviation table (saved with the
    /// next [`Vault::save`]). Check them with
    /// [`AbbreviationSettings::problems`] first.
    ///
    /// # Errors
    ///
    /// [`StoreError::Settings`] if the table cannot be serialized.
    pub fn set_abbreviation_settings(
        &mut self,
        settings: &AbbreviationSettings,
    ) -> Result<(), StoreError> {
        self.store_setting(SETTING_ABBREVIATIONS, settings.to_json()?);
        Ok(())
    }

    /// Seconds a copied value stays on the clipboard: one of
    /// [`tables::CLIPBOARD_CLEAR_CHOICES`]. Kept in the vault with the other
    /// settings about the data (docs/SPEC.md, "Where settings live"). The
    /// default when none is stored, or when what is stored is not a choice
    /// (edited by hand), so a bad value can never keep a secret on the
    /// clipboard longer.
    pub fn clipboard_clear_seconds(&self) -> u32 {
        self.setting(SETTING_CLIPBOARD_CLEAR)
            .and_then(|text| text.parse().ok())
            .filter(|seconds| tables::CLIPBOARD_CLEAR_CHOICES.contains(seconds))
            .unwrap_or(tables::DEFAULT_CLIPBOARD_CLEAR)
    }

    /// Sets the clipboard clear time (saved with the next [`Vault::save`]).
    /// Returns `false`, changing nothing, if `seconds` is not one of
    /// [`tables::CLIPBOARD_CLEAR_CHOICES`].
    pub fn set_clipboard_clear_seconds(&mut self, seconds: u32) -> bool {
        if !tables::CLIPBOARD_CLEAR_CHOICES.contains(&seconds) {
            return false;
        }
        self.store_setting(SETTING_CLIPBOARD_CLEAR, seconds.to_string());
        true
    }

    /// The search history (docs/decisions/0009): which items were picked for
    /// which queries. Empty if none is stored, or if what is stored cannot be
    /// read (written by a newer version, or edited by hand): it only reorders
    /// results, so losing it must never stop search from working.
    pub fn picks(&self) -> Picks {
        read_picks(&self.db)
    }

    /// Records that the item under `key` was picked from the results for
    /// `terms`. Only in memory, like [`Vault::mark_used`], which is called
    /// with it: the next usage save writes both.
    ///
    /// # Errors
    ///
    /// [`StoreError::NotFound`] if no item has this key.
    pub fn record_pick(&mut self, terms: &[String], key: &Key) -> Result<(), StoreError> {
        let id = self
            .find(key)
            .ok_or_else(|| StoreError::NotFound(key.to_string()))?
            .to_string();
        let mut picks = self.picks();
        picks.record(terms, &id, SystemTime::now());
        self.store_picks(&picks)?;
        self.unsaved_usage = true;
        Ok(())
    }

    /// Drops the whole search history (Settings, "Forget search history") and
    /// stores when, also if there is none here: another PC can have some.
    /// Saved with the next save.
    ///
    /// # Errors
    ///
    /// Never in practice: [`StoreError::Settings`] if it cannot be serialized.
    pub fn forget_picks(&mut self) -> Result<(), StoreError> {
        let mut picks = self.picks();
        picks.forget_all(SystemTime::now());
        self.store_picks(&picks)?;
        self.unsaved_usage = true;
        Ok(())
    }

    fn store_picks(&mut self, picks: &Picks) -> Result<(), StoreError> {
        self.store_setting(SETTING_PICKS, picks.to_json()?);
        Ok(())
    }

    /// Encrypts the vault and writes it to disk atomically: the new file is
    /// written next to the vault and renamed over it, after the previous
    /// version is copied to `<name>.backup-1.<ext>` (older backups shift up to
    /// [`BACKUP_COUNT`]).
    ///
    /// # Errors
    ///
    /// [`StoreError::ChangedOnDisk`] if another program changed or deleted the
    /// file since it was opened or last saved; I/O or encryption errors. On
    /// error the existing vault file is unchanged.
    pub fn save(&mut self) -> Result<(), StoreError> {
        self.write(true)
    }

    /// Makes `change` and saves it, or nothing at all: if `change` or the
    /// save fails, the vault in memory is put back as it was, so it keeps
    /// matching the file. Without this, an item deleted while the file was
    /// locked by sync would look deleted until the next unlock, and be
    /// deleted for real by the next successful save.
    ///
    /// # Errors
    ///
    /// The error of `change`, or of [`Vault::save`].
    pub fn change_and_save<T, E>(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E>
    where
        E: From<StoreError>,
    {
        let before = self.db.clone();
        let result = change(self).and_then(|value| {
            self.save()?;
            Ok(value)
        });
        if result.is_err() {
            self.db = before;
        }
        result
    }

    /// Changes the master password. `current` must open the vault file as
    /// it is on disk, so a vault left unlocked cannot be taken over. The
    /// vault is saved under `new`, with the file's key derivation settings.
    ///
    /// The rolling backups are encrypted with the old password, often the
    /// reason for changing it, so they are deleted and replaced by one backup
    /// of the new file. Returns the old backups that could not be deleted
    /// (normally none), so the user can delete them by hand.
    ///
    /// # Errors
    ///
    /// [`StoreError::WrongPassword`] if `current` does not open the file;
    /// [`StoreError::ChangedOnDisk`] if another program changed the file;
    /// I/O and save errors. On any error the password is unchanged.
    pub fn change_password(
        &mut self,
        current: &str,
        new: &str,
    ) -> Result<Vec<PathBuf>, StoreError> {
        self.check_unchanged_on_disk()?;
        let bytes = fs::read(&self.path)?;
        Database::parse(&bytes, DatabaseKey::new().with_password(current))?;

        let old_key = std::mem::replace(&mut self.key, DatabaseKey::new().with_password(new));
        if let Err(error) = self.write(false) {
            self.key = old_key;
            return Err(error);
        }

        let mut left = Vec::new();
        for number in 1..=BACKUP_COUNT {
            let backup = backup_path(&self.path, number);
            if backup.exists() && fs::remove_file(&backup).is_err() {
                left.push(backup);
            }
        }
        // Best effort: without it the next save makes the first backup.
        if left.is_empty() {
            let _ = fs::copy(&self.path, backup_path(&self.path, 1));
        }
        Ok(left)
    }

    /// The vault file this vault reads and writes.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Checks that `path` holds a vault tuck can use, from its header only
    /// (no password needed): for choosing an existing vault file.
    ///
    /// # Errors
    ///
    /// [`StoreError::Open`] if the file is not a KDBX database;
    /// [`StoreError::UnsupportedFormat`] for KDBX 3.1 and older; I/O errors.
    pub fn check_file(path: &Path) -> Result<(), StoreError> {
        // The version is in the first 12 bytes; reading only a little keeps a
        // large file picked by mistake from being read whole.
        let mut header = Vec::new();
        fs::File::open(path)?.take(64).read_to_end(&mut header)?;
        match Database::get_version(&mut header.as_slice())? {
            DatabaseVersion::KDB4(_) => Ok(()),
            DatabaseVersion::KDB3(_) | DatabaseVersion::KDB2(_) | DatabaseVersion::KDB(_) => {
                Err(StoreError::UnsupportedFormat)
            }
        }
    }

    /// Moves the vault file and its rolling backups into `folder`, keeping
    /// their names, and saves there from now on. Every file is copied and
    /// read back before any original is deleted, so a failed move leaves the
    /// vault where it was. Returns the originals that could not be deleted
    /// (a file held by sync or antivirus), for the user to delete.
    ///
    /// # Errors
    ///
    /// [`StoreError::AlreadyExists`] if a file with one of the names is in
    /// `folder` (including the vault's own folder);
    /// [`StoreError::ChangedOnDisk`] if the vault file changed since it was
    /// opened or saved; I/O errors. The originals are untouched on error.
    pub fn move_to(&mut self, folder: &Path) -> Result<Vec<PathBuf>, StoreError> {
        self.check_unchanged_on_disk()?;
        let mut sources = vec![self.path.clone()];
        for number in 1..=BACKUP_COUNT {
            let backup = backup_path(&self.path, number);
            if backup.exists() {
                sources.push(backup);
            }
        }
        let mut moves = Vec::new();
        for source in sources {
            let target = folder.join(source.file_name().unwrap_or_default());
            if target.exists() {
                return Err(StoreError::AlreadyExists(target));
            }
            moves.push((source, target));
        }

        let mut copied: Vec<PathBuf> = Vec::new();
        for (index, (source, target)) in moves.iter().enumerate() {
            match copy_checked(source, target) {
                // Read again here: the check above was a moment ago.
                Ok(bytes) if index == 0 && Some(fingerprint(&bytes)) != self.file_fingerprint => {
                    copied.push(target.clone());
                    remove_all(&copied);
                    return Err(StoreError::ChangedOnDisk);
                }
                Ok(_) => copied.push(target.clone()),
                Err(error) => {
                    remove_all(&copied);
                    return Err(error.into());
                }
            }
        }

        self.path.clone_from(&moves[0].1);
        let mut left = Vec::new();
        for (source, _) in moves {
            if fs::remove_file(&source).is_err() {
                left.push(source);
            }
        }
        Ok(left)
    }

    /// Like [`Vault::save`], but keeps the backups as they are. For changes
    /// that only record use (last used, usage count): copying an item many
    /// times must not push real edits out of the rolling backups.
    ///
    /// # Errors
    ///
    /// As for [`Vault::save`].
    pub fn save_usage(&mut self) -> Result<(), StoreError> {
        self.write(false)
    }

    fn write(&mut self, backup: bool) -> Result<(), StoreError> {
        self.check_unchanged_on_disk()?;

        let mut bytes = Vec::new();
        self.db.save(&mut bytes, self.key.clone())?;

        let temp = temp_path(&self.path);
        let replaced = write_synced(&temp, &bytes).and_then(|()| {
            if backup && self.file_fingerprint.is_some() {
                rotate_backups(&self.path)?;
            }
            fs::rename(&temp, &self.path)
        });
        if let Err(error) = replaced {
            // Also after a failed backup or rename (a file locked by sync
            // or antivirus), so no stray copy of the vault is left behind.
            let _ = fs::remove_file(&temp);
            return Err(error.into());
        }
        self.file_fingerprint = Some(fingerprint(&bytes));
        self.unsaved_usage = false;
        // Undo is for the last change only (docs/SPEC.md, "Management
        // window"). Saving only uses (no backup) is not a change to the user.
        if backup {
            self.undo = None;
        }
        Ok(())
    }

    fn check_unchanged_on_disk(&self) -> Result<(), StoreError> {
        let current = match fs::read(&self.path) {
            Ok(bytes) => Some(fingerprint(&bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        if current == self.file_fingerprint {
            Ok(())
        } else {
            Err(StoreError::ChangedOnDisk)
        }
    }

    fn group_id(&self) -> Option<GroupId> {
        self.db.root().group_by_name(GROUP_NAME).map(|g| g.id())
    }

    /// The group can be missing in a file created by another KeePass app.
    fn group_id_or_create(&mut self) -> GroupId {
        if let Some(id) = self.group_id() {
            return id;
        }
        let mut root = self.db.root_mut();
        let mut group = root.add_group();
        group.name = String::from(GROUP_NAME);
        group.id()
    }

    fn find(&self, key: &Key) -> Option<EntryId> {
        let group = self.db.group(self.group_id()?)?;
        let wanted = key.to_string();
        group
            .entries()
            .find(|e| {
                e.get_title()
                    .is_some_and(|title| title.eq_ignore_ascii_case(&wanted))
            })
            .map(|e| e.id())
    }

    /// Files the item's current state in its KDBX history before a change,
    /// keeping at most the file's history limit (KeePass's "maximum history
    /// items", 10 by default; negative means no limit). Lets a user recover
    /// an overwritten value in KeePassXC.
    fn keep_history(&mut self, key: &Key) -> Result<(), StoreError> {
        let id = self
            .find(key)
            .ok_or_else(|| StoreError::NotFound(key.to_string()))?;
        self.keep_history_of(id)
    }

    /// [`Vault::keep_history`] for the entry `id`.
    fn keep_history_of(&mut self, id: EntryId) -> Result<(), StoreError> {
        keep_history(&mut self.db, id)
    }

    fn entry_mut(&mut self, key: &Key) -> Result<keepass::db::EntryMut<'_>, StoreError> {
        let id = self
            .find(key)
            .ok_or_else(|| StoreError::NotFound(key.to_string()))?;
        self.db.entry_mut(id).ok_or(StoreError::Inconsistent)
    }
}

fn parse_database(bytes: &[u8], key: &DatabaseKey) -> Result<Database, StoreError> {
    // Checked from the header, before the slow key derivation.
    match Database::get_version(&mut &*bytes)? {
        DatabaseVersion::KDB4(_) => Ok(Database::parse(bytes, key.clone())?),
        DatabaseVersion::KDB3(_) | DatabaseVersion::KDB2(_) | DatabaseVersion::KDB(_) => {
            Err(StoreError::UnsupportedFormat)
        }
    }
}

/// The text stored under `name` in the vault's custom data.
fn setting<'a>(db: &'a Database, name: &str) -> Option<&'a str> {
    match db.meta.custom_data.get(name)?.value.as_ref()? {
        CustomDataValue::String(text) => Some(text),
        CustomDataValue::Binary(_) => None,
    }
}

/// See [`Vault::picks`].
fn read_picks(db: &Database) -> Picks {
    setting(db, SETTING_PICKS)
        .and_then(|json| Picks::from_json(json).ok())
        .unwrap_or_default()
}

/// KDBX 4 with Argon2id and ChaCha20. The `keepass` crate defaults to
/// Argon2d and AES; Argon2id also resists side-channel attacks, and ChaCha20
/// is fast without AES hardware support.
fn new_vault_config(kdf: KdfParams) -> DatabaseConfig {
    let mut config = DatabaseConfig::default();
    config.outer_cipher_config = OuterCipherConfig::ChaCha20;
    // The Argon2 version type comes from a crate tuck does not depend on, so
    // it is taken from the default config instead of named here.
    if let KdfConfig::Argon2 { version, .. } = config.kdf_config {
        config.kdf_config = KdfConfig::Argon2id {
            iterations: kdf.iterations,
            memory: kdf.memory,
            parallelism: kdf.parallelism,
            version,
        };
    }
    config
}

/// Files the entry's current state in its history (see [`Vault::keep_history`]).
fn keep_history(db: &mut Database, id: EntryId) -> Result<(), StoreError> {
    db.entry_mut(id)
        .ok_or(StoreError::Inconsistent)?
        .track_changes();
    trim_history(db, id)
}

/// Drops the entry's oldest versions beyond the file's history limit.
fn trim_history(db: &mut Database, id: EntryId) -> Result<(), StoreError> {
    let limit = db.meta.history_max_items.unwrap_or(DEFAULT_HISTORY_ITEMS);
    let Ok(limit) = usize::try_from(limit) else {
        return Ok(());
    };
    if has_attachments(db, id) {
        // Attachment references are tied to history positions inside the
        // keepass crate; leave such entries (added in another app) alone.
        return Ok(());
    }
    let mut target = db.entry_mut(id).ok_or(StoreError::Inconsistent)?;
    if let Some(history) = target.history.as_mut()
        && history.get_entries().len() > limit
    {
        let mut trimmed = History::default();
        // add_entry inserts at the front, so add the kept ones oldest first.
        for version in history.get_entries().iter().take(limit).rev() {
            trimmed.add_entry(version.clone());
        }
        *history = trimmed;
    }
    Ok(())
}

/// Whether the entry or any of its earlier versions has an attachment.
fn has_attachments(db: &Database, id: EntryId) -> bool {
    let Some(entry) = db.entry(id) else {
        return false;
    };
    if entry.attachments().next().is_some() {
        return true;
    }
    (0..)
        .map_while(|index| entry.historical(index))
        .any(|version| version.attachments().next().is_some())
}

fn read_entry(source: &keepass::db::Entry) -> Option<Entry> {
    let key = Key::parse(source.get_title()?).ok()?;
    let value = Zeroizing::new(source.get_password().unwrap_or_default().to_string());
    let kind = source
        .get(FIELD_TYPE)
        .and_then(ValueKind::from_stored_name)
        .unwrap_or_else(|| detect(&value));
    // Missing flag (entry added in another KeePass app): mask to be safe.
    let secret = source.get(FIELD_SECRET) != Some("false");
    let aliases = source
        .get(FIELD_ALIASES)
        .map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|alias| !alias.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let comment = source
        .get(fields::NOTES)
        .filter(|comment| !comment.is_empty())
        .map(String::from);

    let times = &source.times;
    let expires_at = times
        .expires
        .unwrap_or(false)
        .then(|| from_unix_seconds(times.expiry.and_utc().timestamp()));
    let used = times.usage_count.unwrap_or(0) > 0;
    let last_used_at = times
        .last_access
        .filter(|_| used)
        .map(|t| from_unix_seconds(t.and_utc().timestamp()));
    let created_at = times
        .creation
        .map_or(UNIX_EPOCH, |t| from_unix_seconds(t.and_utc().timestamp()));
    let updated_at = times
        .last_modification
        .map_or(created_at, |t| from_unix_seconds(t.and_utc().timestamp()));

    Some(Entry {
        key,
        value,
        kind,
        secret,
        expires_at,
        aliases,
        comment,
        created_at,
        updated_at,
        last_used_at,
        use_count: times
            .usage_count
            .map_or(0, |count| u32::try_from(count).unwrap_or(u32::MAX)),
        id: Some(source.id().to_string()),
    })
}

fn write_entry(target: &mut keepass::db::Entry, entry: &Entry) {
    target.set_unprotected(fields::TITLE, entry.key.to_string());
    target.set_protected(fields::PASSWORD, entry.value.as_str());
    target.set_unprotected(FIELD_TYPE, entry.kind.stored_name());
    target.set_unprotected(FIELD_SECRET, if entry.secret { "true" } else { "false" });
    if entry.aliases.is_empty() {
        target.fields.remove(FIELD_ALIASES);
    } else {
        target.set_unprotected(FIELD_ALIASES, entry.aliases.join("\n"));
    }
    match &entry.comment {
        Some(comment) => target.set_unprotected(fields::NOTES, comment.as_str()),
        None => {
            target.fields.remove(fields::NOTES);
        }
    }

    let times = &mut target.times;
    times.creation = Some(Times::epoch() + since_epoch(entry.created_at));
    times.last_modification = Some(Times::epoch() + since_epoch(entry.updated_at));
    match entry.expires_at {
        Some(at) => {
            times.expires = Some(true);
            times.expiry = Times::epoch() + since_epoch(at);
        }
        None => times.expires = Some(false),
    }
    if let Some(at) = entry.last_used_at {
        times.last_access = Some(Times::epoch() + since_epoch(at));
        // read_entry trusts last_access only once the item was used (KeePass
        // sets it on every open), so a used item must keep a count of at least 1.
        times.usage_count = Some(times.usage_count.unwrap_or(0).max(1));
    }
}

fn set_title(target: &mut keepass::db::Entry, key: &Key) {
    target.set_unprotected(fields::TITLE, key.to_string());
    target.times.last_modification = Some(Times::now());
}

/// The current time at whole seconds, the precision KDBX stores.
fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(since_epoch(SystemTime::now()).as_secs())
}

/// Times before 1970 are clamped to 1970 and times after 9999 to the end of
/// 9999: KDBX entries never need the former and cannot hold the latter
/// (adding a larger duration to the KDBX epoch would panic).
fn since_epoch(time: SystemTime) -> Duration {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .min(Duration::from_secs(LATEST_TIME_SECONDS))
}

fn from_unix_seconds(seconds: i64) -> SystemTime {
    u64::try_from(seconds).map_or(UNIX_EPOCH, |s| UNIX_EPOCH + Duration::from_secs(s))
}

fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// `vault.kdbx` -> `vault.kdbx.tmp`, in the same directory so the final
/// rename stays on one volume (and is atomic).
fn temp_path(vault: &Path) -> PathBuf {
    let mut name = vault.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    vault.with_file_name(name)
}

/// `vault.kdbx` -> `vault.backup-3.kdbx`. Keeping the `.kdbx` extension lets
/// KeePass apps open a backup directly, and the repo's `*.kdbx` ignore and
/// deny rules still cover it.
fn backup_path(vault: &Path, number: usize) -> PathBuf {
    let mut name = vault.file_stem().unwrap_or_default().to_os_string();
    name.push(format!(".backup-{number}"));
    if let Some(extension) = vault.extension() {
        name.push(".");
        name.push(extension);
    }
    vault.with_file_name(name)
}

fn rotate_backups(vault: &Path) -> io::Result<()> {
    for number in (1..BACKUP_COUNT).rev() {
        let from = backup_path(vault, number);
        if from.exists() {
            fs::rename(&from, backup_path(vault, number + 1))?;
        }
    }
    fs::copy(vault, backup_path(vault, 1))?;
    Ok(())
}

/// Copies `source` to `target` through a temp file next to it, and reads the
/// copy back to compare. Returns the bytes copied.
fn copy_checked(source: &Path, target: &Path) -> io::Result<Vec<u8>> {
    let bytes = fs::read(source)?;
    let temp = temp_path(target);
    let written = write_synced(&temp, &bytes).and_then(|()| fs::rename(&temp, target));
    if let Err(error) = written {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if fs::read(target)? != bytes {
        let _ = fs::remove_file(target);
        return Err(io::Error::other(format!(
            "the copy at {} does not match the original",
            target.display()
        )));
    }
    Ok(bytes)
}

/// Best effort: undoes the copies of a failed move.
fn remove_all(paths: &[PathBuf]) {
    for path in paths {
        let _ = fs::remove_file(path);
    }
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abbrev::Abbreviation;

    pub(super) const PASSWORD: &str = "fake-password-123";

    /// Cheap enough for debug-build tests; never used for real vaults.
    const KDF_TEST: KdfParams = KdfParams {
        iterations: 1,
        memory: 1024 * 1024,
        parallelism: 1,
    };

    /// A fresh directory under the system temp dir, removed on drop.
    pub(super) struct TestDir(PathBuf);

    impl TestDir {
        pub(super) fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("tuck-store-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        pub(super) fn vault_path(&self) -> PathBuf {
            self.0.join("vault.kdbx")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(super) fn create(dir: &TestDir) -> Vault {
        Vault::create_with(&dir.vault_path(), PASSWORD, KDF_TEST).unwrap()
    }

    pub(super) fn key(text: &str) -> Key {
        Key::parse(text).unwrap()
    }

    fn sample() -> Entry {
        let mut entry = Entry::new(
            key("stripe.test.secret_key"),
            "fake-secret-value-123",
            ValueKind::Token,
            true,
        );
        entry.aliases = vec![String::from("pay"), String::from("billing")];
        entry.comment = Some(String::from("Sandbox account on example.com"));
        entry.expires_at = Some(UNIX_EPOCH + Duration::from_secs(1_900_000_000));
        entry
    }

    #[test]
    fn items_survive_save_and_reopen() {
        let dir = TestDir::new("roundtrip");
        let mut vault = create(&dir);
        let original = sample();
        vault.insert(&original).unwrap();
        vault
            .insert(&Entry::new(
                key("postgres.local.host"),
                "203.0.113.10:5432",
                ValueKind::Ip,
                false,
            ))
            .unwrap();
        vault.save().unwrap();

        let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert_eq!(
            reopened.keys(),
            [key("stripe.test.secret_key"), key("postgres.local.host")]
        );
        let loaded = reopened.get(&key("stripe.test.secret_key")).unwrap();
        assert_eq!(loaded.value.as_str(), "fake-secret-value-123");
        assert_eq!(loaded.kind, ValueKind::Token);
        assert!(loaded.secret);
        assert_eq!(loaded.aliases, original.aliases);
        assert_eq!(loaded.comment, original.comment);
        assert_eq!(loaded.expires_at, original.expires_at);
        assert_eq!(loaded.created_at, original.created_at);
        assert_eq!(loaded.last_used_at, None);
        assert!(!reopened.get(&key("postgres.local.host")).unwrap().secret);
    }

    #[test]
    fn last_used_survives_insert() {
        let dir = TestDir::new("last-used");
        let mut vault = create(&dir);
        let mut entry = sample();
        let used = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        entry.last_used_at = Some(used);
        vault.insert(&entry).unwrap();
        vault.save().unwrap();

        let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        let loaded = reopened.get(&key("stripe.test.secret_key")).unwrap();
        assert_eq!(loaded.last_used_at, Some(used));
    }

    #[test]
    fn far_future_times_are_clamped_not_a_crash() {
        let dir = TestDir::new("far-future");
        let mut vault = create(&dir);
        let mut entry = sample();
        // Year 20000: past what a KDBX file holds, but still a valid
        // SystemTime on Windows, which stops in the year 30828.
        let far = UNIX_EPOCH + Duration::from_secs(569_000_000_000);
        entry.expires_at = Some(far);
        entry.last_used_at = Some(far);
        vault.insert(&entry).unwrap();
        vault.save().unwrap();

        let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        let loaded = reopened.get(&key("stripe.test.secret_key")).unwrap();
        let latest = UNIX_EPOCH + Duration::from_secs(LATEST_TIME_SECONDS);
        assert_eq!(loaded.expires_at, Some(latest));
        assert_eq!(loaded.last_used_at, Some(latest));
    }

    fn plain(text: &str) -> Entry {
        Entry::new(key(text), "fake-value", ValueKind::Text, false)
    }

    /// Renames an item without other changes, as the management window does.
    fn rename(vault: &mut Vault, old: &str, new: &str) -> Result<(), StoreError> {
        let mut entry = vault.get(&key(old)).unwrap();
        entry.key = key(new);
        vault.update_renamed(&key(old), &entry)
    }

    #[test]
    fn rename_keeps_the_entry_and_its_fields() {
        let dir = TestDir::new("rename");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        vault.mark_used(&key("stripe.test.secret_key")).unwrap();
        let id_before = vault.find(&key("stripe.test.secret_key"));

        rename(
            &mut vault,
            "stripe.test.secret_key",
            "stripe.sandbox.secret_key",
        )
        .unwrap();
        vault.save().unwrap();

        let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert!(reopened.get(&key("stripe.test.secret_key")).is_none());
        let renamed = reopened.get(&key("stripe.sandbox.secret_key")).unwrap();
        assert_eq!(renamed.aliases, sample().aliases);
        assert!(renamed.last_used_at.is_some());
        assert_eq!(id_before, reopened.find(&key("stripe.sandbox.secret_key")));
    }

    #[test]
    fn rename_refuses_a_taken_key_but_allows_a_case_change() {
        let dir = TestDir::new("rename-taken");
        let mut vault = create(&dir);
        vault.insert(&plain("github.work.token")).unwrap();
        vault.insert(&plain("github.home.token")).unwrap();
        assert!(matches!(
            rename(&mut vault, "github.work.token", "GitHub.HOME.token"),
            Err(StoreError::Duplicate(_))
        ));
        rename(&mut vault, "github.work.token", "GitHub.work.token").unwrap();
        assert_eq!(vault.keys()[0].to_string(), "GitHub.work.token");
    }

    #[test]
    fn rename_branch_moves_the_parent_and_children() {
        let dir = TestDir::new("rename-branch");
        let mut vault = create(&dir);
        for text in [
            "acme",
            "acme.staging.token",
            "acme.prod.host",
            "acmex.other",
        ] {
            vault.insert(&plain(text)).unwrap();
        }
        let count = vault
            .rename_branch(&key("acme"), &key("acme-corp"))
            .unwrap();
        assert_eq!(count, 3);
        let mut keys: Vec<String> = vault.keys().iter().map(Key::to_string).collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "acme-corp",
                "acme-corp.prod.host",
                "acme-corp.staging.token",
                "acmex.other"
            ]
        );
    }

    #[test]
    fn rename_branch_changes_nothing_on_a_collision() {
        let dir = TestDir::new("rename-branch-taken");
        let mut vault = create(&dir);
        for text in ["acme.staging.token", "acme.prod.host", "corp.prod.host"] {
            vault.insert(&plain(text)).unwrap();
        }
        assert!(matches!(
            vault.rename_branch(&key("acme"), &key("corp")),
            Err(StoreError::Duplicate(taken)) if taken == "corp.prod.host"
        ));
        assert!(vault.get(&key("acme.staging.token")).is_some());
        assert!(matches!(
            vault.rename_branch(&key("nothing"), &key("corp")),
            Err(StoreError::NotFound(_))
        ));
    }

    #[test]
    fn wrong_password_is_rejected() {
        let dir = TestDir::new("wrong-password");
        create(&dir);
        let result = Vault::open(&dir.vault_path(), "not-the-password");
        assert!(
            matches!(result, Err(StoreError::WrongPassword)),
            "{result:?}"
        );
    }

    #[test]
    fn create_does_not_overwrite() {
        let dir = TestDir::new("no-overwrite");
        create(&dir);
        let result = Vault::create_with(&dir.vault_path(), PASSWORD, KDF_TEST);
        assert!(
            matches!(result, Err(StoreError::AlreadyExists(_))),
            "{result:?}"
        );
    }

    #[test]
    fn new_vaults_use_argon2id_and_chacha20() {
        let dir = TestDir::new("config");
        create(&dir);
        let vault = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert!(matches!(
            vault.db.config.kdf_config,
            KdfConfig::Argon2id { .. }
        ));
        assert_eq!(
            vault.db.config.outer_cipher_config,
            OuterCipherConfig::ChaCha20
        );
    }

    #[test]
    fn default_kdf_is_argon2id() {
        let config = new_vault_config(KDF_DEFAULT);
        assert!(matches!(
            config.kdf_config,
            KdfConfig::Argon2id {
                memory: 67_108_864,
                ..
            }
        ));
    }

    #[test]
    fn keys_are_unique_ignoring_case() {
        let dir = TestDir::new("unique");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        let mut shouting = sample();
        shouting.key = key("Stripe.Test.Secret_Key");
        assert!(matches!(
            vault.insert(&shouting),
            Err(StoreError::Duplicate(_))
        ));
        assert!(vault.get(&key("STRIPE.test.secret_key")).is_some());
    }

    #[test]
    fn update_replaces_and_keeps_creation_time() {
        let dir = TestDir::new("update");
        let mut vault = create(&dir);
        let original = sample();
        vault.insert(&original).unwrap();

        let mut changed = sample();
        changed.value = Zeroizing::new(String::from("fake-rotated-value-456"));
        changed.created_at = UNIX_EPOCH;
        changed.aliases.clear();
        changed.comment = None;
        changed.expires_at = None;
        vault.update(&changed).unwrap();

        let loaded = vault.get(&original.key).unwrap();
        assert_eq!(loaded.value.as_str(), "fake-rotated-value-456");
        assert_eq!(loaded.created_at, original.created_at);
        assert!(loaded.aliases.is_empty());
        assert_eq!(loaded.comment, None);
        assert_eq!(loaded.expires_at, None);
    }

    #[test]
    fn update_and_remove_need_an_existing_item() {
        let dir = TestDir::new("missing");
        let mut vault = create(&dir);
        assert!(matches!(
            vault.update(&sample()),
            Err(StoreError::NotFound(_))
        ));
        assert!(matches!(
            vault.remove(&key("github.work.token")),
            Err(StoreError::NotFound(_))
        ));
    }

    #[test]
    fn removed_items_stay_removed_after_save() {
        let dir = TestDir::new("remove");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        vault.remove(&key("stripe.test.secret_key")).unwrap();
        vault.save().unwrap();
        let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert!(reopened.keys().is_empty());
    }

    #[test]
    fn mark_used_sets_last_used() {
        let dir = TestDir::new("used");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        vault.mark_used(&key("stripe.test.secret_key")).unwrap();
        let loaded = vault.get(&key("stripe.test.secret_key")).unwrap();
        assert!(loaded.last_used_at.is_some());
    }

    #[test]
    fn usage_waits_for_a_save() {
        let dir = TestDir::new("usage-pending");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        vault.save().unwrap();
        assert!(!vault.has_unsaved_usage());
        vault.mark_used(&key("stripe.test.secret_key")).unwrap();
        assert!(vault.has_unsaved_usage());
        vault.save_usage().unwrap();
        assert!(!vault.has_unsaved_usage());
        let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        let loaded = reopened.get(&key("stripe.test.secret_key")).unwrap();
        assert!(loaded.last_used_at.is_some());
    }

    #[test]
    fn save_keeps_rolling_backups() {
        let dir = TestDir::new("backups");
        let mut vault = create(&dir);
        for _ in 0..BACKUP_COUNT + 2 {
            vault.save().unwrap();
        }
        let path = dir.vault_path();
        for number in 1..=BACKUP_COUNT {
            let backup = backup_path(&path, number);
            assert!(backup.exists(), "{}", backup.display());
            Vault::open(&backup, PASSWORD).unwrap();
        }
        assert!(!backup_path(&path, BACKUP_COUNT + 1).exists());
        assert!(!temp_path(&path).exists());
    }

    fn expiring(text: &str, expires_at: u64) -> Entry {
        let mut entry = Entry::new(key(text), "fake-token-123", ValueKind::Text, false);
        entry.expires_at = Some(UNIX_EPOCH + Duration::from_secs(expires_at));
        entry
    }

    #[test]
    fn delete_expired_setting_is_off_by_default_and_only_takes_choices() {
        let dir = TestDir::new("delete-expired-setting");
        let mut vault = create(&dir);
        assert_eq!(vault.delete_expired_after_days(), None);
        assert!(vault.set_delete_expired_after_days(Some(7)));
        vault.save().unwrap();
        let mut vault = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert_eq!(vault.delete_expired_after_days(), Some(7));
        assert!(!vault.set_delete_expired_after_days(Some(3)));
        assert_eq!(vault.delete_expired_after_days(), Some(7));
        assert!(vault.set_delete_expired_after_days(None));
        assert_eq!(vault.delete_expired_after_days(), None);
    }

    #[test]
    fn delete_expired_deletes_only_items_past_the_days_and_can_be_undone() {
        let dir = TestDir::new("delete-expired");
        let mut vault = create(&dir);
        let day = DAY_SECONDS;
        let now_secs = 2_000_000_000;
        let now = UNIX_EPOCH + Duration::from_secs(now_secs);
        vault
            .insert(&expiring("acme.otp.old", now_secs - 8 * day))
            .unwrap();
        vault
            .insert(&expiring("acme.otp.recent", now_secs - 2 * day))
            .unwrap();
        vault
            .insert(&expiring("acme.otp.later", now_secs + day))
            .unwrap();
        vault.insert(&sample()).unwrap(); // expired long ago too
        vault
            .insert(&Entry::new(
                key("acme.api.url"),
                "https://example.com",
                ValueKind::Url,
                false,
            ))
            .unwrap();
        vault.save().unwrap();

        // Off: nothing happens, and nothing is saved.
        assert!(vault.delete_expired_and_save(now).unwrap().is_empty());
        assert_eq!(vault.expired_for(7, now).len(), 2);
        assert_eq!(vault.expired_for(1, now).len(), 3);

        assert!(vault.set_delete_expired_after_days(Some(7)));
        vault.save().unwrap();
        let deleted = vault.delete_expired_and_save(now).unwrap();
        let mut deleted: Vec<String> = deleted.iter().map(ToString::to_string).collect();
        deleted.sort();
        assert_eq!(deleted, ["acme.otp.old", "stripe.test.secret_key"]);
        assert!(vault.get(&key("acme.otp.recent")).is_some());
        assert!(vault.get(&key("acme.api.url")).is_some());
        let undo = vault.undoable_delete().unwrap();
        assert!(undo.expired);
        assert_eq!(undo.keys.len(), 2);
        // Saved: a fresh open sees them gone.
        assert!(
            Vault::open(&dir.vault_path(), PASSWORD)
                .unwrap()
                .get(&key("acme.otp.old"))
                .is_none()
        );

        // Nothing more is due, so a second run saves nothing and keeps the undo.
        assert!(vault.delete_expired_and_save(now).unwrap().is_empty());
        assert!(vault.undoable_delete().is_some());

        vault.undo_delete().unwrap();
        assert!(vault.get(&key("acme.otp.old")).is_some());
        assert!(vault.get(&key("stripe.test.secret_key")).is_some());
    }

    #[test]
    fn undo_delete_brings_the_item_back() {
        let dir = TestDir::new("undo-delete");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        vault.save().unwrap();
        let stripe = key("stripe.test.secret_key");
        assert!(vault.undoable_delete().is_none());

        vault.delete_and_save(&stripe).unwrap();
        assert!(vault.get(&stripe).is_none());
        assert_eq!(
            vault.undoable_delete().map(|undo| undo.keys.to_vec()),
            Some(vec![stripe.clone()])
        );
        // Copying an item meanwhile does not end the undo.
        vault.save_usage().unwrap();

        assert_eq!(vault.undo_delete().unwrap(), stripe);
        assert!(vault.undoable_delete().is_none());
        let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        let entry = reopened.get(&stripe).unwrap();
        assert_eq!(entry.value.as_str(), "fake-secret-value-123");
        assert_eq!(entry.aliases, vec!["pay", "billing"]);
        assert!(matches!(
            vault.undo_delete(),
            Err(StoreError::NothingToUndo)
        ));
    }

    #[test]
    fn a_later_save_ends_the_undo() {
        let dir = TestDir::new("undo-delete-later");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        vault.save().unwrap();
        vault
            .delete_and_save(&key("stripe.test.secret_key"))
            .unwrap();
        vault
            .change_and_save(|vault| {
                vault.insert(&Entry::new(
                    key("home.router.ip"),
                    "192.0.2.1",
                    ValueKind::Ip,
                    false,
                ))
            })
            .unwrap();
        assert!(vault.undoable_delete().is_none());
        assert!(matches!(
            vault.undo_delete(),
            Err(StoreError::NothingToUndo)
        ));
        assert!(vault.get(&key("home.router.ip")).is_some());
    }

    #[test]
    fn a_failed_undo_keeps_everything() {
        let dir = TestDir::new("undo-delete-failed");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        vault.save().unwrap();
        let stripe = key("stripe.test.secret_key");
        vault.delete_and_save(&stripe).unwrap();
        // Another program changes the file: the undo must not overwrite it.
        fs::write(dir.vault_path(), b"changed by another program").unwrap();
        assert!(matches!(
            vault.undo_delete(),
            Err(StoreError::ChangedOnDisk)
        ));
        assert!(vault.get(&stripe).is_none());
        assert_eq!(
            vault.undoable_delete().map(|undo| undo.keys.to_vec()),
            Some(vec![stripe.clone()])
        );
    }

    #[test]
    fn change_password_reopens_only_with_the_new_one() {
        let dir = TestDir::new("change-password");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        vault.save().unwrap();
        let left = vault
            .change_password(PASSWORD, "fake-password-456")
            .unwrap();
        assert!(left.is_empty());

        let path = dir.vault_path();
        assert!(matches!(
            Vault::open(&path, PASSWORD),
            Err(StoreError::WrongPassword)
        ));
        let reopened = Vault::open(&path, "fake-password-456").unwrap();
        assert!(reopened.get(&key("stripe.test.secret_key")).is_some());
        // Later saves use the new password too.
        vault.mark_used(&key("stripe.test.secret_key")).unwrap();
        vault.save_usage().unwrap();
        Vault::open(&path, "fake-password-456").unwrap();
    }

    #[test]
    fn change_password_needs_the_current_one() {
        let dir = TestDir::new("change-password-wrong");
        let mut vault = create(&dir);
        let before = fs::read(dir.vault_path()).unwrap();
        assert!(matches!(
            vault.change_password("fake-wrong-password", "fake-password-456"),
            Err(StoreError::WrongPassword)
        ));
        assert_eq!(fs::read(dir.vault_path()).unwrap(), before);
        // Still saves under the old password.
        vault.save().unwrap();
        Vault::open(&dir.vault_path(), PASSWORD).unwrap();
    }

    #[test]
    fn change_password_replaces_the_old_backups() {
        let dir = TestDir::new("change-password-backups");
        let mut vault = create(&dir);
        for _ in 0..3 {
            vault.save().unwrap();
        }
        let path = dir.vault_path();
        assert!(backup_path(&path, 3).exists());

        vault
            .change_password(PASSWORD, "fake-password-456")
            .unwrap();
        for number in 2..=BACKUP_COUNT {
            assert!(!backup_path(&path, number).exists(), "backup {number}");
        }
        let backup = backup_path(&path, 1);
        assert!(matches!(
            Vault::open(&backup, PASSWORD),
            Err(StoreError::WrongPassword)
        ));
        Vault::open(&backup, "fake-password-456").unwrap();
    }

    #[test]
    fn usage_saves_keep_the_backups() {
        let dir = TestDir::new("usage");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        vault.save().unwrap();
        let path = dir.vault_path();
        assert!(backup_path(&path, 1).exists());
        for _ in 0..3 {
            vault.mark_used(&key("stripe.test.secret_key")).unwrap();
            vault.save_usage().unwrap();
        }
        assert!(!backup_path(&path, 2).exists());
        let reopened = Vault::open(&path, PASSWORD).unwrap();
        let entry = reopened.get(&key("stripe.test.secret_key")).unwrap();
        assert!(entry.last_used_at.is_some());
    }

    #[test]
    fn backup_names_keep_the_extension() {
        let path = Path::new("vaults").join("work.kdbx");
        assert_eq!(
            backup_path(&path, 2),
            Path::new("vaults").join("work.backup-2.kdbx")
        );
    }

    #[test]
    fn save_refuses_when_file_changed_on_disk() {
        let dir = TestDir::new("changed");
        let mut first = create(&dir);
        let mut second = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        second.insert(&sample()).unwrap();
        second.save().unwrap();

        first
            .insert(&Entry::new(
                key("github.work.token"),
                "fake-token",
                ValueKind::Token,
                true,
            ))
            .unwrap();
        assert!(matches!(first.save(), Err(StoreError::ChangedOnDisk)));
        let on_disk = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert_eq!(on_disk.keys(), [key("stripe.test.secret_key")]);
    }

    #[test]
    fn foreign_entries_are_kept_and_ignored() {
        let dir = TestDir::new("foreign");
        let mut vault = create(&dir);
        vault
            .db
            .root_mut()
            .add_entry()
            .set_unprotected(fields::TITLE, "Example login");
        vault.insert(&sample()).unwrap();
        vault.save().unwrap();

        let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert_eq!(reopened.keys(), [key("stripe.test.secret_key")]);
        let titles: Vec<_> = reopened
            .db
            .iter_all_entries()
            .filter_map(|e| e.get_title().map(String::from))
            .collect();
        assert!(titles.iter().any(|t| t == "Example login"), "{titles:?}");
    }

    fn history_len(vault: &Vault, text: &str) -> usize {
        let id = vault.find(&key(text)).unwrap();
        let entry = vault.db.entry(id).unwrap();
        (0..).map_while(|index| entry.historical(index)).count()
    }

    #[test]
    fn edits_keep_earlier_versions_in_history() {
        let dir = TestDir::new("history");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        let mut changed = sample();
        changed.value = Zeroizing::new(String::from("fake-secret-value-456"));
        vault.update(&changed).unwrap();
        rename(
            &mut vault,
            "stripe.test.secret_key",
            "stripe.sandbox.secret_key",
        )
        .unwrap();
        vault.save().unwrap();

        let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert_eq!(history_len(&reopened, "stripe.sandbox.secret_key"), 2);
        let id = reopened.find(&key("stripe.sandbox.secret_key")).unwrap();
        let entry = reopened.db.entry(id).unwrap();
        let oldest = entry.historical(1).unwrap();
        assert_eq!(oldest.get_password(), Some("fake-secret-value-123"));
    }

    #[test]
    fn an_edit_with_a_new_key_files_one_version() {
        let dir = TestDir::new("history-renamed");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        let mut changed = sample();
        changed.key = key("stripe.sandbox.secret_key");
        changed.value = Zeroizing::new(String::from("fake-secret-value-456"));
        vault
            .update_renamed(&key("stripe.test.secret_key"), &changed)
            .unwrap();
        assert!(vault.find(&key("stripe.test.secret_key")).is_none());
        assert_eq!(history_len(&vault, "stripe.sandbox.secret_key"), 1);

        vault.insert(&plain("stripe.live.secret_key")).unwrap();
        changed.key = key("stripe.live.secret_key");
        assert!(matches!(
            vault.update_renamed(&key("stripe.sandbox.secret_key"), &changed),
            Err(StoreError::Duplicate(_))
        ));
        assert_eq!(history_len(&vault, "stripe.sandbox.secret_key"), 1);
    }

    #[test]
    fn a_branch_rename_keeps_the_old_keys_in_history() {
        let dir = TestDir::new("history-branch");
        let mut vault = create(&dir);
        vault.insert(&plain("acme.staging.token")).unwrap();
        vault
            .rename_branch(&key("acme"), &key("acme-corp"))
            .unwrap();
        assert_eq!(history_len(&vault, "acme-corp.staging.token"), 1);
    }

    #[test]
    fn history_is_trimmed_to_the_file_limit() {
        let dir = TestDir::new("history-limit");
        let mut vault = create(&dir);
        vault.db.meta.history_max_items = Some(3);
        vault.insert(&sample()).unwrap();
        for n in 0..5 {
            let mut changed = sample();
            changed.value = Zeroizing::new(format!("fake-secret-value-{n}"));
            vault.update(&changed).unwrap();
        }
        assert_eq!(history_len(&vault, "stripe.test.secret_key"), 3);
        let id = vault.find(&key("stripe.test.secret_key")).unwrap();
        let entry = vault.db.entry(id).unwrap();
        // Newest first: the value before the last update.
        assert_eq!(
            entry.historical(0).unwrap().get_password(),
            Some("fake-secret-value-3")
        );
    }

    #[test]
    fn kdbx3_files_are_refused_with_a_clear_error() {
        let dir = TestDir::new("kdbx3");
        // KDBX signature, then minor version 1 and major version 3.
        let mut header = vec![0x03, 0xd9, 0xa2, 0x9a, 0x67, 0xfb, 0x4b, 0xb5];
        header.extend_from_slice(&[0x01, 0x00, 0x03, 0x00]);
        header.extend_from_slice(&[0; 64]);
        fs::write(dir.vault_path(), header).unwrap();
        let result = Vault::open(&dir.vault_path(), PASSWORD);
        assert!(
            matches!(result, Err(StoreError::UnsupportedFormat)),
            "{result:?}"
        );
    }

    #[test]
    fn check_file_accepts_only_kdbx4() {
        let dir = TestDir::new("check-file");
        create(&dir);
        Vault::check_file(&dir.vault_path()).unwrap();

        let kdbx3 = dir.0.join("old.kdbx");
        let mut header = vec![0x03, 0xd9, 0xa2, 0x9a, 0x67, 0xfb, 0x4b, 0xb5];
        header.extend_from_slice(&[0x01, 0x00, 0x03, 0x00]);
        fs::write(&kdbx3, header).unwrap();
        assert!(matches!(
            Vault::check_file(&kdbx3),
            Err(StoreError::UnsupportedFormat)
        ));

        let text = dir.0.join("notes.kdbx");
        fs::write(&text, "not a vault, just text").unwrap();
        assert!(Vault::check_file(&text).is_err());
        assert!(Vault::check_file(&dir.0.join("missing.kdbx")).is_err());
    }

    #[test]
    fn move_to_moves_the_vault_and_its_backups() {
        let dir = TestDir::new("move");
        let mut vault = create(&dir);
        for _ in 0..2 {
            vault.save().unwrap();
        }
        let target = dir.0.join("moved");
        fs::create_dir(&target).unwrap();

        let left = vault.move_to(&target).unwrap();
        assert!(left.is_empty());
        let moved = target.join("vault.kdbx");
        assert_eq!(vault.path(), moved);
        assert!(!dir.vault_path().exists());
        assert!(backup_path(&moved, 2).exists());
        assert!(!backup_path(&dir.vault_path(), 1).exists());
        Vault::open(&moved, PASSWORD).unwrap();
        Vault::open(&backup_path(&moved, 1), PASSWORD).unwrap();

        // Saves go to the new place, and the file is not seen as changed.
        vault.save().unwrap();
        assert!(!dir.vault_path().exists());
        assert!(backup_path(&moved, 3).exists());
    }

    #[test]
    fn move_to_refuses_names_in_use_and_leaves_everything_in_place() {
        let dir = TestDir::new("move-clash");
        let mut vault = create(&dir);
        vault.save().unwrap();
        let target = dir.0.join("moved");
        fs::create_dir(&target).unwrap();
        // Only a backup's name is taken: the vault copy must be undone too.
        fs::write(backup_path(&target.join("vault.kdbx"), 1), "other file").unwrap();

        assert!(matches!(
            vault.move_to(&target),
            Err(StoreError::AlreadyExists(_))
        ));
        assert!(matches!(
            vault.move_to(&dir.0),
            Err(StoreError::AlreadyExists(_))
        ));
        assert_eq!(vault.path(), dir.vault_path());
        assert!(!target.join("vault.kdbx").exists());
        vault.save().unwrap();
    }

    #[test]
    fn move_to_refuses_a_vault_changed_on_disk() {
        let dir = TestDir::new("move-changed");
        let mut vault = create(&dir);
        fs::write(dir.vault_path(), "changed by another app").unwrap();
        let target = dir.0.join("moved");
        fs::create_dir(&target).unwrap();
        assert!(matches!(
            vault.move_to(&target),
            Err(StoreError::ChangedOnDisk)
        ));
        assert!(!target.join("vault.kdbx").exists());
        assert!(dir.vault_path().exists());
    }

    #[test]
    fn case_duplicates_from_other_apps_are_skipped() {
        let dir = TestDir::new("case-duplicates");
        let mut vault = create(&dir);
        vault.insert(&plain("acme.staging.host")).unwrap();
        let group_id = vault.group_id().unwrap();
        let mut group = vault.db.group_mut(group_id).unwrap();
        let mut copy = group.add_entry();
        copy.set_unprotected(fields::TITLE, "ACME.staging.host");
        copy.set_protected(fields::PASSWORD, "192.0.2.20");

        assert_eq!(vault.keys(), [key("acme.staging.host")]);
        let entries = vault.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].value.as_str(), "fake-value");
    }

    #[test]
    fn a_failed_change_or_save_leaves_the_vault_as_it_was() {
        let dir = TestDir::new("rollback");
        let mut vault = create(&dir);
        vault.insert(&sample()).unwrap();
        vault.save().unwrap();

        // The change itself fails halfway.
        let result: Result<(), StoreError> = vault.change_and_save(|vault| {
            vault.remove(&key("stripe.test.secret_key"))?;
            vault.remove(&key("no.such.item"))
        });
        assert!(matches!(result, Err(StoreError::NotFound(_))));
        assert!(vault.get(&key("stripe.test.secret_key")).is_some());

        // The change works but the save is refused.
        fs::write(dir.vault_path(), b"changed by another program").unwrap();
        let result: Result<(), StoreError> =
            vault.change_and_save(|vault| vault.remove(&key("stripe.test.secret_key")));
        assert!(matches!(result, Err(StoreError::ChangedOnDisk)));
        assert!(vault.get(&key("stripe.test.secret_key")).is_some());
    }

    #[test]
    fn entries_without_tuck_fields_are_secret_and_detected() {
        let dir = TestDir::new("plain-entry");
        let mut vault = create(&dir);
        let group_id = vault.group_id().unwrap();
        let mut group = vault.db.group_mut(group_id).unwrap();
        let mut plain = group.add_entry();
        plain.set_unprotected(fields::TITLE, "acme.staging.host");
        plain.set_protected(fields::PASSWORD, "192.0.2.10");

        let loaded = vault.get(&key("acme.staging.host")).unwrap();
        assert!(loaded.secret);
        assert_eq!(loaded.kind, ValueKind::Ip);
    }

    #[test]
    fn abbreviations_are_stored_in_the_vault() {
        let dir = TestDir::new("abbreviations");
        let mut vault = create(&dir);
        assert_eq!(vault.abbreviations(), Abbreviations::default());
        assert_eq!(vault.abbreviation_settings().unwrap(), None);

        let settings = AbbreviationSettings::saved(
            vec![String::from("email")],
            vec![Abbreviation {
                shorts: vec![String::from("pg")],
                expansions: vec![String::from("postgres")],
                secret: false,
            }],
        );
        vault.set_abbreviation_settings(&settings).unwrap();
        vault.save().unwrap();

        let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert_eq!(
            reopened.abbreviation_settings().unwrap(),
            Some(settings.clone())
        );
        assert_eq!(
            reopened.abbreviations(),
            Abbreviations::from_settings(&settings)
        );
    }

    #[test]
    fn the_clipboard_clear_time_is_stored_in_the_vault() {
        let dir = TestDir::new("clipboard-clear");
        let mut vault = create(&dir);
        assert_eq!(vault.clipboard_clear_seconds(), 30);
        assert!(!vault.set_clipboard_clear_seconds(7));
        assert!(vault.set_clipboard_clear_seconds(120));
        vault.save().unwrap();
        let mut reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert_eq!(reopened.clipboard_clear_seconds(), 120);
        // A value that is not a choice (edited by hand) reads as the default.
        reopened.db.meta.custom_data.insert(
            SETTING_CLIPBOARD_CLEAR.to_string(),
            CustomDataItem {
                value: Some(CustomDataValue::String("86400".into())),
                last_modification_time: None,
            },
        );
        assert_eq!(reopened.clipboard_clear_seconds(), 30);
    }

    #[test]
    fn an_unreadable_abbreviation_table_falls_back_to_the_built_in_one() {
        let dir = TestDir::new("abbreviations-unreadable");
        let mut vault = create(&dir);
        vault.db.meta.custom_data.insert(
            SETTING_ABBREVIATIONS.to_string(),
            CustomDataItem {
                value: Some(CustomDataValue::String(r#"{"version":9}"#.into())),
                last_modification_time: None,
            },
        );
        assert!(vault.abbreviation_settings().is_err());
        assert_eq!(vault.abbreviations(), Abbreviations::default());
    }

    #[test]
    fn picks_are_stored_follow_renames_and_go_with_deletes() {
        let dir = TestDir::new("picks");
        let mut vault = create(&dir);
        let key = Key::parse("postgres.local.password").unwrap();
        vault.insert(&plain("postgres.local.password")).unwrap();
        vault.save().unwrap();
        let terms = vec![String::from("db")];
        vault.record_pick(&terms, &key).unwrap();
        assert!(vault.has_unsaved_usage());
        vault.save_usage().unwrap();

        // Stored encrypted with the vault, and named by the entry's UUID, so
        // a rename keeps the pick.
        let mut vault = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert_eq!(vault.picks().len(), 1);
        let renamed = Key::parse("pg.local.password").unwrap();
        vault
            .rename_branch(&Key::parse("postgres").unwrap(), &Key::parse("pg").unwrap())
            .unwrap();
        let entries = vault.entries();
        let id = entries[0].id.clone().unwrap();
        assert_eq!(entries[0].key, renamed);
        assert!(
            vault
                .picks()
                .learned(&terms, SystemTime::now())
                .contains_key(&id)
        );

        vault.delete_and_save(&renamed).unwrap();
        assert!(vault.picks().is_empty());
        // Undo brings the pick back with the item.
        vault.undo_delete().unwrap();
        assert_eq!(vault.picks().len(), 1);

        vault.forget_picks().unwrap();
        assert!(vault.has_unsaved_usage());
        vault.save_usage().unwrap();
        let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
        assert!(reopened.picks().is_empty());
    }

    #[test]
    fn unreadable_picks_are_ignored() {
        let dir = TestDir::new("bad-picks");
        let mut vault = create(&dir);
        vault.db.meta.custom_data.insert(
            SETTING_PICKS.to_string(),
            CustomDataItem {
                value: Some(CustomDataValue::String(String::from("{not json"))),
                last_modification_time: None,
            },
        );
        assert!(vault.picks().is_empty());
    }

    #[test]
    fn debug_output_hides_the_value() {
        let printed = format!("{:?}", sample());
        assert!(!printed.contains("fake-secret-value-123"), "{printed}");
        assert!(printed.contains("<redacted>"));
    }
}
