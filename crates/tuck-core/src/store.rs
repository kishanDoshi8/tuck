//! The encrypted vault.
//!
//! Plan (see docs/decisions/0001-use-kdbx.md): store entries in a KeePass
//! KDBX 4 file through the `keepass` crate. No custom crypto. Add the
//! dependency when you start here, and keep tests on temporary vaults with
//! fake data (never a real `.kdbx`).
//!
//! Not started yet. Questions to answer in docs/SPEC.md first: how a dotted
//! key maps to KeePass groups/titles, where expiry and kind are stored, and
//! how the master password is obtained and kept in memory.

use std::fmt;
use std::time::SystemTime;

use crate::detect::ValueKind;
use crate::key::Key;

/// One saved value.
///
/// `Debug` is written by hand instead of derived so that `{:?}` can never
/// print the value: a derived `Debug` would leak secrets into logs and panic
/// messages. (Later the value should also be wiped from memory on drop.)
#[derive(Clone)]
pub struct Entry {
    pub key: Key,
    pub value: String,
    pub kind: ValueKind,
    pub secret: bool,
    pub expires_at: Option<SystemTime>,
}

impl fmt::Debug for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Entry")
            .field("key", &self.key)
            .field("value", &"<redacted>")
            .field("kind", &self.kind)
            .field("secret", &self.secret)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}
