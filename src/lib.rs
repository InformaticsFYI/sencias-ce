use rusqlite::{Connection, OpenFlags, OptionalExtension};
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

const STORE_SCHEMA: &str = "CREATE TABLE sencias_store (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    id TEXT NOT NULL
) STRICT;";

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
    tx.execute_batch(STORE_SCHEMA)?;
    tx.execute_batch("INSERT INTO sencias_store VALUES (1, lower(hex(randomblob(16))));")?;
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
    let mut db = open_store(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    validate(&db.transaction()?, "PRAGMA quick_check(1)")
}

pub fn doctor(path: &Path) -> Result<Store> {
    let mut db = open_store(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    validate_full(&mut db)
}

const SIDECARS: [&str; 3] = ["-journal", "-wal", "-shm"];

fn require_absent(path: &Path) -> Result<()> {
    // Even a dangling symlink occupies the name.
    match path.symlink_metadata() {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
        Ok(_) => Err(format!("path already exists: {}", path.display()).into()),
    }
}

fn reject_sidecars(path: &Path) -> Result<()> {
    for suffix in SIDECARS {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        require_absent(Path::new(&name))?;
    }
    Ok(())
}

pub fn restore(backup: &Path, destination: &Path) -> Result<Store> {
    // A transported backup must stand alone. Never replay unrelated journals.
    let backup = backup.canonicalize()?;
    reject_sidecars(&backup)?;
    snapshot(&backup, destination)
}

pub fn snapshot(source: &Path, destination: &Path) -> Result<Store> {
    let parent = destination.parent().ok_or("expected a destination file")?;
    let name = destination.to_string_lossy().to_ascii_lowercase();
    if SIDECARS.iter().any(|&suffix| name.ends_with(suffix)) {
        return Err("destination uses a reserved SQLite sidecar name".into());
    }
    require_absent(destination)?;
    reject_sidecars(destination)?;

    // Check before VACUUM can rebuild damaged indexes. SQLite reads a consistent
    // snapshot including committed WAL pages, even while another client is open.
    let mut db = open_store(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let original = validate_full(&mut db)?;
    let file = NamedTempFile::new_in(parent)?;
    let stage = file
        .path()
        .to_str()
        .ok_or("expected a UTF-8 staging path")?;
    db.execute("VACUUM INTO ?1", [stage])?;
    drop(db);

    let store = doctor(file.path())?;
    if store.id != original.id {
        return Err("snapshot store ID changed".into());
    }
    file.as_file().sync_all()?;
    reject_sidecars(destination)?;
    file.persist_noclobber(destination)?;
    Ok(store)
}

fn validate_full(db: &mut Connection) -> Result<Store> {
    let tx = db.transaction()?;
    let store = validate(&tx, "PRAGMA integrity_check(1)")?;
    // V1 reserves sencias_* for the store, identity and memory. Include
    // index names and FTS shadow tables even if the main table is absent.
    let (identity, memory): (bool, bool) = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name COLLATE NOCASE = 'sencias_identity'),
                EXISTS(SELECT 1 FROM sqlite_schema
                       WHERE lower(name) GLOB 'sencias_*'
                         AND lower(name) NOT IN ('sencias_store', 'sencias_identity'))",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    // Reuse the installers so constraints, defaults and generated columns
    // are checked without trying a write against the input.
    let reference = Connection::open_in_memory()?;
    reference.execute_batch(STORE_SCHEMA)?;
    if identity {
        identity::install(&reference)?;
    }
    if memory {
        memory::install(&reference)?;
    }
    let mut expected = reference.prepare(
        "SELECT name, sql FROM sqlite_schema WHERE name GLOB 'sencias_*' AND sql IS NOT NULL",
    )?;
    let mut actual = tx.prepare("SELECT sql FROM sqlite_schema WHERE name = ?1")?;
    let mut rows = expected.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(0)?;
        let ddl: String = row.get(1)?;
        let found: Option<String> = actual.query_row([&name], |r| r.get(0)).optional()?;
        if !found.is_some_and(|sql| sql.split_whitespace().eq(ddl.split_whitespace())) {
            return Err(format!("missing or incompatible v1 schema for {name}").into());
        }
    }
    Ok(store)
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
