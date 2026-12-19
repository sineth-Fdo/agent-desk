ALTER TABLE projects ADD COLUMN trusted_at INTEGER;  -- NULL: project settings not trusted

CREATE TABLE agents (
  id              TEXT PRIMARY KEY,
  name            TEXT NOT NULL CHECK (length(trim(name)) > 0),
  runtime         TEXT NOT NULL DEFAULT 'claude_code',
  model           TEXT,                          -- NULL: the CLI's default
  instructions    TEXT NOT NULL DEFAULT '',
  permission_mode TEXT NOT NULL DEFAULT 'default'
                    CHECK (permission_mode IN ('default', 'acceptEdits', 'plan')),
  archived_at     INTEGER,
  created_at      INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL
) STRICT;
-- The name of a deleted agent can be used again.
CREATE UNIQUE INDEX idx_agents_name ON agents(name) WHERE archived_at IS NULL;

CREATE TABLE agent_sessions (
  id                   TEXT PRIMARY KEY,
  agent_id             TEXT NOT NULL REFERENCES agents(id),
  project_id           TEXT NOT NULL REFERENCES projects(id),
  external_session_id  TEXT NOT NULL UNIQUE,     -- UUID passed to --session-id / --resume
  conversation_started INTEGER NOT NULL DEFAULT 0
                         CHECK (conversation_started IN (0, 1)),
  title                TEXT NOT NULL DEFAULT '',
  working_dir          TEXT NOT NULL,
  created_at           INTEGER NOT NULL,
  last_activity_at     INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_agent_sessions_project ON agent_sessions(project_id, last_activity_at DESC);
CREATE INDEX idx_agent_sessions_agent ON agent_sessions(agent_id, last_activity_at DESC);

CREATE TABLE agent_runs (
  id                 TEXT PRIMARY KEY,           -- the same as in process_runs
  session_id         TEXT NOT NULL REFERENCES agent_sessions(id) ON DELETE CASCADE,
  prompt             TEXT NOT NULL,
  outcome            TEXT CHECK (outcome IN ('completed', 'failed', 'stopped', 'lost')),
  error_code         TEXT,
  error_message      TEXT,
  result_text        TEXT,
  estimated_cost_usd REAL,                       -- client-side estimate, not a bill
  started_at         INTEGER NOT NULL,
  ended_at           INTEGER,
  CHECK ((outcome IS NULL) = (ended_at IS NULL))
) STRICT;
CREATE INDEX idx_agent_runs_session ON agent_runs(session_id, started_at);
-- A session can have only one active run.
CREATE UNIQUE INDEX idx_agent_runs_one_active ON agent_runs(session_id) WHERE ended_at IS NULL;

-- SQLite cannot relax the NOT NULL constraint of service_id, so the table is rebuilt.
CREATE TABLE process_runs_new (
  id             TEXT PRIMARY KEY,               -- also names the systemd scope
  service_id     TEXT REFERENCES services(id) ON DELETE CASCADE,
  agent_run_id   TEXT REFERENCES agent_runs(id) ON DELETE CASCADE,
  boot_id        TEXT NOT NULL,
  started_at     INTEGER NOT NULL,
  ended_at       INTEGER,
  exit_code      INTEGER,
  exit_signal    INTEGER,
  failure_reason TEXT,
  forced_kill    INTEGER NOT NULL DEFAULT 0 CHECK (forced_kill IN (0, 1)),
  CHECK ((service_id IS NULL) <> (agent_run_id IS NULL))
) STRICT;
INSERT INTO process_runs_new
  (id, service_id, boot_id, started_at, ended_at, exit_code, exit_signal, failure_reason, forced_kill)
  SELECT id, service_id, boot_id, started_at, ended_at, exit_code, exit_signal, failure_reason, forced_kill
  FROM process_runs;
DROP TABLE process_runs;
ALTER TABLE process_runs_new RENAME TO process_runs;
CREATE INDEX idx_process_runs_service ON process_runs(service_id, started_at DESC);
CREATE INDEX idx_process_runs_agent_run ON process_runs(agent_run_id);
CREATE INDEX idx_process_runs_open ON process_runs(id) WHERE ended_at IS NULL;

CREATE TABLE approvals (
  id           TEXT PRIMARY KEY,
  run_id       TEXT NOT NULL REFERENCES agent_runs(id) ON DELETE CASCADE,
  tool_name    TEXT NOT NULL,
  summary      TEXT NOT NULL,                    -- a file path or the start of a command
  decision     TEXT CHECK (decision IN ('allowed', 'denied', 'expired')),
  requested_at INTEGER NOT NULL,
  decided_at   INTEGER,
  CHECK ((decision IS NULL) = (decided_at IS NULL))
) STRICT;
CREATE INDEX idx_approvals_run ON approvals(run_id, requested_at);
