//! Core logic for the vault: everything that can be tested without a UI,
//! a clipboard, a hotkey or an OS.
//!
//! Modules:
//! - [`key`]: dotted keys like `stripe.test.secret_key` and their validation
//! - [`parse`]: the save box input, key plus modifiers (`*`, `!`, `@2h`)
//! - [`detect`]: guess what a value is (JWT, connection string, IP, URL, ...)
//! - [`query`]: the search box input, free-text terms plus filters (`ip:`, `*`, `@`)
//! - [`search`]: per-segment fuzzy matching and ranking (`pw postgres` finds `postgres.local.password`)
//! - [`close`]: close matches, looser rules when search finds little (typos, `production` for `prod`)
//! - [`picks`]: learning from the items picked for each query
//! - [`abbrev`]: the user-editable abbreviation table and the secret-by-name rule
//! - [`notes`]: note file names, titles and line endings (notes are plain files outside the vault)
//! - [`suggest`]: key suggestions while saving, towards the words the vault already uses
//! - [`store`]: the encrypted KDBX vault
//! - [`tables`]: all built-in data tables in one place
//!
//! docs/SPEC.md is the source of truth for the rules each module implements.

// Every public item is documented; CI checks it with -D warnings.
#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod abbrev;
pub mod close;
pub mod detect;
pub mod key;
pub mod notes;
pub mod parse;
pub mod picks;
pub mod query;
pub mod search;
pub mod store;
pub mod suggest;
pub mod tables;
