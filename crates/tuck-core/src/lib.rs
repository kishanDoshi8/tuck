//! Core logic for the vault: everything that can be tested without a UI,
//! a clipboard, a hotkey or an OS.
//!
//! Modules:
//! - [`key`]: dotted keys like `stripe.test.secret_key` and their validation
//! - [`parse`]: the save box input, key plus modifiers (`*`, `!`, `@2h`)
//! - [`detect`]: guess what a value is (JWT, connection string, IP, URL, ...)
//! - [`search`]: per-segment fuzzy matching (`postgres.pw` finds `postgres.local.password`)
//! - [`abbrev`]: the user-editable abbreviation table and the secret-by-name rule
//! - [`store`]: the encrypted KDBX vault
//! - [`tables`]: all built-in data tables in one place
//!
//! docs/SPEC.md is the source of truth for the rules each module implements.

#![forbid(unsafe_code)]

pub mod abbrev;
pub mod detect;
pub mod key;
pub mod parse;
pub mod query;
pub mod search;
pub mod store;
pub mod tables;
