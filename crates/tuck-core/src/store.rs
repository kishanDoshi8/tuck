//! The encrypted vault (docs/SPEC.md, "Data model" and "Security model").
//!
//! Plan (see docs/decisions/0001-use-kdbx.md):
//! - one KeePass KDBX 4 file (Argon2id + ChaCha20) via the `keepass` crate;
//!   no custom crypto
//! - each item is a KDBX entry: title = key, password = value, kind and
//!   aliases in custom fields, expiry in the native KDBX expiry field
//! - writes are atomic: write a temp file, then rename it over the vault
//! - decrypted values wiped from memory with `zeroize` (ask before adding)
//!
//! Not started yet. Add `keepass` when you begin here, and test only on
//! temporary vaults with fake data (never a real `.kdbx`).

use std::fmt;
use std::time::SystemTime;

use crate::detect::ValueKind;
use crate::key::Key;

/// One saved item: exactly one value under one dotted key.
///
/// `Debug` is written by hand instead of derived so that `{:?}` can never
/// print the value: a derived `Debug` would leak secrets into logs and panic
/// messages.
#[derive(Clone)]
pub struct Entry {
    pub key: Key,
    /// Stored exactly as saved.
    pub value: String,
    pub kind: ValueKind,
    /// Masked in the UI.
    pub secret: bool,
    /// Past this time the item is stale (dimmed), never deleted automatically.
    pub expires_at: Option<SystemTime>,
    /// Extra names search should match, e.g. `db`, `pg`.
    pub aliases: Vec<String>,
    pub note: Option<String>,
    pub created_at: SystemTime,
    pub updated_at: SystemTime,
    pub last_used_at: Option<SystemTime>,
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
            .field("note", &self.note)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .field("last_used_at", &self.last_used_at)
            .finish()
    }
}
