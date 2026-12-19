use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use super::{DatabaseError, now_ms};
use crate::domain::graph::{self, Cycle, Dependencies};
use crate::domain::service::{EnvSource, EnvVariable, Service, ServiceDetails};

/// A service with the parts of its command, as it is stored and started.
pub struct ServiceRow {
    pub id: String,
    pub project_id: String,
    pub project_path: String,
    pub program: String,
    pub arguments: Vec<String>,
    /// Its `command` is empty. Use `program` and `arguments`.
    pub details: ServiceDetails,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    /// Another service of the project has this name.
    NameTaken,
    /// The service to update, or the project of the new one, is not registered.
    NotFound,
    UnknownDependency,
    /// The names of the services on the cycle.
    Cycle(Vec<String>),
}

const SELECT: &str = "SELECT services.id, project_id, projects.path, command, args, services.name,
        working_subdir, env_file, expected_port, startup_timeout_ms, stop_timeout_ms
     FROM services JOIN projects ON projects.id = project_id
     WHERE projects.archived_at IS NULL";

/// Services of registered projects.
pub fn list(connection: &Connection) -> Result<Vec<ServiceRow>, DatabaseError> {
    let mut dependencies = dependencies(connection)?;
    let mut variables: HashMap<String, Vec<EnvVariable>> = HashMap::new();
    let mut statement = connection
        .prepare_cached("SELECT service_id, name, source, value FROM service_env ORDER BY name")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        variables
            .entry(row.get(0)?)
            .or_default()
            .push(read_variable(row)?);
    }

    let mut statement = connection.prepare_cached(&format!(
        "{SELECT} ORDER BY services.name COLLATE NOCASE, services.name, projects.path"
    ))?;
    let mut services: Vec<ServiceRow> = statement.query_map([], read)?.collect::<Result<_, _>>()?;
    let known: Vec<String> = services.iter().map(|service| service.id.clone()).collect();
    for service in &mut services {
        service.details.env = variables.remove(&service.id).unwrap_or_default();
        service.details.depends_on = dependencies.remove(&service.id).unwrap_or_default();
        service.details.depends_on.retain(|id| known.contains(id));
    }
    Ok(services)
}

pub fn create(
    connection: &mut Connection,
    id: &str,
    project_id: &str,
    details: &ServiceDetails,
    command: &[String],
) -> Result<SaveOutcome, DatabaseError> {
    save(connection, id, details, command, |transaction| {
        transaction.execute(
            "INSERT INTO services (id, project_id, name, command, created_at, updated_at)
             SELECT ?1, id, ?3, 'new', ?4, ?4 FROM projects
             WHERE id = ?2 AND archived_at IS NULL",
            params![id, project_id, details.name, now_ms()],
        )
    })
}

pub fn update(
    connection: &mut Connection,
    id: &str,
    details: &ServiceDetails,
    command: &[String],
) -> Result<SaveOutcome, DatabaseError> {
    save(connection, id, details, command, |transaction| {
        transaction.execute(
            "UPDATE services SET name = ?2 WHERE id = ?1
             AND project_id IN (SELECT id FROM projects WHERE archived_at IS NULL)",
            params![id, details.name],
        )
    })
}

/// Returns `false` if the service does not exist.
pub fn delete(connection: &Connection, id: &str) -> Result<bool, DatabaseError> {
    Ok(connection.execute("DELETE FROM services WHERE id = ?1", [id])? > 0)
}

/// Any outcome other than `Saved` drops the transaction, which undoes everything. `write_name`
/// creates the row or renames it. The rest is the same for new and existing services.
fn save(
    connection: &mut Connection,
    id: &str,
    details: &ServiceDetails,
    command: &[String],
    write_name: impl FnOnce(&Transaction) -> rusqlite::Result<usize>,
) -> Result<SaveOutcome, DatabaseError> {
    let transaction = connection.transaction()?;
    match write_name(&transaction) {
        Ok(0) => return Ok(SaveOutcome::NotFound),
        Ok(_) => {}
        Err(error) if is_unique_violation(&error) => return Ok(SaveOutcome::NameTaken),
        Err(error) => return Err(error.into()),
    }
    let (program, arguments) = command.split_first().unwrap_or((&details.command, &[]));
    transaction.execute(
        "UPDATE services SET working_subdir = ?2, command = ?3, args = ?4, env_file = ?5,
                expected_port = ?6, startup_timeout_ms = ?7, stop_timeout_ms = ?8, updated_at = ?9
         WHERE id = ?1",
        params![
            id,
            details.working_subdir,
            program,
            serde_json::to_string(arguments).unwrap_or_else(|_| "[]".to_owned()),
            details.env_file,
            details.expected_port,
            details.startup_timeout_ms,
            details.stop_timeout_ms,
            now_ms()
        ],
    )?;

    transaction.execute("DELETE FROM service_env WHERE service_id = ?1", [id])?;
    for variable in &details.env {
        let source = match variable.source {
            EnvSource::Literal => "literal",
            EnvSource::Inherit => "inherit",
        };
        transaction.execute(
            "INSERT INTO service_env (service_id, name, source, value) VALUES (?1, ?2, ?3, ?4)",
            params![id, variable.name, source, variable.value],
        )?;
    }

    // Services of removed projects stay, so that restoring the project restores the dependency.
    transaction.execute(
        "DELETE FROM service_dependencies WHERE service_id = ?1 AND depends_on_id IN (
             SELECT services.id FROM services JOIN projects ON projects.id = project_id
             WHERE archived_at IS NULL)",
        [id],
    )?;
    for dependency in &details.depends_on {
        let added = transaction.execute(
            "INSERT INTO service_dependencies (service_id, depends_on_id)
             SELECT ?1, services.id FROM services JOIN projects ON projects.id = project_id
             WHERE services.id = ?2 AND services.id <> ?1 AND archived_at IS NULL",
            params![id, dependency],
        )?;
        if added == 0 {
            return Ok(SaveOutcome::UnknownDependency);
        }
    }
    // Includes hidden dependencies, so that restoring a project cannot create a cycle.
    if let Err(Cycle(ids)) = graph::start_order(&dependencies(&transaction)?, [id.to_owned()]) {
        let names = ids.iter().map(|id| {
            transaction.query_row("SELECT name FROM services WHERE id = ?1", [id], |row| {
                row.get(0)
            })
        });
        return Ok(SaveOutcome::Cycle(names.collect::<Result<_, _>>()?));
    }
    transaction.commit()?;
    Ok(SaveOutcome::Saved)
}

fn dependencies(connection: &Connection) -> Result<Dependencies, DatabaseError> {
    let mut dependencies = Dependencies::new();
    let mut statement = connection.prepare_cached(
        "SELECT service_id, depends_on_id FROM service_dependencies ORDER BY depends_on_id",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        dependencies
            .entry(row.get(0)?)
            .or_default()
            .push(row.get(1)?);
    }
    Ok(dependencies)
}

pub fn exists(connection: &Connection, id: &str) -> Result<bool, DatabaseError> {
    let found = connection
        .query_row("SELECT 1 FROM services WHERE id = ?1", [id], |_| Ok(()))
        .optional()?;
    Ok(found.is_some())
}

/// The services of a project, including one that was removed.
pub fn ids_of_project(
    connection: &Connection,
    project_id: &str,
) -> Result<Vec<String>, DatabaseError> {
    let mut statement =
        connection.prepare_cached("SELECT id FROM services WHERE project_id = ?1")?;
    let ids = statement.query_map([project_id], |row| row.get(0))?;
    Ok(ids.collect::<Result<_, _>>()?)
}

fn read(row: &Row) -> rusqlite::Result<ServiceRow> {
    let arguments: String = row.get(4)?;
    Ok(ServiceRow {
        id: row.get(0)?,
        project_id: row.get(1)?,
        project_path: row.get(2)?,
        program: row.get(3)?,
        arguments: serde_json::from_str(&arguments).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                4,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?,
        details: ServiceDetails {
            name: row.get(5)?,
            command: String::new(),
            working_subdir: row.get(6)?,
            env_file: row.get(7)?,
            env: Vec::new(),
            expected_port: row.get(8)?,
            startup_timeout_ms: row.get(9)?,
            stop_timeout_ms: row.get(10)?,
            depends_on: Vec::new(),
        },
    })
}

fn read_variable(row: &Row) -> rusqlite::Result<EnvVariable> {
    let source: String = row.get(2)?;
    Ok(EnvVariable {
        name: row.get(1)?,
        source: if source == "inherit" {
            EnvSource::Inherit
        } else {
            EnvSource::Literal
        },
        value: row.get(3)?,
    })
}

pub(super) fn is_unique_violation(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(failure, _)
            if failure.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
    )
}

impl ServiceRow {
    /// The command as one line.
    fn command(&self) -> String {
        let parts: Vec<String> = std::iter::once(&self.program)
            .chain(&self.arguments)
            .cloned()
            .collect();
        crate::domain::service::join_command(&parts)
    }

    pub fn into_service(self) -> Service {
        Service {
            command: self.command(),
            id: self.id,
            project_id: self.project_id,
            name: self.details.name,
            expected_port: self.details.expected_port,
            depends_on: self.details.depends_on,
        }
    }

    pub fn into_details(self) -> ServiceDetails {
        ServiceDetails {
            command: self.command(),
            ..self.details
        }
    }
}
