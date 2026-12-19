//! Tauri command handlers: read arguments, call a use case, convert errors.
//!
//! A new command must be added in three places: `register` below, the list in `build.rs`, and
//! `capabilities/main.json`. The tests in `tests/ipc/` call every
//! command except the directory chooser, which needs a real window.

pub mod app;
pub mod projects;
pub mod settings;
pub mod workspaces;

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
        workspaces::workspace_list,
        workspaces::workspace_create,
        workspaces::workspace_update,
        workspaces::workspace_delete,
    ])
}
