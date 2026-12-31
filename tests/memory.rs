use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Store {
    path: PathBuf,
    id: String,
}

impl Store {
    fn new(path: &Path) -> Self {
        Self {
            path: path.into(),
            id: sencias::init(path).unwrap().id,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sencias"))
            .arg("--store")
            .arg(&self.path)
            .args(["--json", "memory"])
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        assert!(out.status.success(), "{args:?} {out:?}");
        let result: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(result["ok"], true);
        assert_eq!(result["store_id"], self.id);
        result
    }

    fn error(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        assert!(!out.status.success() && out.stdout.is_empty(), "{args:?}");
        let result: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(result["ok"], false);
        assert!(result["error"].is_string());
        result
    }

    fn hits(&self, query: &str, expected: &[&str]) {
        let page = self.ok(&["search", query]);
        assert_eq!(page["count"], expected.len());
        assert_eq!(page["has_more"], false);
        let ids: Vec<_> = page["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, expected);
    }
}

const DECISION: &str = r#"{
    "type":"decision","text":"Kite chose Cedar","tags":["kite","exports"],
    "source":{"kind":"note","ref":"kite-review-4","author":"agent_7"},
    "scope":{"project":"kite","principal":"principal_3"},
    "access":{"read":["owner"],"write":["owner"]},
    "relationships":[{"kind":"supersedes","id":"mem_a16"}],
    "recall_pinned":true,"actionable":true,"d_score":0.32,"salience":0.85,
    "metadata":{"kite":[null,{"雪":[9007199254740993,0.1234567890123456789012345]}]}
}"#;

#[test]
fn correction_survives_restarts_and_stays_local() {
    let dir = tempfile::tempdir().unwrap();
    let a = Store::new(&dir.path().join("a"));
    let b = Store::new(&dir.path().join("b"));
    let added = a.ok(&["add", DECISION]);
    let id = added["record"]["id"].as_str().unwrap();
    let mut expected: Value = serde_json::from_str(DECISION).unwrap();
    expected["version"] = json!(1);
    expected["revision"] = json!(1);
    expected["protected"] = json!(false);
    expected["id"] = json!(id);
    expected["created_at"] = added["record"]["created_at"].clone();
    expected["updated_at"] = expected["created_at"].clone();
    assert_eq!(added["record"], expected);
    a.hits("Cedar", &[id]);
    a.hits("exports", &[id]);

    for (revision, patch) in [
        (2, json!({"text":"Kite chose Maple"})),
        (3, json!({"tags":["kite","delivery"]})),
        (4, json!({"tags":["kite","delivery"]})),
    ] {
        let saved = a.ok(&["update", id, &patch.to_string()]);
        expected
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        expected["updated_at"] = saved["record"]["updated_at"].clone();
        expected["revision"] = json!(revision);
        assert_eq!(saved["record"], expected);
        assert_eq!(a.ok(&["get", id])["record"], expected);
    }
    a.error(&["update", id, r#"{"text":" "}"#]);
    a.hits("Cedar", &[]);
    a.hits("exports", &[]);
    b.error(&["get", id, "--store", a.path.to_str().unwrap()]);
    let absent = b.error(&["get", id]);
    assert_eq!(b.error(&["update", id, r#"{"text":"X"}"#]), absent);
    assert_eq!(b.error(&["remove", id]), absent);
    assert_eq!(b.ok(&["list"])["count"], 0);
    for term in ["Maple", "delivery"] {
        b.hits(term, &[]);
        a.hits(term, &[id]);
    }
    assert_eq!(a.ok(&["get", id])["record"], expected);

    let locked = a.ok(&[
        "add",
        r#"{"type":"note","text":"Quartz","protected":true,
            "source":{"kind":"note","ref":"sample"}}"#,
    ]);
    let other = locked["record"]["id"].as_str().unwrap();
    assert_eq!(locked["record"]["recall_pinned"], false);
    a.error(&["update", other, r#"{"text":"X"}"#]);
    a.error(&["update", other, r#"{"protected":false,"text":"X"}"#]);
    a.error(&["remove", other]);
    assert_eq!(a.ok(&["remove", id])["id"], id);
    assert_eq!(a.error(&["get", id]), absent);
    a.hits("Maple", &[]);
    a.hits("delivery", &[]);
    a.hits("Quartz", &[other]);
    assert_eq!(a.ok(&["list"])["records"], json!([locked["record"]]));
}

#[test]
fn literal_tokens_and_whole_tags_are_separate() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(&dir.path().join("search"));
    let added = store.ok(&[
        "add",
        r#"{"type":"note","text":"Café and ộak green",
            "source":{"kind":"note","ref":"hiddenword"},"tags":["Green","Ice Blue","Été"]}"#,
    ]);
    let id = added["record"]["id"].as_str().unwrap();
    for term in [
        "oak-cafe",
        "green",
        " ICE BLUE ",
        "ÉTé",
        r#""green café""#,
        "AND",
    ] {
        store.hits(term, &[id]);
    }
    for term in [
        "caf*",
        "blue",
        "oak blue",
        "oak OR green",
        "été",
        "hiddenword",
    ] {
        store.hits(term, &[]);
    }
    store.ok(&["update", id, r#"{"tags":[],"text":"Birch"}"#]);
    store.hits("ice blue", &[]);
    store.hits("oak", &[]);
    store.hits("Birch", &[id]);

    let prefix = "a".repeat(32768);
    let patch = json!({"text": format!("{prefix}x")});
    store.ok(&["update", id, &patch.to_string()]);
    store.hits(&prefix[..32767], &[]);
    store.error(&["search", &prefix]);
    store.error(&["search", &format!("{prefix}y")]);
    store.error(&["search", &"雪".repeat(10923)]);
}

#[test]
fn restrictions_precede_protection_order_and_limits() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(&dir.path().join("access"));
    let mut ids = Vec::new();
    for _ in 0..3 {
        let added = store.ok(&["add", DECISION]);
        ids.push(added["record"]["id"].as_str().unwrap().to_owned());
    }
    ids.sort();
    let hidden = &ids[0];
    let db = Connection::open(&store.path).unwrap();
    db.execute(
        "UPDATE sencias_memory SET updated_at = '2000-01-10T12:00:00Z'",
        [],
    )
    .unwrap();
    db.execute(
        "UPDATE sencias_memory SET record = json_set(record, '$.access.read[0]', 'unknown',
         '$.protected', json('true')), updated_at = '2099-01-01T00:00:00Z' WHERE id = ?1",
        [hidden],
    )
    .unwrap();
    drop(db);
    let absent = store.error(&["get", "missing"]);
    assert_eq!(store.error(&["get", hidden]), absent);
    assert_eq!(store.error(&["remove", hidden]), absent);
    assert_eq!(store.error(&["update", hidden, r#"{"tags":[]}"#]), absent);
    for args in [&["list"][..], &["search", "Cedar"], &["search", "exports"]] {
        let page = store.ok(&[args, &["--limit", "1"]].concat());
        assert_eq!(page["count"], 1);
        assert_eq!(page["records"][0]["id"], ids[1]);
        assert_eq!(page["has_more"], true);
        let page = store.ok(&[args, &["--limit", "2"]].concat());
        assert_eq!(page["count"], 2);
        assert_eq!(page["records"][1]["id"], ids[2]);
        assert_eq!(page["has_more"], false);
    }
    store.ok(&["update", &ids[2], r#"{"text":"Kite chose Cedar"}"#]);
    assert_eq!(store.ok(&["list"])["records"][0]["id"], ids[2]);
}

#[test]
fn invalid_inputs_do_not_change_records() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(&dir.path().join("invalid"));
    for extra in [
        r#""id":"chosen""#,
        r#""version":2"#,
        r#""store":"other""#,
        r#""access":{"read":["owner"],"write":["all"]}"#,
        r#""scope":{"store":"other"}"#,
        r#""relationships":[{"id":"x","kind":"ref","path":"b"}]"#,
        r#""metadata":{"x":[{"a":1,"\u0061":2}]}"#,
        r#""protected":1"#,
        r#""d_score":1e999"#,
        r#""tags":["Blue","blue"]"#,
    ] {
        let input =
            format!(r#"{{"type":"note","text":"ok","source":{{"kind":"a","ref":"b"}},{extra}}}"#);
        store.error(&["add", &input]);
    }
    assert_eq!(store.ok(&["list"])["count"], 0);
    let added = store.ok(&["add", DECISION]);
    let id = added["record"]["id"].as_str().unwrap();
    for patch in [
        "{}",
        "{",
        "{}{}",
        r#"{"text":"a","text":"b"}"#,
        r#"{"tags":[null]}"#,
        r#"{"tags":[" "]}"#,
        r#"{"source":null}"#,
        r#"{"store":"b"}"#,
    ] {
        store.error(&["update", id, patch]);
    }
    for query in ["", "   ", "!!!"] {
        store.error(&["search", query]);
    }
    for limit in ["0", "101", "-1", "many"] {
        store.error(&["list", "--limit", limit]);
    }
    assert_eq!(store.ok(&["get", id])["record"], added["record"]);
}
