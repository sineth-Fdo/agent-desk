use std::collections::HashMap;

use rusqlite::{Connection, Transaction, params};

use super::DatabaseError;
use super::services::is_unique_violation;
use crate::domain::profile::{Profile, ProfileDetails};

#[derive(Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    /// Another profile of the workspace has this name.
    NameTaken,
    /// The profile to update, or the workspace of the new one, does not exist.
    NotFound,
    /// A service does not belong to a project of the workspace.
    UnknownService,
}

/// Services that the user can currently choose for a profile's workspace.
const AVAILABLE: &str = "SELECT services.id FROM services
     JOIN projects ON projects.id = services.project_id AND projects.archived_at IS NULL
     JOIN workspace_projects ON workspace_projects.project_id = projects.id
     JOIN profiles ON profiles.workspace_id = workspace_projects.workspace_id";

pub fn list(connection: &Connection) -> Result<Vec<Profile>, DatabaseError> {
    let mut members: HashMap<String, Vec<String>> = HashMap::new();
    let mut statement = connection.prepare_cached(&format!(
        "SELECT profile_id, service_id FROM profile_services
         WHERE service_id IN ({AVAILABLE} WHERE profiles.id = profile_id)"
    ))?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        members.entry(row.get(0)?).or_default().push(row.get(1)?);
    }
    let mut statement = connection.prepare_cached(
        "SELECT id, workspace_id, name, is_default FROM profiles
         ORDER BY name COLLATE NOCASE, name",
    )?;
    let profiles = statement.query_map([], |row| {
        let id: String = row.get(0)?;
        Ok(Profile {
            service_ids: members.remove(&id).unwrap_or_default(),
            id,
            workspace_id: row.get(1)?,
            name: row.get(2)?,
            is_default: row.get(3)?,
        })
    })?;
    Ok(profiles.collect::<Result<_, _>>()?)
}

pub fn create(
    connection: &mut Connection,
    id: &str,
    workspace_id: &str,
    details: &ProfileDetails,
) -> Result<SaveOutcome, DatabaseError> {
    save(connection, id, details, |transaction| {
        transaction.execute(
            "INSERT INTO profiles (id, workspace_id, name)
             SELECT ?1, id, ?3 FROM workspaces WHERE id = ?2",
            params![id, workspace_id, details.name],
        )
    })
}

pub fn update(
    connection: &mut Connection,
    id: &str,
    details: &ProfileDetails,
) -> Result<SaveOutcome, DatabaseError> {
    save(connection, id, details, |transaction| {
        transaction.execute(
            "UPDATE profiles SET name = ?2 WHERE id = ?1",
            params![id, details.name],
        )
    })
}

/// Returns `false` if the profile does not exist.
pub fn delete(connection: &Connection, id: &str) -> Result<bool, DatabaseError> {
    Ok(connection.execute("DELETE FROM profiles WHERE id = ?1", [id])? > 0)
}

/// Any outcome other than `Saved` drops the transaction, which undoes everything.
fn save(
    connection: &mut Connection,
    id: &str,
    details: &ProfileDetails,
    write_name: impl FnOnce(&Transaction) -> rusqlite::Result<usize>,
) -> Result<SaveOutcome, DatabaseError> {
    let transaction = connection.transaction()?;
    match write_name(&transaction) {
        Ok(0) => return Ok(SaveOutcome::NotFound),
        Ok(_) => {}
        Err(error) if is_unique_violation(&error) => return Ok(SaveOutcome::NameTaken),
        Err(error) => return Err(error.into()),
    }
    // The previous default has to go first, because there can be only one at any time.
    if details.is_default {
        transaction.execute(
            "UPDATE profiles SET is_default = 0
             WHERE workspace_id = (SELECT workspace_id FROM profiles WHERE id = ?1)",
            [id],
        )?;
    }
    transaction.execute(
        "UPDATE profiles SET is_default = ?2 WHERE id = ?1",
        params![id, details.is_default],
    )?;

    // Services that are not available now stay, so that restoring their project restores them here.
    transaction.execute(
        &format!(
            "DELETE FROM profile_services WHERE profile_id = ?1
             AND service_id IN ({AVAILABLE} WHERE profiles.id = ?1)"
        ),
        [id],
    )?;
    for service_id in &details.service_ids {
        let added = transaction.execute(
            &format!(
                "INSERT INTO profile_services (profile_id, service_id)
                 SELECT ?1, id FROM services
                 WHERE id = ?2 AND id IN ({AVAILABLE} WHERE profiles.id = ?1)"
            ),
            params![id, service_id],
        )?;
        if added == 0 {
            return Ok(SaveOutcome::UnknownService);
        }
    }
    transaction.commit()?;
    Ok(SaveOutcome::Saved)
}
