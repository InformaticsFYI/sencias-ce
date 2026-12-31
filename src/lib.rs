use rusqlite::{Connection, OpenFlags};
use std::fs::DirBuilder;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

pub mod identity;
pub mod mcp;
pub mod memory;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const VERSION: i64 = 1;
const APPLICATION_ID: i64 = 0x53454e43; // SENC

pub struct Store {
    pub id: String,
    pub schema_version: i64,
}

pub fn store_path(selected: Option<PathBuf>) -> Result<PathBuf> {
    match selected {
        Some(path) => Ok(std::path::absolute(path)?),
        None => Ok(std::env::home_dir()
            .filter(|home| home.is_absolute())
            .ok_or("cannot locate home directory, specify --store FILE")?
            .join(".sencias/store.sqlite3")),
    }
}

pub fn init(path: &Path) -> Result<Store> {
    if path.try_exists()? {
        return status(path);
    }

    let parent = path.parent().ok_or("expected a store file")?;
    let mut dirs = DirBuilder::new();
    dirs.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dirs.mode(0o700);
    }
    dirs.create(parent)?;

    // Publish only a committed database, without replacing a concurrent creator.
    let file = NamedTempFile::new_in(parent)?;
    let mut db = Connection::open_with_flags(file.path(), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let tx = db.transaction()?;
    tx.execute_batch(
        "CREATE TABLE sencias_store (
                singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
                id TEXT NOT NULL
             ) STRICT;
             INSERT INTO sencias_store VALUES (1, lower(hex(randomblob(16))));",
    )?;
    tx.pragma_update(None, "application_id", APPLICATION_ID)?;
    tx.pragma_update(None, "user_version", VERSION)?;
    tx.commit()?;
    drop(db);
    if let Err(err) = file.persist_noclobber(path)
        && err.error.kind() != std::io::ErrorKind::AlreadyExists
    {
        return Err(err.error.into());
    }
    status(path)
}

pub fn status(path: &Path) -> Result<Store> {
    inspect(path, "PRAGMA quick_check(1)")
}

pub fn doctor(path: &Path) -> Result<Store> {
    inspect(path, "PRAGMA integrity_check(1)")
}

fn inspect(path: &Path, check: &str) -> Result<Store> {
    let mut db = open_store(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = db.transaction()?;
    validate(&tx, check)
}

fn open_store(path: &Path, flags: OpenFlags) -> Result<Connection> {
    match path.metadata() {
        Ok(meta) if !meta.is_file() => return Err("expected a regular store file".into()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err("store does not exist, run init first".into());
        }
        Err(err) => return Err(err.into()),
        Ok(_) => {}
    }
    Ok(Connection::open_with_flags(path, flags)?)
}

fn validate(tx: &rusqlite::Transaction<'_>, check: &str) -> Result<Store> {
    let app: i64 = tx.query_row("PRAGMA application_id", [], |row| row.get(0))?;
    if app != APPLICATION_ID {
        return Err("not a Sencias store".into());
    }
    let schema_version: i64 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if schema_version != VERSION {
        return Err(
            format!("unsupported schema version {schema_version} (expected {VERSION})").into(),
        );
    }
    let result: String = tx.query_row(check, [], |row| row.get(0))?;
    if result != "ok" {
        return Err(format!("store integrity check failed: {result}").into());
    }
    let id: String = tx.query_row(
        "SELECT id FROM sencias_store WHERE singleton = 1",
        [],
        |row| row.get(0),
    )?;
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid store ID".into());
    }
    Ok(Store { id, schema_version })
}
