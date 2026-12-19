use uuid::Uuid;

use crate::domain::profile::{Profile, ProfileDetails};
use crate::domain::text::InvalidText;
use crate::infrastructure::database::profiles::{self as store, SaveOutcome};
use crate::infrastructure::database::{Database, DatabaseError};

#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error(transparent)]
    Text(#[from] InvalidText),
    #[error("another profile of the workspace has this name")]
    NameTaken,
    #[error("no profile or workspace has this ID")]
    NotFound,
    #[error("a chosen service is not in the workspace")]
    UnknownService,
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

pub async fn list(database: &Database) -> Result<Vec<Profile>, ProfileError> {
    Ok(database.call(|connection| store::list(connection)).await?)
}

/// Returns the ID of the new profile.
pub async fn create(
    database: &Database,
    workspace_id: String,
    details: ProfileDetails,
) -> Result<String, ProfileError> {
    let details = details.validated()?;
    let id = Uuid::now_v7().to_string();
    let new_id = id.clone();
    let outcome = database
        .call(move |connection| store::create(connection, &new_id, &workspace_id, &details))
        .await?;
    check(outcome).map(|()| id)
}

pub async fn update(
    database: &Database,
    id: String,
    details: ProfileDetails,
) -> Result<(), ProfileError> {
    let details = details.validated()?;
    let outcome = database
        .call(move |connection| store::update(connection, &id, &details))
        .await?;
    check(outcome)
}

/// Deletes the selection. Its services stay.
pub async fn delete(database: &Database, id: String) -> Result<(), ProfileError> {
    let found = database
        .call(move |connection| store::delete(connection, &id))
        .await?;
    found.then_some(()).ok_or(ProfileError::NotFound)
}

fn check(outcome: SaveOutcome) -> Result<(), ProfileError> {
    match outcome {
        SaveOutcome::Saved => Ok(()),
        SaveOutcome::NameTaken => Err(ProfileError::NameTaken),
        SaveOutcome::NotFound => Err(ProfileError::NotFound),
        SaveOutcome::UnknownService => Err(ProfileError::UnknownService),
    }
}
