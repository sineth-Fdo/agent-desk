use serde::de::DeserializeOwned;

use crate::domain::settings::AppSettings;
use crate::infrastructure::database::{Database, DatabaseError, settings as store};

const THEME: &str = "theme";

pub async fn load(database: &Database) -> Result<AppSettings, DatabaseError> {
    database
        .call(|connection| {
            Ok(AppSettings {
                theme: parse_or_default(THEME, store::get(connection, THEME)?),
            })
        })
        .await
}

pub async fn save(database: &Database, settings: AppSettings) -> Result<(), DatabaseError> {
    database
        .call(move |connection| store::set(connection, THEME, &settings.theme))
        .await
}

/// One unreadable setting must not keep the application from starting.
fn parse_or_default<T: DeserializeOwned + Default>(key: &str, stored: Option<String>) -> T {
    let Some(json) = stored else {
        return T::default();
    };
    serde_json::from_str(&json).unwrap_or_else(|error| {
        tracing::warn!(key, %error, "ignoring an unreadable setting");
        T::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::settings::Theme;

    fn database() -> (tempfile::TempDir, Database) {
        let directory = tempfile::tempdir().unwrap();
        let database = Database::open(&directory.path().join("test.db")).unwrap();
        (directory, database)
    }

    #[test]
    fn defaults_to_the_dark_theme() {
        let (_directory, database) = database();
        let settings = tauri::async_runtime::block_on(load(&database)).unwrap();
        assert_eq!(settings.theme, Theme::Dark);
    }

    #[test]
    fn settings_survive_reopening_the_database() {
        let (directory, database) = database();
        let light = AppSettings {
            theme: Theme::Light,
        };
        tauri::async_runtime::block_on(save(&database, light.clone())).unwrap();
        drop(database);

        let reopened = Database::open(&directory.path().join("test.db")).unwrap();
        assert_eq!(
            tauri::async_runtime::block_on(load(&reopened)).unwrap(),
            light
        );
    }

    #[test]
    fn an_unknown_stored_value_falls_back_to_the_default() {
        let (_directory, database) = database();
        tauri::async_runtime::block_on(
            database.call(|connection| store::set(connection, THEME, &"sepia")),
        )
        .unwrap();
        let settings = tauri::async_runtime::block_on(load(&database)).unwrap();
        assert_eq!(settings, AppSettings::default());
    }
}
