use tauri::State;

use crate::agents::RuntimeStatus;
use crate::application;
use crate::domain::agent::{Agent, AgentDetails};
use crate::error::AppError;
use crate::state::AppState;

#[tauri::command]
pub async fn runtime_status(state: State<'_, AppState>) -> Result<RuntimeStatus, AppError> {
    Ok(state.sessions()?.runtime_status().await)
}

/// Opens the user's terminal with the runtime's own sign-in. Returns `false` if that is not
/// possible.
#[tauri::command]
pub async fn runtime_sign_in(state: State<'_, AppState>) -> Result<bool, AppError> {
    Ok(state.sessions()?.open_sign_in().await)
}

#[tauri::command]
pub async fn agent_list(state: State<'_, AppState>) -> Result<Vec<Agent>, AppError> {
    Ok(application::agents::list(state.database()?).await?)
}

#[tauri::command]
pub async fn agent_create(
    state: State<'_, AppState>,
    details: AgentDetails,
) -> Result<String, AppError> {
    Ok(application::agents::create(state.database()?, details).await?)
}

#[tauri::command]
pub async fn agent_update(
    state: State<'_, AppState>,
    id: String,
    details: AgentDetails,
) -> Result<(), AppError> {
    Ok(application::agents::update(state.database()?, id, details).await?)
}

#[tauri::command]
pub async fn agent_delete(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    Ok(application::agents::delete(state.database()?, state.sessions()?, id).await?)
}
