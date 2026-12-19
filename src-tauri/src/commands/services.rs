use tauri::State;
use tauri::ipc::Channel;

use crate::application;
use crate::domain::process::ServiceStatus;
use crate::domain::service::{Service, ServiceDetails};
use crate::error::AppError;
use crate::process::logs::{LogBatch, LogMatches};
use crate::process::supervisor::{RunnerStatus, StopRequest};
use crate::state::AppState;

#[tauri::command]
pub async fn service_list(state: State<'_, AppState>) -> Result<Vec<Service>, AppError> {
    Ok(application::services::list(state.database()?).await?)
}

#[tauri::command]
pub async fn service_get(
    state: State<'_, AppState>,
    id: String,
) -> Result<ServiceDetails, AppError> {
    Ok(application::services::get(state.database()?, &id).await?)
}

#[tauri::command]
pub async fn service_create(
    state: State<'_, AppState>,
    project_id: String,
    details: ServiceDetails,
) -> Result<String, AppError> {
    Ok(application::services::create(state.database()?, project_id, details).await?)
}

#[tauri::command]
pub async fn service_update(
    state: State<'_, AppState>,
    id: String,
    details: ServiceDetails,
) -> Result<(), AppError> {
    Ok(application::services::update(state.database()?, id, details).await?)
}

#[tauri::command]
pub async fn service_delete(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    Ok(application::services::delete(state.database()?, state.supervisor()?, id).await?)
}

#[tauri::command]
pub async fn service_status_list(
    state: State<'_, AppState>,
) -> Result<Vec<ServiceStatus>, AppError> {
    Ok(state.supervisor()?.statuses().await)
}

#[tauri::command]
pub async fn service_start(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    Ok(application::services::start(state.database()?, state.supervisor()?, id).await?)
}

/// Returns when the service has stopped. `force` kills it without waiting, also during a stop.
#[tauri::command]
pub async fn service_stop(
    state: State<'_, AppState>,
    id: String,
    force: bool,
) -> Result<(), AppError> {
    let request = if force {
        StopRequest::Force
    } else {
        StopRequest::Graceful
    };
    state.supervisor()?.stop(&id, request).await;
    Ok(())
}

#[tauri::command]
pub async fn service_restart(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    Ok(application::services::restart(state.database()?, state.supervisor()?, id).await?)
}

#[tauri::command]
pub async fn workspace_start(
    state: State<'_, AppState>,
    id: String,
    profile_id: Option<String>,
) -> Result<(), AppError> {
    let (database, supervisor) = (state.database()?, state.supervisor()?);
    Ok(application::services::start_workspace(database, supervisor, id, profile_id).await?)
}

/// Returns when all services of the workspace have stopped.
#[tauri::command]
pub async fn workspace_stop(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    let (database, supervisor) = (state.database()?, state.supervisor()?);
    Ok(application::services::stop_workspace(database, supervisor, id).await?)
}

/// Sends the service's output to `channel` until `log_unfollow` is called with the returned number.
#[tauri::command]
pub async fn log_follow(
    state: State<'_, AppState>,
    service_id: String,
    channel: Channel<LogBatch>,
) -> Result<u32, AppError> {
    let send = move |batch| {
        let _ = channel.send(batch);
    };
    let (database, supervisor) = (state.database()?, state.supervisor()?);
    Ok(application::services::follow_log(database, supervisor, service_id, send).await?)
}

#[tauri::command]
pub async fn log_unfollow(state: State<'_, AppState>, viewer: u32) -> Result<(), AppError> {
    state.supervisor()?.unfollow_log(viewer);
    Ok(())
}

#[tauri::command]
pub async fn log_search(
    state: State<'_, AppState>,
    service_id: String,
    text: String,
) -> Result<LogMatches, AppError> {
    let (database, supervisor) = (state.database()?, state.supervisor()?);
    Ok(application::services::search_log(database, supervisor, service_id, text).await?)
}

#[tauri::command]
pub async fn runner_status(state: State<'_, AppState>) -> Result<RunnerStatus, AppError> {
    Ok(state.supervisor()?.runner_status().await)
}

/// While AgentDesk is closing, kills the services that it is still waiting for.
#[tauri::command]
pub async fn app_force_close(state: State<'_, AppState>) -> Result<(), AppError> {
    state.supervisor()?.force_shut_down();
    Ok(())
}
