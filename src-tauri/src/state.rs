use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::infrastructure::database::{DATABASE_FILE, Database};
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
    supervisor: Supervisor,
}

impl AppState {
    pub fn initialize(data_dir: PathBuf, listener: StatusListener) -> Self {
        let core = Database::open(&data_dir.join(DATABASE_FILE))
            .map(|database| Core {
                supervisor: Supervisor::new(
                    database.clone(),
                    data_dir.join("logs").join("services"),
                    listener,
                ),
                database,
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

    pub fn supervisor(&self) -> Result<&Supervisor, AppError> {
        Ok(&self.core()?.supervisor)
    }

    fn core(&self) -> Result<&Core, AppError> {
        self.core.as_ref().map_err(Clone::clone)
    }
}
