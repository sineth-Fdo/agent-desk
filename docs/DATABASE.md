# Database

AgentDesk uses one SQLite file, `agentdesk.db`, in the directory Tauri reports as the application data directory (on Linux, `~/.local/share/<app identifier>/`). Log files are stored next to it in `logs/`.

## Conventions

- Primary keys are UUIDv7 text, generated in Rust. `agent_events` uses an integer key because it is append-only and high-volume.
- Timestamps are integers: Unix milliseconds, UTC.
- Enumerations are text with a `CHECK` constraint.
- Each connection sets `foreign_keys = ON`, `journal_mode = WAL`, `synchronous = NORMAL` and `busy_timeout = 5000`.

## What is not stored

- **Claude credentials**, or any output of `claude auth status` beyond sign-in state and method.
- **Project source files.** Agent tool results contain file contents, so raw agent messages are not stored. What is stored is the user's prompt, the agent's final answer, and, for each permission request, the tool with the path or the start of the command. Prompts and answers can quote code, because the user or the agent put it there. Deleting a session deletes them. The events of Phase 6 will keep only the tool name, path, status and a short summary.
- **Secret values**, unless the user enters one. A service variable is either a literal, or the name of a variable to take from the user's environment. Literals are stored unencrypted, and the form says so. Services can also reference an env file by path. Its contents are read at each start and not stored.
- **Process output.** It goes to log files.

## Relationships

```
workspaces ─┬─< workspace_projects >─ projects ─┬─< services ─┬─< service_env
            └─< profiles ─< profile_services >──┼────┘        └─< service_dependencies
                                                ├─< agent_sessions ─< agent_runs ─< agent_events
agents ─────────────────────────────────────────┼──────┘                 └─< approvals
                                                └─< tasks ─< task_dependencies
services, agent_runs ─< process_runs
```

Design decisions:

- **A service belongs to a project, not a workspace.** If two workspaces share a project, they share its service, so it cannot be started twice on the same port. Profiles choose which services a workspace starts.
- **Removing a project archives it.** It disappears from the UI, and its history remains readable. Adding the same path again restores it. Files on disk are never touched.
- **A removed project keeps its workspace memberships.** They are hidden while it is archived, so restoring it also returns it to its workspaces. Deleting a workspace deletes only its memberships, never projects.
- **Dependencies and profiles keep services of removed projects.** They are hidden and not started while the project is archived, and return with it. The cycle check includes them.
- **A run's ID is also the name of its systemd scope.** No PID is stored, because PIDs are reused. The ID is recorded before the process starts, so a run cannot be missed after a crash.
- **An agent is a role, not a conversation.** It has instructions, a model and a permission mode, but no project. The project is chosen for each session.
- **Deleting an agent archives it.** Its sessions stay readable. They cannot be continued, and its name can be used again.
- **`conversation_started` decides how a run continues a session.** Claude Code refuses `--session-id` for a conversation that exists, and `--resume` for one that does not.
- **The trust in a project is withdrawn when it is removed**, because its files can change before it is added again.
- **Sessions are listed by their latest prompt.** If the end of a run changed the order, the list would move under the user's pointer.
- **Git state and technologies are not stored.** They are read from the directory each time projects are listed, so they cannot be out of date.
- **Dependency cycles** are rejected in Rust when saving. SQLite only prevents a row from depending on itself.

## Schema

Each phase adds only the tables it uses, as its own migration. This is the complete target schema.

```sql
-- Phase 1 ------------------------------------------------------------------
CREATE TABLE settings (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL CHECK (json_valid(value)),
  updated_at INTEGER NOT NULL
) STRICT;

-- Phase 2 ------------------------------------------------------------------
CREATE TABLE projects (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL CHECK (length(trim(name)) > 0),
  path        TEXT NOT NULL UNIQUE,              -- canonical absolute path
  archived_at INTEGER,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
) STRICT;

-- Phase 3 ------------------------------------------------------------------
CREATE TABLE workspaces (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL UNIQUE CHECK (length(trim(name)) > 0),
  description TEXT NOT NULL DEFAULT '',
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE workspace_projects (
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  project_id   TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  PRIMARY KEY (workspace_id, project_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX idx_workspace_projects_project ON workspace_projects(project_id);

-- Phase 4 ------------------------------------------------------------------
CREATE TABLE services (
  id                 TEXT PRIMARY KEY,
  project_id         TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name               TEXT NOT NULL CHECK (length(trim(name)) > 0),
  working_subdir     TEXT NOT NULL DEFAULT '',   -- relative to the project path
  command            TEXT NOT NULL CHECK (length(command) > 0),
  args               TEXT NOT NULL DEFAULT '[]'
                       CHECK (json_valid(args) AND json_type(args) = 'array'),
  env_file           TEXT,                       -- relative to the project path
  expected_port      INTEGER CHECK (expected_port BETWEEN 1 AND 65535),
  startup_timeout_ms INTEGER NOT NULL DEFAULT 60000 CHECK (startup_timeout_ms > 0),
  stop_timeout_ms    INTEGER NOT NULL DEFAULT 10000 CHECK (stop_timeout_ms > 0),
  created_at         INTEGER NOT NULL,
  updated_at         INTEGER NOT NULL,
  UNIQUE (project_id, name)
) STRICT;

CREATE TABLE service_env (
  service_id TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  name       TEXT NOT NULL,
  source     TEXT NOT NULL CHECK (source IN ('literal', 'inherit')),
  value      TEXT NOT NULL,                      -- literal value, or source variable name
  PRIMARY KEY (service_id, name)
) STRICT, WITHOUT ROWID;

CREATE TABLE service_dependencies (
  service_id    TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  depends_on_id TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  PRIMARY KEY (service_id, depends_on_id),
  CHECK (service_id <> depends_on_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX idx_service_dependencies_reverse ON service_dependencies(depends_on_id);

CREATE TABLE profiles (
  id           TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name         TEXT NOT NULL CHECK (length(trim(name)) > 0),
  is_default   INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
  UNIQUE (workspace_id, name)
) STRICT;
CREATE UNIQUE INDEX idx_profiles_one_default ON profiles(workspace_id) WHERE is_default = 1;

CREATE TABLE profile_services (
  profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  service_id TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  PRIMARY KEY (profile_id, service_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX idx_profile_services_service ON profile_services(service_id);

-- Phase 5 ------------------------------------------------------------------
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

-- process_runs exists since Phase 4, for services only. Phase 5 rebuilds it in this form and keeps
-- its rows, because SQLite cannot relax the NOT NULL constraint of service_id.
CREATE TABLE process_runs (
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

-- Phase 6 ------------------------------------------------------------------
CREATE TABLE agent_events (
  id                 INTEGER PRIMARY KEY,
  run_id             TEXT NOT NULL REFERENCES agent_runs(id) ON DELETE CASCADE,
  event_type         TEXT NOT NULL,
  tool_name          TEXT,
  tool_use_id        TEXT,
  parent_tool_use_id TEXT,                       -- set for subagent activity
  file_path          TEXT,                       -- relative to the project when inside it
  is_error           INTEGER NOT NULL DEFAULT 0 CHECK (is_error IN (0, 1)),
  summary            TEXT NOT NULL DEFAULT '',
  created_at         INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_agent_events_run ON agent_events(run_id, id);
CREATE INDEX idx_agent_events_time ON agent_events(created_at DESC);

-- Phase 8 ------------------------------------------------------------------
CREATE TABLE tasks (
  id                TEXT PRIMARY KEY,
  project_id        TEXT NOT NULL REFERENCES projects(id),
  assigned_agent_id TEXT REFERENCES agents(id) ON DELETE SET NULL,
  session_id        TEXT REFERENCES agent_sessions(id) ON DELETE SET NULL,
  title             TEXT NOT NULL CHECK (length(trim(title)) > 0),
  description       TEXT NOT NULL DEFAULT '',
  status            TEXT NOT NULL DEFAULT 'BACKLOG' CHECK (status IN
                      ('BACKLOG', 'READY', 'IN_PROGRESS', 'BLOCKED',
                       'COMPLETED', 'FAILED', 'CANCELLED')),
  priority          INTEGER NOT NULL DEFAULT 2 CHECK (priority BETWEEN 0 AND 3),
  created_at        INTEGER NOT NULL,
  updated_at        INTEGER NOT NULL,
  completed_at      INTEGER
) STRICT;
CREATE INDEX idx_tasks_project_status ON tasks(project_id, status);
CREATE INDEX idx_tasks_agent ON tasks(assigned_agent_id);

CREATE TABLE task_dependencies (
  task_id       TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
  depends_on_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
  PRIMARY KEY (task_id, depends_on_id),
  CHECK (task_id <> depends_on_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX idx_task_dependencies_reverse ON task_dependencies(depends_on_id);
```

Current process and session states are not stored as columns. They live in memory while AgentDesk runs. After a restart they are derived from `process_runs` and the real state of each systemd scope, so a stale "running" value cannot be displayed.

## Migrations

- SQL files in `src-tauri/migrations/`, embedded in the binary and applied in a transaction at startup. The version is tracked in `PRAGMA user_version`.
- A released migration is never edited. Changes are always new migrations.
- Before migrating an existing database, AgentDesk copies it with SQLite's backup API to `agentdesk.db.bak-<version>` and keeps the last three copies.
- If the database is newer than the application, AgentDesk refuses to open it and explains why.
- Tests apply every migration to an empty database and to a populated database at each earlier version.

## Write load and retention

- `process_runs` gets one row per start, and log files keep the latest 5 runs per service.
- Sessions are kept until the user deletes them. This does not delete Claude Code's own record of the conversation.
- Agent events (Phase 6) are inserted in batches, every 100 ms or 100 events, so a busy agent does not cause one disk sync per event.
- Events older than 90 days are deleted at startup by default (configurable). Sessions, runs and tasks are kept.
