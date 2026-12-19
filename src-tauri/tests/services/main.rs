//! Runs real processes, in real systemd scopes where those are available.

mod failures;
mod lifecycle;
mod sessions;

use std::collections::HashMap;
use std::fs;
use std::future::Future;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agentdesk_lib::agents::claude_code::ClaudeCode;
use agentdesk_lib::agents::sessions::Sessions;
use agentdesk_lib::application::{projects, services, workspaces};
use agentdesk_lib::domain::process::{FailureReason, ServiceState, ServiceStatus};
use agentdesk_lib::domain::service::ServiceDetails;
use agentdesk_lib::domain::workspace::WorkspaceDetails;
use agentdesk_lib::infrastructure::database::{DATABASE_FILE, Database};
use agentdesk_lib::process::containment::Containment;
use agentdesk_lib::process::environment::Environment;
use agentdesk_lib::process::host::Host;
use agentdesk_lib::process::supervisor::{StopRequest, Supervisor};

/// Long enough for a slow machine. Nothing waits this long if it works.
const PATIENCE: Duration = Duration::from_secs(20);

fn block_on<T>(work: impl Future<Output = T>) -> T {
    tauri::async_runtime::block_on(work)
}

/// One AgentDesk session with a project to run services in.
struct Session {
    database: Database,
    supervisor: Supervisor,
    /// Every reported status, in order.
    history: Arc<Mutex<Vec<ServiceStatus>>>,
    project_id: String,
    project: PathBuf,
    directory: Arc<tempfile::TempDir>,
}

impl Session {
    async fn new() -> Self {
        Self::with(Containment::detect().await).await
    }

    async fn with(containment: Containment) -> Self {
        let directory = Arc::new(tempfile::tempdir().unwrap());
        let project = directory.path().canonicalize().unwrap().join("shop");
        fs::create_dir(&project).unwrap();
        let database = Database::open(&directory.path().join("data").join(DATABASE_FILE)).unwrap();
        let path = project.to_str().unwrap().to_owned();
        let project_id = projects::add(&database, path).await.unwrap().id;
        Self::open(directory, database, containment, project_id, project)
    }

    fn open(
        directory: Arc<tempfile::TempDir>,
        database: Database,
        containment: Containment,
        project_id: String,
        project: PathBuf,
    ) -> Self {
        let history = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&history);
        let supervisor = Supervisor::new(
            database.clone(),
            Arc::new(Host::with(containment, Environment::inherited(None))),
            directory.path().join("data/logs"),
            Arc::new(move |status: &ServiceStatus| recorded.lock().unwrap().push(status.clone())),
        );
        Self {
            database,
            supervisor,
            history,
            project_id,
            project,
            directory,
        }
    }

    /// What a new start of AgentDesk with the same data finds.
    async fn next(&self) -> Self {
        Self::open(
            Arc::clone(&self.directory),
            self.database.clone(),
            Containment::detect().await,
            self.project_id.clone(),
            self.project.clone(),
        )
    }

    /// Without any agent.
    fn sessions(&self) -> Sessions {
        Sessions::new(
            self.database.clone(),
            Arc::new(Host::with(
                Containment::Marker,
                Environment::inherited(None),
            )),
            Arc::new(ClaudeCode),
            "/agentdesk".into(),
            self.directory.path().join("run"),
            Arc::new(|_: &_| ()),
        )
    }

    async fn add(&self, details: ServiceDetails) -> String {
        let project_id = self.project_id.clone();
        services::create(&self.database, project_id, details)
            .await
            .unwrap()
    }

    async fn start(&self, id: &str) {
        services::start(&self.database, &self.supervisor, id.to_owned())
            .await
            .unwrap();
    }

    async fn stop(&self, id: &str) {
        self.supervisor.stop(id, StopRequest::Graceful).await;
    }

    async fn status(&self, id: &str) -> ServiceStatus {
        let statuses = self.supervisor.statuses().await;
        let found = statuses.into_iter().find(|status| status.service_id == id);
        found.unwrap_or_else(|| ServiceStatus::new(id, ServiceState::Stopped))
    }

    async fn state(&self, id: &str) -> ServiceState {
        self.status(id).await.state
    }

    async fn wait_for(&self, id: &str, state: ServiceState) -> ServiceStatus {
        eventually(&format!("{id} becomes {state:?}"), async || {
            let status = self.status(id).await;
            (status.state == state).then_some(status)
        })
        .await
    }

    async fn failure(&self, id: &str) -> (FailureReason, String) {
        let status = self.wait_for(id, ServiceState::Failed).await;
        let failure = status.failure.unwrap();
        (failure.reason, failure.message)
    }

    async fn log(&self, id: &str) -> Vec<String> {
        let (database, supervisor) = (&self.database, &self.supervisor);
        services::search_log(database, supervisor, id.to_owned(), String::new())
            .await
            .unwrap()
            .lines
    }

    /// The runs that wrote a log, which are those that got as far as starting a process.
    fn run_ids(&self, id: &str) -> Vec<String> {
        let logs = self.directory.path().join("data/logs").join(id);
        fs::read_dir(logs)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().path())
            .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
            .collect()
    }

    async fn workspace(&self) -> String {
        let details = WorkspaceDetails {
            name: "Shop".into(),
            description: String::new(),
            project_ids: vec![self.project_id.clone()],
        };
        workspaces::create(&self.database, details).await.unwrap()
    }

    /// The states a service went through, without repetitions.
    fn states(&self, id: &str) -> Vec<ServiceState> {
        let history = self.history.lock().unwrap();
        let own = history.iter().filter(|status| status.service_id == id);
        let mut states: Vec<_> = own.map(|status| status.state).collect();
        states.dedup();
        states
    }
}

async fn eventually<T>(what: &str, mut check: impl AsyncFnMut() -> Option<T>) -> T {
    let attempts = async {
        loop {
            if let Some(result) = check().await {
                return result;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(PATIENCE, attempts)
        .await
        .unwrap_or_else(|_| panic!("did not happen in time: {what}"))
}

/// A service that runs the fixture with these options.
fn fixture(name: &str, options: &str) -> ServiceDetails {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/service.py");
    command(name, &format!("python3 '{script}' {options}"))
}

fn command(name: &str, command: &str) -> ServiceDetails {
    ServiceDetails {
        name: name.into(),
        command: command.into(),
        working_subdir: String::new(),
        env_file: None,
        env: Vec::new(),
        expected_port: None,
        startup_timeout_ms: 20_000,
        stop_timeout_ms: 1_000,
        depends_on: Vec::new(),
    }
}

/// A fixture that listens on a free port, and counts as ready when it does.
fn server(name: &str, options: &str) -> (ServiceDetails, u16) {
    let port = free_port();
    let mut details = fixture(name, &format!("--port {port} {options}"));
    details.expected_port = Some(port);
    (details, port)
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn is_running(pid: &str) -> bool {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    !status.is_empty() && !status.contains("State:\tZ")
}

/// Processes whose environment or command line mentions the session's project.
fn processes_of(session: &Session) -> HashMap<String, String> {
    let project = session.project.to_str().unwrap().as_bytes().to_vec();
    let mut found = HashMap::new();
    for entry in fs::read_dir("/proc").unwrap().flatten() {
        let pid = entry.file_name().to_string_lossy().into_owned();
        let directory = fs::read_link(entry.path().join("cwd")).unwrap_or_default();
        if directory.starts_with(std::str::from_utf8(&project).unwrap()) {
            let command = fs::read_to_string(entry.path().join("cmdline")).unwrap_or_default();
            found.insert(pid, command.replace('\0', " "));
        }
    }
    found
}
