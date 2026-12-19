//! The error type every command returns to the frontend.

use serde::Serialize;
use ts_rs::TS;

use crate::infrastructure::database::DatabaseError;

/// Stable codes the UI can switch on. Messages are for people and may change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum ErrorCode {
    DatabaseTooNew,
    DatabaseUnavailable,
    Internal,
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
