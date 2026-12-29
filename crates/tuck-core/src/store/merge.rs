//! Merging the open vault with a vault file that changed on disk
//! (docs/decisions/0013-vault-on-more-than-one-pc.md).
//!
//! The `keepass` crate merges entries, groups and deletions by UUID and
//! modification time. This module adds what tuck needs on top: a check that
//! both are versions of one vault, unique keys, a single `tuck` group, the
//! history limit, and use counts.
//!
//! The file on disk is always the base and the open vault is merged into it.
//! The crate keeps the base's version on a tie, so every PC settles on the
//! version in the file, whichever PC merges first.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use keepass::Database;
use keepass::db::{EntryId, Times, fields};

use super::{
    GROUP_NAME, StoreError, Vault, fingerprint, fs, keep_history, parse_database, set_title,
    trim_history,
};
use crate::key::Key;

/// What [`Vault::merge_from_disk`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Merged {
    /// The open vault has changes the file lacks, so it should be saved.
    /// When this is `false`, saving would only make the other PC merge again.
    pub needs_save: bool,
    /// Items renamed because both sides had added the same key: the key they
    /// shared, and the new one.
    pub renamed: Vec<(Key, Key)>,
}

impl Vault {
    /// Reads the vault file again if it changed since it was opened or last
    /// saved, and merges it with the open vault. The later change to an item
    /// wins, and the other version goes into the item's history. The file is
    /// not written: see [`Merged::needs_save`].
    ///
    /// # Errors
    ///
    /// [`StoreError::WrongPassword`] if the file no longer opens with this
    /// vault's password (changed on another PC, or half written);
    /// [`StoreError::DifferentVault`]; format, merge and I/O errors. The open
    /// vault is unchanged then, and still refuses to overwrite the file.
    pub fn merge_from_disk(&mut self) -> Result<Merged, StoreError> {
        let bytes = fs::read(&self.path)?;
        let current = fingerprint(&bytes);
        if self.file_fingerprint == Some(current) {
            return Ok(Merged::default());
        }
        let on_disk = parse_database(&bytes, &self.key)?;
        let (db, merged) = merge(&on_disk, &self.db)?;
        self.db = db;
        self.file_fingerprint = Some(current);
        // Undo puts back a whole earlier database, without what was merged.
        self.undo = None;
        Ok(merged)
    }
}

/// Merges `ours` into a copy of `base`.
fn merge(base: &Database, ours: &Database) -> Result<(Database, Merged), StoreError> {
    // The crate panics when the root groups differ.
    if base.root().id() != ours.root().id() {
        return Err(StoreError::DifferentVault);
    }
    let mut db = base.clone();
    // The log is not used or written anywhere: `needs_save` compares the
    // databases, which also notices changes the log has no event for.
    db.merge(ours)?;
    keep_later_deletions(&mut db, base, ours);
    join_tuck_groups(&mut db, base)?;
    let renamed = separate_equal_keys(&mut db, base, ours)?;
    let ids: Vec<EntryId> = db.iter_all_entries().map(|entry| entry.id()).collect();
    for id in ids {
        // Only what the merge made longer: other entries stay as they were.
        if history_len(&db, id) > history_len(base, id) {
            trim_history(&mut db, id)?;
        }
    }
    let needs_save = db != *base;
    // After the comparison: a use alone is not worth writing the file for.
    keep_usage(&mut db, ours);
    Ok((
        db,
        Merged {
            needs_save,
            renamed,
        },
    ))
}

fn history_len(db: &Database, id: EntryId) -> usize {
    db.entry(id)
        .and_then(|entry| entry.history.as_ref().map(|h| h.get_entries().len()))
        .unwrap_or(0)
}

/// For something deleted on both sides the crate keeps the earlier time. An
/// item deleted, brought back by an edit and deleted again would then return
/// from a third PC that still has the edit, so the later time is kept.
fn keep_later_deletions(db: &mut Database, base: &Database, ours: &Database) {
    for (id, kept) in &mut db.deleted_objects {
        let times = [base, ours].map(|side| side.deleted_objects.get(id).copied().flatten());
        *kept = times[0].max(times[1]);
    }
}

/// Both sides can have created the `tuck` group, in a file from another
/// KeePass app that had none. Lookups use the first group of that name, the
/// base's, so the other side's items move there.
fn join_tuck_groups(db: &mut Database, base: &Database) -> Result<(), StoreError> {
    let Some(target) = base
        .root()
        .group_by_name(GROUP_NAME)
        .map(|group| group.id())
    else {
        return Ok(());
    };
    // A second group already in the file is not ours to tidy up.
    let added: Vec<EntryId> = db
        .root()
        .groups()
        .filter(|group| group.name == GROUP_NAME && base.group(group.id()).is_none())
        .flat_map(|group| group.entry_ids().collect::<Vec<_>>())
        .collect();
    for id in added {
        db.entry_mut(id)
            .ok_or(StoreError::Inconsistent)?
            .track_changes()
            .move_to(target)
            .map_err(|_| StoreError::Inconsistent)?;
    }
    Ok(())
}

/// Two PCs can add or rename to the same key while apart, but keys are
/// unique. The older item keeps the key. A newer one is deleted if it holds
/// the same, and otherwise renamed to the next free `key_2`, `key_3`.
///
/// These changes are dated from the version they replace, not now. If the PC
/// that wrote it has a fast clock, now is earlier: the change would lose the
/// next merge, and the PCs would keep saving over each other. It also gives
/// every PC the same result.
fn separate_equal_keys(
    db: &mut Database,
    base: &Database,
    ours: &Database,
) -> Result<Vec<(Key, Key)>, StoreError> {
    let root = db.root();
    let Some(group) = root.group_by_name(GROUP_NAME) else {
        return Ok(Vec::new());
    };
    let mut by_key: HashMap<String, Vec<EntryId>> = HashMap::new();
    for entry in group.entries() {
        if let Some(key) = key_of(db, entry.id()) {
            let ids = by_key.entry(folded(&key)).or_default();
            ids.push(entry.id());
        }
    }
    let mut taken: HashSet<String> = by_key.keys().cloned().collect();
    let mut clashes: Vec<(String, Vec<EntryId>)> = by_key
        .into_iter()
        .filter(|(_, ids)| ids.len() > 1)
        .collect();
    // A fixed order, so every PC gives out the same new names.
    clashes.sort_by(|(a, _), (b, _)| a.cmp(b));

    let mut renamed = Vec::new();
    for (key, mut ids) in clashes {
        ids.sort_by_key(|id| {
            let created = db.entry(*id).and_then(|entry| entry.times.creation);
            (created, id.uuid())
        });
        let keeper = ids[0];
        for &id in &ids[1..] {
            // Already so in one of the files (made in another KeePass app):
            // not caused by this merge, and left alone like everywhere else.
            if [base, ours]
                .iter()
                .any(|side| has_key(side, keeper, &key) && has_key(side, id, &key))
            {
                continue;
            }
            if hold_the_same(db, keeper, id) {
                let changed = db.entry(id).and_then(|entry| entry.times.last_modification);
                db.entry_mut(id)
                    .ok_or(StoreError::Inconsistent)?
                    .track_changes()
                    .remove();
                db.deleted_objects
                    .insert(id.uuid(), Some(changed.unwrap_or_else(Times::epoch)));
                continue;
            }
            let old = key_of(db, id).ok_or(StoreError::Inconsistent)?;
            let new = next_free(&old, &taken)?;
            taken.insert(folded(&new));
            keep_history(db, id)?;
            let mut entry = db.entry_mut(id).ok_or(StoreError::Inconsistent)?;
            let changed = entry.times.last_modification.unwrap_or_else(Times::epoch);
            set_title(&mut entry, &new);
            entry.times.last_modification = Some(changed + Duration::from_secs(1));
            renamed.push((old, new));
        }
    }
    Ok(renamed)
}

fn key_of(db: &Database, id: EntryId) -> Option<Key> {
    Key::parse(db.entry(id)?.get_title()?).ok()
}

/// Keys are ASCII and compared ignoring case (see `Key::same_as`).
fn folded(key: &Key) -> String {
    key.to_string().to_ascii_lowercase()
}

fn has_key(db: &Database, id: EntryId, folded_key: &str) -> bool {
    key_of(db, id).is_some_and(|key| folded(&key) == folded_key)
}

fn next_free(key: &Key, taken: &HashSet<String>) -> Result<Key, StoreError> {
    let mut number = 2_usize;
    loop {
        let candidate =
            Key::parse(&format!("{key}_{number}")).map_err(|_| StoreError::Inconsistent)?;
        if !taken.contains(&folded(&candidate)) {
            return Ok(candidate);
        }
        number += 1;
    }
}

/// Whether two items under one key differ in nothing the user could miss:
/// also fields and tags set in another KeePass app. Attachments count as a
/// difference, to be safe.
fn hold_the_same(db: &Database, a: EntryId, b: EntryId) -> bool {
    let (Some(a), Some(b)) = (db.entry(a), db.entry(b)) else {
        return false;
    };
    let expiry = |times: &Times| times.expires.unwrap_or(false).then_some(times.expiry);
    let without_title = |entry: &keepass::db::Entry| {
        let mut all = entry.fields.clone();
        all.remove(fields::TITLE);
        all
    };
    a.attachments().next().is_none()
        && b.attachments().next().is_none()
        && without_title(&a) == without_title(&b)
        && a.tags == b.tags
        && expiry(&a.times) == expiry(&b.times)
}

/// The crate keeps the base's use count and last use; keep the higher count
/// and the later use, so what was recorded here since the last save stays.
fn keep_usage(db: &mut Database, ours: &Database) {
    for entry in ours.iter_all_entries() {
        if let Some(mut target) = db.entry_mut(entry.id()) {
            let times = &mut target.times;
            times.usage_count = times.usage_count.max(entry.times.usage_count);
            times.last_access = times.last_access.max(entry.times.last_access);
        }
    }
}

#[cfg(test)]
mod tests;
