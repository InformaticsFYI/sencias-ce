//! One stdio session owns one SQLite connection and immutable launch permissions.
use crate::memory::{Change, input::only};
use crate::{Result, identity, memory, open_store, validate};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use serde_json::{Value, json};
use std::path::Path;

mod protocol;
mod schema;

#[cfg(unix)]
fn file_id(path: &Path) -> Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = path.metadata()?;
    Ok((metadata.dev(), metadata.ino()))
}

#[cfg(not(unix))]
fn file_id(_: &Path) -> Result<(u64, u64)> {
    Err("MCP requires Unix file identity checks".into())
}

struct Session<'a> {
    db: Connection,
    path: &'a Path,
    file: (u64, u64),
    store_id: String,
    memory_writes: bool,
    agent_revisions: bool,
}

pub fn serve(path: &Path, memory_writes: bool, agent_revisions: bool) -> Result<()> {
    let file = file_id(path)?;
    let flags = if memory_writes || agent_revisions {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let mut db = open_store(path, flags)?;
    let store = validate(&db.transaction()?, "PRAGMA quick_check(1)")?;
    if file_id(path)? != file {
        return Err("store replaced during launch".into());
    }
    let mut session = Session {
        db,
        path,
        file,
        store_id: store.id,
        memory_writes,
        agent_revisions,
    };
    protocol::run(&mut session)
}

impl Session<'_> {
    fn call(&mut self, name: &str, args: &Value) -> Result<Value> {
        let write = match name {
            "identity_update" if !self.agent_revisions => {
                return Err("agent revisions disabled by operator".into());
            }
            "memory_add" | "memory_update" | "memory_remove" if !self.memory_writes => {
                return Err("memory writes disabled by operator".into());
            }
            "identity_update" | "memory_add" | "memory_update" | "memory_remove" => true,
            _ => false,
        };
        if file_id(self.path)? != self.file {
            return Err("selected store replaced".into());
        }
        let tx = self.db.transaction_with_behavior(if write {
            TransactionBehavior::Immediate
        } else {
            TransactionBehavior::Deferred
        })?;
        let store = validate(&tx, "PRAGMA quick_check(1)")?;
        if store.id != self.store_id {
            return Err("selected store identity changed".into());
        }
        let mut result = match name {
            "memory_status" => {
                only(args, &[])?;
                json!({
                    "schema_version": store.schema_version,
                    "memory_writes": self.memory_writes,
                    "agent_revisions": self.agent_revisions
                })
            }
            _ => execute(&tx, name, args)?,
        };
        if file_id(self.path)? != self.file {
            return Err("selected store replaced".into());
        }
        // Read transactions roll back temporary FTS tokenizer tables on drop.
        if write {
            tx.commit()?;
        }
        result["store_id"] = store.id.into();
        result["notice"] = identity::NOTICE.into();
        Ok(result)
    }
}

fn string<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("expected nonblank string for {key}").into())
}

fn execute(tx: &Transaction<'_>, name: &str, args: &Value) -> Result<Value> {
    let id = || string(args, "id");
    match name {
        "orientation" => {
            only(args, &[])?;
            let report = identity::current_in(tx, true)?;
            let statements: Vec<_> = report
                .statements
                .iter()
                .map(identity::Statement::json)
                .collect();
            Ok(json!({
                "statements": statements, "missing": report.missing, "truncated": report.truncated
            }))
        }
        "identity_get" => {
            only(args, &["id", "revision"])?;
            let revision = args
                .get("revision")
                .map(|v| {
                    v.as_i64()
                        .filter(|r| *r > 0)
                        .ok_or("expected positive revision")
                })
                .transpose()?;
            Ok(json!({"statement": identity::get_in(tx, id()?, revision)?.json()}))
        }
        "identity_update" => {
            only(args, &["id", "text"])?;
            let item = identity::revise_agent(tx, id()?, string(args, "text")?)?;
            Ok(json!({"statement": item.json()}))
        }
        "memory_add" => {
            only(args, &["record"])?;
            memory::write_in(tx, Change::Add(&args["record"].to_string()))
        }
        "memory_get" => {
            only(args, &["id"])?;
            memory::get_in(tx, id()?)
        }
        "memory_query" => {
            only(args, &["query", "limit"])?;
            let limit = args
                .get("limit")
                .map(|v| v.as_u64().ok_or("expected integer limit"))
                .transpose()?
                .unwrap_or(20);
            memory::list_in(tx, Some(string(args, "query")?), limit.try_into()?)
        }
        "memory_update" => {
            only(args, &["id", "patch"])?;
            memory::write_in(tx, Change::Update(id()?, &args["patch"].to_string()))
        }
        "memory_remove" => {
            only(args, &["id"])?;
            memory::write_in(tx, Change::Remove(id()?))
        }
        _ => Err("unknown tool".into()),
    }
}
