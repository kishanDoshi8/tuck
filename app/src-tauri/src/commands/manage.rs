//! The management window's item commands: the tree, one item's details,
//! editing, renaming and deleting.

// Tauri passes `State` and `AppHandle` to commands by value.
#![allow(clippy::needless_pass_by_value)]

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tuck_core::detect::{ValueKind, detect};
use tuck_core::key::Key;
use tuck_core::parse::parse_expiry;
use tuck_core::picks::Picks;
use tuck_core::query::parse_query;
use tuck_core::search;
use tuck_core::store::{Entry, Vault};
use zeroize::Zeroizing;

use super::items::{filter_names, preview};
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

/// Opens the management window (tray menu, Ctrl+O in the popup), with
/// `select` selected. Hides the popup first: the two never compete for focus.
/// Async because creating a window from a synchronous command deadlocks on
/// Windows.
#[tauri::command]
pub async fn open_manager(app: AppHandle, select: Option<String>) -> CommandResult<()> {
    crate::popup::hide(&app);
    crate::manager::open(&app, select.as_deref())
        .map_err(|e| CommandError::internal(format!("cannot open the window: {e}")))
}

/// One item in the tree. Like the popup's rows, never a value; the tree does
/// not need previews at all.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeItem {
    key: String,
    /// Per key segment, the character positions the filter matched.
    highlights: Vec<Vec<usize>>,
    kind: &'static str,
    secret: bool,
    expired: bool,
}

/// The items for the tree, best match first, and the filters for chips.
#[derive(Serialize)]
pub struct TreeItems {
    items: Vec<TreeItem>,
    filters: Vec<&'static str>,
}

/// All items matching the filter box, with the popup's ranked search. Unlike
/// the popup there is no limit: the tree shows the whole vault.
#[tauri::command]
pub fn list_items(state: State<'_, AppState>, query: &str) -> CommandResult<TreeItems> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or_else(CommandError::locked)?;
    let query = parse_query(query)?;
    let abbreviations = vault.abbreviations();
    let entries = vault.entries();
    let now = SystemTime::now();
    // The tree shows what the filter text matches; picks only reorder the
    // popup's results, where order matters.
    let items = search::search(&query, &entries, &abbreviations, &Picks::default(), now)
        .into_iter()
        .map(|hit| TreeItem {
            key: hit.entry.key.to_string(),
            highlights: hit.highlights,
            kind: hit.entry.kind.filter_name(),
            secret: hit.entry.secret,
            expired: hit.entry.is_expired(now),
        })
        .collect();
    Ok(TreeItems {
        items,
        filters: filter_names(&query),
    })
}

/// Everything the details pane shows about one item, except a secret value.
/// Times are milliseconds since 1970 (what JavaScript's `Date` takes).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDetails {
    key: String,
    kind: &'static str,
    secret: bool,
    expires_at: Option<u64>,
    expired: bool,
    /// When automatic deletion of expired items will delete it; `None`
    /// without an expiry or with that setting off.
    deletes_at: Option<u64>,
    aliases: Vec<String>,
    comment: Option<String>,
    created_at: u64,
    updated_at: u64,
    last_used_at: Option<u64>,
    /// First line of the value, shortened; `None` for secrets. The full
    /// value comes only from `reveal`.
    preview: Option<String>,
}

#[tauri::command]
pub fn get_item(state: State<'_, AppState>, key: &str) -> CommandResult<ItemDetails> {
    let key = Key::parse(key)?;
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or_else(CommandError::locked)?;
    let entry = vault
        .get(&key)
        .ok_or_else(|| CommandError::not_found(&key))?;
    Ok(ItemDetails {
        key: entry.key.to_string(),
        kind: entry.kind.filter_name(),
        secret: entry.secret,
        expires_at: entry.expires_at.map(millis),
        expired: entry.is_expired(SystemTime::now()),
        deletes_at: entry
            .expires_at
            .zip(vault.delete_expired_after_days())
            .map(|(at, days)| millis(Vault::deleted_at(at, days))),
        aliases: entry.aliases.clone(),
        comment: entry.comment.clone(),
        created_at: millis(entry.created_at),
        updated_at: millis(entry.updated_at),
        last_used_at: entry.last_used_at.map(millis),
        preview: (!entry.secret).then(|| preview(&entry.value)),
    })
}

/// One item in a branch's overview: what a row shows, never a secret value.
/// Times are milliseconds since 1970.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchItem {
    key: String,
    kind: &'static str,
    secret: bool,
    expires_at: Option<u64>,
    expired: bool,
    last_used_at: Option<u64>,
    /// First line of the value, shortened; `None` for secrets.
    preview: Option<String>,
}

/// Every item at or below `path`, sorted by key: the branch pane's overview.
/// The whole vault, not only what the filter box shows, so the overview
/// answers "what do I have for acme.staging?" whatever is typed there.
#[tauri::command]
pub fn branch_items(state: State<'_, AppState>, path: &str) -> CommandResult<Vec<BranchItem>> {
    let branch = Key::parse(path)?;
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or_else(CommandError::locked)?;
    let now = SystemTime::now();
    let mut entries: Vec<Entry> = vault
        .entries()
        .into_iter()
        .filter(|entry| entry.key.is_within(&branch))
        .collect();
    entries.sort_by_key(|entry| entry.key.to_string().to_lowercase());
    Ok(entries
        .iter()
        .map(|entry| BranchItem {
            key: entry.key.to_string(),
            kind: entry.kind.filter_name(),
            secret: entry.secret,
            expires_at: entry.expires_at.map(millis),
            expired: entry.is_expired(now),
            last_used_at: entry.last_used_at.map(millis),
            preview: (!entry.secret).then(|| preview(&entry.value)),
        })
        .collect())
}

/// How the details form changes the expiry.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "change", rename_all = "camelCase")]
pub enum ExpiryChange {
    Keep,
    Clear,
    /// The save box's grammar without the `@`: `2h`, `7d`, `2027-03-31`.
    Set {
        text: String,
    },
}

/// The details form as saved. Everything is sent, changed or not, except
/// the value (only when edited) and the type (only when picked by hand).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemUpdate {
    key: String,
    /// A type filter name (`ip`, `url`, ...) picked by hand; `None` keeps the
    /// type, or detects it again when the value changed.
    kind: Option<String>,
    secret: bool,
    expiry: ExpiryChange,
    aliases: Vec<String>,
    comment: String,
    /// The new value; `None` when the user did not edit it. Moved into a
    /// `Zeroizing` as soon as the command runs.
    value: Option<String>,
    /// Seconds east of UTC, for an expiry date (see `save_item`).
    utc_offset_seconds: i32,
}

/// Saves the details form for the item `key`, renaming it if the key
/// changed. Returns the key it is saved under. Async: encrypting the vault
/// takes about half a second.
#[tauri::command]
pub async fn update_item(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
    mut update: ItemUpdate,
) -> CommandResult<String> {
    let value = update.value.take().map(Zeroizing::new);
    let old_key = Key::parse(&key)?;
    let new_key = {
        let mut guard = state.vault()?;
        let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
        let entry = vault
            .get(&old_key)
            .ok_or_else(|| CommandError::not_found(&old_key))?;
        // Everything is checked before the vault changes, so a bad field
        // leaves nothing half-applied.
        let updated = apply_update(
            &entry,
            &update,
            value.as_deref().map(String::as_str),
            SystemTime::now(),
        )?;
        // One step, so a rename and an edit file one version in the history.
        vault.change_and_save(|vault| -> CommandResult<()> {
            vault.update_renamed(&old_key, &updated)?;
            Ok(())
        })?;
        updated.key.to_string()
    };
    super::notify_changed(&app);
    Ok(new_key)
}

/// Renames a branch: every key that is `from` or starts with it.
/// Returns how many items were renamed.
#[tauri::command]
pub async fn rename_branch(
    app: AppHandle,
    state: State<'_, AppState>,
    from: String,
    to: String,
) -> CommandResult<usize> {
    let from = Key::parse(&from)?;
    let to = Key::parse(to.trim())?;
    let count = {
        let mut guard = state.vault()?;
        let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
        vault.change_and_save(|vault| vault.rename_branch(&from, &to))?
    };
    super::notify_changed(&app);
    Ok(count)
}

/// Deletes the item; the window asks first. It can be undone until the next
/// save (`undo_delete`), and the vault's rolling backups still hold it until
/// they rotate out.
#[tauri::command]
pub async fn delete_item(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
) -> CommandResult<()> {
    let key = Key::parse(&key)?;
    {
        let mut guard = state.vault()?;
        let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
        vault.delete_and_save(&key)?;
    }
    super::notify_changed(&app);
    Ok(())
}

/// What the last delete removed, while it can be undone.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoableDelete {
    keys: Vec<String>,
    /// Deleted automatically because they had expired.
    expired: bool,
}

/// The items the last delete removed, while it can be undone (nothing
/// saved since). Asked again after every change.
#[tauri::command]
pub fn undoable_delete(state: State<'_, AppState>) -> CommandResult<Option<UndoableDelete>> {
    let guard = state.vault()?;
    let vault = guard.as_ref().ok_or_else(CommandError::locked)?;
    Ok(vault.undoable_delete().map(|undo| UndoableDelete {
        keys: undo.keys.iter().map(ToString::to_string).collect(),
        expired: undo.expired,
    }))
}

/// Brings back the items the last delete removed; returns the first key.
#[tauri::command]
pub async fn undo_delete(app: AppHandle, state: State<'_, AppState>) -> CommandResult<String> {
    let key = {
        let mut guard = state.vault()?;
        let vault = guard.as_mut().ok_or_else(CommandError::locked)?;
        vault.undo_delete()?
    };
    super::notify_changed(&app);
    Ok(key.to_string())
}

/// The item as it will be saved: `entry` with the form's fields applied.
/// Pure, so the rules are easy to test.
/// `value` is the edited value, if the user edited it.
fn apply_update(
    entry: &Entry,
    update: &ItemUpdate,
    value: Option<&str>,
    now: SystemTime,
) -> CommandResult<Entry> {
    let mut updated = entry.clone();
    updated.key = Key::parse(update.key.trim())?;

    let new_value = value.filter(|value| *value != entry.value.as_str());
    if let Some(value) = new_value {
        if value.trim().is_empty() {
            return Err(invalid("the value is empty"));
        }
        updated.value = Zeroizing::new(value.to_string());
    }
    updated.kind = match &update.kind {
        Some(name) => ValueKind::from_filter_name(name)
            .ok_or_else(|| invalid(format!("unknown type {name}")))?,
        None if new_value.is_some() => detect(&updated.value),
        None => entry.kind,
    };
    updated.secret = update.secret;

    updated.expires_at = match &update.expiry {
        ExpiryChange::Keep => entry.expires_at,
        ExpiryChange::Clear => None,
        ExpiryChange::Set { text } => {
            let text = text.trim().trim_start_matches('@');
            Some(parse_expiry(text)?.resolve(now, update.utc_offset_seconds))
        }
    };

    updated.aliases = clean_aliases(&update.aliases)?;
    let comment = update.comment.trim();
    updated.comment = (!comment.is_empty()).then(|| comment.to_string());
    updated.updated_at = now;
    Ok(updated)
}

/// Trimmed, without empty or repeated (ignoring case) aliases. The vault
/// stores aliases one per line, so an alias cannot contain a line break.
fn clean_aliases(aliases: &[String]) -> CommandResult<Vec<String>> {
    let mut clean: Vec<String> = Vec::new();
    for alias in aliases {
        let alias = alias.trim();
        if alias.contains(['\n', '\r']) {
            return Err(invalid("an alias cannot contain a line break"));
        }
        if !alias.is_empty() && !clean.iter().any(|a| a.eq_ignore_ascii_case(alias)) {
            clean.push(alias.to_string());
        }
    }
    Ok(clean)
}

fn millis(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::InvalidInput, message)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn entry() -> Entry {
        let mut entry = Entry::new(
            Key::parse("postgres.local.host").unwrap(),
            "203.0.113.10:5432",
            ValueKind::Ip,
            false,
        );
        entry.aliases = vec![String::from("db")];
        entry.comment = Some(String::from("docker compose"));
        entry.expires_at = Some(UNIX_EPOCH + Duration::from_secs(2_000_000_000));
        entry
    }

    /// The form as loaded: nothing changed.
    fn unchanged() -> ItemUpdate {
        ItemUpdate {
            key: String::from("postgres.local.host"),
            kind: None,
            secret: false,
            expiry: ExpiryChange::Keep,
            aliases: vec![String::from("db")],
            comment: String::from("docker compose"),
            value: None,
            utc_offset_seconds: 0,
        }
    }

    fn now() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_900_000_000)
    }

    #[test]
    fn an_unchanged_form_keeps_everything_but_the_update_time() {
        let updated = apply_update(&entry(), &unchanged(), None, now()).unwrap();
        assert_eq!(updated.key.to_string(), "postgres.local.host");
        assert_eq!(updated.kind, ValueKind::Ip);
        assert_eq!(updated.expires_at, entry().expires_at);
        assert_eq!(updated.aliases, ["db"]);
        assert_eq!(updated.comment.as_deref(), Some("docker compose"));
        assert_eq!(updated.updated_at, now());
    }

    #[test]
    fn a_new_value_is_detected_again_unless_a_type_was_picked() {
        let mut update = unchanged();
        let url = Some("https://example.com/db");
        let updated = apply_update(&entry(), &update, url, now()).unwrap();
        assert_eq!(updated.kind, ValueKind::Url);
        assert_eq!(updated.value.as_str(), "https://example.com/db");

        update.kind = Some(String::from("text"));
        let picked = apply_update(&entry(), &update, url, now()).unwrap();
        assert_eq!(picked.kind, ValueKind::Text);
    }

    #[test]
    fn the_same_value_sent_back_is_not_a_change() {
        let mut typed_by_hand = entry();
        typed_by_hand.kind = ValueKind::Text;
        let same = Some("203.0.113.10:5432");
        let updated = apply_update(&typed_by_hand, &unchanged(), same, now()).unwrap();
        assert_eq!(updated.kind, ValueKind::Text);
    }

    #[test]
    fn expiry_can_be_cleared_or_set_with_the_save_grammar() {
        let mut update = unchanged();
        update.expiry = ExpiryChange::Clear;
        assert_eq!(
            apply_update(&entry(), &update, None, now())
                .unwrap()
                .expires_at,
            None
        );

        update.expiry = ExpiryChange::Set {
            text: String::from("@2h"),
        };
        assert_eq!(
            apply_update(&entry(), &update, None, now())
                .unwrap()
                .expires_at,
            Some(now() + Duration::from_secs(7_200))
        );

        update.expiry = ExpiryChange::Set {
            text: String::from("soon"),
        };
        assert!(apply_update(&entry(), &update, None, now()).is_err());
    }

    #[test]
    fn aliases_and_note_are_cleaned_up() {
        let mut update = unchanged();
        update.aliases = vec![
            String::from(" pg "),
            String::new(),
            String::from("PG"),
            String::from("db"),
        ];
        update.comment = String::from("   ");
        let updated = apply_update(&entry(), &update, None, now()).unwrap();
        assert_eq!(updated.aliases, ["pg", "db"]);
        assert_eq!(updated.comment, None);
    }

    #[test]
    fn bad_input_is_rejected() {
        let mut update = unchanged();
        update.key = String::from("postgres local");
        assert!(apply_update(&entry(), &update, None, now()).is_err());

        assert!(apply_update(&entry(), &unchanged(), Some("  "), now()).is_err());

        let mut update = unchanged();
        update.kind = Some(String::from("nope"));
        assert!(apply_update(&entry(), &update, None, now()).is_err());
    }
}
