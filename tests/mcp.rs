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
