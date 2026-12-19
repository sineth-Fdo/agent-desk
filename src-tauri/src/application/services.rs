use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use uuid::Uuid;

use crate::domain::graph::{self, Dependencies};
use crate::domain::service::{InvalidService, Service, ServiceDetails, split_command};
use crate::infrastructure::database::services::{self as store, SaveOutcome, ServiceRow};
use crate::infrastructure::database::{Database, DatabaseError, profiles, workspaces};
use crate::process::logs::{LogBatch, LogMatches};
use crate::process::supervisor::{ServiceSpec, StartError, StopRequest, Supervisor};

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error(transparent)]
    Invalid(#[from] InvalidService),
    #[error("another service of the project has this name")]
    NameTaken,
    #[error("no service has this ID")]
    NotFound,
    #[error("a chosen dependency does not exist")]
    UnknownDependency,
    #[error("the dependencies form a cycle: {0:?}")]
    Cycle(Vec<String>),
    #[error("the service is active")]
    Active,
    #[error("no workspace has this ID")]
    WorkspaceNotFound,
    #[error("there is nothing to start")]
    NothingToStart,
    #[error(transparent)]
    Start(#[from] StartError),
    #[error("the log could not be read: {0}")]
    Log(String),
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

pub async fn list(database: &Database) -> Result<Vec<Service>, ServiceError> {
    let rows = rows(database).await?;
    Ok(rows.into_iter().map(ServiceRow::into_service).collect())
}

/// Returns everything about one service, including its variables, for the form that edits it.
pub async fn get(database: &Database, id: &str) -> Result<ServiceDetails, ServiceError> {
    let rows = rows(database).await?;
    let row = rows.into_iter().find(|row| row.id == id);
    Ok(row.ok_or(ServiceError::NotFound)?.into_details())
}

/// Returns the ID of the new service.
pub async fn create(
    database: &Database,
    project_id: String,
    details: ServiceDetails,
) -> Result<String, ServiceError> {
    let details = details.validated()?;
    let command = split_command(&details.command)?;
    let id = Uuid::now_v7().to_string();
    let new_id = id.clone();
    let outcome = database
        .call(move |connection| store::create(connection, &new_id, &project_id, &details, &command))
        .await?;
    check(outcome).map(|()| id)
}

/// A running service keeps its old configuration until it is started again.
pub async fn update(
    database: &Database,
    id: String,
    details: ServiceDetails,
) -> Result<(), ServiceError> {
    let details = details.validated()?;
    let command = split_command(&details.command)?;
    let outcome = database
        .call(move |connection| store::update(connection, &id, &details, &command))
        .await?;
    check(outcome)
}

fn check(outcome: SaveOutcome) -> Result<(), ServiceError> {
    match outcome {
        SaveOutcome::Saved => Ok(()),
        SaveOutcome::NameTaken => Err(ServiceError::NameTaken),
        SaveOutcome::NotFound => Err(ServiceError::NotFound),
        SaveOutcome::UnknownDependency => Err(ServiceError::UnknownDependency),
        SaveOutcome::Cycle(names) => Err(ServiceError::Cycle(names)),
    }
}

/// Deletes the service and its logs. Refused while it is active.
pub async fn delete(
    database: &Database,
    supervisor: &Supervisor,
    id: String,
) -> Result<(), ServiceError> {
    supervisor.statuses().await;
    if supervisor.is_active(&id) {
        return Err(ServiceError::Active);
    }
    let deleted = id.clone();
    let found = database
        .call(move |connection| store::delete(connection, &deleted))
        .await?;
    if !found {
        return Err(ServiceError::NotFound);
    }
    supervisor.forget(&id);
    Ok(())
}

/// Starts a service and everything it depends on.
pub async fn start(
    database: &Database,
    supervisor: &Supervisor,
    id: String,
) -> Result<(), ServiceError> {
    let rows = rows(database).await?;
    if !rows.iter().any(|row| row.id == id) {
        return Err(ServiceError::NotFound);
    }
    Ok(supervisor.start(specs(rows, [id])?).await?)
}

pub async fn restart(
    database: &Database,
    supervisor: &Supervisor,
    id: String,
) -> Result<(), ServiceError> {
    supervisor.stop(&id, StopRequest::Graceful).await;
    start(database, supervisor, id).await
}

/// Starts the services of a profile, or all services of the workspace's projects.
pub async fn start_workspace(
    database: &Database,
    supervisor: &Supervisor,
    workspace_id: String,
    profile_id: Option<String>,
) -> Result<(), ServiceError> {
    let rows = rows(database).await?;
    let wanted: Vec<String> = match profile_id {
        None => of_workspace(database, &rows, workspace_id).await?,
        Some(profile_id) => database
            .call(|connection| profiles::list(connection))
            .await?
            .into_iter()
            .find(|profile| profile.id == profile_id && profile.workspace_id == workspace_id)
            .map(|profile| profile.service_ids)
            .ok_or(ServiceError::WorkspaceNotFound)?,
    };
    if wanted.is_empty() {
        return Err(ServiceError::NothingToStart);
    }
    Ok(supervisor.start(specs(rows, wanted)?).await?)
}

/// Stops all services of the workspace's projects, each before the ones it depends on.
pub async fn stop_workspace(
    database: &Database,
    supervisor: &Supervisor,
    workspace_id: String,
) -> Result<(), ServiceError> {
    let rows = rows(database).await?;
    let ids = of_workspace(database, &rows, workspace_id).await?;
    supervisor.statuses().await;
    let active = ids.into_iter().filter(|id| supervisor.is_active(id));
    for group in graph::stop_order(&dependencies(&rows), active.collect()) {
        let mut stops = tokio::task::JoinSet::new();
        for id in group {
            let supervisor = supervisor.clone();
            stops.spawn(async move { supervisor.stop(&id, StopRequest::Graceful).await });
        }
        stops.join_all().await;
    }
    Ok(())
}

/// Sends the service's output to `send`. Returns a number for `Supervisor::unfollow_log`.
pub async fn follow_log(
    database: &Database,
    supervisor: &Supervisor,
    id: String,
    send: impl Fn(LogBatch) + Send + Sync + 'static,
) -> Result<u32, ServiceError> {
    require(database, &id).await?;
    Ok(supervisor.follow_log(&id, send))
}

pub async fn search_log(
    database: &Database,
    supervisor: &Supervisor,
    id: String,
    text: String,
) -> Result<LogMatches, ServiceError> {
    require(database, &id).await?;
    let log = supervisor.log(&id);
    tauri::async_runtime::spawn_blocking(move || log.search(&text))
        .await
        .map_err(|error| ServiceError::Log(error.to_string()))?
        .map_err(|error| ServiceError::Log(error.to_string()))
}

/// The ID becomes part of a path, so it must be one that AgentDesk created.
async fn require(database: &Database, id: &str) -> Result<(), ServiceError> {
    let id = id.to_owned();
    let found = database
        .call(move |connection| store::exists(connection, &id))
        .await?;
    found.then_some(()).ok_or(ServiceError::NotFound)
}

async fn rows(database: &Database) -> Result<Vec<ServiceRow>, DatabaseError> {
    database.call(|connection| store::list(connection)).await
}

async fn of_workspace(
    database: &Database,
    rows: &[ServiceRow],
    workspace_id: String,
) -> Result<Vec<String>, ServiceError> {
    let workspace = database
        .call(|connection| workspaces::list(connection))
        .await?
        .into_iter()
        .find(|workspace| workspace.id == workspace_id)
        .ok_or(ServiceError::WorkspaceNotFound)?;
    let projects: HashSet<String> = workspace.project_ids.into_iter().collect();
    let services = rows.iter().filter(|row| projects.contains(&row.project_id));
    Ok(services.map(|row| row.id.clone()).collect())
}

fn dependencies(rows: &[ServiceRow]) -> Dependencies {
    rows.iter()
        .map(|row| (row.id.clone(), row.details.depends_on.clone()))
        .collect()
}

/// `wanted` and everything it depends on, in the order in which it can be started.
fn specs(
    rows: Vec<ServiceRow>,
    wanted: impl IntoIterator<Item = String>,
) -> Result<Vec<ServiceSpec>, ServiceError> {
    let order = graph::start_order(&dependencies(&rows), wanted)
        .map_err(|graph::Cycle(ids)| ServiceError::Cycle(ids))?;
    let mut rows: std::collections::HashMap<String, ServiceRow> =
        rows.into_iter().map(|row| (row.id.clone(), row)).collect();
    Ok(order
        .iter()
        .filter_map(|id| rows.remove(id))
        .map(to_spec)
        .collect())
}

fn to_spec(row: ServiceRow) -> ServiceSpec {
    let details = row.details;
    ServiceSpec {
        id: row.id,
        name: details.name,
        project_path: PathBuf::from(row.project_path),
        working_subdir: details.working_subdir,
        program: row.program,
        arguments: row.arguments,
        env_file: details.env_file,
        env: details.env,
        expected_port: details.expected_port,
        startup_timeout: Duration::from_millis(details.startup_timeout_ms.into()),
        stop_timeout: Duration::from_millis(details.stop_timeout_ms.into()),
        depends_on: details.depends_on,
    }
}
