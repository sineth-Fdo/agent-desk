//! Runs agents with a program that stands in for Claude Code, so no account is needed. The processes,
//! the approval bridge and the database are the real ones.

mod output;
mod runs;

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agentdesk_lib::agents::claude_code::ClaudeCode;
use agentdesk_lib::agents::sessions::Sessions;
use agentdesk_lib::application::{agents, projects, sessions};
use agentdesk_lib::domain::agent::{AgentDetails, PermissionMode};
use agentdesk_lib::domain::session::{AgentRun, RunOutcome, SessionState, SessionStatus};
use agentdesk_lib::infrastructure::database::{DATABASE_FILE, Database};
use agentdesk_lib::process::containment::Containment;
use agentdesk_lib::process::environment::Environment;
use agentdesk_lib::process::host::Host;
use agentdesk_lib::process::managed::StopRequest;

/// Long enough for a slow machine. Nothing waits this long if it works.
const PATIENCE: Duration = Duration::from_secs(20);

fn block_on<T>(work: impl Future<Output = T>) -> T {
    tauri::async_runtime::block_on(work)
}

/// AgentDesk with one agent and one project.
struct Desk {
    database: Database,
    sessions: Sessions,
    /// Every reported status, in order.
    history: Arc<Mutex<Vec<SessionStatus>>>,
    agent_id: String,
    project_id: String,
    project: PathBuf,
    directory: Arc<tempfile::TempDir>,
}

impl Desk {
    async fn new() -> Self {
        let directory = Arc::new(tempfile::tempdir().unwrap());
        let root = directory.path().canonicalize().unwrap();
        let project = root.join("shop");
        for name in ["shop", "bin", "claude-home"] {
            fs::create_dir(root.join(name)).unwrap();
        }
        let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/claude.py");
        symlink(fixture, root.join("bin/claude")).unwrap();
        let database = Database::open(&root.join("data").join(DATABASE_FILE)).unwrap();
        let path = project.to_str().unwrap().to_owned();
        let project_id = projects::add(&database, path).await.unwrap().id;
        let agent_id = agents::create(&database, details("Backend Developer"))
            .await
            .unwrap();
        Self::open(directory, database, agent_id, project_id, project).await
    }

    async fn open(
        directory: Arc<tempfile::TempDir>,
        database: Database,
        agent_id: String,
        project_id: String,
        project: PathBuf,
    ) -> Self {
        let root = directory.path().canonicalize().unwrap();
        let mut environment = Environment::inherited(None);
        let own = environment.variables.get(std::ffi::OsStr::new("PATH"));
        let mut path = root.join("bin").into_os_string();
        path.push(":");
        path.push(own.unwrap());
        environment.variables.insert("PATH".into(), path);
        let home = root.join("claude-home").into_os_string();
        environment
            .variables
            .insert("FAKE_CLAUDE_HOME".into(), home);
        environment
            .variables
            .insert("CLAUDECODE".into(), "1".into());

        let history = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&history);
        let sessions = Sessions::new(
            database.clone(),
            Arc::new(Host::with(Containment::detect().await, environment)),
            Arc::new(ClaudeCode),
            env!("CARGO_BIN_EXE_agentdesk").into(),
            root.join("run"),
            Arc::new(move |status: &SessionStatus| recorded.lock().unwrap().push(status.clone())),
        );
        Self {
            database,
            sessions,
            history,
            agent_id,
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
            self.agent_id.clone(),
            self.project_id.clone(),
            self.project.clone(),
        )
        .await
    }

    fn home(&self) -> PathBuf {
        self.directory.path().join("claude-home")
    }

    async fn create(&self, prompt: &str) -> String {
        let (agent, project) = (self.agent_id.clone(), self.project_id.clone());
        sessions::create(&self.database, &self.sessions, agent, project, prompt)
            .await
            .unwrap()
    }

    async fn prompt(&self, id: &str, prompt: &str) -> Result<(), sessions::SessionError> {
        sessions::prompt(&self.database, &self.sessions, id.to_owned(), prompt).await
    }

    async fn stop(&self, id: &str) {
        self.sessions.stop(id, StopRequest::Graceful).await;
    }

    async fn status(&self, id: &str) -> SessionStatus {
        let statuses = self.sessions.statuses().await;
        let found = statuses.into_iter().find(|status| status.session_id == id);
        found.unwrap_or_else(|| SessionStatus::new(id, SessionState::Idle))
    }

    async fn wait_for(&self, id: &str, state: SessionState) -> SessionStatus {
        eventually(&format!("{id} becomes {state:?}"), async || {
            let status = self.status(id).await;
            (status.state == state).then_some(status)
        })
        .await
    }

    /// Waits until the process really runs, not only the state says so.
    async fn wait_until_started(&self, id: &str) {
        eventually("the agent reports itself", async || {
            self.status(id).await.runtime
        })
        .await;
    }

    async fn runs(&self, id: &str) -> Vec<AgentRun> {
        sessions::runs(&self.database, id.to_owned()).await.unwrap()
    }

    /// Waits for the end of the latest run.
    async fn finished(&self, id: &str) -> AgentRun {
        eventually("the run ends", async || {
            let is_active = self.status(id).await.state.is_active();
            (!is_active).then_some(())
        })
        .await;
        self.runs(id).await.pop().unwrap()
    }

    async fn result(&self, id: &str) -> String {
        let run = self.finished(id).await;
        assert_eq!(run.outcome, Some(RunOutcome::Completed), "{run:?}");
        run.result.unwrap()
    }

    /// The states a session went through, without repetitions.
    fn states(&self, id: &str) -> Vec<SessionState> {
        let history = self.history.lock().unwrap();
        let own = history.iter().filter(|status| status.session_id == id);
        let mut states: Vec<_> = own.map(|status| status.state).collect();
        states.dedup();
        states
    }

    /// Processes that work in the project, with their command lines.
    fn processes(&self) -> HashMap<String, String> {
        let entries = fs::read_dir("/proc").unwrap().flatten();
        entries
            .filter(|entry| {
                let directory = fs::read_link(entry.path().join("cwd")).unwrap_or_default();
                directory.starts_with(&self.project)
            })
            .map(|entry| {
                let command = fs::read_to_string(entry.path().join("cmdline")).unwrap_or_default();
                let pid = entry.file_name().to_string_lossy().into_owned();
                (pid, command.replace('\0', " "))
            })
            .collect()
    }

    fn exists(&self, file: &str) -> bool {
        Path::new(&self.project).join(file).exists()
    }
}

fn details(name: &str) -> AgentDetails {
    AgentDetails {
        name: name.into(),
        model: None,
        instructions: String::new(),
        permission_mode: PermissionMode::Default,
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
