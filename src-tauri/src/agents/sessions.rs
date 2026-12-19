//! Keeps the state of every session. The task in `session_run` owns a run and its process.
//! Permission requests come from other tasks, so every change is made while the registry is locked.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::{OnceCell, oneshot, watch};
use uuid::Uuid;

use super::activity::{ActivityBatch, ActivityLog};
use super::claude_project::ProjectConfiguration;
use super::{AgentRuntime, RuntimeStatus, approvals, probe, session_run, terminal};
use crate::domain::session::{
    Approval, Decision, RunError, RunRequest, SessionState, SessionStatus,
};
use crate::infrastructure::database::process_runs::Ending;
use crate::infrastructure::database::sessions::{self as store, RunResult};
use crate::infrastructure::database::{Database, DatabaseError, now_ms};
use crate::process::host::Host;
use crate::process::managed::{Ask, StopRequest, boot_id};
use crate::process::viewers::Viewers;

/// An interrupted agent ends its turn and keeps the conversation in order. One that does not react
/// is ended together with its commands.
pub(super) const STOP_STEPS: [(Ask, Duration); 2] = [
    (Ask::Interrupt, Duration::from_secs(5)),
    (Ask::Terminate, Duration::from_secs(5)),
];
/// Time on top of that for processes to disappear once they were killed.
const KILL_MARGIN: Duration = Duration::from_secs(5);

/// Is told about every change of a session's status. Must return quickly.
pub type SessionListener = Arc<dyn Fn(&SessionStatus) + Send + Sync>;

pub struct RunSpec {
    pub session_id: String,
    pub directory: PathBuf,
    pub request: RunRequest,
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("AgentDesk is closing.")]
    Closing,
    #[error("The agent is still working. Wait until it is done, or stop it first.")]
    Active,
    #[error(
        "A process of this session from an earlier AgentDesk session is still running. Stop it first."
    )]
    LeftOver,
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

#[derive(Clone)]
pub struct Sessions(Arc<Shared>);

/// What the tasks of all runs have in common.
pub(super) struct Shared {
    pub(super) database: Database,
    pub(super) host: Arc<Host>,
    pub(super) runtime: Arc<dyn AgentRuntime>,
    /// AgentDesk's own program, which agents run to ask for permission.
    bridge: PathBuf,
    /// Contains the socket for permission requests.
    directory: PathBuf,
    listener: SessionListener,
    approvals: OnceCell<Result<(), String>>,
    reconciled: OnceCell<()>,
    version: AtomicU64,
    registry: Mutex<Registry>,
    viewers: Viewers,
}

#[derive(Default)]
struct Registry {
    closing: bool,
    sessions: HashMap<String, Entry>,
}

struct Entry {
    status: watch::Sender<SessionStatus>,
    stop: watch::Sender<StopRequest>,
    /// The latest run.
    run_id: String,
    /// Permission requests by ID. Dropping one ends the wait for it.
    waiting: HashMap<String, oneshot::Sender<Decision>>,
    activity: Arc<ActivityLog>,
}

impl Entry {
    fn state(&self) -> SessionState {
        self.status.borrow().state
    }

    fn request_stop(&self, request: StopRequest) {
        self.stop.send_if_modified(|current| {
            let stronger = request > *current;
            if stronger {
                *current = request;
            }
            stronger
        });
    }
}

impl Sessions {
    pub fn new(
        database: Database,
        host: Arc<Host>,
        runtime: Arc<dyn AgentRuntime>,
        bridge: PathBuf,
        directory: PathBuf,
        listener: SessionListener,
    ) -> Self {
        Self(Arc::new(Shared {
            database,
            host,
            runtime,
            bridge,
            directory,
            listener,
            approvals: OnceCell::new(),
            reconciled: OnceCell::new(),
            version: AtomicU64::new(0),
            registry: Mutex::default(),
            viewers: Viewers::default(),
        }))
    }

    /// Waits until processes of earlier AgentDesk sessions are accounted for.
    pub async fn ready(&self) {
        let shared = &self.0;
        let reconcile = || async {
            if let Err(error) = shared.reconcile().await {
                tracing::error!(%error, "could not look for agents of an earlier session");
            }
        };
        shared.reconciled.get_or_init(reconcile).await;
    }

    /// Asks the runtime's program each time, because the user can install it or sign in meanwhile.
    pub async fn runtime_status(&self) -> RuntimeStatus {
        let environment = self.0.host.environment().await;
        probe::status(&*self.0.runtime, environment).await
    }

    /// Lets the user sign in with the runtime's own program. Returns `false` if it is not installed
    /// or if there is no terminal to run it in.
    pub async fn open_sign_in(&self) -> bool {
        let environment = self.0.host.environment().await;
        match probe::find(&*self.0.runtime, environment) {
            Some(program) => {
                terminal::open(environment, &program, self.0.runtime.sign_in_arguments()).await
            }
            None => false,
        }
    }

    /// Reads files, so call it from a blocking thread.
    pub fn inspect_project(&self, project: &Path, git_root: Option<&Path>) -> ProjectConfiguration {
        self.0.runtime.inspect_project(project, git_root)
    }

    /// The sessions that were active since AgentDesk started. All others are idle.
    pub async fn statuses(&self) -> Vec<SessionStatus> {
        self.ready().await;
        let registry = self.0.registry();
        let statuses = registry.sessions.values();
        statuses
            .map(|entry| entry.status.borrow().clone())
            .collect()
    }

    pub async fn any_active(&self, ids: &[String]) -> bool {
        self.ready().await;
        let registry = self.0.registry();
        ids.iter()
            .filter_map(|id| registry.sessions.get(id))
            .any(|entry| entry.state().is_active())
    }

    pub fn has_active(&self) -> bool {
        let registry = self.0.registry();
        let mut entries = registry.sessions.values();
        entries.any(|entry| entry.state().is_active())
    }

    /// Starts a run. Returns when it is recorded. What happens then is reported as the status.
    pub async fn start(&self, spec: RunSpec) -> Result<(), StartError> {
        self.ready().await;
        let run_id = Uuid::now_v7().to_string();
        let stop = {
            let mut registry = self.0.registry();
            if registry.closing {
                return Err(StartError::Closing);
            }
            let entry = registry.entry(&spec.session_id);
            match entry.state() {
                SessionState::Unknown => return Err(StartError::LeftOver),
                state if state.is_active() => return Err(StartError::Active),
                _ => {}
            }
            entry.stop = watch::Sender::new(StopRequest::None);
            entry.run_id.clone_from(&run_id);
            entry.activity.begin(&run_id);
            self.0.update(entry, |status| {
                status.state = SessionState::Running;
                status.error = None;
                status.runtime = None;
                status.last_activity_at = Some(now_ms());
            });
            entry.stop.subscribe()
        };
        let (sender, recorded) = oneshot::channel();
        let shared = Arc::clone(&self.0);
        tauri::async_runtime::spawn(session_run::run(shared, spec, run_id, stop, sender));
        // Without an answer, the task panicked.
        Ok(recorded.await.unwrap_or(Err(DatabaseError::TaskFailed))?)
    }

    /// Stops a run and returns when none of its processes is left.
    pub async fn stop(&self, session_id: &str, request: StopRequest) {
        self.ready().await;
        let mut status = {
            let registry = self.0.registry();
            let Some(entry) = registry.sessions.get(session_id) else {
                return;
            };
            if !entry.state().is_active() {
                return;
            }
            entry.request_stop(request);
            entry.status.subscribe()
        };
        let _ = status.wait_for(|status| !status.state.is_active()).await;
    }

    /// Answers a permission request. Returns `false` if nobody waits for it any more.
    pub fn decide(&self, approval_id: &str, decision: Decision) -> bool {
        self.0
            .withdraw(approval_id)
            .is_some_and(|waiting| waiting.send(decision).is_ok())
    }

    /// Refuses new starts and stops everything. Gives up, with a message in the log, if processes
    /// are still there after they were killed.
    pub async fn shut_down(&self) {
        let statuses: Vec<_> = {
            let mut registry = self.0.registry();
            registry.closing = true;
            let entries = registry.sessions.values();
            let active = entries.filter(|entry| entry.state().is_active());
            active
                .map(|entry| {
                    entry.request_stop(StopRequest::Graceful);
                    entry.status.subscribe()
                })
                .collect()
        };
        let all_stopped = async {
            for mut status in statuses {
                let _ = status.wait_for(|status| !status.state.is_active()).await;
            }
        };
        let limit = STOP_STEPS.iter().map(|(_, limit)| *limit).sum::<Duration>() + KILL_MARGIN;
        if tokio::time::timeout(limit, all_stopped).await.is_err() {
            tracing::error!("some agents did not stop");
        }
    }

    /// Kills everything that `shut_down` is still waiting for.
    pub fn force_shut_down(&self) {
        for entry in self.0.registry().sessions.values() {
            entry.request_stop(StopRequest::Force);
        }
    }

    /// Drops what is kept about a session that was deleted. It must not be active.
    pub fn forget(&self, session_id: &str) {
        self.0.registry().sessions.remove(session_id);
    }

    /// Sends what the agent does to `send` until `unfollow` is called with the returned number.
    pub fn follow(
        &self,
        session_id: &str,
        send: impl Fn(ActivityBatch) + Send + Sync + 'static,
    ) -> u32 {
        let activity = Arc::clone(&self.0.registry().entry(session_id).activity);
        self.0
            .viewers
            .start(async move { activity.follow(send).await })
    }

    pub fn unfollow(&self, viewer: u32) {
        self.0.viewers.end(viewer);
    }

    pub fn unfollow_all(&self) {
        self.0.viewers.end_all();
    }
}

impl Registry {
    fn entry(&mut self, session_id: &str) -> &mut Entry {
        self.sessions
            .entry(session_id.to_owned())
            .or_insert_with(|| Entry {
                status: watch::Sender::new(SessionStatus::new(session_id, SessionState::Idle)),
                stop: watch::Sender::new(StopRequest::None),
                run_id: String::new(),
                waiting: HashMap::new(),
                activity: Arc::new(ActivityLog::new()),
            })
    }
}

impl Shared {
    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn update(&self, entry: &Entry, change: impl FnOnce(&mut SessionStatus)) {
        let mut status = entry.status.borrow().clone();
        let previous = status.state;
        change(&mut status);
        if status.state != previous && !previous.can_become(status.state) {
            tracing::error!(?previous, next = ?status.state, "a state change that should not happen");
            debug_assert!(false, "{previous:?} became {:?}", status.state);
        }
        status.version = self.version.fetch_add(1, Ordering::Relaxed) + 1;
        // Told first, so that whoever waits for the end of a run cannot overtake the message.
        (self.listener)(&status);
        entry.status.send_replace(status);
    }

    /// Changes the status of a session and returns where to add what the agent does.
    pub(super) fn report(
        &self,
        session_id: &str,
        change: impl FnOnce(&mut SessionStatus),
    ) -> Arc<ActivityLog> {
        let mut registry = self.registry();
        let entry = registry.entry(session_id);
        self.update(entry, change);
        Arc::clone(&entry.activity)
    }

    /// Nobody can answer permission requests any more once a run is being stopped.
    pub(super) fn begin_stop(&self, session_id: &str) {
        let mut registry = self.registry();
        let entry = registry.entry(session_id);
        entry.waiting.clear();
        self.update(entry, |status| {
            status.state = SessionState::Stopping;
            status.approvals.clear();
        });
    }

    pub(super) fn end(&self, session_id: &str, error: Option<RunError>) {
        let mut registry = self.registry();
        let entry = registry.entry(session_id);
        entry.waiting.clear();
        self.update(entry, |status| {
            status.state = match error {
                Some(_) => SessionState::Failed,
                None => SessionState::Idle,
            };
            status.error = error;
            status.approvals.clear();
            status.last_activity_at = Some(now_ms());
        });
    }

    /// Shows a permission request to the user. Returns `None` if the run is not going on.
    pub(super) fn ask(
        &self,
        run_id: &str,
        approval: Approval,
    ) -> Option<oneshot::Receiver<Decision>> {
        let mut registry = self.registry();
        let mut entries = registry.sessions.values_mut();
        let entry = entries.find(|entry| entry.run_id == run_id)?;
        let is_going_on = matches!(
            entry.state(),
            SessionState::Running | SessionState::AwaitingApproval
        );
        if !is_going_on || *entry.stop.borrow() != StopRequest::None {
            return None;
        }
        let (sender, decision) = oneshot::channel();
        entry.waiting.insert(approval.id.clone(), sender);
        self.update(entry, |status| {
            status.state = SessionState::AwaitingApproval;
            status.approvals.push(approval);
            status.last_activity_at = Some(now_ms());
        });
        Some(decision)
    }

    /// Stops showing a permission request. Returns `None` if it is not shown.
    pub(super) fn withdraw(&self, approval_id: &str) -> Option<oneshot::Sender<Decision>> {
        let mut registry = self.registry();
        let mut entries = registry.sessions.values_mut();
        let entry = entries.find(|entry| entry.waiting.contains_key(approval_id))?;
        let sender = entry.waiting.remove(approval_id);
        self.update(entry, |status| {
            status
                .approvals
                .retain(|approval| approval.id != approval_id);
            if status.approvals.is_empty() && status.state == SessionState::AwaitingApproval {
                status.state = SessionState::Running;
            }
        });
        sender
    }

    /// The command that agents use to ask for permission.
    pub(super) async fn bridge(self: &Arc<Self>, run_id: &str) -> Result<Vec<String>, String> {
        let open =
            || async { approvals::open(&self.directory, self).map_err(|error| error.to_string()) };
        self.approvals.get_or_init(open).await.clone()?;
        let socket = self.directory.join(approvals::SOCKET);
        [self.bridge.as_path(), socket.as_path()]
            .map(|path| path.to_str().map(str::to_owned))
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .map(|paths| {
                let [bridge, socket] = [paths[0].clone(), paths[1].clone()];
                vec![
                    bridge,
                    super::bridge::ARGUMENT.to_owned(),
                    socket,
                    run_id.to_owned(),
                ]
            })
            .ok_or_else(|| "a path is not valid text".to_owned())
    }

    /// Finds out what became of runs whose end an earlier session did not record.
    async fn reconcile(self: &Arc<Self>) -> Result<(), DatabaseError> {
        let containment = self.host.containment().await;
        let boot_id = boot_id();
        let open = self
            .database
            .call(|connection| store::list_open(connection))
            .await?;
        for run in open {
            // Processes do not survive a restart of the computer.
            let survivors = (run.boot_id == boot_id)
                .then(|| containment.find_survivors(&run.id))
                .flatten();
            let Some(group) = survivors else {
                self.database
                    .call(move |connection| {
                        store::finish_run(
                            connection,
                            &run.id,
                            &RunResult::lost(),
                            &Ending::default(),
                        )
                    })
                    .await?;
                continue;
            };
            tracing::warn!(
                run = run.id,
                "an agent of an earlier session is still running"
            );
            let stop = {
                let mut registry = self.registry();
                let entry = registry.entry(&run.session_id);
                self.update(entry, |status| status.state = SessionState::Unknown);
                entry.stop.subscribe()
            };
            let shared = Arc::clone(self);
            tauri::async_runtime::spawn(session_run::watch_left_over(shared, run, group, stop));
        }
        Ok(())
    }
}
