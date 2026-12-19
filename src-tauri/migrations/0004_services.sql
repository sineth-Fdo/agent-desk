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

CREATE TABLE process_runs (
  id             TEXT PRIMARY KEY,               -- also names the systemd scope
  service_id     TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  boot_id        TEXT NOT NULL,
  started_at     INTEGER NOT NULL,
  ended_at       INTEGER,
  exit_code      INTEGER,
  exit_signal    INTEGER,
  failure_reason TEXT,
  forced_kill    INTEGER NOT NULL DEFAULT 0 CHECK (forced_kill IN (0, 1))
) STRICT;
CREATE INDEX idx_process_runs_service ON process_runs(service_id, started_at DESC);
CREATE INDEX idx_process_runs_open ON process_runs(id) WHERE ended_at IS NULL;
