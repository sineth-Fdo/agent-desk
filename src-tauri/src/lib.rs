//! AgentDesk's Rust core. See docs/ARCHITECTURE.md.

pub mod application;
pub mod commands;
pub mod domain;
pub mod error;
pub mod infrastructure;
pub mod state;

use std::sync::Mutex;

use tauri::{App, AppHandle, Manager, RunEvent, Url, WebviewWindowBuilder};
use tracing_appender::non_blocking::WorkerGuard;

use infrastructure::logging;
use state::AppState;

const MAIN_WINDOW: &str = "main";

/// Dropped on shutdown, which writes the last log lines to the file.
struct LogGuard(Mutex<Option<WorkerGuard>>);

pub fn run() {
    // The single-instance plugin has to be registered first.
    let builder = tauri::Builder::default().plugin(tauri_plugin_single_instance::init(
        |app, _arguments, _directory| focus_main_window(app),
    ));
    let builder = builder.plugin(tauri_plugin_dialog::init());
    commands::register(builder)
        .setup(|app| Ok(setup(app)?))
        .build(tauri::generate_context!())
        .expect("failed to start AgentDesk")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                shut_down(app);
            }
        });
}

fn setup(app: &mut App) -> tauri::Result<()> {
    let data_dir = app.path().app_data_dir()?;
    app.manage(LogGuard(Mutex::new(logging::initialize(
        &data_dir.join("logs"),
    ))));
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "starting");
    app.manage(AppState::initialize(data_dir));

    // The window is created last, so the frontend cannot call a command before its state exists.
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN_WINDOW)
        .cloned()
        .ok_or(tauri::Error::WindowNotFound)?;
    let dev_url = app.config().build.dev_url.clone();
    WebviewWindowBuilder::from_config(app.handle(), &config)?
        .on_navigation(move |url| is_local_url(url, dev_url.as_ref()))
        .build()?;
    Ok(())
}

/// The window may only show AgentDesk's own pages, even if a link in displayed text is clicked.
fn is_local_url(url: &Url, dev_url: Option<&Url>) -> bool {
    let bundled = url.scheme() == "tauri" && url.host_str() == Some("localhost");
    let dev_server =
        tauri::is_dev() && dev_url.is_some_and(|dev_url| dev_url.origin() == url.origin());
    bundled || dev_server
}

fn focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn shut_down(app: &AppHandle) {
    if let Ok(database) = app.state::<AppState>().database()
        && let Err(error) = database.checkpoint()
    {
        tracing::warn!(%error, "could not checkpoint the database");
    }
    tracing::info!("stopped");
    // Tauri ends the process without dropping managed state.
    if let Ok(mut guard) = app.state::<LogGuard>().0.lock() {
        drop(guard.take());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_pages_can_be_opened() {
        let allowed = |url: &str| is_local_url(&Url::parse(url).unwrap(), None);
        assert!(allowed("tauri://localhost/index.html"));
        assert!(!allowed("https://example.com/"));
        assert!(!allowed("https://localhost/"));
        assert!(!allowed("tauri://example.com/"));
        assert!(!allowed("file:///etc/passwd"));
        assert!(!allowed("data:text/html,hello"));
    }
}
