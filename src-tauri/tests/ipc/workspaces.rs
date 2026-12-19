use std::fs;

use serde_json::{Value, json};

use super::{TestApp, invoke, restart, start};

/// Starts the application with some registered projects and returns their IDs.
fn start_with_projects<const N: usize>(
    names: [&str; N],
) -> (TestApp, tempfile::TempDir, [Value; N]) {
    let code = tempfile::tempdir().unwrap();
    let test = start("main");
    let ids = names.map(|name| {
        let path = code.path().join(name);
        fs::create_dir(&path).unwrap();
        invoke(&test, "project_add", json!({ "path": path })).unwrap()["id"].clone()
    });
    (test, code, ids)
}

fn details(name: &str, project_ids: &[&Value]) -> Value {
    json!({ "name": name, "description": "", "projectIds": project_ids })
}

fn create(test: &TestApp, details: Value) -> Result<Value, Value> {
    invoke(test, "workspace_create", json!({ "details": details }))
}

fn update(test: &TestApp, id: &Value, details: Value) -> Result<Value, Value> {
    invoke(
        test,
        "workspace_update",
        json!({ "id": id, "details": details }),
    )
}

fn list(test: &TestApp) -> Vec<Value> {
    let workspaces = invoke(test, "workspace_list", json!({})).unwrap();
    workspaces.as_array().unwrap().clone()
}

/// The only workspace, with its project IDs sorted.
fn only(test: &TestApp) -> Value {
    let [mut workspace] = <[Value; 1]>::try_from(list(test)).unwrap();
    workspace["projectIds"]
        .as_array_mut()
        .unwrap()
        .sort_by_key(|id| id.to_string());
    workspace
}

#[test]
fn a_workspace_with_several_repositories_survives_a_restart() {
    let (test, _code, [web, api, ui]) = start_with_projects(["web", "api", "ui"]);
    let id = create(
        &test,
        json!({
            "name": " Shop ",
            "description": "Web shop\nand its API",
            "projectIds": [web, api, ui],
        }),
    )
    .unwrap();

    let test = restart(test);
    let workspace = only(&test);
    assert_eq!(workspace["id"], id);
    assert_eq!(workspace["name"], "Shop");
    assert_eq!(workspace["description"], "Web shop\nand its API");
    // IDs sort by creation time.
    assert_eq!(workspace["projectIds"], json!([web, api, ui]));
}

#[test]
fn every_part_can_be_changed() {
    let (test, _code, [web, api, ui]) = start_with_projects(["web", "api", "ui"]);
    let id = create(&test, details("Shop", &[&web, &api])).unwrap();
    let changed = json!({ "name": "Store", "description": "New", "projectIds": [api, ui] });
    update(&test, &id, changed).unwrap();

    let workspace = only(&test);
    assert_eq!(workspace["name"], "Store");
    assert_eq!(workspace["description"], "New");
    assert_eq!(workspace["projectIds"], json!([api, ui]));

    update(&test, &id, details("Store", &[])).unwrap();
    assert_eq!(only(&test)["projectIds"], json!([]));
}

#[test]
fn deleting_a_workspace_keeps_its_projects() {
    let (test, code, [web]) = start_with_projects(["web"]);
    let id = create(&test, details("Shop", &[&web])).unwrap();
    create(&test, details("Other", &[&web])).unwrap();
    invoke(&test, "workspace_delete", json!({ "id": id })).unwrap();

    assert_eq!(only(&test)["name"], "Other");
    let projects = invoke(&test, "project_list", json!({})).unwrap();
    assert_eq!(projects[0]["id"], web);
    assert!(code.path().join("web").is_dir());
}

#[test]
fn a_removed_project_returns_to_its_workspaces_when_restored() {
    let (test, code, [web, api]) = start_with_projects(["web", "api"]);
    let id = create(&test, details("Shop", &[&web, &api])).unwrap();
    invoke(&test, "project_remove", json!({ "id": web })).unwrap();
    assert_eq!(only(&test)["projectIds"], json!([api]));

    // Saving what the user can see must not forget the removed project.
    update(&test, &id, details("Store", &[&api])).unwrap();
    let path = code.path().join("web");
    invoke(&test, "project_add", json!({ "path": path })).unwrap();
    assert_eq!(only(&test)["projectIds"], json!([web, api]));
}

#[test]
fn a_refused_change_leaves_everything_as_it_was() {
    let (test, _code, [web, api]) = start_with_projects(["web", "api"]);
    let shop = create(&test, details("Shop", &[&web])).unwrap();
    create(&test, details("Other", &[])).unwrap();
    invoke(&test, "project_remove", json!({ "id": api })).unwrap();
    let before = list(&test);
    let code = |result: Result<Value, Value>| result.unwrap_err()["code"].clone();

    let unknown = json!("unknown");
    for project in [&unknown, &api] {
        // The workspace itself is written before the missing project is noticed.
        let changed = details("Renamed", &[&web, project]);
        assert_eq!(code(update(&test, &shop, changed.clone())), "NOT_FOUND");
        assert_eq!(code(create(&test, changed)), "NOT_FOUND");
    }
    assert_eq!(
        code(update(&test, &shop, details("Other", &[]))),
        "NAME_TAKEN"
    );
    assert_eq!(code(create(&test, details("Shop", &[]))), "NAME_TAKEN");
    assert_eq!(code(create(&test, details(" ", &[]))), "INVALID_INPUT");
    assert_eq!(
        code(update(&test, &unknown, details("X", &[]))),
        "NOT_FOUND"
    );
    let missing = json!({ "id": "unknown" });
    assert_eq!(
        code(invoke(&test, "workspace_delete", missing)),
        "NOT_FOUND"
    );

    assert_eq!(list(&test), before);
}

#[test]
fn a_project_listed_twice_is_added_once() {
    let (test, _code, [web]) = start_with_projects(["web"]);
    create(&test, details("Shop", &[&web, &web])).unwrap();
    assert_eq!(only(&test)["projectIds"], json!([web]));
}
