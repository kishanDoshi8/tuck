//! Throwaway CLI for trying tuck-core by hand. Not the real app.
//!
//! Examples (use fake data only):
//!   cargo run -p tuck-cli -- parse "*acme.staging.access_token @2h"
//!   cargo run -p tuck-cli -- detect 203.0.113.10:5432
//!   cargo run -p tuck-cli -- search stripe.sec stripe.test.secret_key github.work.token
//!
//! The real CLI (`tuck find stripe.sec`) is planned for later; see docs/SPEC.md.

use anyhow::Result;
use clap::{Parser, Subcommand};
use tuck_core::detect::detect;
use tuck_core::key::Key;
use tuck_core::parse::parse_save_input;
use tuck_core::search::matches;

/// clap's derive API builds the argument parser from this struct, similar to
/// picocli annotations in Java or System.CommandLine attributes in C#.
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
}

// `main` can return a Result: if it is an Err, Rust prints it and exits
// with a non-zero code. `?` returns early on errors, like a checked
// exception that is rethrown automatically.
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
            for raw in &keys {
                let key = Key::parse(raw)?;
                let mark = if matches(&query, &key) { "match" } else { "-" };
                println!("{mark:>5}  {key}");
            }
        }
    }

    Ok(())
}
