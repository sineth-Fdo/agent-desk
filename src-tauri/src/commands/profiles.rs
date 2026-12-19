use tauri::State;

use crate::application;
use crate::domain::profile::{Profile, ProfileDetails};
use crate::error::AppError;
use crate::state::AppState;

#[tauri::command]
pub async fn profile_list(state: State<'_, AppState>) -> Result<Vec<Profile>, AppError> {
    Ok(application::profiles::list(state.database()?).await?)
}

#[tauri::command]
pub async fn profile_create(
    state: State<'_, AppState>,
    workspace_id: String,
    details: ProfileDetails,
) -> Result<String, AppError> {
    Ok(application::profiles::create(state.database()?, workspace_id, details).await?)
}

#[tauri::command]
pub async fn profile_update(
    state: State<'_, AppState>,
    id: String,
    details: ProfileDetails,
) -> Result<(), AppError> {
    Ok(application::profiles::update(state.database()?, id, details).await?)
}

#[tauri::command]
pub async fn profile_delete(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    Ok(application::profiles::delete(state.database()?, id).await?)
}
