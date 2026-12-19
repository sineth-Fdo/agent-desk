use std::collections::HashMap;

use rusqlite::{Connection, Transaction, params};

use super::{DatabaseError, now_ms};
use crate::domain::workspace::{Workspace, WorkspaceDetails};

#[derive(Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    /// Another workspace has this name.
    NameTaken,
    /// The workspace to update does not exist.
    NotFound,
    /// One of the projects is not registered.
    UnknownProject,
}

pub fn list(connection: &Connection) -> Result<Vec<Workspace>, DatabaseError> {
    let mut members: HashMap<String, Vec<String>> = HashMap::new();
    let mut statement = connection.prepare_cached(
        "SELECT workspace_id, project_id FROM workspace_projects
         JOIN projects ON projects.id = project_id
         WHERE projects.archived_at IS NULL",
    )?;
    for row in statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))? {
        let (workspace_id, project_id) = row?;
        members.entry(workspace_id).or_default().push(project_id);
    }

    let mut statement = connection.prepare_cached(
        "SELECT id, name, description FROM workspaces ORDER BY name COLLATE NOCASE, name",
    )?;
    let workspaces = statement.query_map([], |row| {
        let id: String = row.get(0)?;
        Ok(Workspace {
            project_ids: members.remove(&id).unwrap_or_default(),
            id,
            name: row.get(1)?,
            description: row.get(2)?,
        })
    })?;
    Ok(workspaces.collect::<Result<_, _>>()?)
}

pub fn create(
    connection: &mut Connection,
    id: &str,
    details: &WorkspaceDetails,
) -> Result<SaveOutcome, DatabaseError> {
    save(connection, id, details, |transaction| {
        transaction.execute(
            "INSERT INTO workspaces (id, name, description, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)",
            params![id, details.name, details.description, now_ms()],
        )
    })
}

pub fn update(
    connection: &mut Connection,
    id: &str,
    details: &WorkspaceDetails,
) -> Result<SaveOutcome, DatabaseError> {
    save(connection, id, details, |transaction| {
        transaction.execute(
            "UPDATE workspaces SET name = ?2, description = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, details.name, details.description, now_ms()],
        )
    })
}

/// Returns `false` if the workspace does not exist. Its projects are not affected.
pub fn delete(connection: &Connection, id: &str) -> Result<bool, DatabaseError> {
    Ok(connection.execute("DELETE FROM workspaces WHERE id = ?1", [id])? > 0)
}

/// Any outcome other than `Saved` drops the transaction, which undoes everything.
fn save(
    connection: &mut Connection,
    id: &str,
    details: &WorkspaceDetails,
    write_workspace: impl FnOnce(&Transaction) -> rusqlite::Result<usize>,
) -> Result<SaveOutcome, DatabaseError> {
    let transaction = connection.transaction()?;
    let name_taken: bool = transaction.query_row(
        "SELECT EXISTS (SELECT 1 FROM workspaces WHERE name = ?1 AND id <> ?2)",
        params![details.name, id],
        |row| row.get(0),
    )?;
    if name_taken {
        return Ok(SaveOutcome::NameTaken);
    }
    if write_workspace(&transaction)? == 0 {
        return Ok(SaveOutcome::NotFound);
    }

    // Removed projects stay members, so that restoring one also restores it here.
    transaction.execute(
        "DELETE FROM workspace_projects WHERE workspace_id = ?1
         AND project_id IN (SELECT id FROM projects WHERE archived_at IS NULL)",
        [id],
    )?;
    for project_id in &details.project_ids {
        let added = transaction.execute(
            "INSERT INTO workspace_projects (workspace_id, project_id)
             SELECT ?1, id FROM projects WHERE id = ?2 AND archived_at IS NULL",
            params![id, project_id],
        )?;
        if added == 0 {
            return Ok(SaveOutcome::UnknownProject);
        }
    }
    transaction.commit()?;
    Ok(SaveOutcome::Saved)
}
