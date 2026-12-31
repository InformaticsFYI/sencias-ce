use super::{Result, Store, open_store, validate};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, TransactionBehavior, params};
use serde_json::{Value, json};
use std::path::Path;

pub(crate) mod input;
mod markdown;

pub use markdown::export_markdown;

const ABSENT: &str = "memory not found";
const TOKENIZER: &str = "unicode61 remove_diacritics 2";
const COLUMNS: &str = "seq, id, revision, created_at, updated_at, record";

fn installed(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = 'sencias_memory')",
        [],
        |row| row.get(0),
    )
}

pub(super) fn install(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch(&format!(
        "CREATE TABLE sencias_memory (
            seq INTEGER PRIMARY KEY AUTOINCREMENT,
            nonce TEXT NOT NULL DEFAULT (lower(hex(randomblob(16)))),
            id TEXT AS ('mem_' || nonce || '_' || seq) STORED UNIQUE,
            revision INTEGER NOT NULL DEFAULT 1 CHECK (revision > 0),
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            record TEXT NOT NULL
         ) STRICT;
         CREATE INDEX sencias_memory_order ON sencias_memory(updated_at DESC, id);
         CREATE TABLE sencias_tags (
            seq INTEGER NOT NULL,
            tag TEXT NOT NULL,
            PRIMARY KEY (seq, tag)
         ) STRICT;
         CREATE INDEX sencias_tag_lookup ON sencias_tags(tag, seq);
         CREATE VIRTUAL TABLE sencias_text USING fts5(text, tokenize='{TOKENIZER}');"
    ))
}

struct Memory {
    seq: i64,
    id: String,
    revision: i64,
    created_at: String,
    updated_at: String,
    fields: Value,
}

impl Memory {
    fn result(mut self) -> Value {
        self.fields["id"] = self.id.into();
        self.fields["revision"] = self.revision.into();
        self.fields["created_at"] = self.created_at.into();
        self.fields["updated_at"] = self.updated_at.into();
        self.fields
    }
}

// Fail closed on unknown stored policies or fields, including in direct ID lookups.
fn visible(row: &Row<'_>) -> rusqlite::Result<Option<Memory>> {
    let raw: String = row.get(5)?;
    let Ok(fields) = input::record(&raw) else {
        return Ok(None);
    };
    Ok(Some(Memory {
        seq: row.get(0)?,
        id: row.get(1)?,
        revision: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
        fields,
    }))
}

fn current(db: &Connection, id: &str) -> Result<Memory> {
    if installed(db)?
        && let Some(item) = db
            .query_row(
                &format!("SELECT {COLUMNS} FROM sencias_memory WHERE id = ?1"),
                [id],
                visible,
            )
            .optional()?
            .flatten()
    {
        return Ok(item);
    }
    Err(ABSENT.into())
}

pub fn get(path: &Path, id: &str) -> Result<(Store, Value)> {
    let mut db = open_store(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = db.transaction()?;
    let store = validate(&tx, "PRAGMA quick_check(1)")?;
    Ok((store, get_in(&tx, id)?))
}

pub(crate) fn get_in(tx: &rusqlite::Transaction<'_>, id: &str) -> Result<Value> {
    Ok(json!({"record": current(tx, id)?.result()}))
}

fn editable(db: &Connection, id: &str) -> Result<Memory> {
    let item = current(db, id)?;
    if item.fields["protected"].as_bool() != Some(false) {
        return Err("memory is protected".into());
    }
    Ok(item)
}

fn unindex(db: &Connection, seq: i64) -> rusqlite::Result<()> {
    db.execute("DELETE FROM sencias_tags WHERE seq = ?1", [seq])?;
    db.execute("DELETE FROM sencias_text WHERE rowid = ?1", [seq])?;
    Ok(())
}

fn index(db: &Connection, item: &Memory) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO sencias_text(rowid, text) VALUES (?1, ?2)",
        params![item.seq, item.fields["text"].as_str().unwrap()],
    )?;
    let mut insert = db.prepare("INSERT INTO sencias_tags(seq, tag) VALUES (?1, ?2)")?;
    for tag in item.fields["tags"].as_array().unwrap() {
        let key = tag.as_str().unwrap().trim().to_ascii_lowercase();
        insert.execute(params![item.seq, key])?;
    }
    Ok(())
}

pub enum Change<'a> {
    Add(&'a str),
    Update(&'a str, &'a str),
    Remove(&'a str),
}

pub fn write(path: &Path, change: Change<'_>) -> Result<(Store, Value)> {
    let mut db = open_store(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let store = validate(&tx, "PRAGMA quick_check(1)")?;
    let saved = write_in(&tx, change)?;
    tx.commit()?;
    Ok((store, saved))
}

pub(crate) fn write_in(tx: &rusqlite::Transaction<'_>, change: Change<'_>) -> Result<Value> {
    let saved = match change {
        Change::Add(raw) => {
            let fields = input::record(raw)?;
            if !installed(tx)? {
                install(tx)?;
            }
            tx.query_row(
                &format!(
                    "INSERT INTO sencias_memory(created_at, updated_at, record)
                     VALUES (strftime('%FT%H:%M:%fZ','now'), strftime('%FT%H:%M:%fZ','now'), ?1)
                     RETURNING {COLUMNS}"
                ),
                [fields.to_string()],
                visible,
            )?
        }
        Change::Remove(id) => {
            let item = editable(tx, id)?;
            unindex(tx, item.seq)?;
            tx.execute("DELETE FROM sencias_memory WHERE seq = ?1", [item.seq])?;
            return Ok(json!({"id": id}));
        }
        Change::Update(id, raw) => {
            let mut item = editable(tx, id)?;
            input::apply(&mut item.fields, raw)?;
            unindex(tx, item.seq)?;
            tx.query_row(
                &format!(
                    "UPDATE sencias_memory SET revision = revision + 1,
                     updated_at = strftime('%FT%H:%M:%fZ','now'), record = ?1
                     WHERE seq = ?2 RETURNING {COLUMNS}"
                ),
                params![item.fields.to_string(), item.seq],
                visible,
            )?
        }
    }
    .ok_or("invalid saved memory")?;
    index(tx, &saved)?;
    Ok(json!({"record": saved.result()}))
}

// Tokenize with the same SQLite engine as the index. Only quoted, individual
// terms enter MATCH, so punctuation, phrases and operators have no syntax.
fn literal_query(db: &Connection, query: &str) -> Result<(String, String)> {
    let query = query.trim();
    db.execute_batch(&format!(
        "CREATE VIRTUAL TABLE temp.terms USING fts5(text, tokenize='{TOKENIZER}');
         CREATE VIRTUAL TABLE temp.tokens USING fts5vocab(terms, 'row');"
    ))?;
    db.execute("INSERT INTO temp.terms(text) VALUES (?1)", [query])?;
    // FTS5 truncates indexed tokens at 32 KiB. Even an exact-length query
    // could match the truncated prefix of a longer token already on disk.
    let ambiguous: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM temp.tokens WHERE length(CAST(term AS BLOB)) >= 32768)",
        [],
        |row| row.get(0),
    )?;
    if ambiguous {
        return Err("normalized search tokens must be under 32768 UTF-8 bytes".into());
    }
    let expression: Option<String> = db.query_row(
        r#"SELECT group_concat('"' || term || '"', ' AND ') FROM temp.tokens"#,
        [],
        |row| row.get(0),
    )?;
    let terms = expression.ok_or("expected at least one search token")?;
    Ok((query.to_ascii_lowercase(), terms))
}

pub fn list(path: &Path, query: Option<&str>, limit: usize) -> Result<(Store, Value)> {
    let mut db = open_store(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = db.transaction()?;
    let store = validate(&tx, "PRAGMA quick_check(1)")?;
    Ok((store, list_in(&tx, query, limit)?))
}

pub(crate) fn list_in(
    tx: &rusqlite::Transaction<'_>,
    query: Option<&str>,
    limit: usize,
) -> Result<Value> {
    if !(1..=100).contains(&limit) {
        return Err("expected limit from 1 to 100".into());
    }
    let search = query.map(|q| literal_query(tx, q)).transpose()?;
    let mut records = Vec::new();
    let mut has_more = false;
    if installed(tx)? {
        let mut statement;
        let mut rows = if let Some((tag, terms)) = search {
            statement = tx.prepare(&format!(
                "SELECT {COLUMNS} FROM sencias_memory WHERE seq IN (
                    SELECT seq FROM sencias_tags WHERE tag = ?1
                    UNION SELECT rowid FROM sencias_text WHERE sencias_text MATCH ?2
                 ) ORDER BY updated_at DESC, id ASC"
            ))?;
            statement.query(params![tag, terms])?
        } else {
            statement = tx.prepare(&format!(
                "SELECT {COLUMNS} FROM sencias_memory ORDER BY updated_at DESC, id ASC"
            ))?;
            statement.query([])?
        };
        while let Some(row) = rows.next()? {
            let Some(item) = visible(row)? else {
                continue;
            };
            if records.len() == limit {
                has_more = true;
                break;
            }
            records.push(item.result());
        }
    }
    Ok(json!({"count": records.len(), "has_more": has_more, "records": records}))
}
