use tauri::{Runtime, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::application;
use crate::application::projects::ProjectTrust;
use crate::domain::project::Project;
use crate::error::AppError;
use crate::state::AppState;

/// Opens the system's directory chooser. Returns `None` if the user cancels.
///
/// It is opened from Rust so that the webview needs no permission for dialogs or files.
#[tauri::command]
pub async fn project_pick_directory<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<Option<String>, AppError> {
    Ok(application::projects::choose(move || {
        let chosen = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choose a project directory")
            .blocking_pick_folder()?;
        chosen.into_path().ok()
    })
    .await?)
}

#[tauri::command]
pub async fn project_add(state: State<'_, AppState>, path: String) -> Result<Project, AppError> {
    Ok(application::projects::add(state.database()?, path).await?)
}

#[tauri::command]
pub async fn project_list(state: State<'_, AppState>) -> Result<Vec<Project>, AppError> {
    Ok(application::projects::list(state.database()?).await?)
}

#[tauri::command]
pub async fn project_rename(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Result<(), AppError> {
    Ok(application::projects::rename(state.database()?, id, &name).await?)
}

#[tauri::command]
pub async fn project_remove(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    Ok(application::projects::remove(
        state.database()?,
        state.supervisor()?,
        state.sessions()?,
        id,
    )
    .await?)
}

/// Returns whether agents may use the project's own settings, and what those contain.
#[tauri::command]
pub async fn project_trust_get(
    state: State<'_, AppState>,
    id: String,
) -> Result<ProjectTrust, AppError> {
    Ok(application::projects::trust(state.database()?, state.sessions()?, id).await?)
}

#[tauri::command]
pub async fn project_trust_set(
    state: State<'_, AppState>,
    id: String,
    trusted: bool,
) -> Result<(), AppError> {
    Ok(application::projects::set_trust(state.database()?, id, trusted).await?)
}
