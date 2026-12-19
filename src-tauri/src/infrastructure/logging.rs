use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, fmt};

use super::files::create_private_dir;

const DAYS_KEPT: usize = 7;

/// Logs to stderr and, if possible, to a daily file. `AGENTDESK_LOG` overrides the level.
///
/// Keep the returned guard alive: dropping it writes the remaining lines to the file.
pub fn initialize(log_dir: &Path) -> Option<WorkerGuard> {
    let (file_writer, guard, file_error) = match open_log_file(log_dir) {
        Ok(appender) => {
            let (writer, guard) = tracing_appender::non_blocking(appender);
            (Some(writer), Some(guard), None)
        }
        Err(error) => (None, None, Some(error)),
    };

    let filter = EnvFilter::try_from_env("AGENTDESK_LOG")
        .unwrap_or_else(|_| EnvFilter::new("warn,agentdesk_lib=info"));
    tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_writer(std::io::stderr))
        .with(file_writer.map(|writer| fmt::layer().with_ansi(false).with_writer(writer)))
        .init();

    if let Some(error) = file_error {
        tracing::warn!(error, "logging to stderr only");
    }
    guard
}

fn open_log_file(log_dir: &Path) -> Result<RollingFileAppender, String> {
    create_private_dir(log_dir).map_err(|error| error.to_string())?;
    RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("agentdesk")
        .filename_suffix("log")
        .max_log_files(DAYS_KEPT)
        .build(log_dir)
        .map_err(|error| error.to_string())
}
