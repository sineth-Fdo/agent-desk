use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::agents::claude_code::ClaudeCode;
use crate::agents::sessions::{SessionListener, Sessions};
use crate::error::AppError;
use crate::infrastructure::database::{DATABASE_FILE, Database};
use crate::process::host::Host;
use crate::process::supervisor::{StatusListener, Supervisor};

/// State shared by all commands.
///
/// A database that cannot be opened does not stop the application: the window still opens, and
/// every command that needs the database returns the reason.
pub struct AppState {
    data_dir: PathBuf,
    core: Result<Core, AppError>,
}

struct Core {
    database: Database,
    host: Arc<Host>,
    supervisor: Supervisor,
    sessions: Sessions,
}

/// Where AgentDesk finds and keeps things.
pub struct Paths {
    pub data_dir: PathBuf,
    /// For the socket that agents use to ask for permission. Private to the user.
    pub runtime_dir: PathBuf,
    /// AgentDesk's own program, which agents run to ask for permission.
    pub program: PathBuf,
}

impl AppState {
    pub fn initialize(paths: Paths, services: StatusListener, agents: SessionListener) -> Self {
        let data_dir = paths.data_dir;
        let core = Database::open(&data_dir.join(DATABASE_FILE))
            .map(|database| {
                let host = Arc::new(Host::default());
                Core {
                    supervisor: Supervisor::new(
                        database.clone(),
                        Arc::clone(&host),
                        data_dir.join("logs").join("services"),
                        services,
                    ),
                    sessions: Sessions::new(
                        database.clone(),
                        Arc::clone(&host),
                        Arc::new(ClaudeCode),
                        paths.program,
                        paths.runtime_dir,
                        agents,
                    ),
                    host,
                    database,
                }
            })
            .map_err(|error| {
                tracing::error!(%error, "could not open the database");
                AppError::from(error)
            });
        Self { data_dir, core }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn database(&self) -> Result<&Database, AppError> {
        Ok(&self.core()?.database)
    }

    pub fn host(&self) -> Result<&Host, AppError> {
        Ok(&self.core()?.host)
    }

    pub fn supervisor(&self) -> Result<&Supervisor, AppError> {
        Ok(&self.core()?.supervisor)
    }

    pub fn sessions(&self) -> Result<&Sessions, AppError> {
        Ok(&self.core()?.sessions)
    }

    /// Does slow preparations early, so that the first start does not have to wait for them.
    pub async fn prepare(&self) {
        if let Ok(core) = self.core() {
            tokio::join!(core.supervisor.prepare(), core.sessions.ready());
        }
    }

    /// Whether processes are running that end with AgentDesk.
    pub fn has_active(&self) -> bool {
        self.core()
            .is_ok_and(|core| core.supervisor.has_active() || core.sessions.has_active())
    }

    /// Stops all processes and refuses new ones.
    pub async fn shut_down(&self) {
        if let Ok(core) = self.core() {
            tokio::join!(core.supervisor.shut_down(), core.sessions.shut_down());
        }
    }

    /// Kills everything that `shut_down` is still waiting for.
    pub fn force_shut_down(&self) {
        if let Ok(core) = self.core() {
            core.supervisor.force_shut_down();
            core.sessions.force_shut_down();
        }
    }

    /// The page that showed output is gone.
    pub fn end_viewers(&self) {
        if let Ok(core) = self.core() {
            core.supervisor.unfollow_all_logs();
            core.sessions.unfollow_all();
        }
    }

    fn core(&self) -> Result<&Core, AppError> {
        self.core.as_ref().map_err(Clone::clone)
    }
}
