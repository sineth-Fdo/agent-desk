use uuid::Uuid;

use crate::agents::sessions::Sessions;
use crate::domain::agent::{Agent, AgentDetails, InvalidAgent};
use crate::infrastructure::database::agents::{self as store, SaveOutcome};
use crate::infrastructure::database::{Database, DatabaseError, sessions};

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error(transparent)]
    Invalid(#[from] InvalidAgent),
    #[error("another agent has this name")]
    NameTaken,
    #[error("no agent has this ID")]
    NotFound,
    #[error("a session of the agent is active")]
    Active,
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

pub async fn list(database: &Database) -> Result<Vec<Agent>, AgentError> {
    Ok(database.call(|connection| store::list(connection)).await?)
}

/// Returns the ID of the new agent.
pub async fn create(database: &Database, details: AgentDetails) -> Result<String, AgentError> {
    let details = details.validated()?;
    let id = Uuid::now_v7().to_string();
    let new_id = id.clone();
    let outcome = database
        .call(move |connection| store::create(connection, &new_id, &details))
        .await?;
    check(outcome).map(|()| id)
}

/// Sessions use the new model and permission mode from their next run on. A conversation keeps the
/// instructions it began with.
pub async fn update(
    database: &Database,
    id: String,
    details: AgentDetails,
) -> Result<(), AgentError> {
    let details = details.validated()?;
    let outcome = database
        .call(move |connection| store::update(connection, &id, &details))
        .await?;
    check(outcome)
}

/// Its sessions stay as a record, but cannot be continued.
pub async fn delete(
    database: &Database,
    sessions: &Sessions,
    id: String,
) -> Result<(), AgentError> {
    let agent_id = id.clone();
    let own = database
        .call(move |connection| sessions::ids_of_agent(connection, &agent_id))
        .await?;
    if sessions.any_active(&own).await {
        return Err(AgentError::Active);
    }
    let found = database
        .call(move |connection| store::archive(connection, &id))
        .await?;
    found.then_some(()).ok_or(AgentError::NotFound)
}

fn check(outcome: SaveOutcome) -> Result<(), AgentError> {
    match outcome {
        SaveOutcome::Saved => Ok(()),
        SaveOutcome::NameTaken => Err(AgentError::NameTaken),
        SaveOutcome::NotFound => Err(AgentError::NotFound),
    }
}
