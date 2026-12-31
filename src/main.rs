use clap::{Parser, Subcommand};
use sencias::identity::{self, Change, Statement};
use sencias::memory;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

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
    /// Snapshot the selected store to a new file
    Backup { destination: PathBuf },
    /// Restore a standalone backup to a new, explicitly selected --store FILE
    Restore { backup: PathBuf },
    /// Manage stored identity statements
    #[command(subcommand)]
    Identity(Identity),
    /// Save, correct and search local memory records
    #[command(subcommand)]
    Memory(Memory),
    /// Show bounded identity context for a new session
    Orient,
    /// Serve one existing store over MCP on stdin/stdout
    Mcp {
        /// Allow memory add, update and remove
        #[arg(long)]
        allow_memory_writes: bool,
        /// Allow text revisions of existing agent statements
        #[arg(long)]
        allow_agent_revisions: bool,
    },
}

#[derive(Subcommand)]
enum Memory {
    /// Save a new record with type, text and source
    Add { json_record: String },
    /// Read a current record
    Get { id: String },
    /// List current records, most recently updated first
    List {
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Match a whole tag or all literal text tokens
    Search {
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Replace text and/or tags with a JSON object
    Update { id: String, patch: String },
    /// Delete an unprotected record
    Remove { id: String },
    /// Export visible, unprotected memories to a new Markdown directory
    ExportMarkdown { directory: PathBuf },
}

fn show_memory(path: &Path, action: Memory, json: bool) -> Result<(), Box<dyn std::error::Error>> {
    use memory::Change;
    let (command, (store, mut result)) = match action {
        Memory::Add { json_record } => (
            "memory add",
            memory::write(path, Change::Add(&json_record))?,
        ),
        Memory::Get { id } => ("memory get", memory::get(path, &id)?),
        Memory::List { limit } => ("memory list", memory::list(path, None, limit)?),
        Memory::Search { query, limit } => {
            ("memory search", memory::list(path, Some(&query), limit)?)
        }
        Memory::Update { id, patch } => (
            "memory update",
            memory::write(path, Change::Update(&id, &patch))?,
        ),
        Memory::Remove { id } => ("memory remove", memory::write(path, Change::Remove(&id))?),
        Memory::ExportMarkdown { directory } => (
            "memory export-markdown",
            memory::export_markdown(path, &directory)?,
        ),
    };
    result["command"] = command.into();
    result["store_id"] = store.id.into();
    result["ok"] = true.into();
    if json {
        println!("{result}");
    } else {
        println!("{result:#}");
    }
    Ok(())
}

#[derive(Subcommand)]
enum Identity {
    /// Record a new statement
    Add {
        #[arg(value_parser = identity::ROLES)]
        role: String,
        text: String,
    },
    /// Show all current statements
    List,
    /// Read the latest or a specific revision
    Get {
        id: String,
        #[arg(long)]
        revision: Option<i64>,
    },
    /// Append a revision to an existing statement
    Update { id: String, text: String },
}

fn show_identity(
    path: &Path,
    action: Option<Identity>,
    json: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let (command, store, statements, context) = match action {
        Some(Identity::Add { role, text }) => {
            let (store, item) = identity::write(path, Change::Add { role: &role }, &text)?;
            ("identity add", store, vec![item], None)
        }
        Some(Identity::Update { id, text }) => {
            let (store, item) = identity::write(path, Change::Update { id: &id }, &text)?;
            ("identity update", store, vec![item], None)
        }
        Some(Identity::Get { id, revision }) => {
            let (store, item) = identity::get(path, &id, revision)?;
            ("identity get", store, vec![item], None)
        }
        Some(Identity::List) => {
            let (store, items) = identity::list(path)?;
            ("identity list", store, items, None)
        }
        None => {
            let (store, report) = identity::orient(path)?;
            let context = (report.missing, report.truncated);
            ("orient", store, report.statements, Some(context))
        }
    };
    let notice = identity::NOTICE;
    if json {
        let items: Vec<Value> = statements.iter().map(Statement::json).collect();
        let mut result = json!({
            "ok": true, "command": command, "store_id": store.id,
            "notice": notice, "statements": items
        });
        if let Some((missing, truncated)) = context {
            result["missing"] = json!(missing);
            result["truncated"] = json!(truncated);
        }
        println!("{result}");
    } else {
        println!("Store ID: {}\n{notice}", store.id);
        for Statement {
            id,
            revision,
            role,
            text,
        } in statements
        {
            println!("{role} [{id} rev {revision}] {text:?}");
        }
        if let Some((missing, truncated)) = context {
            for role in missing {
                println!("Missing: {role}");
            }
            for role in truncated {
                println!("More available: {role} (use identity list)");
            }
        }
    }
    Ok(())
}

fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    // Global options can occur at different subcommand levels. Reject a second
    // selector even when clap would let the inner value override the outer one.
    if std::env::args_os()
        .skip(1)
        .take_while(|arg| arg != "--")
        .filter(|arg| arg == "--store" || arg.as_encoded_bytes().starts_with(b"--store="))
        .nth(1)
        .is_some()
    {
        return Err("select only one --store".into());
    }
    if matches!(cli.command, Command::Restore { .. }) && cli.store.is_none() {
        return Err("restore requires an explicit --store destination".into());
    }
    let mut path = sencias::store_path(cli.store)?;
    let (command, result) = match cli.command {
        Command::Mcp {
            allow_memory_writes,
            allow_agent_revisions,
        } => return sencias::mcp::serve(&path, allow_memory_writes, allow_agent_revisions),
        Command::Init => ("init", sencias::init(&path)),
        Command::Status => ("status", sencias::status(&path)),
        Command::Doctor => ("doctor", sencias::doctor(&path)),
        Command::Backup { destination } => {
            let source = path;
            path = std::path::absolute(destination)?;
            ("backup", sencias::snapshot(&source, &path))
        }
        Command::Restore { backup } => ("restore", sencias::restore(&backup, &path)),
        Command::Identity(action) => return show_identity(&path, Some(action), cli.json),
        Command::Memory(action) => return show_memory(&path, action, cli.json),
        Command::Orient => return show_identity(&path, None, cli.json),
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
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) if err.use_stderr() && std::env::args_os().any(|arg| arg == "--json") => {
            eprintln!("{}", json!({"ok": false, "error": err.to_string()}));
            return ExitCode::from(2);
        }
        Err(err) => err.exit(),
    };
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
