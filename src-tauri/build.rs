fn main() {
    // Listing the commands makes Tauri generate a permission for each one. A command that is not
    // also allowed in capabilities/main.json is rejected before its handler runs.
    let manifest = tauri_build::AppManifest::new().commands(&[
        "app_info",
        "project_pick_directory",
        "project_add",
        "project_list",
        "project_rename",
        "project_remove",
        "settings_get",
        "settings_set",
        "workspace_list",
        "workspace_create",
        "workspace_update",
        "workspace_delete",
        "service_list",
        "service_get",
        "service_create",
        "service_update",
        "service_delete",
        "service_status_list",
        "service_start",
        "service_stop",
        "service_restart",
        "workspace_start",
        "workspace_stop",
        "log_follow",
        "log_unfollow",
        "log_search",
        "runner_status",
        "app_force_close",
        "profile_list",
        "profile_create",
        "profile_update",
        "profile_delete",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to run the Tauri build script");
}
