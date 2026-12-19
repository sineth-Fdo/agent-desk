//! Tauri command handlers: read arguments, call a use case, convert errors.
//!
//! A new command must be added in three places: `register` below, the list in `build.rs`, and
//! `capabilities/main.json`. The test in `tests/ipc.rs` covers all three.

pub mod app;
pub mod projects;
pub mod settings;

use tauri::{Builder, Runtime};

pub fn register<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    builder.invoke_handler(tauri::generate_handler![
        app::app_info,
        projects::project_pick_directory,
        projects::project_add,
        projects::project_list,
        projects::project_rename,
        projects::project_remove,
        settings::settings_get,
        settings::settings_set,
    ])
}
