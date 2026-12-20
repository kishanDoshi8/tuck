//! Built-in data tables, kept in one place so they are easy to review and
//! extend. Logic lives in the modules that use them.
//!
//! - [`ABBREVIATIONS`]: defaults for the search abbreviation table, which
//!   users can change at runtime (see [`crate::abbrev::Abbreviations`]).
//! - [`TYPE_FIELDS`]: field names suggested by value type when saving
//!   ([`crate::suggest`]).
//! - The rest are fixed detection rules used by [`crate::detect`].
//!
//! Entries are lowercase unless the source format is case-sensitive
//! (token prefixes).

/// One row of the abbreviation table (docs/SPEC.md, "Abbreviation table").
#[derive(Debug, Clone, Copy)]
pub struct AbbreviationRow {
    /// Stable name for the row, stored when the user turns it off
    /// (docs/decisions/0011). Never change it once released.
    pub id: &'static str,
    /// What the user types, e.g. `pw`.
    pub shorts: &'static [&'static str],
    /// The words it stands for in keys, e.g. `password`.
    pub expansions: &'static [&'static str],
    /// A key segment containing one of these names is secret by default.
    pub secret: bool,
}

/// v1 defaults for the abbreviation table.
pub const ABBREVIATIONS: &[AbbreviationRow] = &[
    AbbreviationRow {
        id: "password",
        shorts: &["pw", "pwd", "pass"],
        expansions: &["password"],
        secret: true,
    },
    AbbreviationRow {
        id: "secret",
        shorts: &["sec"],
        expansions: &["secret"],
        secret: true,
    },
    AbbreviationRow {
        id: "token",
        shorts: &["tok"],
        expansions: &["token"],
        secret: true,
    },
    AbbreviationRow {
        id: "key",
        shorts: &["key"],
        expansions: &["key", "api_key"],
        secret: true,
    },
    AbbreviationRow {
        id: "email",
        shorts: &["em"],
        expansions: &["email"],
        secret: false,
    },
    AbbreviationRow {
        id: "user",
        shorts: &["usr", "u"],
        expansions: &["user", "username"],
        secret: false,
    },
    AbbreviationRow {
        id: "database",
        shorts: &["db"],
        expansions: &["database"],
        secret: false,
    },
    AbbreviationRow {
        id: "client_id",
        shorts: &["cid"],
        expansions: &["client_id"],
        secret: false,
    },
    AbbreviationRow {
        id: "url",
        shorts: &["url", "link"],
        expansions: &["url", "link"],
        secret: false,
    },
    AbbreviationRow {
        id: "environment",
        shorts: &["env"],
        expansions: &["environment"],
        secret: false,
    },
];

/// Choices for how long a copied value stays on the clipboard, in seconds
/// (docs/SPEC.md, "Retrieval and clipboard hygiene"). There is no "never":
/// clearing is part of clipboard hygiene, so a value always leaves.
pub const CLIPBOARD_CLEAR_CHOICES: &[u32] = &[10, 15, 30, 60, 120, 300];

/// The clear time when none is set, or the one set is not a choice.
pub const DEFAULT_CLIPBOARD_CLEAR: u32 = 30;

/// Choices for deleting expired items automatically, in days after each
/// item's expiry (docs/SPEC.md, "Expiry behavior"). Off unless chosen. Never
/// at the moment of expiry: tokens expire on their own, and a dated item is
/// often a reminder that should show as expired for a while.
pub const DELETE_EXPIRED_CHOICES: &[u32] = &[1, 7, 30, 90];

/// Field names typical for a value's type, suggested after a parent and a
/// `.` when saving (docs/decisions/0009). `kind` is the type's filter name
/// (`url` for `url:`); `secret_only` rows apply only to secret values.
#[derive(Debug, Clone, Copy)]
pub struct TypeFieldRow {
    /// The type's filter name, e.g. `url`.
    pub kind: &'static str,
    /// Only for values that are secret (plain text that is a password).
    pub secret_only: bool,
    /// The usual field names, best first.
    pub fields: &'static [&'static str],
}

/// Field suggestions by value type.
pub const TYPE_FIELDS: &[TypeFieldRow] = &[
    TypeFieldRow {
        kind: "url",
        secret_only: false,
        fields: &["url"],
    },
    TypeFieldRow {
        kind: "email",
        secret_only: false,
        fields: &["email"],
    },
    TypeFieldRow {
        kind: "ip",
        secret_only: false,
        fields: &["host"],
    },
    TypeFieldRow {
        kind: "jwt",
        secret_only: false,
        fields: &["token"],
    },
    TypeFieldRow {
        kind: "token",
        secret_only: false,
        fields: &["token"],
    },
    TypeFieldRow {
        kind: "conn",
        secret_only: false,
        fields: &["url"],
    },
    TypeFieldRow {
        kind: "key",
        secret_only: false,
        fields: &["private_key"],
    },
    TypeFieldRow {
        kind: "uuid",
        secret_only: false,
        fields: &["id"],
    },
    TypeFieldRow {
        kind: "text",
        secret_only: true,
        fields: &["password", "secret"],
    },
];

/// Known token prefixes (`token:`). Case-sensitive. Grow from public
/// secret-scanner rules such as gitleaks.
pub const TOKEN_PREFIXES: &[&str] = &[
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "rk_test_",
    "xoxb-",
    "xoxp-",
    "npm_",
    "AKIA",
    "AIza",
];

/// Commands whose `-p` flag takes the password attached (`mysql -pfake`), so a
/// command with it is secret. Elsewhere `-p` usually means port.
pub const PASSWORD_SHORT_FLAG_BINARIES: &[&str] = &[
    "mysql",
    "mysqldump",
    "mysqladmin",
    "mariadb",
    "mariadb-dump",
];

/// First words that mark a value as a command (`cmd:`).
pub const COMMAND_BINARIES: &[&str] = &[
    "ssh",
    "scp",
    "sftp",
    "rsync",
    "curl",
    "wget",
    "docker",
    "docker-compose",
    "podman",
    "kubectl",
    "helm",
    "git",
    "psql",
    "mysql",
    "mongosh",
    "redis-cli",
    "sqlcmd",
    "npm",
    "npx",
    "yarn",
    "pnpm",
    "pip",
    "python",
    "node",
    "cargo",
    "dotnet",
    "az",
    "aws",
    "gcloud",
    "terraform",
    "ansible",
    "sudo",
    "make",
];

/// URI schemes that mark a value as a connection string (`conn:`).
pub const CONNECTION_SCHEMES: &[&str] = &[
    "postgres",
    "postgresql",
    "mysql",
    "mariadb",
    "mongodb",
    "mongodb+srv",
    "redis",
    "rediss",
    "amqp",
    "amqps",
    "mssql",
    "sqlserver",
    "oracle",
];

/// Keys in `Server=...;Password=...` strings that name the host (`conn:`).
pub const CONNECTION_HOST_KEYS: &[&str] = &[
    "server",
    "data source",
    "host",
    "hostname",
    "address",
    "addr",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn all_lowercase(words: &[&str]) -> bool {
        words
            .iter()
            .all(|w| !w.chars().any(|c| c.is_ascii_uppercase()))
    }

    #[test]
    fn case_insensitive_tables_are_lowercase() {
        assert!(all_lowercase(COMMAND_BINARIES));
        assert!(all_lowercase(PASSWORD_SHORT_FLAG_BINARIES));
        assert!(all_lowercase(CONNECTION_SCHEMES));
        assert!(all_lowercase(CONNECTION_HOST_KEYS));
        for row in ABBREVIATIONS {
            assert!(all_lowercase(row.shorts), "{row:?}");
            assert!(all_lowercase(row.expansions), "{row:?}");
        }
    }

    #[test]
    fn abbreviation_ids_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for row in ABBREVIATIONS {
            assert!(seen.insert(row.id), "duplicate id {:?}", row.id);
        }
    }

    #[test]
    fn no_short_is_listed_twice() {
        let mut seen = std::collections::HashSet::new();
        for short in ABBREVIATIONS.iter().flat_map(|row| row.shorts) {
            assert!(seen.insert(*short), "duplicate short {short:?}");
        }
    }
}
