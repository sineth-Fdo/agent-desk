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
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to run the Tauri build script");
}
