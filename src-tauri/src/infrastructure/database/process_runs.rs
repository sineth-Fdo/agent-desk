//! One row per started process, so that a later session can find what an earlier one left behind.
//! This module has those of services. Those of agents are written together with the agent's run, in
//! `sessions`.

use rusqlite::{Connection, params};

use super::{DatabaseError, now_ms};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRun {
    pub id: String,
    pub service_id: String,
    pub boot_id: String,
}

/// How a run ended. Empty if AgentDesk was not there to see it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ending {
    pub exit_code: Option<i32>,
    pub exit_signal: Option<i32>,
    pub failure_reason: Option<&'static str>,
    pub forced: bool,
}

pub fn insert(connection: &Connection, run: &OpenRun) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT INTO process_runs (id, service_id, boot_id, started_at) VALUES (?1, ?2, ?3, ?4)",
        params![run.id, run.service_id, run.boot_id, now_ms()],
    )?;
    Ok(())
}

pub fn finish(connection: &Connection, id: &str, ending: &Ending) -> Result<(), DatabaseError> {
    connection.execute(
        "UPDATE process_runs SET ended_at = ?2, exit_code = ?3, exit_signal = ?4,
                failure_reason = ?5, forced_kill = ?6
         WHERE id = ?1 AND ended_at IS NULL",
        params![
            id,
            now_ms(),
            ending.exit_code,
            ending.exit_signal,
            ending.failure_reason,
            ending.forced
        ],
    )?;
    Ok(())
}

pub fn list_open(connection: &Connection) -> Result<Vec<OpenRun>, DatabaseError> {
    let mut statement = connection.prepare(
        "SELECT id, service_id, boot_id FROM process_runs
         WHERE ended_at IS NULL AND service_id IS NOT NULL",
    )?;
    let runs = statement.query_map([], |row| {
        Ok(OpenRun {
            id: row.get(0)?,
            service_id: row.get(1)?,
            boot_id: row.get(2)?,
        })
    })?;
    Ok(runs.collect::<Result<_, _>>()?)
}
