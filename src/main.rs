use clap::{Parser, Subcommand};
use serde_json::json;
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(version, about = "Manage a local Sencias store")]
struct Cli {
    /// Store file [default: ~/.sencias/store.sqlite3]
    #[arg(long, global = true, value_name = "FILE")]
    store: Option<PathBuf>,
    /// Print machine-readable results
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a private store or verify an existing one
    Init,
    /// Show the store identity and schema version
    Status,
    /// Run a full SQLite integrity check
    Doctor,
}

fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    let path = sencias::store_path(cli.store)?;
    let (command, result) = match cli.command {
        Command::Init => ("init", sencias::init(&path)),
        Command::Status => ("status", sencias::status(&path)),
        Command::Doctor => ("doctor", sencias::doctor(&path)),
    };
    let path = path.display().to_string();
    let store = result.map_err(|err| format!("{command}: {path}: {err}"))?;
    if cli.json {
        println!(
            "{}",
            json!({"command": command, "ok": true, "store": path,
            "store_id": store.id, "schema_version": store.schema_version})
        );
    } else {
        println!(
            "{command}: ok\nStore: {path}\nStore ID: {}\nSchema version: {}",
            store.id, store.schema_version
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            if json {
                eprintln!("{}", json!({"ok": false, "error": err.to_string()}));
            } else {
                eprintln!("{err}");
            }
            ExitCode::FAILURE
        }
    }
}
