//! One run of a service, from waiting for its dependencies until its last process is gone.

use std::ffi::{OsStr, OsString};
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use std::time::Duration;

use std::os::unix::process::ExitStatusExt;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, timeout};
use uuid::Uuid;

use super::containment::Group;
use super::environment::{Environment, find_program};
use super::logs::{LineSplitter, ServiceLog};
use super::managed::{Ask, MainProcess, Program, blocking, boot_id, is_empty, launch, stop_group};
use super::ports;
use super::supervisor::{Handle, LEFT_OVER_STOP_TIMEOUT, ServiceSpec};
use crate::domain::process::{Failure, FailureReason, ServiceState, ServiceStatus};
use crate::domain::service::EnvSource;
use crate::infrastructure::database::process_runs::{self, Ending, OpenRun};
use crate::infrastructure::project_files;

const CHECK_INTERVAL: Duration = Duration::from_millis(250);
/// Ports rarely change once a service is ready.
const PORT_INTERVAL: Duration = Duration::from_secs(2);
/// Without an expected port, a service counts as ready when it has lived this long.
const SETTLE_TIME: Duration = Duration::from_secs(2);
/// For the rest of the output to arrive once all processes are gone.
const OUTPUT_TIMEOUT: Duration = Duration::from_secs(1);

pub struct Dependency {
    pub name: String,
    pub status: watch::Receiver<ServiceStatus>,
}

pub(super) async fn run(spec: ServiceSpec, dependencies: Vec<Dependency>, mut handle: Handle) {
    let shared = Arc::clone(&handle.shared);
    let prepared = tokio::select! {
        biased;
        () = handle.stop_requested() => None,
        prepared = prepare(&spec, dependencies, shared) => Some(prepared),
    };
    let Some(prepared) = prepared else {
        handle.update(|status| status.state = ServiceState::Stopping);
        handle.update(|status| status.state = ServiceState::Stopped);
        return;
    };
    let run_id = Uuid::now_v7().to_string();
    let started = match prepared {
        Ok(program) => start(&spec.id, &run_id, program, &handle).await,
        Err(failure) => Err(failure),
    };
    match started {
        Ok(run) => run.supervise(&spec, handle).await,
        Err(failure) => {
            record_end(&handle, run_id, None, Some(&failure), false).await;
            handle.fail(failure);
        }
    }
}

impl Handle {
    fn fail(&self, failure: Failure) {
        self.update(|status| {
            status.state = ServiceState::Failed;
            status.failure = Some(failure);
            status.ports.clear();
        });
    }
}

fn spawn_error(message: impl Into<String>) -> Failure {
    Failure::new(FailureReason::SpawnError, message)
}

/// Everything that has to be true before a process is started. Can be interrupted at any time.
async fn prepare(
    spec: &ServiceSpec,
    dependencies: Vec<Dependency>,
    shared: Arc<super::supervisor::Shared>,
) -> Result<Program, Failure> {
    for mut dependency in dependencies {
        let outcome = dependency
            .status
            .wait_for(|status| status.state != ServiceState::Starting)
            .await
            .map(|status| status.state);
        if outcome.ok() != Some(ServiceState::Running) {
            return Err(Failure::new(
                FailureReason::DependencyFailed,
                format!(
                    "It needs \u{201c}{}\u{201d}, which is not running.",
                    dependency.name
                ),
            ));
        }
    }
    let environment = shared.host.environment().await.clone();
    let spec = spec.clone();
    blocking(move || {
        let program = resolve(&spec, environment)?;
        if let Some(port) = spec.expected_port
            && let Some(user) = ports::use_of(port).description()
        {
            return Err(Failure::new(
                FailureReason::PortInUse,
                format!("Port {port} is already used by {user}."),
            ));
        }
        Ok(program)
    })
    .await
    .unwrap_or_else(|| Err(spawn_error("The start was interrupted.")))
}

/// Finds the directory, the variables and the program. Reads files.
fn resolve(spec: &ServiceSpec, environment: Environment) -> Result<Program, Failure> {
    let directory = project_files::resolve_inside(&spec.project_path, &spec.working_subdir)
        .map_err(|error| {
            let path = spec.project_path.join(&spec.working_subdir);
            spawn_error(format!("{}: {error}.", path.display()))
        })?;

    let login = environment.variables;
    let mut variables = login.clone();
    if let Some(file) = &spec.env_file {
        let inherited = |name: &str| login.get(OsStr::new(name))?.to_str().map(str::to_owned);
        let entries = project_files::read_env_file(&spec.project_path, file, inherited)
            .map_err(|error| spawn_error(format!("{file}: {error}.")))?;
        variables.extend(entries.into_iter().map(|(k, v)| (k.into(), v.into())));
    }
    for variable in &spec.env {
        let value = match variable.source {
            EnvSource::Literal => OsString::from(&variable.value),
            EnvSource::Inherit => {
                login
                    .get(OsStr::new(&variable.value))
                    .cloned()
                    .ok_or_else(|| {
                        spawn_error(format!(
                            "The variable {} is not set in your login environment.",
                            variable.value
                        ))
                    })?
            }
        };
        variables.insert(OsString::from(&variable.name), value);
    }

    let search_path = variables
        .get(OsStr::new("PATH"))
        .cloned()
        .unwrap_or_default();
    let path = find_program(&spec.program, &search_path, &directory).ok_or_else(|| {
        spawn_error(format!(
            "The program \u{201c}{}\u{201d} was not found.",
            spec.program
        ))
    })?;
    Ok(Program {
        path,
        arguments: spec.arguments.clone(),
        directory,
        environment: variables.into_iter().collect(),
    })
}

/// A started process and everything that belongs to it.
struct Run {
    id: String,
    main: MainProcess,
    group: Group,
    readers: Vec<JoinHandle<()>>,
}

/// Not interruptible, so that a process can never be started without being supervised.
async fn start(
    service_id: &str,
    run_id: &str,
    program: Program,
    handle: &Handle,
) -> Result<Run, Failure> {
    // Recorded first. If AgentDesk is killed right after the start, the next session still finds
    // the process.
    let record = OpenRun {
        id: run_id.to_owned(),
        service_id: service_id.to_owned(),
        boot_id: boot_id(),
    };
    let database = &handle.shared.database;
    database
        .call(move |connection| process_runs::insert(connection, &record))
        .await
        .map_err(|_| spawn_error("The start could not be recorded in the database."))?;

    handle.log.begin_run(run_id);
    let containment = handle.shared.host.containment().await;
    let (mut main, group) = launch(containment, run_id, &program, Stdio::null())
        .await
        .map_err(spawn_error)?;
    let readers = [
        main.child
            .stdout
            .take()
            .map(|output| read(output, &handle.log)),
        main.child
            .stderr
            .take()
            .map(|output| read(output, &handle.log)),
    ];
    Ok(Run {
        id: run_id.to_owned(),
        main,
        group,
        readers: readers.into_iter().flatten().collect(),
    })
}

fn read(
    mut output: impl AsyncRead + Unpin + Send + 'static,
    log: &Arc<ServiceLog>,
) -> JoinHandle<()> {
    let log = Arc::clone(log);
    tokio::spawn(async move {
        let mut splitter = LineSplitter::default();
        let mut chunk = vec![0; 16 * 1024];
        while let Ok(length @ 1..) = output.read(&mut chunk).await {
            log.append(splitter.push(&chunk[..length]));
        }
        log.append(splitter.finish());
    })
}

impl Run {
    async fn supervise(mut self, spec: &ServiceSpec, mut handle: Handle) {
        let failure = self.until_end(spec, &mut handle).await;

        let mut forced = false;
        if !self.main.has_ended() || !is_empty(&self.group).await {
            handle.update(|status| status.state = ServiceState::Stopping);
            forced = stop_group(
                &self.group,
                Some(&mut self.main),
                &[(Ask::Terminate, spec.stop_timeout)],
                || handle.is_forced(),
            )
            .await;
        } else if failure.is_none() {
            handle.update(|status| status.state = ServiceState::Stopping);
        }

        for reader in &mut self.readers {
            if timeout(OUTPUT_TIMEOUT, &mut *reader).await.is_err() {
                reader.abort();
            }
        }
        record_end(&handle, self.id, self.main.status, failure.as_ref(), forced).await;
        match failure {
            Some(failure) => {
                handle.update(|status| status.forced = forced);
                handle.fail(failure);
            }
            None => handle.update(|status| {
                status.state = ServiceState::Stopped;
                status.ports.clear();
                status.forced = forced;
            }),
        }
    }

    /// Returns why the service has to end, or `None` if the user wants it to.
    async fn until_end(&mut self, spec: &ServiceSpec, handle: &mut Handle) -> Option<Failure> {
        let started = Instant::now();
        let mut ready = false;
        let mut ports = Vec::new();
        let mut ports_checked = None;
        let mut checks = interval(CHECK_INTERVAL);
        checks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                biased;
                () = handle.stop_requested() => return None,
                status = self.main.wait() => {
                    // A program may put its work into the background and end. It did so on purpose
                    // only if it reported success.
                    if !status.success() || is_empty(&self.group).await {
                        return Some(exit_failure(status));
                    }
                }
                _ = checks.tick() => {
                    if let Some(status) = self.main.status
                        && is_empty(&self.group).await
                    {
                        return Some(exit_failure(status));
                    }
                    let pause = if ready { PORT_INTERVAL } else { Duration::ZERO };
                    if ports_checked.is_none_or(|last: Instant| last.elapsed() >= pause) {
                        ports_checked = Some(Instant::now());
                        let group = self.group.clone();
                        let found = blocking(move || ports::listening(&group.members()))
                            .await
                            .unwrap_or_default();
                        if found != ports {
                            ports = found;
                            handle.update(|status| status.ports.clone_from(&ports));
                        }
                    }
                    if ready {
                        continue;
                    }
                    ready = match spec.expected_port {
                        Some(port) => ports.contains(&port),
                        None => started.elapsed() >= SETTLE_TIME,
                    };
                    if ready {
                        handle.update(|status| status.state = ServiceState::Running);
                    } else if started.elapsed() >= spec.startup_timeout {
                        return Some(timeout_failure(spec, &ports).await);
                    }
                }
            }
        }
    }
}

fn exit_failure(status: ExitStatus) -> Failure {
    match status.signal() {
        Some(signal) => Failure::new(
            FailureReason::Signaled,
            format!("It was ended by another program (signal {signal})."),
        ),
        None => Failure::new(
            FailureReason::Exited,
            format!(
                "It ended by itself with exit code {}.",
                status.code().unwrap_or_default()
            ),
        ),
    }
}

async fn timeout_failure(spec: &ServiceSpec, ports: &[u16]) -> Failure {
    let seconds = spec.startup_timeout.as_secs();
    let mut message = match spec.expected_port {
        Some(port) => format!("It did not open port {port} within {seconds} seconds."),
        None => format!("It was not ready within {seconds} seconds."),
    };
    if !ports.is_empty() {
        let ports: Vec<_> = ports.iter().map(u16::to_string).collect();
        message += &format!(" It uses port {} instead.", ports.join(", "));
    } else if let Some(port) = spec.expected_port {
        let user = blocking(move || ports::use_of(port)).await;
        if let Some(user) = user.and_then(|user| user.description()) {
            message += &format!(
                " The port is used by {user}, which is not part of this service. If that is where \
                 the command does its work, for example in a container, leave the port empty."
            );
        }
    }
    Failure::new(FailureReason::StartupTimeout, message)
}

/// Owns a process that was found running at startup.
pub(super) async fn watch_left_over(run_id: String, group: Group, mut handle: Handle) {
    let mut forced = false;
    let gone = async {
        while !is_empty(&group).await {
            sleep(PORT_INTERVAL).await;
        }
    };
    let stop = tokio::select! {
        () = gone => false,
        () = handle.stop_requested() => true,
    };
    if stop {
        handle.update(|status| status.state = ServiceState::Stopping);
        let steps = [(Ask::Terminate, LEFT_OVER_STOP_TIMEOUT)];
        forced = stop_group(&group, None, &steps, || handle.is_forced()).await;
    }
    record_end(&handle, run_id, None, None, forced).await;
    handle.update(|status| {
        status.state = ServiceState::Stopped;
        status.forced = forced;
    });
}

async fn record_end(
    handle: &Handle,
    run_id: String,
    exit: Option<ExitStatus>,
    failure: Option<&Failure>,
    forced: bool,
) {
    let ending = Ending {
        exit_code: exit.and_then(|status| status.code()),
        exit_signal: exit.and_then(|status| status.signal()),
        failure_reason: failure.map(|failure| failure.reason.as_str()),
        forced,
    };
    // A failure is logged by the database. The next session then finds no process and ends the run.
    let _ = handle
        .shared
        .database
        .call(move |connection| process_runs::finish(connection, &run_id, &ending))
        .await;
}
