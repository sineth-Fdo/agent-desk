use std::time::Duration;

use serde_json::{Value, json};

use super::{TestApp, invoke, restart, start};

/// Registers a project and returns its ID.
fn project(test: &TestApp, name: &str) -> (tempfile::TempDir, Value) {
    let directory = tempfile::Builder::new().prefix(name).tempdir().unwrap();
    let project = invoke(test, "project_add", json!({ "path": directory.path() })).unwrap();
    (directory, project["id"].clone())
}

fn details(name: &str, depends_on: &[&Value]) -> Value {
    json!({
        "name": name,
        "command": "sleep 300",
        "workingSubdir": "",
        "envFile": null,
        "env": [],
        "expectedPort": null,
        "startupTimeoutMs": 60000,
        "stopTimeoutMs": 10000,
        "dependsOn": depends_on,
    })
}

fn create(test: &TestApp, project_id: &Value, details: Value) -> Result<Value, Value> {
    let arguments = json!({ "projectId": project_id, "details": details });
    invoke(test, "service_create", arguments)
}

fn update(test: &TestApp, id: &Value, details: Value) -> Result<Value, Value> {
    let arguments = json!({ "id": id, "details": details });
    invoke(test, "service_update", arguments)
}

fn list(test: &TestApp, command: &str) -> Vec<Value> {
    let items = invoke(test, command, json!({})).unwrap();
    items.as_array().unwrap().clone()
}

fn code(result: Result<Value, Value>) -> Value {
    result.unwrap_err()["code"].clone()
}

#[test]
fn a_service_survives_a_restart_and_its_values_are_only_in_the_form() {
    let test = start("main");
    let (_directory, shop) = project(&test, "shop");
    let full = json!({
        "name": " API ",
        "command": "bun run  dev --title 'My API'",
        "workingSubdir": "./apps/api/",
        "envFile": ".env",
        "env": [
            { "name": "A", "source": "literal", "value": "hunter2" },
            { "name": "B", "source": "inherit", "value": "HOME" },
        ],
        "expectedPort": 3000,
        "startupTimeoutMs": 90000,
        "stopTimeoutMs": 5000,
        "dependsOn": [],
    });
    let id = create(&test, &shop, full.clone()).unwrap();

    let test = restart(test);
    let mut expected = full;
    expected["name"] = json!("API");
    expected["command"] = json!("bun run dev --title 'My API'");
    expected["workingSubdir"] = json!("apps/api");
    let saved = invoke(&test, "service_get", json!({ "id": id })).unwrap();
    assert_eq!(saved, expected);

    let services = list(&test, "service_list");
    assert_eq!(services[0]["id"], id);
    assert_eq!(services[0]["projectId"], shop);
    assert!(!json!(services).to_string().contains("hunter2"));

    // Saving replaces the variables.
    update(&test, &id, details("API", &[])).unwrap();
    let saved = invoke(&test, "service_get", json!({ "id": id })).unwrap();
    assert_eq!(saved, details("API", &[]));
}

#[test]
fn a_refused_change_leaves_the_services_as_they_were() {
    let test = start("main");
    let (_shop, shop) = project(&test, "shop");
    let (_other, other) = project(&test, "other");
    let api = create(&test, &shop, details("API", &[])).unwrap();
    let web = create(&test, &shop, details("Web", &[&api])).unwrap();
    // A name has to be unique only within its project.
    create(&test, &other, details("API", &[])).unwrap();
    let before = list(&test, "service_list");
    let unknown = json!("unknown");

    let cycle = update(&test, &api, details("API", &[&web])).unwrap_err();
    assert_eq!(cycle["code"], "INVALID_INPUT");
    let message = cycle["message"].as_str().unwrap();
    assert!(
        message.contains("API \u{2192} Web \u{2192} API"),
        "{message}"
    );

    let changed = |change: fn(&mut Value)| {
        let mut details = details("New", &[]);
        change(&mut details);
        code(create(&test, &shop, details))
    };
    assert_eq!(changed(|d| d["command"] = json!("a && b")), "INVALID_INPUT");
    assert_eq!(
        changed(|d| d["workingSubdir"] = json!("../x")),
        "INVALID_INPUT"
    );
    assert_eq!(changed(|d| d["expectedPort"] = json!(0)), "INVALID_INPUT");

    for (name, depends_on, expected) in [
        ("Web", vec![], "NAME_TAKEN"),
        ("API", vec![&unknown], "NOT_FOUND"),
        // Itself.
        ("API", vec![&api], "NOT_FOUND"),
    ] {
        assert_eq!(
            code(update(&test, &api, details(name, &depends_on))),
            expected
        );
    }
    assert_eq!(
        code(create(&test, &shop, details("Web", &[]))),
        "NAME_TAKEN"
    );
    assert_eq!(
        code(create(&test, &unknown, details("X", &[]))),
        "NOT_FOUND"
    );
    assert_eq!(
        code(update(&test, &unknown, details("X", &[]))),
        "NOT_FOUND"
    );
    for command in ["service_get", "service_start", "service_delete"] {
        let result = invoke(&test, command, json!({ "id": "unknown" }));
        assert_eq!(code(result), "NOT_FOUND", "{command}");
    }
    assert_eq!(list(&test, "service_list"), before);
}

#[test]
fn dependencies_return_with_a_restored_project() {
    let test = start("main");
    let (directory, backend) = project(&test, "backend");
    let (_shop, shop) = project(&test, "shop");
    let api = create(&test, &backend, details("API", &[])).unwrap();
    let web = create(&test, &shop, details("Web", &[&api])).unwrap();
    invoke(&test, "project_remove", json!({ "id": backend })).unwrap();
    let services = list(&test, "service_list");
    assert_eq!(services.len(), 1);
    assert_eq!(services[0]["dependsOn"], json!([]));

    update(&test, &web, details("Website", &[])).unwrap();
    invoke(&test, "project_add", json!({ "path": directory.path() })).unwrap();
    let services = list(&test, "service_list");
    assert_eq!(services[1]["name"], "Website");
    assert_eq!(services[1]["dependsOn"], json!([api]));
}

#[test]
fn profiles_belong_to_a_workspace_and_only_one_is_the_default() {
    let test = start("main");
    let (_shop, shop) = project(&test, "shop");
    let (_other, other) = project(&test, "other");
    let api = create(&test, &shop, details("API", &[])).unwrap();
    let foreign = create(&test, &other, details("Foreign", &[])).unwrap();
    let workspace = json!({ "name": "Shop", "description": "", "projectIds": [shop] });
    let workspace = invoke(&test, "workspace_create", json!({ "details": workspace })).unwrap();

    let profile = |name: &str, is_default: bool, services: &[&Value]| json!({ "name": name, "isDefault": is_default, "serviceIds": services });
    let create = |details: Value| {
        let arguments = json!({ "workspaceId": workspace, "details": details });
        invoke(&test, "profile_create", arguments)
    };
    let first = create(profile("Backend", true, &[&api])).unwrap();
    let second = create(profile("Nothing", true, &[])).unwrap();
    let profiles = list(&test, "profile_list");
    assert_eq!(profiles[0]["id"], first);
    assert_eq!(profiles[0]["workspaceId"], workspace);
    assert_eq!(profiles[0]["serviceIds"], json!([api]));
    assert_eq!(
        [&profiles[0]["isDefault"], &profiles[1]["isDefault"]],
        [false, true]
    );

    let update = |id: &Value, details: Value| {
        invoke(
            &test,
            "profile_update",
            json!({ "id": id, "details": details }),
        )
    };
    update(&second, profile("All", false, &[&api])).unwrap();
    let before = list(&test, "profile_list");
    assert_eq!(before[0]["name"], "All");
    assert_eq!(before[0]["isDefault"], false);

    assert_eq!(code(create(profile("All", false, &[]))), "NAME_TAKEN");
    assert_eq!(code(create(profile(" ", false, &[]))), "INVALID_INPUT");
    assert_eq!(
        code(update(&first, profile("X", true, &[&foreign]))),
        "NOT_FOUND"
    );
    assert_eq!(list(&test, "profile_list"), before);

    let start = json!({ "id": workspace, "profileId": "unknown" });
    assert_eq!(code(invoke(&test, "workspace_start", start)), "NOT_FOUND");
    invoke(&test, "profile_delete", json!({ "id": second })).unwrap();
    invoke(&test, "workspace_delete", json!({ "id": workspace })).unwrap();
    assert!(list(&test, "profile_list").is_empty());
    assert_eq!(list(&test, "service_list").len(), 2);
}

#[test]
fn an_empty_workspace_has_nothing_to_start() {
    let test = start("main");
    let workspace = json!({ "name": "Empty", "description": "", "projectIds": [] });
    let workspace = invoke(&test, "workspace_create", json!({ "details": workspace })).unwrap();
    let start = invoke(&test, "workspace_start", json!({ "id": workspace }));
    assert_eq!(code(start), "INVALID_INPUT");
    invoke(&test, "workspace_stop", json!({ "id": workspace })).unwrap();
}

/// Uses the real login shell and containment of the machine.
#[test]
fn a_service_runs_through_the_commands() {
    let test = start("main");
    let (_shop, shop) = project(&test, "shop");
    let mut printing = details("API", &[]);
    printing["command"] = json!("bash -c 'echo hello; sleep 300'");
    let id = create(&test, &shop, printing).unwrap();

    // What arrives in the channel is covered in tests/services. Here it only has to be accepted.
    let follow = json!({ "serviceId": id, "channel": "__CHANNEL__:1" });
    let viewer = invoke(&test, "log_follow", follow).unwrap();

    invoke(&test, "service_start", json!({ "id": id })).unwrap();
    let statuses = list(&test, "service_status_list");
    assert_eq!(statuses[0]["serviceId"], id);
    assert_eq!(statuses[0]["state"], "starting");
    assert_eq!(
        code(invoke(&test, "service_delete", json!({ "id": id }))),
        "INVALID_TRANSITION"
    );
    let search = json!({ "serviceId": id, "text": "HELLO" });
    let found = (0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        let matches = invoke(&test, "log_search", search.clone()).unwrap();
        matches["lines"] == json!(["hello"])
    });
    assert!(found);

    invoke(&test, "log_unfollow", json!({ "viewer": viewer })).unwrap();
    invoke(&test, "service_stop", json!({ "id": id, "force": false })).unwrap();
    assert_eq!(list(&test, "service_status_list")[0]["state"], "stopped");
    invoke(&test, "service_delete", json!({ "id": id })).unwrap();
}
