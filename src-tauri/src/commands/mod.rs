//! Tauri command handlers: read arguments, call a use case, convert errors.
//!
//! A new command must be added in three places: `register` below, the list in `build.rs`, and
//! `capabilities/main.json`. The tests in `tests/ipc/` call every
//! command except the directory chooser and the sign-in, which open windows of their own.

pub mod agents;
pub mod app;
pub mod profiles;
pub mod projects;
pub mod services;
pub mod sessions;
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
        projects::project_trust_get,
        projects::project_trust_set,
        settings::settings_get,
        settings::settings_set,
        workspaces::workspace_list,
        workspaces::workspace_create,
        workspaces::workspace_update,
        workspaces::workspace_delete,
        services::service_list,
        services::service_get,
        services::service_create,
        services::service_update,
        services::service_delete,
        services::service_status_list,
        services::service_start,
        services::service_stop,
        services::service_restart,
        services::workspace_start,
        services::workspace_stop,
        services::log_follow,
        services::log_unfollow,
        services::log_search,
        services::runner_status,
        services::app_force_close,
        profiles::profile_list,
        profiles::profile_create,
        profiles::profile_update,
        profiles::profile_delete,
        agents::runtime_status,
        agents::runtime_sign_in,
        agents::agent_list,
        agents::agent_create,
        agents::agent_update,
        agents::agent_delete,
        sessions::session_list,
        sessions::session_status_list,
        sessions::session_run_list,
        sessions::session_create,
        sessions::session_prompt,
        sessions::session_stop,
        sessions::session_delete,
        sessions::session_follow,
        sessions::session_unfollow,
        sessions::approval_decide,
    ])
}
