//! The error type every command returns to the frontend.

use serde::Serialize;
use ts_rs::TS;

use crate::agents::sessions::StartError;
use crate::application::agents::AgentError;
use crate::application::profiles::ProfileError;
use crate::application::projects::ProjectError;
use crate::application::services::ServiceError;
use crate::application::sessions::SessionError;
use crate::application::workspaces::WorkspaceError;
use crate::domain::text::InvalidText;
use crate::infrastructure::database::DatabaseError;
use crate::infrastructure::project_files::PathError;

/// Stable codes the UI can switch on. Messages are for people and may change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum ErrorCode {
    DatabaseTooNew,
    DatabaseUnavailable,
    Internal,
    InvalidInput,
    InvalidTransition,
    NameTaken,
    NotFound,
    PathNotADirectory,
    PathNotAccessible,
    PathNotFound,
    ProjectExists,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{message}")]
#[ts(export)]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub details: Option<String>,
}

impl AppError {
    fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
        }
    }
}

impl From<DatabaseError> for AppError {
    fn from(error: DatabaseError) -> Self {
        let (code, message) = match &error {
            DatabaseError::TooNew { .. } => (
                ErrorCode::DatabaseTooNew,
                "The database was created by a newer version of AgentDesk. Update AgentDesk to open it.",
            ),
            DatabaseError::Io { .. } | DatabaseError::Open { .. } | DatabaseError::Migration(_) => {
                (
                    ErrorCode::DatabaseUnavailable,
                    "AgentDesk could not open its database. Fix the problem below, then restart AgentDesk.",
                )
            }
            DatabaseError::Sqlite(_) => (ErrorCode::Internal, "A database operation failed."),
            DatabaseError::TaskFailed => {
                (ErrorCode::Internal, "A database operation was interrupted.")
            }
        };
        Self {
            code,
            message: message.to_owned(),
            details: Some(error.to_string()),
        }
    }
}

impl From<ProjectError> for AppError {
    fn from(error: ProjectError) -> Self {
        let details = Some(error.to_string());
        let (code, message) = match error {
            ProjectError::Database(error) => return error.into(),
            ProjectError::Text(problem) => return problem.into(),
            ProjectError::AlreadyRegistered { name, .. } => (
                ErrorCode::ProjectExists,
                format!("This directory is already registered as \u{201c}{name}\u{201d}."),
            ),
            ProjectError::ServicesActive => (
                ErrorCode::InvalidTransition,
                "Services of this project are still running. Stop them first.".to_owned(),
            ),
            ProjectError::SessionsActive => (
                ErrorCode::InvalidTransition,
                "An agent is still working in this project. Stop it first.".to_owned(),
            ),
            ProjectError::NotFound => (
                ErrorCode::NotFound,
                "This project is no longer registered.".to_owned(),
            ),
            ProjectError::TaskFailed => (
                ErrorCode::Internal,
                "The project directory could not be read.".to_owned(),
            ),
            ProjectError::Path { source, .. } => match source {
                PathError::NotFound => (
                    ErrorCode::PathNotFound,
                    "This directory does not exist.".to_owned(),
                ),
                PathError::NotADirectory => (
                    ErrorCode::PathNotADirectory,
                    "This is a file. Choose a directory.".to_owned(),
                ),
                PathError::Inaccessible(_) => (
                    ErrorCode::PathNotAccessible,
                    "AgentDesk is not allowed to read this directory.".to_owned(),
                ),
                PathError::InsideGitDirectory => (
                    ErrorCode::InvalidInput,
                    "This is Git's internal directory. Choose the repository that contains it."
                        .to_owned(),
                ),
                PathError::NotUnicode => (
                    ErrorCode::InvalidInput,
                    "The path contains characters that AgentDesk cannot store. Rename the directory to add it."
                        .to_owned(),
                ),
                PathError::NotAbsolute => (
                    ErrorCode::InvalidInput,
                    "The path must start with \u{201c}/\u{201d}.".to_owned(),
                ),
            },
        };
        Self {
            code,
            message,
            details,
        }
    }
}

impl From<InvalidText> for AppError {
    fn from(problem: InvalidText) -> Self {
        Self::new(ErrorCode::InvalidInput, problem.to_string())
    }
}

impl From<WorkspaceError> for AppError {
    fn from(error: WorkspaceError) -> Self {
        let (code, message) = match error {
            WorkspaceError::Database(error) => return error.into(),
            WorkspaceError::Text(problem) => return problem.into(),
            WorkspaceError::NameTaken => (
                ErrorCode::NameTaken,
                "Another workspace already has this name. Choose a different one.",
            ),
            WorkspaceError::NotFound => (ErrorCode::NotFound, "This workspace no longer exists."),
            WorkspaceError::UnknownProject => (
                ErrorCode::NotFound,
                "One of the chosen projects is no longer registered.",
            ),
        };
        Self::new(code, message)
    }
}

impl From<ServiceError> for AppError {
    fn from(error: ServiceError) -> Self {
        let (code, message) = match error {
            ServiceError::Database(error) => return error.into(),
            ServiceError::Invalid(problem) => {
                return Self::new(ErrorCode::InvalidInput, problem.to_string());
            }
            ServiceError::Start(problem) => {
                return Self::new(ErrorCode::InvalidTransition, problem.to_string());
            }
            ServiceError::Cycle(names) => {
                let names = names.join(" \u{2192} ");
                return Self::new(
                    ErrorCode::InvalidInput,
                    format!("These services would wait for each other: {names}."),
                );
            }
            ServiceError::Log(problem) => {
                return Self {
                    details: Some(problem),
                    ..Self::new(ErrorCode::Internal, "The log could not be read.")
                };
            }
            ServiceError::NameTaken => (
                ErrorCode::NameTaken,
                "Another service of this project already has this name. Choose a different one.",
            ),
            ServiceError::NotFound => (ErrorCode::NotFound, "This service no longer exists."),
            ServiceError::UnknownDependency => (
                ErrorCode::NotFound,
                "One of the chosen dependencies no longer exists.",
            ),
            ServiceError::Active => (
                ErrorCode::InvalidTransition,
                "This service is still running. Stop it first.",
            ),
            ServiceError::WorkspaceNotFound => (
                ErrorCode::NotFound,
                "This workspace or profile no longer exists.",
            ),
            ServiceError::NothingToStart => {
                (ErrorCode::InvalidInput, "There are no services to start.")
            }
        };
        Self::new(code, message)
    }
}

impl From<AgentError> for AppError {
    fn from(error: AgentError) -> Self {
        let (code, message) = match error {
            AgentError::Database(error) => return error.into(),
            AgentError::Invalid(problem) => {
                return Self::new(ErrorCode::InvalidInput, problem.to_string());
            }
            AgentError::NameTaken => (
                ErrorCode::NameTaken,
                "Another agent already has this name. Choose a different one.",
            ),
            AgentError::NotFound => (ErrorCode::NotFound, "This agent no longer exists."),
            AgentError::Active => (
                ErrorCode::InvalidTransition,
                "This agent is still working in a session. Stop it first.",
            ),
        };
        Self::new(code, message)
    }
}

impl From<SessionError> for AppError {
    fn from(error: SessionError) -> Self {
        let (code, message) = match error {
            SessionError::Database(error) | SessionError::Start(StartError::Database(error)) => {
                return error.into();
            }
            SessionError::Prompt(problem) => {
                return Self::new(ErrorCode::InvalidInput, problem.to_string());
            }
            SessionError::Start(problem) => {
                return Self::new(ErrorCode::InvalidTransition, problem.to_string());
            }
            SessionError::NotFound => (ErrorCode::NotFound, "This session no longer exists."),
            SessionError::UnknownAgentOrProject => (
                ErrorCode::NotFound,
                "The chosen agent or project no longer exists.",
            ),
            SessionError::AgentDeleted => (
                ErrorCode::NotFound,
                "The agent of this session was deleted, so the session cannot be continued.",
            ),
            SessionError::ProjectRemoved => (
                ErrorCode::NotFound,
                "The project of this session is no longer registered.",
            ),
            SessionError::Active => (
                ErrorCode::InvalidTransition,
                "The agent is still working in this session. Stop it first.",
            ),
            SessionError::AlreadyDecided => (
                ErrorCode::InvalidTransition,
                "The agent no longer waits for this decision.",
            ),
        };
        Self::new(code, message)
    }
}

impl From<ProfileError> for AppError {
    fn from(error: ProfileError) -> Self {
        let (code, message) = match error {
            ProfileError::Database(error) => return error.into(),
            ProfileError::Text(problem) => return problem.into(),
            ProfileError::NameTaken => (
                ErrorCode::NameTaken,
                "Another profile of this workspace already has this name. Choose a different one.",
            ),
            ProfileError::NotFound => (ErrorCode::NotFound, "This profile no longer exists."),
            ProfileError::UnknownService => (
                ErrorCode::NotFound,
                "One of the chosen services is no longer in this workspace.",
            ),
        };
        Self::new(code, message)
    }
}
