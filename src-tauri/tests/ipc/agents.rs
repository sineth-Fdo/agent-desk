//! No agent is started here, because that would run the real Claude Code. See `tests/agents/`.

use super::*;

fn details(name: &str) -> Value {
    json!({ "name": name, "model": "haiku", "instructions": "Be brief.", "permissionMode": "plan" })
}

fn add_project(test: &TestApp) -> (String, PathBuf) {
    let path = test.directory.path().canonicalize().unwrap().join("shop");
    std::fs::create_dir_all(&path).unwrap();
    let project = invoke(test, "project_add", json!({ "path": path })).unwrap();
    (project["id"].as_str().unwrap().to_owned(), path)
}

#[test]
fn agents_can_be_created_changed_and_deleted() {
    let test = start("main");
    let id = invoke(
        &test,
        "agent_create",
        json!({ "details": details("Reviewer") }),
    )
    .unwrap();
    let taken = invoke(
        &test,
        "agent_create",
        json!({ "details": details("Reviewer") }),
    );
    assert_eq!(taken.unwrap_err()["code"], "NAME_TAKEN");

    let test = restart(test);
    let mut expected = details("Reviewer");
    expected["id"] = id.clone();
    assert_eq!(
        invoke(&test, "agent_list", json!({})).unwrap(),
        json!([expected])
    );

    let changes = json!({ "id": id, "details": details("Tester") });
    invoke(&test, "agent_update", changes.clone()).unwrap();
    assert_eq!(
        invoke(&test, "agent_list", json!({})).unwrap()[0]["name"],
        "Tester"
    );
    invoke(&test, "agent_delete", json!({ "id": id })).unwrap();
    assert_eq!(invoke(&test, "agent_list", json!({})).unwrap(), json!([]));
    for (command, arguments) in [
        ("agent_update", changes),
        ("agent_delete", json!({ "id": id })),
    ] {
        let error = invoke(&test, command, arguments).unwrap_err();
        assert_eq!(error["code"], "NOT_FOUND", "{command}");
    }
}

#[test]
fn unsafe_agents_are_refused() {
    let test = start("main");
    let create = |field: &str, value: Value| {
        let mut details = details("Reviewer");
        details[field] = value;
        invoke(&test, "agent_create", json!({ "details": details })).unwrap_err()
    };
    assert_eq!(create("name", json!(" "))["code"], "INVALID_INPUT");
    assert_eq!(create("model", json!("--bare"))["code"], "INVALID_INPUT");
    // Not one of the known values, so the command is not even called.
    for mode in ["bypassPermissions", "dontAsk", "auto"] {
        assert!(create("permissionMode", json!(mode)).is_string(), "{mode}");
    }
    assert_eq!(invoke(&test, "agent_list", json!({})).unwrap(), json!([]));
}

#[test]
fn a_session_needs_an_agent_a_project_and_a_prompt() {
    let test = start("main");
    let (project, _) = add_project(&test);
    let agent = invoke(
        &test,
        "agent_create",
        json!({ "details": details("Reviewer") }),
    )
    .unwrap();
    let create = |agent: &Value, project: &str, prompt: &str| {
        let arguments = json!({ "agentId": agent, "projectId": project, "prompt": prompt });
        invoke(&test, "session_create", arguments).unwrap_err()["code"].clone()
    };
    assert_eq!(create(&agent, &project, " "), "INVALID_INPUT");
    assert_eq!(create(&agent, "unknown", "Hello"), "NOT_FOUND");
    assert_eq!(create(&json!("unknown"), &project, "Hello"), "NOT_FOUND");
    assert_eq!(invoke(&test, "session_list", json!({})).unwrap(), json!([]));
    assert_eq!(
        invoke(&test, "session_status_list", json!({})).unwrap(),
        json!([])
    );
}

#[test]
fn unknown_sessions_and_decisions_are_reported() {
    let test = start("main");
    let refused = [
        (
            "session_prompt",
            json!({ "id": "x", "prompt": "Hello" }),
            "NOT_FOUND",
        ),
        ("session_delete", json!({ "id": "x" }), "NOT_FOUND"),
        (
            "session_follow",
            json!({ "id": "x", "channel": "__CHANNEL__:1" }),
            "NOT_FOUND",
        ),
        (
            "approval_decide",
            json!({ "id": "x", "decision": "allow" }),
            "INVALID_TRANSITION",
        ),
    ];
    for (command, arguments, code) in refused {
        assert_eq!(
            invoke(&test, command, arguments).unwrap_err()["code"],
            code,
            "{command}"
        );
    }
    invoke(&test, "session_stop", json!({ "id": "x", "force": false })).unwrap();
    invoke(&test, "session_unfollow", json!({ "viewer": 7 })).unwrap();
    assert_eq!(
        invoke(&test, "session_run_list", json!({ "id": "x" })).unwrap(),
        json!([])
    );
}

#[test]
fn trust_is_given_to_one_project_until_it_is_removed() {
    let test = start("main");
    let (id, path) = add_project(&test);
    std::fs::write(path.join("CLAUDE.md"), "Hello").unwrap();
    let trust = || invoke(&test, "project_trust_get", json!({ "id": id })).unwrap();
    assert_eq!(trust()["trusted"], false);
    assert_eq!(trust()["configuration"]["guidance"], json!(["CLAUDE.md"]));
    invoke(
        &test,
        "project_trust_set",
        json!({ "id": id, "trusted": true }),
    )
    .unwrap();
    assert_eq!(trust()["trusted"], true);

    invoke(&test, "project_remove", json!({ "id": id })).unwrap();
    let error = invoke(&test, "project_trust_get", json!({ "id": id })).unwrap_err();
    assert_eq!(error["code"], "NOT_FOUND");
    let set = json!({ "id": id, "trusted": true });
    let error = invoke(&test, "project_trust_set", set).unwrap_err();
    assert_eq!(error["code"], "NOT_FOUND");
    assert_eq!(add_project(&test).0, id);
    assert_eq!(trust()["trusted"], false);
}

#[test]
fn the_runtime_status_contains_no_personal_data() {
    let test = start("main");
    let status = invoke(&test, "runtime_status", json!({})).unwrap();
    assert_eq!(status["name"], "Claude Code");
    let mut names: Vec<_> = status.as_object().unwrap().keys().collect();
    names.sort();
    assert_eq!(names, ["account", "name", "program", "support", "version"]);
    if let Some(account) = status["account"].as_object() {
        let mut names: Vec<_> = account.keys().collect();
        names.sort();
        assert_eq!(names, ["method", "signedIn"]);
    }
}
