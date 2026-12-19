use std::path::PathBuf;

use uuid::Uuid;

use crate::agents::ActivityBatch;
use crate::agents::sessions::{RunSpec, Sessions, StartError};
use crate::domain::session::{
    AgentRun, Decision, InvalidPrompt, RunRequest, Session, title_of, validate_prompt,
};
use crate::infrastructure::database::sessions::{self as store, NewSession, SessionRow};
use crate::infrastructure::database::{Database, DatabaseError};

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error(transparent)]
    Prompt(#[from] InvalidPrompt),
    #[error("no session has this ID")]
    NotFound,
    #[error("the agent or the project does not exist")]
    UnknownAgentOrProject,
    #[error("the agent was deleted")]
    AgentDeleted,
    #[error("the project was removed")]
    ProjectRemoved,
    #[error("the session is active")]
    Active,
    #[error("the permission request was answered or withdrawn")]
    AlreadyDecided,
    #[error(transparent)]
    Start(#[from] StartError),
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

pub async fn list(database: &Database) -> Result<Vec<Session>, SessionError> {
    Ok(database.call(|connection| store::list(connection)).await?)
}

pub async fn runs(database: &Database, id: String) -> Result<Vec<AgentRun>, SessionError> {
    Ok(database
        .call(move |connection| store::runs(connection, &id))
        .await?)
}

/// Creates a session and starts its first run. Returns the ID of the session.
pub async fn create(
    database: &Database,
    sessions: &Sessions,
    agent_id: String,
    project_id: String,
    prompt: &str,
) -> Result<String, SessionError> {
    let prompt = validate_prompt(prompt)?;
    let session = NewSession {
        id: Uuid::now_v7().to_string(),
        agent_id,
        project_id,
        // Claude Code expects a random UUID, which also says nothing about when it was made.
        conversation_id: Uuid::new_v4().to_string(),
        title: title_of(&prompt),
    };
    let id = session.id.clone();
    let created = database
        .call(move |connection| store::create(connection, &session))
        .await?;
    if !created {
        return Err(SessionError::UnknownAgentOrProject);
    }
    if let Err(error) = start(database, sessions, id.clone(), prompt).await {
        // A session in which nothing was ever asked is of no use.
        let unused = id.clone();
        let _ = database
            .call(move |connection| store::delete(connection, &unused))
            .await;
        sessions.forget(&id);
        return Err(error);
    }
    Ok(id)
}

/// Continues a session, also one from before a restart.
pub async fn prompt(
    database: &Database,
    sessions: &Sessions,
    id: String,
    prompt: &str,
) -> Result<(), SessionError> {
    start(database, sessions, id, validate_prompt(prompt)?).await
}

async fn start(
    database: &Database,
    sessions: &Sessions,
    id: String,
    prompt: String,
) -> Result<(), SessionError> {
    let session_id = id.clone();
    let row = database
        .call(move |connection| store::get(connection, &session_id))
        .await?
        .ok_or(SessionError::NotFound)?;
    if row.project_removed {
        return Err(SessionError::ProjectRemoved);
    }
    if row.agent_deleted {
        return Err(SessionError::AgentDeleted);
    }
    Ok(sessions.start(to_spec(id, row, prompt)).await?)
}

fn to_spec(session_id: String, row: SessionRow, prompt: String) -> RunSpec {
    RunSpec {
        session_id,
        directory: PathBuf::from(row.working_dir),
        request: RunRequest {
            conversation_id: row.conversation_id,
            resume: row.conversation_started,
            prompt,
            model: row.model,
            instructions: row.instructions,
            permission_mode: row.permission_mode,
            trusted: row.project_trusted,
        },
    }
}

/// Deletes AgentDesk's record of a session. What the runtime itself keeps is not touched.
pub async fn delete(
    database: &Database,
    sessions: &Sessions,
    id: String,
) -> Result<(), SessionError> {
    if sessions.any_active(std::slice::from_ref(&id)).await {
        return Err(SessionError::Active);
    }
    let deleted = id.clone();
    let found = database
        .call(move |connection| store::delete(connection, &deleted))
        .await?;
    if !found {
        return Err(SessionError::NotFound);
    }
    sessions.forget(&id);
    Ok(())
}

/// Sends what the agent does in the latest run to `send`. Returns a number for
/// `Sessions::unfollow`.
pub async fn follow(
    database: &Database,
    sessions: &Sessions,
    id: String,
    send: impl Fn(ActivityBatch) + Send + Sync + 'static,
) -> Result<u32, SessionError> {
    let session_id = id.clone();
    let row = database
        .call(move |connection| store::get(connection, &session_id))
        .await?;
    row.ok_or(SessionError::NotFound)?;
    Ok(sessions.follow(&id, send))
}

pub fn decide(
    sessions: &Sessions,
    approval_id: &str,
    decision: Decision,
) -> Result<(), SessionError> {
    let decided = sessions.decide(approval_id, decision);
    decided.then_some(()).ok_or(SessionError::AlreadyDecided)
}
