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
        for command in ["init", "status", "doctor"] {
            let out = Command::new(env!("CARGO_BIN_EXE_sencias"))
                .env("HOME", home.path())
                .env("USERPROFILE", home.path())
                .arg("--store")
                .arg(&selected)
                .arg(command)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(1), "{case} {command}");
            assert!(out.stdout.is_empty() && !out.stderr.is_empty());
            assert_eq!(fs::read(&selected).unwrap(), before);
        }
    }
}
