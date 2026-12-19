use rusqlite::{Connection, params};

use super::services::is_unique_violation;
use super::{DatabaseError, now_ms};
use crate::domain::agent::{Agent, AgentDetails, PermissionMode};

#[derive(Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    NameTaken,
    NotFound,
}

pub fn list(connection: &Connection) -> Result<Vec<Agent>, DatabaseError> {
    let mut statement = connection.prepare_cached(
        "SELECT id, name, model, instructions, permission_mode FROM agents
         WHERE archived_at IS NULL ORDER BY name COLLATE NOCASE, name",
    )?;
    let agents = statement.query_map([], |row| {
        Ok(Agent {
            id: row.get(0)?,
            details: AgentDetails {
                name: row.get(1)?,
                model: row.get(2)?,
                instructions: row.get(3)?,
                permission_mode: PermissionMode::from_stored(&row.get::<_, String>(4)?),
            },
        })
    })?;
    Ok(agents.collect::<Result<_, _>>()?)
}

pub fn create(
    connection: &Connection,
    id: &str,
    details: &AgentDetails,
) -> Result<SaveOutcome, DatabaseError> {
    outcome(connection.execute(
        "INSERT INTO agents (id, name, model, instructions, permission_mode, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![
            id,
            details.name,
            details.model,
            details.instructions,
            details.permission_mode.as_str(),
            now_ms()
        ],
    ))
}

pub fn update(
    connection: &Connection,
    id: &str,
    details: &AgentDetails,
) -> Result<SaveOutcome, DatabaseError> {
    outcome(connection.execute(
        "UPDATE agents SET name = ?2, model = ?3, instructions = ?4, permission_mode = ?5,
                updated_at = ?6
         WHERE id = ?1 AND archived_at IS NULL",
        params![
            id,
            details.name,
            details.model,
            details.instructions,
            details.permission_mode.as_str(),
            now_ms()
        ],
    ))
}

/// Hides the agent. Its sessions stay as a record. Returns `false` if there is no such agent.
pub fn archive(connection: &Connection, id: &str) -> Result<bool, DatabaseError> {
    let changed = connection.execute(
        "UPDATE agents SET archived_at = ?2, updated_at = ?2 WHERE id = ?1 AND archived_at IS NULL",
        params![id, now_ms()],
    )?;
    Ok(changed > 0)
}

fn outcome(written: rusqlite::Result<usize>) -> Result<SaveOutcome, DatabaseError> {
    match written {
        Ok(0) => Ok(SaveOutcome::NotFound),
        Ok(_) => Ok(SaveOutcome::Saved),
        Err(error) if is_unique_violation(&error) => Ok(SaveOutcome::NameTaken),
        Err(error) => Err(error.into()),
    }
}
