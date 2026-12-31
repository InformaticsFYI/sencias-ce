#![cfg(unix)]

use sencias::{identity, memory};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

struct Client {
    child: Child,
    out: BufReader<ChildStdout>,
    next: u64,
}

impl Client {
    fn start(path: &Path, flags: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sencias"))
            .arg("--store")
            .arg(path)
            .arg("mcp")
            .args(flags)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let mut client = Self {
            child,
            out,
            next: 0,
        };
        let init = client.request(
            "initialize",
            json!({
                "protocolVersion":"2025-06-18", "capabilities":{},
                "clientInfo":{"name":"test","version":"1"}
            }),
        );
        assert!(init["capabilities"]["tools"].is_object());
        client.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        client
    }

    fn send(&mut self, line: &str) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        self.send(
            &json!({"jsonrpc":"2.0","id":self.next,"method":method,"params":params}).to_string(),
        );
        let reply = self.read();
        assert_eq!(reply["id"], self.next);
        reply["result"].clone()
    }

    fn call(&mut self, name: &str, args: Value, denied: bool) -> Value {
        let result = self.request("tools/call", json!({"name":name, "arguments":args}));
        assert_eq!(result["isError"], denied, "{result}");
        if denied {
            return Value::Null;
        }
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    fn finish(mut self) {
        assert!(self.child.wait().unwrap().success());
        assert!(self.out.fill_buf().unwrap().is_empty());
    }
}

#[test]
fn independent_write_permissions_and_agent_only_revisions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    sencias::init(&path).unwrap();
    let [agent, principal, org] = identity::ROLES.map(|role| {
        identity::write(&path, identity::Change::Add { role }, "First")
            .unwrap()
            .1
            .id
    });
    let edit = |id: &str| json!({"id":id, "text":"Second"});
    let mut reader = Client::start(&path, &[]);
    reader.call("memory_add", json!({"record":record()}), true);
    reader.call("identity_update", edit(&agent), true);
    reader.finish();

    let mut memory = Client::start(&path, &["--allow-memory-writes"]);
    memory.call("identity_update", edit(&agent), true);
    memory.finish();

    let mut client = Client::start(&path, &["--allow-agent-revisions"]);
    for id in [&principal, &org] {
        client.call("identity_update", edit(id), true);
        assert_eq!(identity::get(&path, id, None).unwrap().1.revision, 1);
    }
    client.call(
        "identity_update",
        json!({"id":agent,"text":"X","role":"principal"}),
        true,
    );
    client.call("memory_add", json!({"record":record()}), true);
    let saved = client.call("identity_update", edit(&agent), false);
    assert_eq!(saved["statement"]["revision"], 2);
    let old = client.call("identity_get", json!({"id":agent,"revision":1}), false);
    assert_eq!(old["statement"]["text"], "First");
    let report = client.call("orientation", json!({}), false);
    assert_eq!(report["statements"][0], saved["statement"]);
    client.finish();
}

fn record() -> Value {
    serde_json::from_str(
        r#"{
        "type":"decision","text":"Orchard uses JSON","source":{"kind":"note","ref":"design-1"},
        "metadata":{"exact":[9007199254740993,0.1234567890123456789012345]},
        "access":{"read":["owner"],"write":["owner"]}
    }"#,
    )
    .unwrap()
}

#[test]
fn strict_frames_and_lossless_partial_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let store = sencias::init(&path).unwrap();
    let mut client = Client::start(&path, &["--allow-memory-writes"]);
    client.send(r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"memory_add","arguments":{"record":{"text":"Orchard","type":"x","source":{"kind":"a","ref":"b"}}}}}"#);
    client.send(r#"{"jsonrpc":"2.0","id":"bad","method":"tools/call","params":{"name":"memory_add","arguments":{"record":{"text":"Orchard","type":"x","source":{"kind":"a","ref":"b","ref":"c"}}}}}"#);
    assert!(client.read()["error"].is_object());
    client.call(
        "memory_add",
        json!({"record":record(),"store":"other.db"}),
        true,
    );
    let saved = client.call("memory_add", json!({"record":record()}), false);
    assert_eq!(saved["store_id"], store.id);
    let id = &saved["record"]["id"];
    client.call(
        "memory_update",
        json!({"id":id,"patch":{"access":{}}}),
        true,
    );
    client.call(
        "memory_update",
        json!({"id":id,"patch":{"tags":["new"]}}),
        false,
    );
    for query in ["new", "Orchard"] {
        let page = client.call("memory_query", json!({"query":query}), false);
        assert_eq!(page["count"], 1);
        let item = &page["records"][0];
        assert_eq!(item["revision"], 2);
        assert_eq!(item["metadata"], record()["metadata"]);
        assert_eq!(item["access"], record()["access"]);
    }
    client.call("memory_remove", json!({"id":id}), false);
    client.finish();
    assert!(memory::get(&path, id.as_str().unwrap()).is_err());
}

#[test]
fn replacing_the_file_even_with_a_copy_blocks_reads_and_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let original = dir.path().join("original");
    sencias::init(&path).unwrap();
    let mut client = Client::start(&path, &["--allow-memory-writes"]);
    std::fs::rename(&path, &original).unwrap();
    std::fs::copy(&original, &path).unwrap();
    client.call("memory_status", json!({}), true);
    client.call("memory_add", json!({"record":record()}), true);
    client.finish();
    for file in [path, original] {
        assert_eq!(memory::list(&file, None, 1).unwrap().1["count"], 0);
    }
}

// Run the same test executable as a one-session client. The parent alone
// compares results, so the reader gets no transcript or expected answer.
fn session(store: &Path, input: Value) -> Value {
    let work = tempfile::tempdir().unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "day_one", "--quiet"])
        .current_dir(work.path())
        .env_clear()
        .env("DAY_ONE_STORE", store)
        .env("DAY_ONE_INPUT", input.to_string())
        .status()
        .unwrap();
    assert!(status.success());
    serde_json::from_slice(&std::fs::read(work.path().join("reply")).unwrap()).unwrap()
}

fn run_client(store: &Path, input: Value) -> Value {
    if let Some(record) = input.get("record") {
        let mut writer = Client::start(store, &["--allow-memory-writes"]);
        let saved = writer.call("memory_add", json!({"record":record}), false);
        let id = &saved["record"]["id"];
        assert_eq!(saved["record"]["revision"], 1);
        assert_eq!(saved["record"]["text"], record["text"]);
        assert_eq!(saved["record"]["source"], record["source"]);
        let edit = json!({"id":id, "patch":{"text":input["revision"]}});
        let updated = writer.call("memory_update", edit, false);
        assert_eq!(updated["record"]["id"], *id);
        writer.finish();
        updated
    } else {
        let mut reader = Client::start(store, &[]);
        let page = reader.call("memory_query", input, false);
        assert_eq!(page["count"], 1);
        let id = &page["records"][0]["id"];
        let found = reader.call("memory_get", json!({"id":id}), false);
        assert_eq!(page["records"], json!([found["record"]]));
        let retired = reader.call("memory_query", json!({"query":"legacy"}), false);
        assert_eq!(retired["records"], json!([]));
        reader.finish();
        found
    }
}

#[test]
fn day_one() {
    if let Some(store) = std::env::var_os("DAY_ONE_STORE") {
        let input = serde_json::from_str(&std::env::var("DAY_ONE_INPUT").unwrap()).unwrap();
        let reply = run_client(Path::new(&store), input);
        let mut file = std::fs::File::create_new("reply").unwrap();
        writeln!(file, "{reply}").unwrap();
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let cli = |store: &str, args: &[&str]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_sencias"))
            .current_dir(root)
            .args(["--json", "--store", store])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let a = cli("a.db", &["init"])["store_id"].clone();
    let b = cli("b.db", &["init"])["store_id"].clone();
    assert_ne!(a, b);
    for store in ["a.db", "b.db"] {
        assert_eq!(cli(store, &["memory", "list"])["count"], 0);
    }

    let seed = a.as_str().unwrap();
    let project = format!("Orchard{}", &seed[..6]);
    let agent = format!("Keeper{}", &seed[6..12]);
    cli("a.db", &["identity", "add", "agent", &agent]);
    assert_eq!(cli("a.db", &["orient"])["statements"][0]["text"], agent);
    let minutes = u16::from_str_radix(&seed[12..16], 16).unwrap() % 120 + 1;
    let deadline = minutes + u16::from_str_radix(&seed[16..20], 16).unwrap() % 30 + 1;
    let text = format!("{project} syncs every {minutes} min to meet a {deadline}-minute deadline");
    let reference = format!("design-{}", &seed[20..]);
    let source = json!({"kind":"note","ref":reference});
    let old = format!("{project} syncs weekly for the legacy reader");
    let record = json!({"type":"decision","text":old,"source":source});
    println!("A {a}, B {b} empty. A adds {old} from {reference}, then revises to {text}");
    let saved = session(&root.join("a.db"), json!({"record":record,"revision":text}));
    let query = json!({"query":project});
    let fresh = session(&root.join("a.db"), query.clone());
    assert_eq!(fresh, saved);
    assert_eq!(fresh["store_id"], a);
    let item = &fresh["record"];
    let id = item["id"].as_str().unwrap();
    assert_eq!(item["revision"], 2);
    assert_eq!(item["text"], text);
    assert_eq!(item["source"], source);
    println!("Fresh client found {id} rev 2: {item}");

    let mut other = Client::start(&root.join("b.db"), &[]);
    let lookup = json!({"name":"memory_get","arguments":{"id":id}});
    let miss = other.request("tools/call", lookup);
    let error = json!({"type":"text","text":"memory not found"});
    assert_eq!(miss, json!({"isError":true,"content":[error]}));
    let page = other.call("memory_query", query, false);
    let orientation = other.call("orientation", json!({}), false);
    other.finish();
    assert_eq!(page["count"], 0);
    assert_eq!(page["records"], json!([]));
    assert_eq!(orientation["statements"], json!([]));
    let export = cli("b.db", &["memory", "export-markdown", "empty"]);
    let empty = root.join("empty");
    let index = std::fs::read_to_string(empty.join("index.md")).unwrap();
    let raw = std::fs::read(empty.join("manifest.json")).unwrap();
    let manifest: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(std::fs::read_dir(empty).unwrap().count(), 2);
    assert!(index.contains(b.as_str().unwrap()));
    assert_eq!(manifest["files"], json!([]));
    assert_eq!(manifest["total"], 0);
    assert_eq!(export["total"], 0);
    let mut output = index;
    for result in [page, orientation, export, manifest] {
        assert_eq!(result["store_id"], b);
        output.push_str(&result.to_string());
    }
    for marker in [seed, id, &project, &agent, &reference, "deadline", "legacy"] {
        assert!(!output.contains(marker), "B disclosed {marker}");
    }
    println!("B returned memory not found. Search, orientation and export were empty.");

    assert_eq!(cli("a.db", &["backup", "snapshot.db"])["store_id"], a);
    std::fs::create_dir(root.join("clean")).unwrap();
    let restored = "clean/restored.db";
    assert_eq!(cli(restored, &["restore", "snapshot.db"])["store_id"], a);
    assert_eq!(cli(restored, &["doctor"])["store_id"], a);
    assert_eq!(cli(restored, &["memory", "get", id])["record"], *item);
    let exported = cli(restored, &["memory", "export-markdown", "notes"]);
    assert_eq!(exported["exported"], 1);
    let notes = root.join("notes");
    let note = std::fs::read_to_string(notes.join(format!("{id}.md"))).unwrap();
    assert!(note.contains(id) && note.contains("revision: 2"));
    assert!(note.contains(&text) && note.contains(&reference) && !note.contains("legacy"));
    println!("Restored note\n{note}");
    if std::env::var_os("KEEP_DAY_ONE").is_some() {
        println!("Inspect {}", dir.keep().display());
    }
}
