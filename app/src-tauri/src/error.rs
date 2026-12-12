//! Errors returned to the frontend: a stable code the UI can react to, and
//! a message for people. Messages never contain values.

use serde::Serialize;
use tuck_core::key::KeyError;
use tuck_core::parse::ParseError;
use tuck_core::query::QueryError;
use tuck_core::store::StoreError;

/// What kind of failure a command hit. The frontend decides what to do from
/// this (e.g. show the unlock screen on `Locked`), never from the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// The vault is locked; unlock first.
    Locked,
    /// The master password does not open the vault.
    WrongPassword,
    /// No item with that key.
    NotFound,
    /// An item or file with that name already exists.
    AlreadyExists,
    /// A key, value or password the command cannot accept.
    InvalidInput,
    /// The vault file changed on disk since it was opened.
    ChangedOnDisk,
    /// A system feature (Windows Hello, auto-paste) cannot be used right now.
    Unavailable,
    /// Anything else: I/O, a damaged vault, a bug.
    Internal,
}

/// The error type of every command.
#[derive(Debug, Serialize)]
pub struct CommandError {
    /// What the frontend branches on.
    pub code: ErrorCode,
    /// For people; never holds a value.
    pub message: String,
}

/// `message` as the app shows it: starting with a capital letter. Errors from
/// the core and from libraries start in lower case (the Rust convention, so
/// they read well inside other messages); the user sees them on their own.
pub fn sentence(message: &str) -> String {
    let mut chars = message.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The result type of every command.
pub type CommandResult<T> = Result<T, CommandError>;

impl CommandError {
    /// An error with `code`. Internal, unavailable and changed-on-disk
    /// errors are also logged; the others are everyday events or carry key
    /// names, which the log never holds.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        let message = message.into();
        // Only failures worth a bug report. The other codes are everyday
        // events (locked, wrong password) or carry key names and user input
        // (not found, already exists, invalid input), which the log never holds.
        if matches!(
            code,
            ErrorCode::Internal | ErrorCode::Unavailable | ErrorCode::ChangedOnDisk
        ) {
            crate::log::error(&format!("{code:?}: {message}"));
        }
        Self {
            code,
            message: sentence(&message),
        }
    }

    /// The vault is locked: the frontend shows the unlock form.
    pub fn locked() -> Self {
        Self::new(ErrorCode::Locked, "the vault is locked")
    }

    /// A failure that is not the user's doing (I/O, a bug).
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    /// No item has `key`, perhaps deleted in another window.
    pub fn not_found(key: &tuck_core::key::Key) -> Self {
        Self::new(ErrorCode::NotFound, format!("no item has the key {key}"))
    }
}

impl From<StoreError> for CommandError {
    fn from(error: StoreError) -> Self {
        let code = match error {
            StoreError::WrongPassword => ErrorCode::WrongPassword,
            StoreError::NotFound(_) | StoreError::NothingToUndo => ErrorCode::NotFound,
            StoreError::AlreadyExists(_) | StoreError::Duplicate(_) => ErrorCode::AlreadyExists,
            StoreError::ChangedOnDisk => ErrorCode::ChangedOnDisk,
            StoreError::UnsupportedFormat => ErrorCode::InvalidInput,
            _ => ErrorCode::Internal,
        };
        Self::new(code, error.to_string())
    }
}

impl From<KeyError> for CommandError {
    fn from(error: KeyError) -> Self {
        Self::new(ErrorCode::InvalidInput, error.to_string())
    }
}

impl From<ParseError> for CommandError {
    fn from(error: ParseError) -> Self {
        Self::new(ErrorCode::InvalidInput, error.to_string())
    }
}

impl From<QueryError> for CommandError {
    fn from(error: QueryError) -> Self {
        Self::new(ErrorCode::InvalidInput, error.to_string())
    }
}

/// Failures from app code (clipboard, config file, Windows APIs).
impl From<anyhow::Error> for CommandError {
    fn from(error: anyhow::Error) -> Self {
        Self::internal(format!("{error:#}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_start_with_a_capital_letter() {
        assert_eq!(sentence("the vault is locked"), "The vault is locked");
        assert_eq!(sentence("Already capital"), "Already capital");
        assert_eq!(sentence("`key` quoted"), "`key` quoted");
        assert_eq!(sentence(""), "");
        assert_eq!(
            CommandError::new(ErrorCode::NotFound, "no item has the key a.b").message,
            "No item has the key a.b"
        );
    }

    #[test]
    fn store_errors_map_to_codes() {
        assert_eq!(
            CommandError::from(StoreError::WrongPassword).code,
            ErrorCode::WrongPassword
        );
        assert_eq!(
            CommandError::from(StoreError::Duplicate(String::from(
                "stripe.test.secret_key"
            )))
            .code,
            ErrorCode::AlreadyExists
        );
        assert_eq!(
            CommandError::from(StoreError::Inconsistent).code,
            ErrorCode::Internal
        );
    }

    #[test]
    fn errors_serialize_as_code_and_message() {
        let json = serde_json::to_value(CommandError::locked()).unwrap();
        assert_eq!(json["code"], "locked");
        assert_eq!(json["message"], "The vault is locked");
    }
}
