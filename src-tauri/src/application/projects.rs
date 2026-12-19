use std::path::Path;

use uuid::Uuid;

use crate::domain::project::{InvalidName, Project, validate_name};
use crate::infrastructure::database::projects::{self as store, AddOutcome, ProjectRow};
use crate::infrastructure::database::{Database, DatabaseError};
use crate::infrastructure::project_files::{self, PathError};

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("{path}: {source}")]
    Path { path: String, source: PathError },
    #[error(transparent)]
    Name(#[from] InvalidName),
    #[error("{path} is registered as {name}")]
    AlreadyRegistered { name: String, path: String },
    #[error("no active project has this ID")]
    NotFound,
    #[error("reading the project directory did not finish")]
    TaskFailed,
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

/// Registers a directory under its own name, or restores it if it was removed earlier.
pub async fn add(database: &Database, path: String) -> Result<Project, ProjectError> {
    let path = blocking(move || {
        project_files::resolve_directory(&path)
            .map_err(|source| ProjectError::Path { path, source })
    })
    .await??;

    let directory_name = Path::new(&path)
        .file_name()
        .map_or(path.clone(), |name| name.to_string_lossy().into_owned());
    let project = ProjectRow {
        id: Uuid::now_v7().to_string(),
        // A directory can have a name that is not acceptable here, such as one with a line break.
        name: validate_name(&directory_name).unwrap_or_else(|_| "Project".to_owned()),
        path,
    };
    match database
        .call(move |connection| store::add(connection, project))
        .await?
    {
        AddOutcome::Added(row) | AddOutcome::Restored(row) => {
            blocking(move || with_current_state(row)).await
        }
        AddOutcome::AlreadyActive(row) => Err(ProjectError::AlreadyRegistered {
            name: row.name,
            path: row.path,
        }),
    }
}

pub async fn list(database: &Database) -> Result<Vec<Project>, ProjectError> {
    let rows = database.call(|connection| store::list(connection)).await?;
    // After the query, so that a slow disk does not hold the database connection.
    blocking(move || rows.into_iter().map(with_current_state).collect()).await
}

pub async fn rename(database: &Database, id: String, name: &str) -> Result<(), ProjectError> {
    let name = validate_name(name)?;
    let found = database
        .call(move |connection| store::rename(connection, &id, &name))
        .await?;
    found.then_some(()).ok_or(ProjectError::NotFound)
}

/// Hides the project from AgentDesk. Its directory is not touched.
pub async fn remove(database: &Database, id: String) -> Result<(), ProjectError> {
    let found = database
        .call(move |connection| store::archive(connection, &id))
        .await?;
    found.then_some(()).ok_or(ProjectError::NotFound)
}

fn with_current_state(row: ProjectRow) -> Project {
    let inspection = project_files::inspect(Path::new(&row.path));
    Project {
        id: row.id,
        name: row.name,
        path: row.path,
        status: inspection.status,
        git_root: inspection.git_root,
        technologies: inspection.technologies,
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ProjectError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| ProjectError::TaskFailed)
}
