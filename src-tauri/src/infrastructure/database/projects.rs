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
    Added(ProjectRow),
    /// The path belonged to a removed project, which is active again under its previous name.
    Restored(ProjectRow),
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
            AddOutcome::Restored(archived)
        }
        None => {
            transaction.execute(
                "INSERT INTO projects (id, name, path, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)",
                params![project.id, project.name, project.path, now],
            )?;
            AddOutcome::Added(project)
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

/// Returns `false` if there is no active project with this ID.
pub fn archive(connection: &Connection, id: &str) -> Result<bool, DatabaseError> {
    let changed = connection.execute(
        "UPDATE projects SET archived_at = ?2, updated_at = ?2 WHERE id = ?1 AND archived_at IS NULL",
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
