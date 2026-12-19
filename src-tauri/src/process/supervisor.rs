//! Keeps the state of every service. Each run is owned by one task, the only code that changes the
//! state while the run lasts, so changes cannot race. See `service_run`.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use tauri::async_runtime::JoinHandle;
use tokio::sync::{OnceCell, watch};
use ts_rs::TS;

use super::containment::{Containment, ContainmentKind};
use super::environment::Environment;
use super::logs::{LogBatch, ServiceLog};
use super::service_run::{self, Dependency};
use crate::domain::process::{ServiceState, ServiceStatus};
use crate::domain::service::EnvVariable;
use crate::infrastructure::database::process_runs::{self, Ending};
use crate::infrastructure::database::{Database, DatabaseError};

const SHELL_TIMEOUT: Duration = Duration::from_secs(10);
/// Time on top of a service's own limit for its processes to disappear once they were killed.
const KILL_MARGIN: Duration = Duration::from_secs(5);
/// The service's own limit is not known when its process comes from an earlier session.
pub(super) const LEFT_OVER_STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// Is told about every change of a service's status. Must return quickly.
pub type StatusListener = Arc<dyn Fn(&ServiceStatus) + Send + Sync>;

/// Everything that is needed to run a service once. Has no `Debug`, because variables can be secret.
#[derive(Clone)]
pub struct ServiceSpec {
    pub id: String,
    pub name: String,
    pub project_path: PathBuf,
    pub working_subdir: String,
    pub program: String,
    pub arguments: Vec<String>,
    pub env_file: Option<String>,
    pub env: Vec<EnvVariable>,
    pub expected_port: Option<u16>,
    pub startup_timeout: Duration,
    pub stop_timeout: Duration,
    pub depends_on: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StopRequest {
    None,
    /// Ask the processes to end, and kill them when the time limit of the service has passed.
    Graceful,
    /// Kill them now.
    Force,
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("AgentDesk is closing.")]
    Closing,
    #[error("\u{201c}{0}\u{201d} is still stopping. Start it again when it has stopped.")]
    Stopping(String),
    #[error(
        "A process of \u{201c}{0}\u{201d} from an earlier AgentDesk session is still running. Stop it first."
    )]
    LeftOver(String),
}

/// Whether services run under the intended conditions, for the Settings screen.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RunnerStatus {
    pub containment: ContainmentKind,
    /// Why services do not get the environment of the login shell.
    pub environment_problem: Option<String>,
}

#[derive(Clone)]
pub struct Supervisor(Arc<Shared>);

/// What the tasks of all runs have in common.
pub(super) struct Shared {
    pub(super) database: Database,
    log_dir: PathBuf,
    listener: StatusListener,
    containment: OnceCell<Containment>,
    environment: OnceCell<Environment>,
    reconciled: OnceCell<()>,
    version: AtomicU64,
    registry: Mutex<Registry>,
    viewers: Mutex<HashMap<u32, JoinHandle<()>>>,
    next_viewer: AtomicU32,
}

#[derive(Default)]
struct Registry {
    closing: bool,
    services: HashMap<String, Entry>,
}

struct Entry {
    status: watch::Sender<ServiceStatus>,
    stop: watch::Sender<StopRequest>,
    stop_timeout: Duration,
    log: Arc<ServiceLog>,
}

impl Entry {
    fn state(&self) -> ServiceState {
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

impl Supervisor {
    pub fn new(database: Database, log_dir: PathBuf, listener: StatusListener) -> Self {
        Self(Arc::new(Shared {
            database,
            log_dir,
            listener,
            containment: OnceCell::new(),
            environment: OnceCell::new(),
            reconciled: OnceCell::new(),
            version: AtomicU64::new(0),
            registry: Mutex::default(),
            viewers: Mutex::default(),
            next_viewer: AtomicU32::new(0),
        }))
    }

    /// For tests that need a certain containment or environment.
    pub fn with_host(self, containment: Containment, environment: Environment) -> Self {
        let _ = self.0.containment.set(containment);
        let _ = self.0.environment.set(environment);
        self
    }

    /// Does the slow preparations early, so that the first start does not have to wait for them.
    pub async fn prepare(&self) {
        self.ready().await;
        self.0.environment().await;
    }

    /// Waits until processes of earlier sessions are accounted for.
    async fn ready(&self) {
        let shared = &self.0;
        let reconcile = || async {
            if let Err(error) = shared.reconcile().await {
                tracing::error!(%error, "could not look for processes of an earlier session");
            }
        };
        shared.reconciled.get_or_init(reconcile).await;
    }

    pub async fn runner_status(&self) -> RunnerStatus {
        RunnerStatus {
            containment: self.0.containment().await.kind(),
            environment_problem: self.0.environment().await.problem.clone(),
        }
    }

    /// The services that were started, or found running, in this session. All others are stopped.
    pub async fn statuses(&self) -> Vec<ServiceStatus> {
        self.ready().await;
        let registry = self.0.registry();
        let statuses = registry.services.values();
        statuses
            .map(|entry| entry.status.borrow().clone())
            .collect()
    }

    pub fn is_active(&self, service_id: &str) -> bool {
        let registry = self.0.registry();
        registry
            .services
            .get(service_id)
            .is_some_and(|entry| entry.state().is_active())
    }

    pub fn has_active(&self) -> bool {
        let registry = self.0.registry();
        registry
            .services
            .values()
            .any(|entry| entry.state().is_active())
    }

    /// Starts services that are not active yet. Each must come after its dependencies. Returns when
    /// they are on their way. What happens then is reported as their status.
    pub async fn start(&self, specs: Vec<ServiceSpec>) -> Result<(), StartError> {
        self.ready().await;
        let mut registry = self.0.registry();
        if registry.closing {
            return Err(StartError::Closing);
        }
        // All or nothing, so that the message is not about a part of what was asked for.
        for spec in &specs {
            match registry.services.get(&spec.id).map(Entry::state) {
                Some(ServiceState::Stopping) => {
                    return Err(StartError::Stopping(spec.name.clone()));
                }
                Some(ServiceState::Unknown) => return Err(StartError::LeftOver(spec.name.clone())),
                _ => {}
            }
        }
        let names: HashMap<_, _> = specs
            .iter()
            .map(|spec| (spec.id.clone(), spec.name.clone()))
            .collect();
        for spec in specs {
            let dependencies = spec
                .depends_on
                .iter()
                .filter_map(|id| {
                    Some(Dependency {
                        name: names.get(id).cloned()?,
                        status: registry.services.get(id)?.status.subscribe(),
                    })
                })
                .collect();
            let entry = self.0.entry(&mut registry, &spec.id);
            if entry.state().is_active() {
                continue;
            }
            entry.stop = watch::Sender::new(StopRequest::None);
            entry.stop_timeout = spec.stop_timeout;
            let handle = self.0.handle(entry);
            handle.update(|status| {
                *status = ServiceStatus::new(&spec.id, ServiceState::Starting);
            });
            tauri::async_runtime::spawn(service_run::run(spec, dependencies, handle));
        }
        Ok(())
    }

    /// Stops a service and returns when none of its processes is left.
    pub async fn stop(&self, service_id: &str, request: StopRequest) {
        self.ready().await;
        let mut status = {
            let registry = self.0.registry();
            let Some(entry) = registry.services.get(service_id) else {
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

    /// Refuses new starts and stops everything. Gives up, with a message in the log, if processes
    /// are still there after they were killed.
    pub async fn shut_down(&self) {
        let (statuses, limit) = {
            let mut registry = self.0.registry();
            registry.closing = true;
            let active = registry
                .services
                .values()
                .filter(|entry| entry.state().is_active());
            let mut statuses = Vec::new();
            let mut limit = Duration::ZERO;
            for entry in active {
                entry.request_stop(StopRequest::Graceful);
                limit = limit.max(entry.stop_timeout);
                statuses.push(entry.status.subscribe());
            }
            (statuses, limit + KILL_MARGIN)
        };
        let all_stopped = async {
            for mut status in statuses {
                let _ = status.wait_for(|status| !status.state.is_active()).await;
            }
        };
        if tokio::time::timeout(limit, all_stopped).await.is_err() {
            tracing::error!("some services did not stop");
        }
    }

    /// Kills everything that `shut_down` is still waiting for.
    pub fn force_shut_down(&self) {
        let registry = self.0.registry();
        for entry in registry.services.values() {
            entry.request_stop(StopRequest::Force);
        }
    }

    /// Deletes what is kept about a service that was deleted. It must not be active.
    pub fn forget(&self, service_id: &str) {
        let entry = self.0.registry().services.remove(service_id);
        if entry.is_some_and(|entry| entry.state().is_active()) {
            tracing::error!("an active service was deleted");
        }
        let _ = fs::remove_dir_all(self.0.log_dir.join(service_id));
    }

    /// The service must exist, because its ID becomes part of a path.
    pub fn log(&self, service_id: &str) -> Arc<ServiceLog> {
        let mut registry = self.0.registry();
        Arc::clone(&self.0.entry(&mut registry, service_id).log)
    }

    /// Sends a service's output to `send` until `unfollow` is called with the returned number.
    pub fn follow_log(
        &self,
        service_id: &str,
        send: impl Fn(LogBatch) + Send + Sync + 'static,
    ) -> u32 {
        let log = self.log(service_id);
        let viewer = self.0.next_viewer.fetch_add(1, Ordering::Relaxed);
        let task = tauri::async_runtime::spawn(async move { log.follow(send).await });
        self.0.viewers().insert(viewer, task);
        viewer
    }

    /// For when the page that shows the output is gone, so that it cannot say so itself.
    pub fn unfollow_all_logs(&self) {
        for (_, task) in self.0.viewers().drain() {
            task.abort();
        }
    }

    pub fn unfollow_log(&self, viewer: u32) {
        if let Some(task) = self.0.viewers().remove(&viewer) {
            task.abort();
        }
    }
}

impl Shared {
    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn viewers(&self) -> MutexGuard<'_, HashMap<u32, JoinHandle<()>>> {
        self.viewers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) async fn containment(&self) -> &Containment {
        self.containment.get_or_init(Containment::detect).await
    }

    pub(super) async fn environment(&self) -> &Environment {
        let ask = || async {
            Environment::from_login_shell(self.containment().await, SHELL_TIMEOUT).await
        };
        self.environment.get_or_init(ask).await
    }

    fn entry<'a>(&self, registry: &'a mut Registry, service_id: &str) -> &'a mut Entry {
        registry
            .services
            .entry(service_id.to_owned())
            .or_insert_with(|| Entry {
                status: watch::Sender::new(ServiceStatus::new(service_id, ServiceState::Stopped)),
                stop: watch::Sender::new(StopRequest::None),
                stop_timeout: LEFT_OVER_STOP_TIMEOUT,
                log: Arc::new(ServiceLog::open(self.log_dir.join(service_id))),
            })
    }

    fn handle(self: &Arc<Self>, entry: &Entry) -> Handle {
        Handle {
            shared: Arc::clone(self),
            status: entry.status.clone(),
            stop: entry.stop.subscribe(),
            log: Arc::clone(&entry.log),
        }
    }

    /// Finds out what became of runs whose end an earlier session did not record.
    async fn reconcile(self: &Arc<Self>) -> Result<(), DatabaseError> {
        let containment = self.containment().await;
        let boot_id = boot_id();
        let open = self
            .database
            .call(|connection| process_runs::list_open(connection))
            .await?;
        for run in open {
            // Processes do not survive a restart of the computer, and their scopes are gone too.
            let survivors = (run.boot_id == boot_id)
                .then(|| containment.find_survivors(&run.id))
                .flatten();
            let Some(group) = survivors else {
                self.database
                    .call(move |connection| {
                        process_runs::finish(connection, &run.id, &Ending::default())
                    })
                    .await?;
                continue;
            };
            tracing::warn!(
                run = run.id,
                "a process of an earlier session is still running"
            );
            let mut registry = self.registry();
            let handle = self.handle(self.entry(&mut registry, &run.service_id));
            handle.update(|status| status.state = ServiceState::Unknown);
            tauri::async_runtime::spawn(service_run::watch_left_over(run.id, group, handle));
        }
        Ok(())
    }
}

/// What a run needs to report its state and to notice requests.
pub(super) struct Handle {
    pub(super) shared: Arc<Shared>,
    pub(super) status: watch::Sender<ServiceStatus>,
    pub(super) stop: watch::Receiver<StopRequest>,
    pub(super) log: Arc<ServiceLog>,
}

impl Handle {
    pub(super) fn update(&self, change: impl FnOnce(&mut ServiceStatus)) {
        let mut status = self.status.borrow().clone();
        let previous = status.state;
        change(&mut status);
        if status.state != previous && !previous.can_become(status.state) {
            tracing::error!(?previous, next = ?status.state, "a state change that should not happen");
            debug_assert!(false, "{previous:?} became {:?}", status.state);
        }
        status.version = self.shared.version.fetch_add(1, Ordering::Relaxed) + 1;
        // Told first, so that whoever waits for the end of a service cannot overtake the message.
        (self.shared.listener)(&status);
        self.status.send_replace(status);
    }

    pub(super) async fn stop_requested(&mut self) {
        // Cannot fail, because the registry keeps the sender.
        let _ = self
            .stop
            .wait_for(|request| *request > StopRequest::None)
            .await;
    }

    pub(super) fn is_forced(&self) -> bool {
        *self.stop.borrow() == StopRequest::Force
    }
}

/// Identifies the time since the computer was started.
pub(super) fn boot_id() -> String {
    fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map(|id| id.trim().to_owned())
        .unwrap_or_default()
}
