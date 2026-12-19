use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::infrastructure::database::{DATABASE_FILE, Database};

/// State shared by all commands.
///
/// A database that cannot be opened does not stop the application: the window still opens, and
/// every command that needs the database returns the reason.
pub struct AppState {
    data_dir: PathBuf,
    database: Result<Database, AppError>,
}

impl AppState {
    pub fn initialize(data_dir: PathBuf) -> Self {
        let database = Database::open(&data_dir.join(DATABASE_FILE)).map_err(|error| {
            tracing::error!(%error, "could not open the database");
            AppError::from(error)
        });
        Self { data_dir, database }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn database(&self) -> Result<&Database, AppError> {
        self.database.as_ref().map_err(Clone::clone)
    }
}
