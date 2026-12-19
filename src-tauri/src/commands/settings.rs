use tauri::State;

use crate::application;
use crate::domain::settings::AppSettings;
use crate::error::AppError;
use crate::state::AppState;

#[tauri::command]
pub async fn settings_get(state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    Ok(application::settings::load(state.database()?).await?)
}

#[tauri::command]
pub async fn settings_set(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), AppError> {
    Ok(application::settings::save(state.database()?, settings).await?)
}
