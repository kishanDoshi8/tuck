//! Core logic for the vault: everything that can be tested without a UI,
//! a clipboard, a hotkey or an OS.
//!
//! Modules (each one is a stub for you to implement):
//! - [`key`]: dotted keys like `stripe.test.secret_key` and their validation
//! - [`parse`]: the save box input, key plus modifiers (`*`, `!`, `@2h`)
//! - [`detect`]: guess what a value is (JWT, connection string, IP, URL, ...)
//! - [`search`]: per-segment fuzzy matching (`postgres.pw` finds `postgres.local.password`)
//! - [`store`]: the encrypted KDBX vault
//!
//! docs/SPEC.md is the source of truth for the rules each module implements.
//!
//! The example tests are marked `#[ignore]`. List them with
//! `cargo test -p tuck-core -- --ignored`, and delete the `#[ignore]` line
//! of a test when you start working on it.

pub mod detect;
pub mod key;
pub mod parse;
pub mod search;
pub mod store;

#[cfg(test)]
mod tests {
    /// Not an exercise: proves the test harness runs, so `cargo test`
    /// always has at least one passing test.
    #[test]
    fn test_harness_runs() {
        assert_eq!(1 + 1, 2);
    }
}
