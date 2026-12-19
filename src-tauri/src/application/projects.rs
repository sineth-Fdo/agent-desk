use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;
use uuid::Uuid;

use crate::agents::claude_project::ProjectConfiguration;
use crate::agents::sessions::Sessions;
use crate::domain::project::Project;
use crate::domain::text::{InvalidText, validate_name};
use crate::infrastructure::database::projects::{self as store, AddOutcome, ProjectRow};
use crate::infrastructure::database::{
    Database, DatabaseError, services, sessions as session_store,
};
use crate::infrastructure::project_files::{self, PathError};
use crate::process::supervisor::Supervisor;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("{path}: {source}")]
    Path { path: String, source: PathError },
    #[error(transparent)]
    Text(#[from] InvalidText),
    #[error("{path} is registered as {name}")]
    AlreadyRegistered { name: String, path: String },
    #[error("services of the project are active")]
    ServicesActive,
    #[error("sessions of the project are active")]
    SessionsActive,
    #[error("no active project has this ID")]
    NotFound,
    #[error("reading the project directory did not finish")]
    TaskFailed,
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

/// Runs a directory chooser, which returns `None` if the user cancels.
///
/// The chooser can stay open for minutes, so it must not occupy a thread that serves commands.
pub async fn choose(
    chooser: impl FnOnce() -> Option<PathBuf> + Send + 'static,
) -> Result<Option<String>, ProjectError> {
    let Some(path) = blocking(chooser).await? else {
        return Ok(None);
    };
    let displayed = path.display().to_string();
    project_files::to_text(path)
        .map(Some)
        .map_err(|source| ProjectError::Path {
            path: displayed,
            source,
        })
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
        AddOutcome::Registered(row) => blocking(move || with_current_state(row)).await,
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

/// Hides the project from AgentDesk. Its directory is not touched. Refused while one of its services
/// or agents is active, because nobody could see or stop it any more.
pub async fn remove(
    database: &Database,
    supervisor: &Supervisor,
    sessions: &Sessions,
    id: String,
) -> Result<(), ProjectError> {
    supervisor.statuses().await;
    let project_id = id.clone();
    let services = database
        .call(move |connection| services::ids_of_project(connection, &project_id))
        .await?;
    if services.iter().any(|service| supervisor.is_active(service)) {
        return Err(ProjectError::ServicesActive);
    }
    let project_id = id.clone();
    let own = database
        .call(move |connection| session_store::ids_of_project(connection, &project_id))
        .await?;
    if sessions.any_active(&own).await {
        return Err(ProjectError::SessionsActive);
    }
    let found = database
        .call(move |connection| store::archive(connection, &id))
        .await?;
    found.then_some(()).ok_or(ProjectError::NotFound)
}

/// Whether agents may use what the project itself says about them, for the user's decision.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectTrust {
    pub trusted: bool,
    /// What agents would use, or use already.
    pub configuration: ProjectConfiguration,
}

pub async fn trust(
    database: &Database,
    sessions: &Sessions,
    id: String,
) -> Result<ProjectTrust, ProjectError> {
    let (path, trusted) = database
        .call(move |connection| store::trust(connection, &id))
        .await?
        .ok_or(ProjectError::NotFound)?;
    let sessions = sessions.clone();
    let configuration = blocking(move || {
        let path = Path::new(&path);
        let git_root = project_files::inspect(path).git_root;
        sessions.inspect_project(path, git_root.as_deref().map(Path::new))
    })
    .await?;
    Ok(ProjectTrust {
        trusted,
        configuration,
    })
}

/// Counts from the next run of each session.
pub async fn set_trust(database: &Database, id: String, trusted: bool) -> Result<(), ProjectError> {
    let found = database
        .call(move |connection| store::set_trusted(connection, &id, trusted))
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

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    use super::*;

    fn choose_path(path: Option<PathBuf>) -> Result<Option<String>, ProjectError> {
        tauri::async_runtime::block_on(choose(move || path))
    }

    #[test]
    fn a_chosen_directory_is_returned_unchanged_or_refused() {
        assert_eq!(choose_path(None).unwrap(), None);
        assert_eq!(
            choose_path(Some("/code/caf\u{e9}".into())).unwrap(),
            Some("/code/caf\u{e9}".to_owned())
        );
        // Replacing the invalid byte would name a directory that does not exist.
        let not_unicode = PathBuf::from(OsStr::from_bytes(b"/code/caf\xe9"));
        assert!(matches!(
            choose_path(Some(not_unicode)),
            Err(ProjectError::Path {
                source: PathError::NotUnicode,
                ..
            })
        ));
    }
}
