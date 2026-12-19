use uuid::Uuid;

use crate::domain::text::InvalidText;
use crate::domain::workspace::{Workspace, WorkspaceDetails};
use crate::infrastructure::database::workspaces::{self as store, SaveOutcome};
use crate::infrastructure::database::{Database, DatabaseError};

#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error(transparent)]
    Text(#[from] InvalidText),
    #[error("another workspace has this name")]
    NameTaken,
    #[error("no workspace has this ID")]
    NotFound,
    #[error("a chosen project is not registered")]
    UnknownProject,
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

pub async fn list(database: &Database) -> Result<Vec<Workspace>, WorkspaceError> {
    Ok(database.call(|connection| store::list(connection)).await?)
}

/// Returns the ID of the new workspace.
pub async fn create(
    database: &Database,
    details: WorkspaceDetails,
) -> Result<String, WorkspaceError> {
    let details = details.validated()?;
    let id = Uuid::now_v7().to_string();
    let new_id = id.clone();
    let outcome = database
        .call(move |connection| store::create(connection, &new_id, &details))
        .await?;
    check(outcome).map(|()| id)
}

pub async fn update(
    database: &Database,
    id: String,
    details: WorkspaceDetails,
) -> Result<(), WorkspaceError> {
    let details = details.validated()?;
    let outcome = database
        .call(move |connection| store::update(connection, &id, &details))
        .await?;
    check(outcome)
}

/// Deletes the group. Its projects stay registered.
pub async fn delete(database: &Database, id: String) -> Result<(), WorkspaceError> {
    let found = database
        .call(move |connection| store::delete(connection, &id))
        .await?;
    found.then_some(()).ok_or(WorkspaceError::NotFound)
}

fn check(outcome: SaveOutcome) -> Result<(), WorkspaceError> {
    match outcome {
        SaveOutcome::Saved => Ok(()),
        SaveOutcome::NameTaken => Err(WorkspaceError::NameTaken),
        SaveOutcome::NotFound => Err(WorkspaceError::NotFound),
        SaveOutcome::UnknownProject => Err(WorkspaceError::UnknownProject),
    }
}
