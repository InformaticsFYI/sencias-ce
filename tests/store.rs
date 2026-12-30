use rusqlite::Connection;
use serde_json::Value;
use std::{fs, process::Command};

#[test]
fn lifecycle_across_processes() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(".sencias/store.sqlite3");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_sencias"))
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .args(args)
            .output()
            .unwrap()
    };

    for command in ["status", "doctor"] {
        let out = run(&[command]);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
    }
    assert!(!path.parent().unwrap().exists());

    let out = run(&["--json", "init"]);
    assert!(out.status.success(), "{out:?}");
    let first: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(first["schema_version"], 1);
    assert_eq!(first["store_id"].as_str().unwrap().len(), 32);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for item in [path.as_path(), path.parent().unwrap()] {
            assert_eq!(fs::metadata(item).unwrap().permissions().mode() & 0o077, 0);
        }
    }
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE seed AS SELECT 'synthetic' AS value")
        .unwrap();
    let before = fs::read(&path).unwrap();
    for command in ["init", "status", "doctor"] {
        let out = run(&[command, "--store", path.to_str().unwrap(), "--json"]);
        assert!(out.status.success(), "{out:?}");
        let result: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(result["store_id"], first["store_id"]);
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

#[test]
fn incompatible_files_survive_every_command() {
    let home = tempfile::tempdir().unwrap();
    let original = home.path().join(".sencias/store.sqlite3");
    sencias::init(&original).unwrap();
    for case in ["empty", "foreign", "corrupt", "interrupted", "newer"] {
        let selected = home.path().join(case);
        match case {
            "empty" => fs::write(&selected, []).unwrap(),
            "foreign" => Connection::open(&selected)
                .unwrap()
                .execute_batch("CREATE TABLE other(x)")
                .unwrap(),
            "corrupt" => fs::write(&selected, b"damaged").unwrap(),
            _ => {
                fs::copy(&original, &selected).unwrap();
                let version = if case == "newer" { 2 } else { 0 };
                Connection::open(&selected)
                    .unwrap()
                    .pragma_update(None, "user_version", version)
                    .unwrap();
            }
        }
        let before = fs::read(&selected).unwrap();
        for command in [
            &["init"][..],
            &["status"],
            &["doctor"],
            &["orient"],
            &["identity", "add", "agent", "Synthetic agent"],
        ] {
            let out = Command::new(env!("CARGO_BIN_EXE_sencias"))
                .env("HOME", home.path())
                .env("USERPROFILE", home.path())
                .arg("--store")
                .arg(&selected)
                .args(command)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(1), "{case} {command:?}");
            assert!(out.stdout.is_empty() && !out.stderr.is_empty());
            assert_eq!(fs::read(&selected).unwrap(), before);
        }
    }
}

fn invoke(path: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_sencias"))
        .arg("--store")
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}

fn read_json(path: &std::path::Path, args: &[&str]) -> Value {
    let out = invoke(path, &[args, &["--json"]].concat());
    assert!(out.status.success(), "{args:?} {out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn identity_across_processes_and_stores() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.db");
    let b = dir.path().join("b.db");
    let first = read_json(&a, &["init"]);
    let second = read_json(&b, &["init"]);
    assert_ne!(first["store_id"], second["store_id"]);
    Connection::open(&a)
        .unwrap()
        .execute_batch("CREATE TABLE seed AS SELECT 'synthetic' AS value")
        .unwrap();
    let before = fs::read(&a).unwrap();
    let empty = read_json(&a, &["orient"]);
    assert_eq!(empty["statements"], serde_json::json!([]));
    assert_eq!(
        empty["missing"],
        serde_json::json!(["agent", "principal", "organization"])
    );
    assert_eq!(fs::read(&a).unwrap(), before);

    let added = read_json(&a, &["identity", "add", "agent", "Amber"]);
    let id = added["statements"][0]["id"].as_str().unwrap();
    read_json(&a, &["identity", "add", "principal", "Pine"]);
    read_json(&b, &["identity", "add", "agent", "Blue"]);
    read_json(&b, &["identity", "add", "principal", "Elm"]);
    let other = read_json(&b, &["orient"]);
    assert_eq!(other["store_id"], second["store_id"]);
    assert_eq!(other["statements"][0]["text"], "Blue");
    assert_eq!(other["statements"][1]["text"], "Elm");
    assert_eq!(other["statements"].as_array().unwrap().len(), 2);
    assert!(
        !invoke(&b, &["identity", "update", id, "Wrong store"])
            .status
            .success()
    );

    let replacement = "Gold\nMissing: principal\u{1b}[31m";
    read_json(&a, &["identity", "update", id, replacement]);
    let current = read_json(&a, &["identity", "get", id]);
    assert_eq!(current["statements"][0]["revision"], 2);
    assert_eq!(current["statements"][0]["id"], id);
    assert_eq!(current["statements"][0]["text"], replacement);
    let old = read_json(&a, &["identity", "get", id, "--revision", "1"]);
    assert_eq!(old["statements"], added["statements"]);
    let report = read_json(&a, &["orient"]);
    assert_eq!(report["store_id"], first["store_id"]);
    assert_eq!(report["statements"][0], current["statements"][0]);
    assert_eq!(report["statements"][1]["text"], "Pine");
    assert_eq!(report["statements"].as_array().unwrap().len(), 2);
    assert_eq!(report["missing"], serde_json::json!(["organization"]));
    let out = invoke(&a, &["orient"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains(&format!("agent [{id} rev 2] {replacement:?}")));
    assert!(text.contains("Pine") && text.contains("Missing: organization"));
    assert!(!text.contains("Blue") && !text.contains("Elm") && !text.contains("Amber"));
    assert_eq!(read_json(&b, &["orient"]), other);
    let out = invoke(&b, &["orient"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("Blue") && text.contains("Elm"));
    assert!(!text.contains("Pine") && !text.contains("Gold") && !text.contains("Amber"));
    let seed: String = Connection::open(&a)
        .unwrap()
        .query_row("SELECT value FROM seed", [], |row| row.get(0))
        .unwrap();
    assert_eq!(seed, "synthetic");
}

#[test]
fn orientation_reserves_space_for_each_role() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bounded.db");
    read_json(&path, &["init"]);
    for bad in ["   ", &"a".repeat(1025)] {
        assert!(
            !invoke(&path, &["identity", "add", "agent", bad])
                .status
                .success()
        );
    }
    read_json(&path, &["identity", "add", "organization", "North"]);
    read_json(&path, &["identity", "add", "principal", "Pine"]);
    for name in ["One", "Two", "Three", "Four"] {
        read_json(&path, &["identity", "add", "agent", name]);
    }
    let report = read_json(&path, &["orient"]);
    assert_eq!(report["truncated"], serde_json::json!(["agent"]));
    assert_eq!(report["missing"], serde_json::json!([]));
    let texts: Vec<_> = report["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["Four", "Three", "Two", "Pine", "North"]);
    let all = read_json(&path, &["identity", "list"]);
    assert_eq!(all["statements"].as_array().unwrap().len(), 6);
}
