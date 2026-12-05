//! Throwaway CLI for trying tuck-core by hand. Not the real app.
//!
//! Examples (use fake data only):
//!   cargo run -p tuck-cli -- parse "*acme.staging.access_token @2h"
//!   cargo run -p tuck-cli -- detect 203.0.113.10:5432
//!   cargo run -p tuck-cli -- search stripe.sec stripe.test.secret_key github.work.token
//!   cargo run -p tuck-cli -- vault init scratch.kdbx
//!   cargo run -p tuck-cli -- vault add scratch.kdbx "postgres.local.host" 203.0.113.10:5432
//!   cargo run -p tuck-cli -- vault list scratch.kdbx pg.host
//!
//! The vault commands read the master password from stdin, and it is shown as
//! typed. Values given as arguments end up in shell history. Both are fine for
//! fake test vaults and are why this CLI must not be used with real data.
//!
//! The real CLI (`tuck find stripe.sec`) is planned for later; see docs/SPEC.md.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use tuck_core::abbrev::Abbreviations;
use tuck_core::detect::detect;
use tuck_core::key::Key;
use tuck_core::parse::{Date, Expiry, parse_save_input};
use tuck_core::search::matches;
use tuck_core::store::{Entry, Vault};

#[derive(Debug, Parser)]
#[command(version, about = "Try tuck-core from the command line")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Parse save box input, e.g. `*acme.staging.access_token @2h`
    Parse { input: String },
    /// Detect the kind of a value, e.g. `203.0.113.10:5432`
    Detect { value: String },
    /// Show which keys match a search query
    Search {
        query: String,
        #[arg(required = true)]
        keys: Vec<String>,
    },
    /// Work with a vault file (fake data only)
    Vault {
        #[command(subcommand)]
        command: VaultCommand,
    },
}

#[derive(Debug, Subcommand)]
enum VaultCommand {
    /// Create a new, empty vault
    Init { path: PathBuf },
    /// List items, optionally only those matching a search query
    List {
        path: PathBuf,
        query: Option<String>,
    },
    /// Save a value under save box input, e.g. `"*acme.staging.access_token @2h" fake-token`
    Add {
        path: PathBuf,
        input: String,
        value: String,
    },
    /// Show one item; the value is masked unless --show (which also counts as a use)
    Get {
        path: PathBuf,
        key: String,
        #[arg(long)]
        show: bool,
    },
    /// Delete an item
    Rm { path: PathBuf, key: String },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Parse { input } => {
            let request = parse_save_input(&input)?;
            println!("{request:#?}");
        }
        Command::Detect { value } => {
            println!("{:?}", detect(&value));
        }
        Command::Search { query, keys } => {
            let abbreviations = Abbreviations::default();
            for raw in &keys {
                let key = Key::parse(raw)?;
                let mark = if matches(&query, &key, &abbreviations) {
                    "match"
                } else {
                    "-"
                };
                let secret = if abbreviations.is_secret_name(&key) {
                    "  (secret name)"
                } else {
                    ""
                };
                println!("{mark:>5}  {key}{secret}");
            }
        }
        Command::Vault { command } => run_vault(command)?,
    }

    Ok(())
}

fn run_vault(command: VaultCommand) -> Result<()> {
    match command {
        VaultCommand::Init { path } => {
            let password = read_password()?;
            if password.is_empty() {
                bail!("the master password must not be empty");
            }
            Vault::create(&path, &password)?;
            println!("created {}", path.display());
        }
        VaultCommand::List { path, query } => {
            let vault = open(&path)?;
            let abbreviations = vault.abbreviations()?;
            let now = SystemTime::now();
            for entry in vault.entries() {
                if let Some(query) = &query
                    && !matches(query, &entry.key, &abbreviations)
                {
                    continue;
                }
                let secret = if entry.secret { "*" } else { " " };
                let stale = if entry.expires_at.is_some_and(|at| at <= now) {
                    "  (expired)"
                } else {
                    ""
                };
                println!(
                    "{secret} {:<40} {}{stale}",
                    entry.key.to_string(),
                    entry.kind.filter_name()
                );
            }
        }
        VaultCommand::Add { path, input, value } => {
            let request = parse_save_input(&input)?;
            let mut vault = open(&path)?;
            let abbreviations = vault.abbreviations()?;
            let kind = detect(&value);
            // Explicit `*` / `!` wins; otherwise the type or the key name decides
            // (docs/SPEC.md, "Saving").
            let secret = request.secret.unwrap_or_else(|| {
                kind.is_secret_by_default() || abbreviations.is_secret_name(&request.key)
            });
            let mut entry = Entry::new(request.key, &value, kind, secret);
            entry.expires_at = request.expiry.map(expiry_time);
            vault.insert(&entry)?;
            vault.save()?;
            println!(
                "saved {} as {}{}",
                entry.key,
                kind.filter_name(),
                if secret { " (secret)" } else { "" }
            );
        }
        VaultCommand::Get { path, key, show } => {
            let key = Key::parse(&key)?;
            let mut vault = open(&path)?;
            let entry = vault
                .get(&key)
                .with_context(|| format!("no item named {key}"))?;
            print_entry(&entry, show);
            if show {
                vault.mark_used(&key)?;
                vault.save()?;
            }
        }
        VaultCommand::Rm { path, key } => {
            let key = Key::parse(&key)?;
            let mut vault = open(&path)?;
            vault.remove(&key)?;
            vault.save()?;
            println!("removed {key}");
        }
    }
    Ok(())
}

fn open(path: &Path) -> Result<Vault> {
    let password = read_password()?;
    Vault::open(path, &password).with_context(|| format!("cannot open {}", path.display()))
}

/// Reads one line from stdin. Echoes, so piping works
/// (`echo fake-password-123 | tuck-cli vault list v.kdbx`); hiding input
/// would need a terminal crate, which this throwaway CLI does not justify.
fn read_password() -> Result<String> {
    eprint!("master password (fake vaults only, shown as typed): ");
    io::stderr().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

fn print_entry(entry: &Entry, show: bool) {
    let value = if show || !entry.secret {
        entry.value.as_str()
    } else {
        "********"
    };
    println!("key:      {}", entry.key);
    println!("value:    {value}");
    println!("type:     {}", entry.kind.filter_name());
    println!("secret:   {}", entry.secret);
    if let Some(at) = entry.expires_at {
        println!("expires:  {}", format_utc(at));
    }
    if !entry.aliases.is_empty() {
        println!("aliases:  {}", entry.aliases.join(", "));
    }
    if let Some(note) = &entry.note {
        println!("note:     {note}");
    }
    println!("created:  {}", format_utc(entry.created_at));
    println!("updated:  {}", format_utc(entry.updated_at));
    if let Some(at) = entry.last_used_at {
        println!("used:     {}", format_utc(at));
    }
}

/// A date expires at the end of that day (docs/SPEC.md, "Expiry values").
/// The spec says local time; this CLI uses UTC because finding the local
/// offset needs a time-zone crate. The app will use local time.
fn expiry_time(expiry: Expiry) -> SystemTime {
    match expiry {
        Expiry::After(duration) => SystemTime::now() + duration,
        Expiry::On(date) => {
            let days = u64::try_from(days_from_civil(date)).unwrap_or(0);
            UNIX_EPOCH + Duration::from_secs(days * 86_400 + 86_399)
        }
    }
}

/// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
fn days_from_civil(date: Date) -> i64 {
    let month = i64::from(date.month);
    let year = i64::from(date.year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_from_march + 2) / 5 + i64::from(date.day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// `YYYY-MM-DD HH:MM UTC` (inverse of [`days_from_civil`]).
fn format_utc(time: SystemTime) -> String {
    let seconds = time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let days = i64::try_from(seconds / 86_400).unwrap_or(0) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let minutes_of_day = (seconds % 86_400) / 60;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        minutes_of_day / 60,
        minutes_of_day % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: u16, month: u8, day: u8) -> Date {
        Date { year, month, day }
    }

    #[test]
    fn days_from_civil_known_dates() {
        assert_eq!(days_from_civil(date(1970, 1, 1)), 0);
        assert_eq!(days_from_civil(date(2000, 3, 1)), 11_017);
        assert_eq!(days_from_civil(date(2028, 2, 29)), 21_243);
    }

    #[test]
    fn format_utc_inverts_days_from_civil() {
        let at = expiry_time(Expiry::On(date(2027, 3, 31)));
        assert_eq!(format_utc(at), "2027-03-31 23:59 UTC");
        let leap = expiry_time(Expiry::On(date(2028, 2, 29)));
        assert_eq!(format_utc(leap), "2028-02-29 23:59 UTC");
    }
}
