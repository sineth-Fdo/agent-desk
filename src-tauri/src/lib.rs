//! AgentDesk's Rust core. See docs/ARCHITECTURE.md.

pub mod application;
pub mod commands;
pub mod domain;
pub mod error;
pub mod infrastructure;
pub mod process;
pub mod state;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::webview::PageLoadEvent;
use tauri::{App, AppHandle, Emitter, Manager, RunEvent, Url, WebviewWindowBuilder, WindowEvent};
use tokio::signal::unix::{SignalKind, signal};
use tracing_appender::non_blocking::WorkerGuard;

use infrastructure::logging;
use state::AppState;

const MAIN_WINDOW: &str = "main";
/// Carries a `ServiceStatus`.
const STATUS_EVENT: &str = "service://status";
/// Sent when AgentDesk waits for services before it closes.
const CLOSING_EVENT: &str = "app://closing";

/// Set once AgentDesk has begun to stop its services in order to close.
#[derive(Default)]
struct Closing(AtomicBool);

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
        .run(|app, event| match event {
            RunEvent::WindowEvent {
                event: WindowEvent::CloseRequested { api, .. },
                ..
            } => {
                // Also without active services, because a start can be on its way.
                api.prevent_close();
                stop_services_and_exit(app);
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
    let listener = Arc::new(move |status: &_| {
        if let Err(error) = handle.emit(STATUS_EVENT, status) {
            tracing::warn!(%error, "could not report a service status");
        }
    });
    app.manage(Closing::default());
    app.manage(AppState::initialize(data_dir, listener));
    tauri::async_runtime::spawn(exit_on_signal(app.handle().clone()));
    if let Ok(supervisor) = app.state::<AppState>().supervisor() {
        let supervisor = supervisor.clone();
        tauri::async_runtime::spawn(async move { supervisor.prepare().await });
    }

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
            if page.event() == PageLoadEvent::Started
                && let Ok(supervisor) = window.state::<AppState>().supervisor()
            {
                supervisor.unfollow_all_logs();
            }
        })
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

fn has_active_services(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    state.supervisor().is_ok_and(|s| s.has_active())
}

/// The window stays open and shows what is still running. Does nothing if it was called before.
fn stop_services_and_exit(app: &AppHandle) {
    if app.state::<Closing>().0.swap(true, Ordering::Relaxed) {
        return;
    }
    if has_active_services(app) {
        let _ = app.emit(CLOSING_EVENT, ());
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let supervisor = app.state::<AppState>().supervisor().cloned();
        if let Ok(supervisor) = supervisor {
            supervisor.shut_down().await;
        }
        app.exit(0);
    });
}

/// Logging out, `kill` and Ctrl+C in a terminal end AgentDesk like closing its window does. A second
/// signal does not wait for the services.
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
                if closing && let Ok(supervisor) = app.state::<AppState>().supervisor() {
                    supervisor.force_shut_down();
                }
                stop_services_and_exit(&app);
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
