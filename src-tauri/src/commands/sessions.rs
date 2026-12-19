use tauri::State;
use tauri::ipc::Channel;

use crate::agents::ActivityBatch;
use crate::application;
use crate::domain::session::{AgentRun, Decision, Session, SessionStatus};
use crate::error::AppError;
use crate::process::managed::StopRequest;
use crate::state::AppState;

#[tauri::command]
pub async fn session_list(state: State<'_, AppState>) -> Result<Vec<Session>, AppError> {
    Ok(application::sessions::list(state.database()?).await?)
}

#[tauri::command]
pub async fn session_status_list(
    state: State<'_, AppState>,
) -> Result<Vec<SessionStatus>, AppError> {
    Ok(state.sessions()?.statuses().await)
}

#[tauri::command]
pub async fn session_run_list(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<AgentRun>, AppError> {
    Ok(application::sessions::runs(state.database()?, id).await?)
}

/// Creates a session and sends its first prompt.
#[tauri::command]
pub async fn session_create(
    state: State<'_, AppState>,
    agent_id: String,
    project_id: String,
    prompt: String,
) -> Result<String, AppError> {
    let (database, sessions) = (state.database()?, state.sessions()?);
    Ok(application::sessions::create(database, sessions, agent_id, project_id, &prompt).await?)
}

#[tauri::command]
pub async fn session_prompt(
    state: State<'_, AppState>,
    id: String,
    prompt: String,
) -> Result<(), AppError> {
    let (database, sessions) = (state.database()?, state.sessions()?);
    Ok(application::sessions::prompt(database, sessions, id, &prompt).await?)
}

/// Returns when the run has ended. `force` kills it without waiting, also during a stop.
#[tauri::command]
pub async fn session_stop(
    state: State<'_, AppState>,
    id: String,
    force: bool,
) -> Result<(), AppError> {
    let request = if force {
        StopRequest::Force
    } else {
        StopRequest::Graceful
    };
    state.sessions()?.stop(&id, request).await;
    Ok(())
}

#[tauri::command]
pub async fn session_delete(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    Ok(application::sessions::delete(state.database()?, state.sessions()?, id).await?)
}

/// Sends what the agent does to `channel` until `session_unfollow` is called with the returned
/// number.
#[tauri::command]
pub async fn session_follow(
    state: State<'_, AppState>,
    id: String,
    channel: Channel<ActivityBatch>,
) -> Result<u32, AppError> {
    let send = move |batch| {
        let _ = channel.send(batch);
    };
    let (database, sessions) = (state.database()?, state.sessions()?);
    Ok(application::sessions::follow(database, sessions, id, send).await?)
}

#[tauri::command]
pub async fn session_unfollow(state: State<'_, AppState>, viewer: u32) -> Result<(), AppError> {
    state.sessions()?.unfollow(viewer);
    Ok(())
}

#[tauri::command]
pub async fn approval_decide(
    state: State<'_, AppState>,
    id: String,
    decision: Decision,
) -> Result<(), AppError> {
    Ok(application::sessions::decide(
        state.sessions()?,
        &id,
        decision,
    )?)
}
