use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Value, json};

use super::{TestApp, invoke, start, start_in};

/// A repository with a few files, outside AgentDesk's data directory.
fn repository() -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().canonicalize().unwrap().join("shop-api");
    fs::create_dir_all(path.join(".git")).unwrap();
    fs::create_dir_all(path.join("src")).unwrap();
    fs::write(path.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(path.join("src/main.ts"), "export {};\n").unwrap();
    fs::write(
        path.join("package.json"),
        r#"{"dependencies":{"express":"5"}}"#,
    )
    .unwrap();
    (directory, path)
}

/// Every file and directory with its contents and modification time.
fn snapshot(path: &Path) -> BTreeMap<PathBuf, (SystemTime, Option<Vec<u8>>)> {
    let mut found = BTreeMap::new();
    let mut pending = vec![path.to_owned()];
    while let Some(path) = pending.pop() {
        let metadata = fs::metadata(&path).unwrap();
        let contents = metadata.is_file().then(|| fs::read(&path).unwrap());
        if metadata.is_dir() {
            pending.extend(
                fs::read_dir(&path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path()),
            );
        }
        found.insert(path, (metadata.modified().unwrap(), contents));
    }
    found
}

fn add(test: &TestApp, path: &Path) -> Result<Value, Value> {
    invoke(test, "project_add", json!({ "path": path }))
}

fn list(test: &TestApp) -> Vec<Value> {
    let projects = invoke(test, "project_list", json!({})).unwrap();
    projects.as_array().unwrap().clone()
}

#[test]
fn a_project_survives_a_restart() {
    let (_directory, path) = repository();
    let TestApp {
        _app: app,
        window,
        directory,
    } = {
        let test = start("main");
        let added = add(&test, &path).unwrap();
        assert_eq!(added["name"], "shop-api");
        assert_eq!(added["path"], path.to_str().unwrap());
        assert_eq!(added["gitRoot"], path.to_str().unwrap());
        assert_eq!(added["technologies"], json!(["Express", "Node.js"]));
        assert_eq!(added["status"], "available");
        test
    };
    drop((app, window));

    let data_dir = directory.path().to_owned();
    let restarted = start_in(directory, data_dir, "main");
    let projects = list(&restarted);
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0]["name"], "shop-api");
}

#[test]
fn no_operation_changes_the_directory() {
    let (_directory, path) = repository();
    let before = snapshot(&path);
    assert!(before.len() > 5);

    let test = start("main");
    let id = add(&test, &path).unwrap()["id"].clone();
    list(&test);
    invoke(&test, "project_rename", json!({ "id": id, "name": "Shop" })).unwrap();
    invoke(&test, "project_remove", json!({ "id": id })).unwrap();

    assert!(list(&test).is_empty());
    assert_eq!(snapshot(&path), before);
}

#[test]
fn adding_a_removed_project_again_restores_it() {
    let (_directory, path) = repository();
    let test = start("main");
    let id = add(&test, &path).unwrap()["id"].clone();
    invoke(&test, "project_rename", json!({ "id": id, "name": "Shop" })).unwrap();
    invoke(&test, "project_remove", json!({ "id": id })).unwrap();

    let restored = add(&test, &path).unwrap();
    assert_eq!(restored["id"], id);
    assert_eq!(restored["name"], "Shop");
    assert_eq!(list(&test).len(), 1);
}

#[test]
fn a_directory_can_be_registered_only_once() {
    let (_directory, path) = repository();
    let test = start("main");
    add(&test, &path).unwrap();
    let error = add(&test, &path.join("src/..")).unwrap_err();
    assert_eq!(error["code"], "PROJECT_EXISTS");
    assert_eq!(list(&test).len(), 1);
}

#[test]
fn a_moved_directory_is_listed_as_missing_until_it_returns() {
    let (_directory, path) = repository();
    let test = start("main");
    add(&test, &path).unwrap();

    let elsewhere = path.with_file_name("moved");
    fs::rename(&path, &elsewhere).unwrap();
    assert_eq!(list(&test)[0]["status"], "missing");

    fs::rename(&elsewhere, &path).unwrap();
    assert_eq!(list(&test)[0]["status"], "available");
}

#[test]
fn invalid_requests_have_specific_codes() {
    let (_directory, path) = repository();
    let test = start("main");
    let code = |result: Result<Value, Value>| result.unwrap_err()["code"].clone();

    assert_eq!(code(add(&test, &path.join("absent"))), "PATH_NOT_FOUND");
    assert_eq!(
        code(add(&test, &path.join("package.json"))),
        "PATH_NOT_A_DIRECTORY"
    );
    assert_eq!(code(add(&test, Path::new("shop-api"))), "INVALID_INPUT");

    let id = add(&test, &path).unwrap()["id"].clone();
    let blank = json!({ "id": id, "name": "  " });
    assert_eq!(
        code(invoke(&test, "project_rename", blank)),
        "INVALID_INPUT"
    );

    let unknown = json!({ "id": "unknown", "name": "x" });
    assert_eq!(code(invoke(&test, "project_rename", unknown)), "NOT_FOUND");
    let unknown = json!({ "id": "unknown" });
    assert_eq!(code(invoke(&test, "project_remove", unknown)), "NOT_FOUND");
}
