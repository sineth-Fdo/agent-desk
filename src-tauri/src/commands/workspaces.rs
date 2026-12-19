use tauri::State;

use crate::application;
use crate::domain::workspace::{Workspace, WorkspaceDetails};
use crate::error::AppError;
use crate::state::AppState;

#[tauri::command]
pub async fn workspace_list(state: State<'_, AppState>) -> Result<Vec<Workspace>, AppError> {
    Ok(application::workspaces::list(state.database()?).await?)
}

#[tauri::command]
pub async fn workspace_create(
    state: State<'_, AppState>,
    details: WorkspaceDetails,
) -> Result<String, AppError> {
    Ok(application::workspaces::create(state.database()?, details).await?)
}

#[tauri::command]
pub async fn workspace_update(
    state: State<'_, AppState>,
    id: String,
    details: WorkspaceDetails,
) -> Result<(), AppError> {
    Ok(application::workspaces::update(state.database()?, id, details).await?)
}

#[tauri::command]
pub async fn workspace_delete(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    Ok(application::workspaces::delete(state.database()?, id).await?)
}
