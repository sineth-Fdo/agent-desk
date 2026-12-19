//! The SQLite connection, migrations and backups.

pub mod agents;
pub mod process_runs;
pub mod profiles;
pub mod projects;
pub mod services;
pub mod sessions;
pub mod settings;
pub mod workspaces;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};
use serde::Serialize;
use ts_rs::TS;

use super::files::{create_private_dir, create_private_file};

pub const DATABASE_FILE: &str = "agentdesk.db";
const BACKUPS_KEPT: usize = 3;

/// Applied in order. Never edit or reorder an entry that has been released.
const MIGRATIONS: &[&str] = &[
    include_str!("../../../migrations/0001_settings.sql"),
    include_str!("../../../migrations/0002_projects.sql"),
    include_str!("../../../migrations/0003_workspaces.sql"),
    include_str!("../../../migrations/0004_services.sql"),
    include_str!("../../../migrations/0005_agents.sql"),
];

#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    #[error("{path}: {source}", path = path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{path}: {source}", path = path.display())]
    Open {
        path: PathBuf,
        source: rusqlite::Error,
    },
    #[error("database version {found} is newer than the supported version {supported}")]
    TooNew { found: usize, supported: usize },
    #[error("migration failed: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("the database task did not finish")]
    TaskFailed,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DatabaseInfo {
    pub path: String,
    pub schema_version: u32,
    pub sqlite_version: String,
}

/// One connection, used from blocking tasks so that queries never block the UI.
#[derive(Clone)]
pub struct Database {
    path: PathBuf,
    connection: Arc<Mutex<Connection>>,
}

impl Database {
    /// Opens the database, creating it or migrating it to the current version as needed.
    pub fn open(path: &Path) -> Result<Self, DatabaseError> {
        Self::open_with(path, MIGRATIONS)
    }

    fn open_with(path: &Path, migrations: &[&str]) -> Result<Self, DatabaseError> {
        // A failure here needs other handling than a failed query later on: retrying cannot help,
        // and the user needs to know which file is affected.
        Self::connect(path, migrations).map_err(|error| match error {
            DatabaseError::Sqlite(source) => DatabaseError::Open {
                path: path.to_owned(),
                source,
            },
            other => other,
        })
    }

    fn connect(path: &Path, migrations: &[&str]) -> Result<Self, DatabaseError> {
        let io_error = |source| DatabaseError::Io {
            path: path.to_owned(),
            source,
        };
        if let Some(directory) = path.parent() {
            create_private_dir(directory).map_err(io_error)?;
        }
        // SQLite gives its -wal and -shm files the permissions of the main file.
        create_private_file(path).map_err(io_error)?;

        let mut connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(5))?;

        // Checked before anything is written, so a newer database is left untouched.
        let found = schema_version(&connection)? as usize;
        let supported = migrations.len();
        if found > supported {
            return Err(DatabaseError::TooNew { found, supported });
        }

        connection.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.pragma_update(None, "foreign_keys", true)?;

        if found < supported {
            if found > 0 {
                back_up(&connection, path, found)?;
            }
            Migrations::new(migrations.iter().copied().map(M::up).collect())
                .to_latest(&mut connection)?;
            tracing::info!(from = found, to = supported, "database migrated");
        }

        Ok(Self {
            path: path.to_owned(),
            connection: Arc::new(Mutex::new(connection)),
        })
    }

    /// Runs `operation` on a blocking thread.
    pub async fn call<T, F>(&self, operation: F) -> Result<T, DatabaseError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, DatabaseError> + Send + 'static,
    {
        let connection = Arc::clone(&self.connection);
        tauri::async_runtime::spawn_blocking(move || {
            // A panic in an earlier operation rolled its transaction back, so the connection
            // itself is still usable.
            let mut connection = connection.lock().unwrap_or_else(PoisonError::into_inner);
            operation(&mut connection)
        })
        .await
        .unwrap_or(Err(DatabaseError::TaskFailed))
        .inspect_err(|error| tracing::error!(%error, "database operation failed"))
    }

    pub async fn info(&self) -> Result<DatabaseInfo, DatabaseError> {
        let path = self.path.display().to_string();
        self.call(move |connection| {
            Ok(DatabaseInfo {
                path,
                schema_version: schema_version(connection)?,
                sqlite_version: rusqlite::version().to_owned(),
            })
        })
        .await
    }

    /// Moves everything from the write-ahead log into the main file. Called on exit.
    pub fn checkpoint(&self) -> Result<(), DatabaseError> {
        let connection = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }
}

/// The current time as stored in the database: Unix milliseconds, UTC.
pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

fn schema_version(connection: &Connection) -> Result<u32, DatabaseError> {
    Ok(connection.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

fn back_up(connection: &Connection, path: &Path, version: usize) -> Result<(), DatabaseError> {
    let target = backup_path(path, version);
    create_private_file(&target).map_err(|source| DatabaseError::Io {
        path: target.clone(),
        source,
    })?;
    connection.backup("main", &target, None::<fn(rusqlite::backup::Progress)>)?;
    tracing::info!(backup = %target.display(), "database backed up before migration");

    for old in (1..version).rev().skip(BACKUPS_KEPT - 1) {
        // A leftover backup is harmless, so failing to delete one is not an error.
        let _ = fs::remove_file(backup_path(path, old));
    }
    Ok(())
}

fn backup_path(path: &Path, version: usize) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".bak-{version}"));
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    const V1: &str = "CREATE TABLE a (x INTEGER) STRICT;";
    const V2: &str = "CREATE TABLE b (y INTEGER) STRICT;";

    fn temp_database() -> (tempfile::TempDir, PathBuf) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("data").join(DATABASE_FILE);
        (directory, path)
    }

    fn with_connection<T>(database: &Database, query: impl FnOnce(&Connection) -> T) -> T {
        query(&database.connection.lock().unwrap())
    }

    #[test]
    fn creates_and_migrates_a_new_database() {
        let (_directory, path) = temp_database();
        let database = Database::open(&path).unwrap();
        with_connection(&database, |connection| {
            assert_eq!(
                schema_version(connection).unwrap() as usize,
                MIGRATIONS.len()
            );
            let journal: String = connection
                .pragma_query_value(None, "journal_mode", |row| row.get(0))
                .unwrap();
            assert_eq!(journal, "wal");
            let foreign_keys: bool = connection
                .pragma_query_value(None, "foreign_keys", |row| row.get(0))
                .unwrap();
            assert!(foreign_keys);
        });
        assert!(!backup_path(&path, 0).exists());
    }

    #[test]
    fn every_released_version_can_be_upgraded_with_its_data() {
        for version in 1..MIGRATIONS.len() {
            let (_directory, path) = temp_database();
            let old = Database::open_with(&path, &MIGRATIONS[..version]).unwrap();
            with_connection(&old, |c| settings::set(c, "theme", &"light").unwrap());
            drop(old);

            let new = Database::open(&path).unwrap();
            with_connection(&new, |connection| {
                let theme = settings::get(connection, "theme").unwrap();
                assert_eq!(
                    theme.as_deref(),
                    Some("\"light\""),
                    "from version {version}"
                );
                assert_eq!(
                    schema_version(connection).unwrap() as usize,
                    MIGRATIONS.len()
                );
            });
        }
    }

    #[test]
    fn rebuilding_the_process_table_keeps_its_rows() {
        let (_directory, path) = temp_database();
        let old = Database::open_with(&path, &MIGRATIONS[..4]).unwrap();
        with_connection(&old, |connection| {
            connection
                .execute_batch(
                    "INSERT INTO projects VALUES ('p', 'Shop', '/shop', NULL, 1, 1);
                     INSERT INTO services (id, project_id, name, command, created_at, updated_at)
                       VALUES ('s', 'p', 'API', 'run', 1, 1);
                     INSERT INTO process_runs (id, service_id, boot_id, started_at, ended_at, exit_code)
                       VALUES ('done', 's', 'boot', 1, 2, 3);
                     INSERT INTO process_runs (id, service_id, boot_id, started_at)
                       VALUES ('open', 's', 'boot', 4);",
                )
                .unwrap();
        });
        drop(old);

        let new = Database::open(&path).unwrap();
        with_connection(&new, |connection| {
            let open = process_runs::list_open(connection).unwrap();
            let [run] = &open[..] else {
                panic!("{open:?}");
            };
            assert_eq!(
                (&*run.id, &*run.service_id, &*run.boot_id),
                ("open", "s", "boot")
            );
            let exit_code: i64 = connection
                .query_row(
                    "SELECT exit_code FROM process_runs WHERE id = 'done'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(exit_code, 3);
            // Each process belongs to a service or to an agent.
            let orphan = "INSERT INTO process_runs (id, boot_id, started_at) VALUES ('x', 'b', 1)";
            assert!(connection.execute(orphan, []).is_err());
            assert!(sessions::list_open(connection).unwrap().is_empty());
        });
    }

    #[test]
    fn upgrading_keeps_the_data_and_writes_a_backup() {
        let (_directory, path) = temp_database();
        let old = Database::open_with(&path, &[V1]).unwrap();
        with_connection(&old, |c| c.execute("INSERT INTO a VALUES (7)", []).unwrap());
        drop(old);

        let new = Database::open_with(&path, &[V1, V2]).unwrap();
        with_connection(&new, |connection| {
            assert_eq!(schema_version(connection).unwrap(), 2);
            let kept: i64 = connection
                .query_row("SELECT x FROM a", [], |row| row.get(0))
                .unwrap();
            assert_eq!(kept, 7);
        });

        let backup_file = fs::metadata(backup_path(&path, 1)).unwrap();
        assert_eq!(backup_file.permissions().mode() & 0o777, 0o600);
        let backup = Connection::open(backup_path(&path, 1)).unwrap();
        assert_eq!(schema_version(&backup).unwrap(), 1);
        let backed_up: i64 = backup
            .query_row("SELECT x FROM a", [], |row| row.get(0))
            .unwrap();
        assert_eq!(backed_up, 7);
    }

    #[test]
    fn a_failed_migration_changes_nothing() {
        let (_directory, path) = temp_database();
        drop(Database::open_with(&path, &[V1]).unwrap());

        let broken = "CREATE TABLE b (y INTEGER) STRICT; CREATE TABLE a (x INTEGER) STRICT;";
        let result = Database::open_with(&path, &[V1, broken]);
        assert!(matches!(result, Err(DatabaseError::Migration(_))));

        let database = Database::open_with(&path, &[V1]).unwrap();
        let tables: i64 = with_connection(&database, |connection| {
            connection
                .query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))
                .unwrap()
        });
        assert_eq!(tables, 1);
    }

    #[test]
    fn refuses_a_database_from_a_newer_version() {
        let (_directory, path) = temp_database();
        drop(Database::open_with(&path, &[V1, V2]).unwrap());
        let result = Database::open_with(&path, &[V1]);
        assert!(matches!(
            result,
            Err(DatabaseError::TooNew {
                found: 2,
                supported: 1
            })
        ));
    }

    #[test]
    fn keeps_only_the_latest_backups() {
        let (_directory, path) = temp_database();
        let all = [
            "CREATE TABLE t1 (x);",
            "CREATE TABLE t2 (x);",
            "CREATE TABLE t3 (x);",
            "CREATE TABLE t4 (x);",
            "CREATE TABLE t5 (x);",
        ];
        for count in 1..=all.len() {
            drop(Database::open_with(&path, &all[..count]).unwrap());
        }
        let kept: Vec<_> = (1..=5)
            .filter(|version| backup_path(&path, *version).exists())
            .collect();
        assert_eq!(kept, [2, 3, 4]);
    }

    #[test]
    fn files_are_private_to_the_user() {
        let (_directory, path) = temp_database();
        let _database = Database::open(&path).unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(mode(&path), 0o600);
    }

    #[test]
    fn a_corrupt_file_is_reported_and_left_alone() {
        let (_directory, path) = temp_database();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let garbage = vec![b'x'; 8192];
        fs::write(&path, &garbage).unwrap();

        let error = Database::open(&path).err().unwrap();
        assert!(matches!(error, DatabaseError::Open { .. }), "{error:?}");
        assert!(error.to_string().contains(DATABASE_FILE));
        assert_eq!(fs::read(&path).unwrap(), garbage);
    }

    #[test]
    fn the_database_still_works_after_an_operation_panics() {
        let (_directory, path) = temp_database();
        let database = Database::open(&path).unwrap();
        let result: Result<(), _> =
            tauri::async_runtime::block_on(database.call(|_| panic!("expected by this test")));
        assert!(matches!(result, Err(DatabaseError::TaskFailed)));
        assert!(tauri::async_runtime::block_on(database.info()).is_ok());
    }

    #[test]
    fn an_unusable_location_is_reported() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("not-a-directory");
        fs::write(&file, "").unwrap();
        let result = Database::open(&file.join(DATABASE_FILE));
        assert!(matches!(result, Err(DatabaseError::Io { .. })));
    }
}
