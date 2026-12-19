use rusqlite::{Connection, OptionalExtension, Row, params};

use super::{DatabaseError, now_ms};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRow {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AddOutcome {
    /// A new project, or a removed one that is active again under its previous name.
    Registered(ProjectRow),
    AlreadyActive(ProjectRow),
}

pub fn list(connection: &Connection) -> Result<Vec<ProjectRow>, DatabaseError> {
    let mut statement = connection.prepare_cached(
        "SELECT id, name, path FROM projects WHERE archived_at IS NULL
         ORDER BY name COLLATE NOCASE, path",
    )?;
    let rows = statement.query_map([], read)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn add(connection: &mut Connection, project: ProjectRow) -> Result<AddOutcome, DatabaseError> {
    let transaction = connection.transaction()?;
    let existing = transaction
        .query_row(
            "SELECT id, name, path, archived_at IS NOT NULL FROM projects WHERE path = ?1",
            [&project.path],
            |row| Ok((read(row)?, row.get::<_, bool>(3)?)),
        )
        .optional()?;
    let now = now_ms();
    let outcome = match existing {
        Some((active, false)) => AddOutcome::AlreadyActive(active),
        Some((archived, true)) => {
            transaction.execute(
                "UPDATE projects SET archived_at = NULL, updated_at = ?2 WHERE id = ?1",
                params![archived.id, now],
            )?;
            AddOutcome::Registered(archived)
        }
        None => {
            transaction.execute(
                "INSERT INTO projects (id, name, path, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)",
                params![project.id, project.name, project.path, now],
            )?;
            AddOutcome::Registered(project)
        }
    };
    transaction.commit()?;
    Ok(outcome)
}

/// Returns `false` if there is no active project with this ID.
pub fn rename(connection: &Connection, id: &str, name: &str) -> Result<bool, DatabaseError> {
    let changed = connection.execute(
        "UPDATE projects SET name = ?2, updated_at = ?3 WHERE id = ?1 AND archived_at IS NULL",
        params![id, name, now_ms()],
    )?;
    Ok(changed > 0)
}

/// Also withdraws the user's trust, because the directory can have other contents by the time it is
/// added again. Returns `false` if there is no active project with this ID.
pub fn archive(connection: &Connection, id: &str) -> Result<bool, DatabaseError> {
    let changed = connection.execute(
        "UPDATE projects SET archived_at = ?2, updated_at = ?2, trusted_at = NULL
         WHERE id = ?1 AND archived_at IS NULL",
        params![id, now_ms()],
    )?;
    Ok(changed > 0)
}

fn read(row: &Row) -> rusqlite::Result<ProjectRow> {
    Ok(ProjectRow {
        id: row.get(0)?,
        name: row.get(1)?,
        path: row.get(2)?,
    })
}

/// Returns the project's path, and whether its own agent settings may be used. `None` if there is
/// no active project with this ID.
pub fn trust(connection: &Connection, id: &str) -> Result<Option<(String, bool)>, DatabaseError> {
    let trust = connection
        .query_row(
            "SELECT path, trusted_at IS NOT NULL FROM projects
             WHERE id = ?1 AND archived_at IS NULL",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(trust)
}

/// Returns `false` if there is no active project with this ID.
pub fn set_trusted(
    connection: &Connection,
    id: &str,
    trusted: bool,
) -> Result<bool, DatabaseError> {
    let now = now_ms();
    let changed = connection.execute(
        "UPDATE projects SET trusted_at = ?2, updated_at = ?3 WHERE id = ?1 AND archived_at IS NULL",
        params![id, trusted.then_some(now), now],
    )?;
    Ok(changed > 0)
}
