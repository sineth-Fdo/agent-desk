//! The error type every command returns to the frontend.

use serde::Serialize;
use ts_rs::TS;

use crate::application::projects::ProjectError;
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
            ProjectError::Name(problem) => {
                return Self {
                    code: ErrorCode::InvalidInput,
                    message: problem.to_string(),
                    details: None,
                };
            }
            ProjectError::AlreadyRegistered { name, .. } => (
                ErrorCode::ProjectExists,
                format!("This directory is already registered as \u{201c}{name}\u{201d}."),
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
