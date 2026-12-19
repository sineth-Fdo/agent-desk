//! Calls the commands the way the webview does, through the real capability file.

mod agents;
mod projects;
mod services;
mod workspaces;

use std::path::PathBuf;
use std::sync::Arc;

use agentdesk_lib::{
    commands,
    state::{AppState, Paths},
};
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Manager, WebviewWindow, WebviewWindowBuilder};

struct TestApp {
    app: tauri::App<MockRuntime>,
    window: WebviewWindow<MockRuntime>,
    directory: tempfile::TempDir,
}

fn start(window_label: &str) -> TestApp {
    let directory = tempfile::tempdir().unwrap();
    let data_dir = directory.path().to_owned();
    start_in(directory, data_dir, window_label)
}

fn start_in(directory: tempfile::TempDir, data_dir: PathBuf, window_label: &str) -> TestApp {
    let app = commands::register(mock_builder())
        .build(tauri::generate_context!())
        .unwrap();
    let paths = Paths {
        data_dir,
        runtime_dir: directory.path().join("run"),
        program: env!("CARGO_BIN_EXE_agentdesk").into(),
    };
    let (services, agents) = (Arc::new(|_: &_| ()), Arc::new(|_: &_| ()));
    app.manage(AppState::initialize(paths, services, agents));
    let window = WebviewWindowBuilder::new(&app, window_label, Default::default())
        // Without this, Tauri creates the user's real data directory, even for a mock window.
        .data_directory(directory.path().join("webview"))
        .build()
        .unwrap();
    TestApp {
        app,
        window,
        directory,
    }
}

/// Closes the application and opens it again with the same data.
fn restart(test: TestApp) -> TestApp {
    let TestApp {
        app,
        window,
        directory,
    } = test;
    drop((app, window));
    let data_dir = directory.path().to_owned();
    start_in(directory, data_dir, "main")
}

fn invoke(test: &TestApp, command: &str, arguments: Value) -> Result<Value, Value> {
    invoke_from("tauri://localhost", test, command, arguments)
}

fn invoke_from(
    origin: &str,
    test: &TestApp,
    command: &str,
    arguments: Value,
) -> Result<Value, Value> {
    let request = InvokeRequest {
        cmd: command.into(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: origin.parse().unwrap(),
        body: InvokeBody::Json(arguments),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    get_ipc_response(&test.window, request).map(|body| body.deserialize().unwrap())
}

#[test]
fn app_info_returns_structured_data() {
    let test = start("main");
    let info = invoke(&test, "app_info", json!({})).unwrap();
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(info["dataDir"], test.directory.path().to_str().unwrap());
    assert_eq!(info["database"]["schemaVersion"], 5);
}

#[test]
fn settings_can_be_read_and_changed() {
    let test = start("main");
    let theme = || invoke(&test, "settings_get", json!({})).unwrap()["theme"].clone();
    assert_eq!(theme(), "dark");
    invoke(
        &test,
        "settings_set",
        json!({ "settings": { "theme": "light" } }),
    )
    .unwrap();
    assert_eq!(theme(), "light");
}

#[test]
fn invalid_settings_are_rejected() {
    let test = start("main");
    for settings in [
        json!({ "theme": "sepia" }),
        json!({ "theme": "dark", "x": 1 }),
    ] {
        assert!(invoke(&test, "settings_set", json!({ "settings": settings })).is_err());
    }
}

#[test]
fn a_window_without_the_capability_is_refused() {
    let test = start("other");
    let error = invoke(&test, "app_info", json!({})).unwrap_err();
    assert!(error.as_str().unwrap().contains("not allowed"), "{error}");
}

#[test]
fn a_remote_page_is_refused() {
    let test = start("main");
    let error = invoke_from("https://example.com", &test, "app_info", json!({})).unwrap_err();
    assert!(error.as_str().unwrap().contains("not allowed"), "{error}");
}

#[test]
fn a_database_failure_reaches_the_frontend_as_a_typed_error() {
    let directory = tempfile::tempdir().unwrap();
    let blocked = directory.path().join("file");
    std::fs::write(&blocked, "").unwrap();

    let test = start_in(directory, blocked, "main");
    let error = invoke(&test, "app_info", json!({})).unwrap_err();
    assert_eq!(error["code"], "DATABASE_UNAVAILABLE");
}
