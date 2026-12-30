use super::{COLUMNS, Result, Store, installed, open_store, validate, visible};
use rusqlite::OpenFlags;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs::{DirBuilder, File};
use std::io::Write;
use std::path::Path;
use tempfile::NamedTempFile;

type Notes = BTreeMap<String, Value>;

pub fn export_markdown(path: &Path, directory: &Path) -> Result<(Store, Value)> {
    let mut db = open_store(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = db.transaction()?;
    let store = validate(&tx, "PRAGMA quick_check(1)")?;
    let mut notes = Notes::new();
    let mut skipped = 0usize;
    if installed(&tx)? {
        let mut query = tx.prepare(&format!("SELECT {COLUMNS} FROM sencias_memory"))?;
        for row in query.query_map([], visible)? {
            let Some(item) = row? else { continue };
            if item.fields["protected"].as_bool() != Some(false) {
                skipped += 1;
                continue;
            }
            // Only generated IDs can become filenames or link destinations.
            let Some((nonce, seq)) = item.id.strip_prefix("mem_").and_then(|s| s.split_once('_'))
            else {
                return Err("invalid memory ID".into());
            };
            if nonce.len() != 32
                || !nonce.bytes().all(|b| b.is_ascii_hexdigit())
                || seq != item.seq.to_string()
            {
                return Err("invalid memory ID".into());
            }
            notes.insert(item.id.clone(), item.result());
        }
    }
    tx.commit()?;

    // A trailing slash can cause mkdir to follow a dangling symlink on macOS.
    let directory = directory.components().as_path();
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(directory).map_err(|err| {
        format!("export requires a new directory under an existing parent: {err}")
    })?;

    let mut index = format!("# Memories\n\nStore: `{}`\n\n", store.id);
    let mut files = Vec::new();
    for (id, record) in &notes {
        let name = format!("{id}.md");
        let text = record["text"].as_str().unwrap();
        let first = text.trim().lines().next().unwrap();
        let title: String = first.chars().take(80).collect();
        index.push_str(&format!("- [{}]({name}) · `{id}`\n", label(&title)));
        let page = page(&store.id, record, text, &notes);
        File::create_new(directory.join(&name))?.write_all(page.as_bytes())?;
        files.push(json!({"id": id, "revision": record["revision"], "path": name}));
    }
    File::create_new(directory.join("index.md"))?.write_all(index.as_bytes())?;

    // Publish the completion marker last. A failed write may leave incomplete notes.
    let summary = json!({
        "store_id": store.id, "total": notes.len() + skipped,
        "exported": notes.len(), "skipped": skipped, "skipped_protected": skipped
    });
    let mut contents = summary.clone();
    contents["files"] = files.into();
    let mut manifest = NamedTempFile::new_in(directory)?;
    writeln!(manifest, "{contents:#}")?;
    manifest.persist_noclobber(directory.join("manifest.json"))?;
    Ok((store, summary))
}

fn label(text: &str) -> String {
    let mut escaped = String::new();
    for ch in text.chars() {
        if ch.is_ascii_punctuation() {
            escaped.push('\\');
        }
        escaped.push(if ch.is_control() { ' ' } else { ch });
    }
    escaped
}

fn page(store: &str, record: &Value, text: &str, notes: &Notes) -> String {
    let mut out = format!("---\nstore_id: \"{store}\"\n");
    for key in [
        "id",
        "revision",
        "type",
        "tags",
        "created_at",
        "updated_at",
        "source",
        "scope",
    ] {
        if let Some(value) = record.get(key) {
            out.push_str(&format!("{key}: "));
            // YAML rejects or normalizes some characters that JSON leaves literal.
            for ch in value.to_string().chars() {
                match ch {
                    '\u{7f}'..='\u{9f}' | '\u{2028}' | '\u{2029}' | '\u{fffe}' | '\u{ffff}' => {
                        out.push_str(&format!("\\u{:04x}", ch as u32));
                    }
                    _ => out.push(ch),
                }
            }
            out.push('\n');
        }
    }
    out.push_str("---\n\n[All memories](index.md)\n\n");
    // Indent literal text so embedded HTML and remote images stay inert.
    for line in text.replace("\r\n", "\n").split(['\r', '\n']) {
        out.push_str("    ");
        out.push_str(line);
        out.push('\n');
    }
    if let Some(links) = record["relationships"].as_array() {
        for link in links {
            let id = link["id"].as_str().unwrap();
            if notes.contains_key(id) {
                let kind = label(link["kind"].as_str().unwrap());
                out.push_str(&format!("\n- {kind}: [{id}]({id}.md)\n"));
            }
        }
    }
    out
}
