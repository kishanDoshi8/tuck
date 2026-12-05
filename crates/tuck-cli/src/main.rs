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
use tuck_core::abbrev::Abbreviations;
use tuck_core::detect::detect;
use tuck_core::key::Key;
use tuck_core::parse::parse_save_input;
use tuck_core::search::matches;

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
    }

    Ok(())
}
