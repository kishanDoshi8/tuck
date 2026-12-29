//! Two PCs are two [`Vault`]s open on one file: what a synced folder comes
//! down to once the sync app has copied the file.

use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use keepass::db::{History, Value};

use super::*;
use crate::detect::ValueKind;
use crate::store::Entry;
use crate::store::tests::{PASSWORD, TestDir, create, key};

/// Times are set by hand, in seconds after this, so tests do not wait. In the
/// past, so changes stamped with the current time come after them.
const START: u64 = 1_700_000_000;

/// Added to a second for a PC whose clock is far ahead (the year 2096).
const FAST_CLOCK: u64 = 2_300_000_000;

fn at(second: u64) -> Duration {
    Duration::from_secs(START + second)
}

fn item(text: &str, value: &str, second: u64) -> Entry {
    let mut entry = Entry::new(key(text), value, ValueKind::Text, true);
    entry.created_at = UNIX_EPOCH + at(second);
    entry.updated_at = entry.created_at;
    entry
}

fn touch(vault: &mut Vault, text: &str, second: u64) {
    let mut entry = vault.entry_mut(&key(text)).unwrap();
    entry.times.last_modification = Some(Times::epoch() + at(second));
}

fn edit(vault: &mut Vault, text: &str, value: &str, second: u64) {
    let mut entry = vault.get(&key(text)).unwrap();
    entry.value = value.to_string().into();
    vault.update(&entry).unwrap();
    touch(vault, text, second);
}

fn rename(vault: &mut Vault, from: &str, to: &str, second: u64) {
    let mut entry = vault.get(&key(from)).unwrap();
    entry.key = key(to);
    vault.update_renamed(&key(from), &entry).unwrap();
    touch(vault, to, second);
}

fn delete(vault: &mut Vault, text: &str, second: u64) {
    let id = vault.find(&key(text)).unwrap();
    vault.remove(&key(text)).unwrap();
    let time = Some(Times::epoch() + at(second));
    vault.db.deleted_objects.insert(id.uuid(), time);
}

/// The same vault with one item, open on two PCs.
fn two_pcs(dir: &TestDir) -> (Vault, Vault) {
    let mut desktop = create(dir);
    desktop.insert(&item("acme.api.token", "first", 0)).unwrap();
    desktop.save().unwrap();
    let laptop = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
    (desktop, laptop)
}

/// The desktop saves, the laptop merges and saves, the desktop merges. Checks
/// that both then hold the same and have nothing left to save.
fn sync(desktop: &mut Vault, laptop: &mut Vault) -> Merged {
    desktop.save().unwrap();
    let merged = laptop.merge_from_disk().unwrap();
    if merged.needs_save {
        laptop.save().unwrap();
    }
    assert!(!desktop.merge_from_disk().unwrap().needs_save);
    assert_eq!(contents(&desktop.db), contents(&laptop.db));
    merged
}

/// Everything about the items that must match on every PC.
fn contents(db: &Database) -> Vec<String> {
    let mut all: Vec<String> = db
        .iter_all_entries()
        .map(|entry| {
            let versions: Vec<_> = entry
                .history
                .iter()
                .flat_map(History::get_entries)
                .map(|version| (version.get_password(), version.times.last_modification))
                .collect();
            format!(
                "{:?} {:?} {:?} {:?} {:?}",
                entry.id(),
                entry.get_title(),
                entry.get_password(),
                entry.times.last_modification,
                versions
            )
        })
        .collect();
    all.sort();
    all
}

fn value(vault: &Vault, text: &str) -> Option<String> {
    vault.get(&key(text)).map(|entry| entry.value.to_string())
}

fn old_values(vault: &Vault, text: &str) -> Vec<String> {
    let id = vault.find(&key(text)).unwrap();
    let entry = vault.db.entry(id).unwrap();
    entry
        .history
        .iter()
        .flat_map(History::get_entries)
        .map(|version| version.get_password().unwrap().to_string())
        .collect()
}

#[test]
fn an_unchanged_file_is_not_merged() {
    let dir = TestDir::new("merge-unchanged");
    let (mut desktop, _) = two_pcs(&dir);
    desktop.insert(&item("acme.new", "x", 1)).unwrap();
    assert_eq!(desktop.merge_from_disk().unwrap(), Merged::default());
    assert!(desktop.get(&key("acme.new")).is_some());
}

#[test]
fn changes_to_different_items_are_all_kept() {
    let dir = TestDir::new("merge-different");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    desktop.insert(&item("acme.desktop", "d", 1)).unwrap();
    laptop.insert(&item("acme.laptop", "l", 2)).unwrap();
    edit(&mut laptop, "acme.api.token", "second", 3);

    let merged = sync(&mut desktop, &mut laptop);
    assert!(merged.needs_save);
    assert_eq!(merged.renamed, []);
    assert_eq!(value(&desktop, "acme.desktop").unwrap(), "d");
    assert_eq!(value(&desktop, "acme.laptop").unwrap(), "l");
    assert_eq!(value(&desktop, "acme.api.token").unwrap(), "second");
}

#[test]
fn only_reading_the_other_pcs_change_needs_no_save() {
    let dir = TestDir::new("merge-read-only");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    edit(&mut desktop, "acme.api.token", "second", 1);
    assert!(!sync(&mut desktop, &mut laptop).needs_save);
    assert_eq!(value(&laptop, "acme.api.token").unwrap(), "second");
}

#[test]
fn the_later_edit_wins_and_the_other_is_in_the_history() {
    for (name, desktop_at, laptop_at, winner, loser) in [
        ("laptop", 1, 2, "from laptop", "from desktop"),
        ("desktop", 2, 1, "from desktop", "from laptop"),
        // A tie goes to the version already in the file.
        ("tie", 1, 1, "from desktop", "from laptop"),
    ] {
        let dir = TestDir::new(&format!("merge-both-{name}"));
        let (mut desktop, mut laptop) = two_pcs(&dir);
        edit(&mut desktop, "acme.api.token", "from desktop", desktop_at);
        edit(&mut laptop, "acme.api.token", "from laptop", laptop_at);

        sync(&mut desktop, &mut laptop);
        assert_eq!(value(&desktop, "acme.api.token").unwrap(), winner, "{name}");
        let old = old_values(&desktop, "acme.api.token");
        assert!(old.contains(&loser.to_string()), "{name}: {old:?}");
        assert!(old.contains(&"first".to_string()), "{name}: {old:?}");
        assert_eq!(old.len(), 2, "{name}: {old:?}");
    }
}

#[test]
fn a_deletion_and_an_edit_go_by_time() {
    for (name, deleted_at, edited_at, kept) in [("edit", 1, 2, true), ("delete", 2, 1, false)] {
        for deleted_on_desktop in [true, false] {
            let dir = TestDir::new(&format!("merge-delete-{name}-{deleted_on_desktop}"));
            let (mut desktop, mut laptop) = two_pcs(&dir);
            let (deletes, edits) = if deleted_on_desktop {
                (&mut desktop, &mut laptop)
            } else {
                (&mut laptop, &mut desktop)
            };
            delete(deletes, "acme.api.token", deleted_at);
            edit(edits, "acme.api.token", "second", edited_at);

            sync(&mut desktop, &mut laptop);
            assert_eq!(value(&laptop, "acme.api.token").is_some(), kept, "{name}");
        }
    }
}

#[test]
fn a_rename_and_an_edit_are_one_item() {
    let dir = TestDir::new("merge-rename");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    rename(&mut desktop, "acme.api.token", "acme.api.key", 1);
    edit(&mut laptop, "acme.api.token", "second", 2);

    // Whole items win, not fields: the later edit brings the old key back.
    sync(&mut desktop, &mut laptop);
    assert_eq!(desktop.keys(), [key("acme.api.token")]);
    assert_eq!(value(&desktop, "acme.api.token").unwrap(), "second");
}

#[test]
fn a_key_added_on_both_pcs_is_renamed_on_the_newer_item() {
    for older_on_desktop in [true, false] {
        let dir = TestDir::new(&format!("merge-same-key-{older_on_desktop}"));
        let (mut desktop, mut laptop) = two_pcs(&dir);
        let (older, newer) = if older_on_desktop {
            (&mut desktop, &mut laptop)
        } else {
            (&mut laptop, &mut desktop)
        };
        older.insert(&item("acme.db.password", "older", 1)).unwrap();
        newer.insert(&item("ACME.db.password", "newer", 2)).unwrap();
        newer
            .insert(&item("acme.db.password_2", "taken", 2))
            .unwrap();

        let merged = sync(&mut desktop, &mut laptop);
        assert_eq!(
            merged.renamed,
            [(key("ACME.db.password"), key("ACME.db.password_3"))]
        );
        assert_eq!(value(&desktop, "acme.db.password").unwrap(), "older");
        assert_eq!(value(&desktop, "acme.db.password_2").unwrap(), "taken");
        assert_eq!(value(&desktop, "acme.db.password_3").unwrap(), "newer");
    }
}

#[test]
fn a_rename_onto_a_key_the_other_pc_added_is_separated() {
    let dir = TestDir::new("merge-rename-clash");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    desktop.insert(&item("acme.new", "added", 1)).unwrap();
    rename(&mut laptop, "acme.api.token", "acme.new", 2);

    // The renamed item was created first, so it keeps the key.
    let merged = sync(&mut desktop, &mut laptop);
    assert_eq!(merged.renamed, [(key("acme.new"), key("acme.new_2"))]);
    assert_eq!(value(&desktop, "acme.new").unwrap(), "first");
    assert_eq!(value(&desktop, "acme.new_2").unwrap(), "added");
}

#[test]
fn the_same_item_added_on_both_pcs_is_kept_once() {
    let dir = TestDir::new("merge-same-item");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    desktop
        .insert(&item("acme.host", "203.0.113.10", 1))
        .unwrap();
    laptop
        .insert(&item("acme.host", "203.0.113.10", 2))
        .unwrap();

    let merged = sync(&mut desktop, &mut laptop);
    assert_eq!(merged.renamed, []);
    assert_eq!(desktop.db.num_entries(), 2);
}

#[test]
fn equal_keys_from_another_app_are_left_alone() {
    let dir = TestDir::new("merge-foreign-duplicate");
    let (mut desktop, _) = two_pcs(&dir);
    let group = desktop.group_id().unwrap();
    desktop
        .db
        .group_mut(group)
        .unwrap()
        .add_entry()
        .set_unprotected(fields::TITLE, "ACME.api.token");
    desktop.save().unwrap();
    let mut laptop = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
    laptop.insert(&item("acme.other", "x", 1)).unwrap();

    let merged = sync(&mut desktop, &mut laptop);
    assert_eq!(merged.renamed, []);
    assert_eq!(desktop.db.num_entries(), 3);
}

#[test]
fn entries_from_another_app_survive_with_their_attachments() {
    let dir = TestDir::new("merge-foreign");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    let foreign = {
        let mut root = desktop.db.root_mut();
        let mut group = root.add_group();
        group.name = String::from("Other");
        let mut entry = group.add_entry();
        entry.set_unprotected(fields::TITLE, "not a key");
        entry.add_attachment("a.txt", Value::unprotected(b"fake file".to_vec()));
        entry.id()
    };
    let token = desktop.find(&key("acme.api.token")).unwrap();
    desktop
        .db
        .entry_mut(token)
        .unwrap()
        .add_attachment("b.txt", Value::unprotected(b"fake b".to_vec()));
    touch(&mut desktop, "acme.api.token", 1);
    edit(&mut laptop, "acme.api.token", "second", 2);

    sync(&mut desktop, &mut laptop);
    let entry = laptop.db.entry(foreign).unwrap();
    let file = entry.attachment_by_name("a.txt").unwrap();
    assert_eq!(file.data.get(), b"fake file");
    // Whole items win here too; the attachment is with the earlier version.
    let entry = laptop.db.entry(token).unwrap();
    assert_eq!(entry.get_password(), Some("second"));
    let earlier = entry.historical(0).unwrap();
    assert!(earlier.attachment_by_name("b.txt").is_some());
}

#[test]
fn a_tuck_group_made_on_both_pcs_becomes_one() {
    let dir = TestDir::new("merge-groups");
    let mut desktop = create(&dir);
    let group = desktop.group_id().unwrap();
    desktop.db.group_mut(group).unwrap().remove();
    desktop.save().unwrap();
    let mut laptop = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
    desktop.insert(&item("acme.desktop", "d", 1)).unwrap();
    laptop.insert(&item("acme.laptop", "l", 1)).unwrap();

    sync(&mut desktop, &mut laptop);
    for vault in [&desktop, &laptop] {
        assert_eq!(vault.keys(), [key("acme.desktop"), key("acme.laptop")]);
    }
}

#[test]
fn history_stays_within_the_limit() {
    let dir = TestDir::new("merge-history");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    for n in 1..=8 {
        edit(&mut desktop, "acme.api.token", &format!("d{n}"), n * 2);
        edit(&mut laptop, "acme.api.token", &format!("l{n}"), n * 2 + 1);
    }
    sync(&mut desktop, &mut laptop);
    assert_eq!(value(&desktop, "acme.api.token").unwrap(), "l8");
    let old = old_values(&desktop, "acme.api.token");
    assert_eq!(old.len(), 10);
    assert!(old.contains(&"d8".to_string()), "{old:?}");
}

#[test]
fn uses_are_kept_but_need_no_save() {
    let dir = TestDir::new("merge-usage");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    laptop.mark_used(&key("acme.api.token")).unwrap();
    desktop.insert(&item("acme.new", "x", 1)).unwrap();
    desktop.save().unwrap();

    assert!(!laptop.merge_from_disk().unwrap().needs_save);
    assert_eq!(laptop.get(&key("acme.api.token")).unwrap().use_count, 1);
    assert!(laptop.has_unsaved_usage());
}

#[test]
fn another_vault_is_refused() {
    let dir = TestDir::new("merge-other-vault");
    let (mut desktop, _) = two_pcs(&dir);
    fs::remove_file(dir.vault_path()).unwrap();
    create(&dir);

    let error = desktop.merge_from_disk().unwrap_err();
    assert!(matches!(error, StoreError::DifferentVault), "{error}");
    assert_eq!(value(&desktop, "acme.api.token").unwrap(), "first");
    assert!(matches!(desktop.save(), Err(StoreError::ChangedOnDisk)));
}

#[test]
fn a_file_that_does_not_open_is_never_overwritten() {
    let dir = TestDir::new("merge-unreadable");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    desktop
        .change_password(PASSWORD, "fake-password-456")
        .unwrap();
    let new_password = fs::read(dir.vault_path()).unwrap();
    let half = new_password[..new_password.len() / 2].to_vec();

    for bytes in [new_password, half, Vec::new()] {
        fs::write(dir.vault_path(), &bytes).unwrap();
        assert!(laptop.merge_from_disk().is_err());
        assert_eq!(value(&laptop, "acme.api.token").unwrap(), "first");
        assert!(matches!(laptop.save(), Err(StoreError::ChangedOnDisk)));
        assert_eq!(fs::read(dir.vault_path()).unwrap(), bytes);
    }
}

#[test]
fn changes_come_back_after_the_file_is_replaced_by_an_older_one() {
    let dir = TestDir::new("merge-replaced");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    let older = fs::read(dir.vault_path()).unwrap();
    edit(&mut desktop, "acme.api.token", "second", 1);
    desktop.save().unwrap();
    // A sync app that keeps only the last file written.
    fs::write(dir.vault_path(), &older).unwrap();
    laptop.insert(&item("acme.laptop", "l", 2)).unwrap();
    laptop.save().unwrap();

    assert!(desktop.merge_from_disk().unwrap().needs_save);
    desktop.save().unwrap();
    assert!(!laptop.merge_from_disk().unwrap().needs_save);
    assert_eq!(value(&laptop, "acme.api.token").unwrap(), "second");
    assert_eq!(value(&desktop, "acme.laptop").unwrap(), "l");
}

#[test]
fn equal_keys_settle_when_a_clock_is_ahead() {
    for (name, laptop_value) in [("rename", "other"), ("delete", "same")] {
        let dir = TestDir::new(&format!("merge-fast-clock-{name}"));
        let (mut desktop, mut laptop) = two_pcs(&dir);
        let now = FAST_CLOCK;
        desktop.insert(&item("acme.new", "same", now + 2)).unwrap();
        laptop
            .insert(&item("acme.new", laptop_value, now + 1))
            .unwrap();
        sync(&mut desktop, &mut laptop);
        let expected = if name == "rename" { 3 } else { 2 };
        assert_eq!(desktop.keys().len(), expected, "{name}");
    }
}

#[test]
fn an_item_deleted_twice_stays_deleted() {
    let mut start = Database::new();
    start.root_mut().add_group().name = String::from(GROUP_NAME);
    let mut edited = in_memory(start);
    edited.insert(&item("acme.api.token", "first", 0)).unwrap();
    let mut early = in_memory(edited.db.clone());
    delete(&mut early, "acme.api.token", 1);
    edit(&mut edited, "acme.api.token", "second", 2);
    let mut late = in_memory(edited.db.clone());
    delete(&mut late, "acme.api.token", 3);

    for (file, pc) in [(&early, &late), (&late, &early)] {
        let (both, _) = merge(&file.db, &pc.db).unwrap();
        let (all, _) = merge(&both, &edited.db).unwrap();
        assert_eq!(all.num_entries(), 0);
    }
}

/// A vault in memory only, for the merge without files.
fn in_memory(db: Database) -> Vault {
    Vault {
        path: PathBuf::new(),
        db,
        key: keepass::DatabaseKey::new(),
        file_fingerprint: None,
        unsaved_usage: false,
        undo: None,
    }
}

/// Merges `pc` with `file` and saves it there if needed.
fn sync_in_memory(pc: &mut Vault, file: &mut Database) -> bool {
    let (db, merged) = merge(file, &pc.db).unwrap();
    pc.db = db;
    if merged.needs_save {
        *file = pc.db.clone();
    }
    merged.needs_save
}

/// Three PCs make random changes, often in the same second, and sync now and
/// then. However it goes, they must end with the same items, unique keys and
/// nothing left to save.
#[test]
fn random_changes_on_three_pcs_settle() {
    for seed in 1..=150_u64 {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut pick = |below: u64| {
            // xorshift: repeatable, and no dependency for it.
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % below
        };
        let mut file = Database::new();
        file.root_mut().add_group().name = String::from(GROUP_NAME);
        let mut pcs = [(); 3].map(|()| in_memory(file.clone()));

        for step in 0..60_u64 {
            let second = step / 4;
            let pc = &mut pcs[usize::try_from(pick(3)).unwrap()];
            let name = format!("acme.k{}", pick(4));
            let exists = pc.get(&key(&name)).is_some();
            match pick(6) {
                0 | 1 if exists => edit(pc, &name, &format!("e{step}"), second),
                0 | 1 => pc
                    .insert(&item(&name, &format!("v{}", pick(3)), second))
                    .unwrap(),
                2 if exists => delete(pc, &name, second),
                3 if exists => {
                    let to = format!("acme.k{}", pick(4));
                    if pc.get(&key(&to)).is_none() {
                        rename(pc, &name, &to, second);
                    }
                }
                4 | 5 => {
                    sync_in_memory(pc, &mut file);
                }
                _ => {}
            }
        }

        for round in 0.. {
            let mut saved = false;
            for pc in &mut pcs {
                saved |= sync_in_memory(pc, &mut file);
            }
            if !saved {
                break;
            }
            assert!(round < 5, "seed {seed}: the PCs keep saving");
        }
        for pc in &pcs {
            assert_eq!(contents(&pc.db), contents(&file), "seed {seed}");
            assert_eq!(pc.keys().len(), pc.db.num_entries(), "seed {seed}");
        }
    }
}

// Settings, picks and undo.

#[test]
fn picks_from_both_pcs_are_joined() {
    let dir = TestDir::new("merge-picks");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    let token = key("acme.api.token");
    desktop.record_pick(&["desktop".into()], &token).unwrap();
    laptop.record_pick(&["laptop".into()], &token).unwrap();
    desktop.save().unwrap();
    laptop.merge_from_disk().unwrap();
    assert_eq!(laptop.picks().len(), 2);
}

#[test]
fn a_setting_turned_off_stays_off() {
    let dir = TestDir::new("merge-setting-off");
    let (mut desktop, _) = two_pcs(&dir);
    desktop.set_delete_expired_after_days(Some(7));
    desktop.save().unwrap();
    let mut laptop = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
    laptop.set_delete_expired_after_days(None);
    desktop.insert(&item("acme.new", "x", 1)).unwrap();
    desktop.save().unwrap();
    laptop.merge_from_disk().unwrap();
    assert_eq!(laptop.delete_expired_after_days(), None);
}

#[test]
fn an_undone_delete_stays_undone() {
    let dir = TestDir::new("merge-undo");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    // Before the deletion, which is now.
    touch(&mut desktop, "acme.api.token", 0);
    desktop.save().unwrap();
    laptop.merge_from_disk().unwrap();
    desktop.delete_and_save(&key("acme.api.token")).unwrap();
    laptop.merge_from_disk().unwrap();
    desktop.undo_delete().unwrap();
    laptop.merge_from_disk().unwrap();
    assert!(laptop.get(&key("acme.api.token")).is_some());
}

/// Only the other PC's picks and uses changed: nothing worth a write.
#[test]
fn picks_alone_do_not_need_a_save() {
    let dir = TestDir::new("merge-picks-only");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    let token = key("acme.api.token");
    laptop.record_pick(&["laptop".into()], &token).unwrap();
    desktop.record_pick(&["desktop".into()], &token).unwrap();
    desktop.save_usage().unwrap();
    assert!(!laptop.merge_from_disk().unwrap().needs_save);
    assert_eq!(laptop.picks().len(), 2);
    assert!(laptop.has_unsaved_usage());
}

#[test]
fn picks_of_an_item_deleted_elsewhere_are_dropped() {
    let dir = TestDir::new("merge-picks-deleted");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    let token = key("acme.api.token");
    laptop.record_pick(&["laptop".into()], &token).unwrap();
    desktop.remove(&token).unwrap();
    desktop.save().unwrap();
    laptop.merge_from_disk().unwrap();
    assert!(laptop.get(&token).is_none());
    assert!(laptop.picks().is_empty());
}

#[test]
fn forgetting_the_search_history_reaches_the_other_pc() {
    let dir = TestDir::new("merge-forget");
    let (mut desktop, _) = two_pcs(&dir);
    let token = key("acme.api.token");
    desktop.record_pick(&["old".into()], &token).unwrap();
    desktop.save().unwrap();
    let mut laptop = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
    laptop.forget_picks().unwrap();
    // The desktop saves first, so the file still has the old picks.
    desktop.insert(&item("acme.new", "x", 1)).unwrap();
    desktop.save().unwrap();

    assert!(laptop.merge_from_disk().unwrap().needs_save);
    assert!(laptop.picks().is_empty());
    laptop.record_pick(&["new".into()], &token).unwrap();
    laptop.save().unwrap();
    assert!(!desktop.merge_from_disk().unwrap().needs_save);
    assert_eq!(desktop.picks().len(), 1);
    assert_eq!(laptop.picks().len(), 1);
}

#[test]
fn a_setting_changed_after_a_fast_clock_wrote_it_wins() {
    let dir = TestDir::new("merge-setting-clock");
    let (mut desktop, _) = two_pcs(&dir);
    desktop.set_delete_expired_after_days(Some(7));
    desktop
        .db
        .meta
        .custom_data
        .get_mut(crate::store::SETTING_DELETE_EXPIRED)
        .unwrap()
        .last_modification_time = Some(Times::epoch() + at(FAST_CLOCK));
    desktop.save().unwrap();
    let mut laptop = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
    laptop.set_delete_expired_after_days(None);
    sync(&mut desktop, &mut laptop);
    assert_eq!(desktop.delete_expired_after_days(), None);
    assert_eq!(laptop.delete_expired_after_days(), None);
}

/// Undo after a merge brings back the item, and only that: what the other PC
/// changed meanwhile stays, and it has nothing to add to the result.
#[test]
fn undo_keeps_what_was_merged_since_the_delete() {
    let dir = TestDir::new("merge-undo-later");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    let token = key("acme.api.token");
    desktop.insert(&item("acme.other", "one", 1)).unwrap();
    desktop.record_pick(&["tok".into()], &token).unwrap();
    sync(&mut desktop, &mut laptop);

    desktop.delete_and_save(&token).unwrap();
    // Not seen by the laptop yet, which still has the item.
    edit(&mut laptop, "acme.other", "two", 2);
    laptop.insert(&item("acme.new", "x", 2)).unwrap();
    laptop.set_clipboard_clear_seconds(120);
    laptop.file_fingerprint = desktop.file_fingerprint;
    // As a sync app that kept only the laptop's file.
    laptop.save().unwrap();
    desktop.merge_from_disk().unwrap();
    assert!(desktop.get(&token).is_none());

    assert_eq!(desktop.undo_delete().unwrap(), token);
    assert_eq!(value(&desktop, "acme.api.token").as_deref(), Some("first"));
    assert_eq!(value(&desktop, "acme.other").as_deref(), Some("two"));
    assert_eq!(value(&desktop, "acme.new").as_deref(), Some("x"));
    assert_eq!(desktop.clipboard_clear_seconds(), 120);
    assert_eq!(desktop.picks().len(), 1);

    assert!(!laptop.merge_from_disk().unwrap().needs_save);
    assert_eq!(contents(&desktop.db), contents(&laptop.db));
    assert_eq!(laptop.picks().len(), 1);
}

#[test]
fn undo_wins_over_a_deletion_dated_ahead() {
    let dir = TestDir::new("merge-undo-clock");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    let token = key("acme.api.token");
    desktop.delete_and_save(&token).unwrap();
    laptop.merge_from_disk().unwrap();
    let id = desktop.undo.as_ref().unwrap().ids[0].uuid();
    for pc in [&mut desktop, &mut laptop] {
        let time = Some(Times::epoch() + at(FAST_CLOCK));
        pc.db.deleted_objects.insert(id, time);
    }
    desktop.undo_delete().unwrap();
    assert!(!laptop.merge_from_disk().unwrap().needs_save);
    assert!(desktop.get(&token).is_some());
    assert!(laptop.get(&token).is_some());
}

#[test]
fn undo_leaves_an_item_that_returned_with_a_later_edit() {
    let dir = TestDir::new("merge-undo-edited");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    desktop.delete_and_save(&key("acme.api.token")).unwrap();
    edit(&mut laptop, "acme.api.token", "edited", FAST_CLOCK);
    assert!(laptop.merge_from_disk().unwrap().needs_save);
    laptop.save().unwrap();
    desktop.merge_from_disk().unwrap();
    desktop.undo_delete().unwrap();
    assert_eq!(value(&desktop, "acme.api.token").as_deref(), Some("edited"));
}

#[test]
fn undo_shares_a_key_taken_meanwhile_like_a_merge() {
    let dir = TestDir::new("merge-undo-key");
    let (mut desktop, mut laptop) = two_pcs(&dir);
    let token = key("acme.api.token");
    desktop.delete_and_save(&token).unwrap();
    laptop.merge_from_disk().unwrap();
    laptop.insert(&item("acme.api.token", "newer", 5)).unwrap();
    laptop.save().unwrap();
    desktop.merge_from_disk().unwrap();
    assert_eq!(desktop.undo_delete().unwrap(), token);
    assert_eq!(value(&desktop, "acme.api.token").as_deref(), Some("first"));
    assert_eq!(
        value(&desktop, "acme.api.token_2").as_deref(),
        Some("newer")
    );
}

#[test]
fn undo_brings_back_attachments_and_history() {
    let dir = TestDir::new("merge-undo-attachment");
    let (mut desktop, _) = two_pcs(&dir);
    let token = key("acme.api.token");
    edit(&mut desktop, "acme.api.token", "second", 1);
    desktop
        .entry_mut(&token)
        .unwrap()
        .add_attachment("notes.txt", Value::unprotected(b"fake file".to_vec()));
    desktop.save().unwrap();
    desktop.delete_and_save(&token).unwrap();
    assert_eq!(desktop.db.num_attachments(), 0);
    desktop.undo_delete().unwrap();

    let reopened = Vault::open(&dir.vault_path(), PASSWORD).unwrap();
    let id = reopened.find(&token).unwrap();
    let entry = reopened.db.entry(id).unwrap();
    assert_eq!(entry.attachments().count(), 1);
    assert_eq!(
        value(&reopened, "acme.api.token").as_deref(),
        Some("second")
    );
    assert!(old_values(&reopened, "acme.api.token").contains(&"first".to_string()));
}
