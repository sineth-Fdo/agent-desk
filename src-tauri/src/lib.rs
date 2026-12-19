//! AgentDesk's Rust core. See docs/ARCHITECTURE.md.

pub mod agents;
pub mod application;
pub mod commands;
pub mod domain;
pub mod error;
pub mod infrastructure;
pub mod process;
pub mod state;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::webview::PageLoadEvent;
use tauri::{App, AppHandle, Emitter, Manager, RunEvent, Url, WebviewWindowBuilder, WindowEvent};
use tokio::signal::unix::{SignalKind, signal};
use tracing_appender::non_blocking::WorkerGuard;

use infrastructure::logging;
use state::{AppState, Paths};

const MAIN_WINDOW: &str = "main";
/// Carries a `ServiceStatus`.
const STATUS_EVENT: &str = "service://status";
/// Carries a `SessionStatus`.
const SESSION_EVENT: &str = "session://status";
/// Sent when AgentDesk waits for services or agents before it closes.
const CLOSING_EVENT: &str = "app://closing";

/// Set once AgentDesk has begun to stop its processes in order to close.
#[derive(Default)]
struct Closing(AtomicBool);

/// Dropped on shutdown, which writes the last log lines to the file.
struct LogGuard(Mutex<Option<WorkerGuard>>);

/// Starts the application, or does a small job for it if an agent runs the program.
pub fn run() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    if arguments
        .next()
        .is_some_and(|first| first == agents::bridge::ARGUMENT)
    {
        return agents::bridge::run(arguments);
    }
    run_application();
    ExitCode::SUCCESS
}

fn run_application() {
    // The single-instance plugin has to be registered first.
    let builder = tauri::Builder::default().plugin(tauri_plugin_single_instance::init(
        |app, _arguments, _directory| focus_main_window(app),
    ));
    let builder = builder.plugin(tauri_plugin_dialog::init());
    commands::register(builder)
        .setup(|app| Ok(setup(app)?))
        .build(tauri::generate_context!())
        .expect("failed to start AgentDesk")
        .run(|app, event| match event {
            RunEvent::WindowEvent {
                event: WindowEvent::CloseRequested { api, .. },
                ..
            } => {
                // Also if nothing is active, because a start can be on its way.
                api.prevent_close();
                stop_and_exit(app);
            }
            RunEvent::Exit => shut_down(app),
            _ => {}
        });
}

fn setup(app: &mut App) -> tauri::Result<()> {
    let data_dir = app.path().app_data_dir()?;
    app.manage(LogGuard(Mutex::new(logging::initialize(
        &data_dir.join("logs"),
    ))));
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "starting");
    let handle = app.handle().clone();
    let services = Arc::new(move |status: &_| {
        if let Err(error) = handle.emit(STATUS_EVENT, status) {
            tracing::warn!(%error, "could not report a service status");
        }
    });
    let handle = app.handle().clone();
    let agents = Arc::new(move |status: &_| {
        if let Err(error) = handle.emit(SESSION_EVENT, status) {
            tracing::warn!(%error, "could not report a session status");
        }
    });
    let paths = Paths {
        runtime_dir: runtime_dir(&data_dir),
        program: std::env::current_exe()?,
        data_dir,
    };
    app.manage(Closing::default());
    app.manage(AppState::initialize(paths, services, agents));
    tauri::async_runtime::spawn(exit_on_signal(app.handle().clone()));
    let handle = app.handle().clone();
    tauri::async_runtime::spawn(async move { handle.state::<AppState>().prepare().await });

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
        .on_page_load(|window, page| {
            // Reloading the page ends its viewers without telling Rust.
            if page.event() == PageLoadEvent::Started {
                window.state::<AppState>().end_viewers();
            }
        })
        .build()?;
    Ok(())
}

/// For files that are only of use while AgentDesk runs. The system deletes them at logout.
fn runtime_dir(data_dir: &Path) -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|directory| directory.is_absolute())
        .map_or_else(
            || data_dir.join("run"),
            |directory| directory.join("agentdesk"),
        )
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

/// The window stays open and shows what is still running. Does nothing if it was called before.
fn stop_and_exit(app: &AppHandle) {
    if app.state::<Closing>().0.swap(true, Ordering::Relaxed) {
        return;
    }
    if app.state::<AppState>().has_active() {
        let _ = app.emit(CLOSING_EVENT, ());
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        app.state::<AppState>().shut_down().await;
        app.exit(0);
    });
}

/// Logging out, `kill` and Ctrl+C in a terminal end AgentDesk like closing its window does. A second
/// signal does not wait for anything.
async fn exit_on_signal(app: AppHandle) {
    let signals = [
        SignalKind::terminate(),
        SignalKind::interrupt(),
        SignalKind::hangup(),
    ];
    let mut tasks = tokio::task::JoinSet::new();
    for kind in signals {
        let app = app.clone();
        tasks.spawn(async move {
            let Ok(mut signal) = signal(kind) else {
                tracing::warn!(?kind, "could not listen for a signal");
                return;
            };
            while signal.recv().await.is_some() {
                let closing = app.state::<Closing>().0.load(Ordering::Relaxed);
                if closing {
                    app.state::<AppState>().force_shut_down();
                }
                stop_and_exit(&app);
            }
        });
    }
    tasks.join_all().await;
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
