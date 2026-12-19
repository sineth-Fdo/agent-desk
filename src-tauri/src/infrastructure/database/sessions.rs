//! Sessions with agents, their runs, and the decisions that the user made during a run.
//!
//! A run has a row in `agent_runs` for what was asked and answered, and one with the same ID in
//! `process_runs` for its process. Both are always written together.

use rusqlite::{Connection, OptionalExtension, params};

use super::process_runs::Ending;
use super::{DatabaseError, now_ms};
use crate::domain::agent::PermissionMode;
use crate::domain::session::{AgentRun, RunError, RunErrorCode, RunOutcome, Session};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSession {
    pub id: String,
    pub agent_id: String,
    pub project_id: String,
    pub conversation_id: String,
    pub title: String,
}

/// What a session needs for its next run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    pub conversation_id: String,
    pub conversation_started: bool,
    pub working_dir: String,
    pub model: Option<String>,
    pub instructions: String,
    pub permission_mode: PermissionMode,
    pub agent_deleted: bool,
    pub project_removed: bool,
    pub project_trusted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRun {
    pub id: String,
    pub session_id: String,
    pub boot_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunResult {
    pub outcome: RunOutcome,
    pub error: Option<RunError>,
    pub text: Option<String>,
    pub cost_usd: Option<f64>,
}

impl RunResult {
    pub fn lost() -> Self {
        Self {
            outcome: RunOutcome::Lost,
            error: Some(RunError::lost()),
            text: None,
            cost_usd: None,
        }
    }
}

/// The sessions of registered projects, the one with the latest prompt first. The end of a run does
/// not change the order, so that no other session gets under the user's pointer.
pub fn list(connection: &Connection) -> Result<Vec<Session>, DatabaseError> {
    let mut statement = connection.prepare_cached(
        "SELECT agent_sessions.id, agent_id, agents.name, agents.archived_at IS NOT NULL,
                project_id, title, last_activity_at, latest.outcome
         FROM agent_sessions
         JOIN agents ON agents.id = agent_id
         JOIN projects ON projects.id = project_id AND projects.archived_at IS NULL
         LEFT JOIN agent_runs AS latest ON latest.id =
                (SELECT id FROM agent_runs WHERE session_id = agent_sessions.id
                 ORDER BY started_at DESC, id DESC LIMIT 1)
         ORDER BY COALESCE(latest.started_at, agent_sessions.created_at) DESC,
                  agent_sessions.id DESC",
    )?;
    let sessions = statement.query_map([], |row| {
        let outcome: Option<String> = row.get(7)?;
        Ok(Session {
            id: row.get(0)?,
            agent_id: row.get(1)?,
            agent_name: row.get(2)?,
            agent_deleted: row.get(3)?,
            project_id: row.get(4)?,
            title: row.get(5)?,
            last_activity_at: row.get(6)?,
            last_outcome: outcome.as_deref().map(RunOutcome::from_stored),
        })
    })?;
    Ok(sessions.collect::<Result<_, _>>()?)
}

/// Returns `false` if the agent or the project does not exist any more.
pub fn create(connection: &Connection, session: &NewSession) -> Result<bool, DatabaseError> {
    let added = connection.execute(
        "INSERT INTO agent_sessions (id, agent_id, project_id, external_session_id, title,
                working_dir, created_at, last_activity_at)
         SELECT ?1, agents.id, projects.id, ?4, ?5, projects.path, ?6, ?6
         FROM agents, projects
         WHERE agents.id = ?2 AND agents.archived_at IS NULL
           AND projects.id = ?3 AND projects.archived_at IS NULL",
        params![
            session.id,
            session.agent_id,
            session.project_id,
            session.conversation_id,
            session.title,
            now_ms()
        ],
    )?;
    Ok(added > 0)
}

pub fn get(connection: &Connection, id: &str) -> Result<Option<SessionRow>, DatabaseError> {
    let row = connection
        .prepare_cached(
            "SELECT external_session_id, conversation_started, working_dir,
                    agents.model, agents.instructions, agents.permission_mode,
                    agents.archived_at IS NOT NULL, projects.archived_at IS NOT NULL,
                    projects.trusted_at IS NOT NULL
             FROM agent_sessions
             JOIN agents ON agents.id = agent_id
             JOIN projects ON projects.id = project_id
             WHERE agent_sessions.id = ?1",
        )?
        .query_row([id], |row| {
            Ok(SessionRow {
                conversation_id: row.get(0)?,
                conversation_started: row.get(1)?,
                working_dir: row.get(2)?,
                model: row.get(3)?,
                instructions: row.get(4)?,
                permission_mode: PermissionMode::from_stored(&row.get::<_, String>(5)?),
                agent_deleted: row.get(6)?,
                project_removed: row.get(7)?,
                project_trusted: row.get(8)?,
            })
        })
        .optional()?;
    Ok(row)
}

/// Returns `false` if the session does not exist.
pub fn delete(connection: &Connection, id: &str) -> Result<bool, DatabaseError> {
    Ok(connection.execute("DELETE FROM agent_sessions WHERE id = ?1", [id])? > 0)
}

pub fn ids_of_project(connection: &Connection, id: &str) -> Result<Vec<String>, DatabaseError> {
    ids(
        connection,
        "SELECT id FROM agent_sessions WHERE project_id = ?1",
        id,
    )
}

pub fn ids_of_agent(connection: &Connection, id: &str) -> Result<Vec<String>, DatabaseError> {
    ids(
        connection,
        "SELECT id FROM agent_sessions WHERE agent_id = ?1",
        id,
    )
}

fn ids(connection: &Connection, query: &str, id: &str) -> Result<Vec<String>, DatabaseError> {
    let mut statement = connection.prepare_cached(query)?;
    let ids = statement.query_map([id], |row| row.get(0))?;
    Ok(ids.collect::<Result<_, _>>()?)
}

/// The runs of a session, the oldest first.
pub fn runs(connection: &Connection, session_id: &str) -> Result<Vec<AgentRun>, DatabaseError> {
    let mut statement = connection.prepare_cached(
        "SELECT id, prompt, outcome, error_code, error_message, result_text, started_at, ended_at
         FROM agent_runs WHERE session_id = ?1 ORDER BY started_at, id",
    )?;
    let runs = statement.query_map([session_id], |row| {
        let outcome: Option<String> = row.get(2)?;
        let code: Option<String> = row.get(3)?;
        let message: Option<String> = row.get(4)?;
        Ok(AgentRun {
            id: row.get(0)?,
            prompt: row.get(1)?,
            outcome: outcome.as_deref().map(RunOutcome::from_stored),
            error: code.map(|code| {
                RunError::new(
                    RunErrorCode::from_stored(&code),
                    message.unwrap_or_default(),
                )
            }),
            result: row.get(5)?,
            started_at: row.get(6)?,
            ended_at: row.get(7)?,
        })
    })?;
    Ok(runs.collect::<Result<_, _>>()?)
}

pub fn begin_run(
    connection: &mut Connection,
    run: &OpenRun,
    prompt: &str,
) -> Result<(), DatabaseError> {
    let now = now_ms();
    let transaction = connection.transaction()?;
    transaction.execute(
        "INSERT INTO agent_runs (id, session_id, prompt, started_at) VALUES (?1, ?2, ?3, ?4)",
        params![run.id, run.session_id, prompt, now],
    )?;
    transaction.execute(
        "INSERT INTO process_runs (id, agent_run_id, boot_id, started_at) VALUES (?1, ?1, ?2, ?3)",
        params![run.id, run.boot_id, now],
    )?;
    transaction.execute(
        "UPDATE agent_sessions SET last_activity_at = ?2 WHERE id = ?1",
        params![run.session_id, now],
    )?;
    Ok(transaction.commit()?)
}

/// From now on, the conversation exists and can only be continued.
pub fn set_conversation_started(
    connection: &Connection,
    session_id: &str,
) -> Result<(), DatabaseError> {
    connection.execute(
        "UPDATE agent_sessions SET conversation_started = 1 WHERE id = ?1",
        [session_id],
    )?;
    Ok(())
}

pub fn finish_run(
    connection: &mut Connection,
    id: &str,
    result: &RunResult,
    ending: &Ending,
) -> Result<(), DatabaseError> {
    let now = now_ms();
    let transaction = connection.transaction()?;
    super::process_runs::finish(&transaction, id, ending)?;
    transaction.execute(
        "UPDATE agent_runs SET ended_at = ?2, outcome = ?3, error_code = ?4, error_message = ?5,
                result_text = ?6, estimated_cost_usd = ?7
         WHERE id = ?1 AND ended_at IS NULL",
        params![
            id,
            now,
            result.outcome.as_str(),
            result.error.as_ref().map(|error| error.code.as_str()),
            result.error.as_ref().map(|error| &error.message),
            result.text,
            result.cost_usd,
        ],
    )?;
    transaction.execute(
        "UPDATE approvals SET decision = 'expired', decided_at = ?2
         WHERE run_id = ?1 AND decision IS NULL",
        params![id, now],
    )?;
    transaction.execute(
        "UPDATE agent_sessions SET last_activity_at = ?2
         WHERE id = (SELECT session_id FROM agent_runs WHERE id = ?1)",
        params![id, now],
    )?;
    Ok(transaction.commit()?)
}

pub fn list_open(connection: &Connection) -> Result<Vec<OpenRun>, DatabaseError> {
    let mut statement = connection.prepare(
        "SELECT agent_runs.id, session_id, boot_id FROM agent_runs
         JOIN process_runs ON process_runs.agent_run_id = agent_runs.id
         WHERE agent_runs.ended_at IS NULL",
    )?;
    let runs = statement.query_map([], |row| {
        Ok(OpenRun {
            id: row.get(0)?,
            session_id: row.get(1)?,
            boot_id: row.get(2)?,
        })
    })?;
    Ok(runs.collect::<Result<_, _>>()?)
}

pub fn add_approval(
    connection: &Connection,
    id: &str,
    run_id: &str,
    tool: &str,
    summary: &str,
) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT INTO approvals (id, run_id, tool_name, summary, requested_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, run_id, tool, summary, now_ms()],
    )?;
    Ok(())
}

/// `decision` is `allowed`, `denied` or `expired`. The first one counts.
pub fn decide_approval(
    connection: &Connection,
    id: &str,
    decision: &str,
) -> Result<(), DatabaseError> {
    connection.execute(
        "UPDATE approvals SET decision = ?2, decided_at = ?3 WHERE id = ?1 AND decision IS NULL",
        params![id, decision, now_ms()],
    )?;
    Ok(())
}
