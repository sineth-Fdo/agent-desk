//! A started process together with everything it starts. Used for services and for agents.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tokio::process::{Child, ChildStdin};
use tokio::time::{Instant, sleep, timeout};

use super::containment::{Containment, Group};

const STOP_INTERVAL: Duration = Duration::from_millis(50);
const SCOPE_TIMEOUT: Duration = Duration::from_secs(5);

/// What to start, found out before the start.
pub struct Program {
    pub path: PathBuf,
    pub arguments: Vec<String>,
    pub directory: PathBuf,
    pub environment: Vec<(OsString, OsString)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StopRequest {
    None,
    /// Ask the processes to end, and kill them when the time limit has passed.
    Graceful,
    /// Kill them now.
    Force,
}

/// How to ask processes to end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Like Ctrl+C, and only for the process that AgentDesk started.
    Interrupt,
    /// For every process.
    Terminate,
}

/// Starts a program as a group that can be stopped as a whole. Its output has to be read from
/// `main.child`. Do not interrupt this, or the process is left without supervision.
pub async fn launch(
    containment: &Containment,
    run_id: &str,
    program: &Program,
    input: Stdio,
) -> Result<(MainProcess, Group), String> {
    let variables = program.environment.iter();
    let mut child = containment
        .command(
            run_id,
            &program.path,
            &program.arguments,
            variables.map(|(name, value)| (name.as_os_str(), value.as_os_str())),
        )
        .current_dir(&program.directory)
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("The program could not be started: {error}."))?;
    let mut main = MainProcess {
        // Taken out, because waiting for the process would close it.
        input: child.stdin.take(),
        child,
        status: None,
    };
    let group = containment.group(run_id);
    // Until it is in its scope, the process cannot be stopped together with its children.
    let deadline = Instant::now() + SCOPE_TIMEOUT;
    while !group.is_entered() && !main.has_ended() {
        if Instant::now() > deadline {
            let _ = main.child.kill().await;
            return Err("systemd did not put it into a scope in time.".to_owned());
        }
        main.wait_at_most(Duration::from_millis(5)).await;
    }
    Ok((main, group))
}

/// The process that AgentDesk started itself. It can end before others of the same group.
pub struct MainProcess {
    pub child: Child,
    pub input: Option<ChildStdin>,
    pub status: Option<ExitStatus>,
}

impl MainProcess {
    pub fn has_ended(&self) -> bool {
        self.status.is_some()
    }

    /// Its ID, as long as that cannot belong to another process.
    fn id(&self) -> Option<u32> {
        self.child.id()
    }

    /// Never returns if the process ended already.
    pub async fn wait(&mut self) -> ExitStatus {
        if self.has_ended() {
            std::future::pending::<()>().await;
        }
        let status = self.child.wait().await.unwrap_or_else(|error| {
            tracing::error!(%error, "could not read an exit status");
            ExitStatus::default()
        });
        self.status = Some(status);
        status
    }

    async fn wait_at_most(&mut self, limit: Duration) {
        let _ = timeout(limit, self.wait()).await;
    }
}

/// Ends all processes and returns when none is left. Each step has its own time limit. After the
/// last one, or when `is_forced` says so, the processes are killed. Returns whether they had to be.
pub async fn stop_group(
    group: &Group,
    mut main: Option<&mut MainProcess>,
    steps: &[(Ask, Duration)],
    is_forced: impl Fn() -> bool,
) -> bool {
    let mut steps = steps.iter();
    let mut deadline = Instant::now();
    let mut forced = false;
    loop {
        let leader = main.as_ref().and_then(|main| main.id());
        let target = group.clone();
        forced = forced || is_forced();
        if !forced && Instant::now() >= deadline {
            match steps.next() {
                Some((ask, limit)) => {
                    let ask = *ask;
                    deadline = Instant::now() + *limit;
                    let target = target.clone();
                    blocking(move || match ask {
                        Ask::Interrupt => target.interrupt(leader),
                        Ask::Terminate => target.terminate(leader),
                    })
                    .await;
                }
                None => forced = true,
            }
        }
        if forced {
            blocking(move || target.kill(leader)).await;
        }
        match &mut main {
            Some(main) if !main.has_ended() => main.wait_at_most(STOP_INTERVAL).await,
            _ => sleep(STOP_INTERVAL).await,
        }
        if main.as_ref().is_none_or(|main| main.has_ended()) {
            if is_empty(group).await {
                return forced;
            }
            // Nothing is left that an interrupt could reach.
            if steps
                .as_slice()
                .first()
                .is_some_and(|(ask, _)| *ask == Ask::Terminate)
            {
                deadline = Instant::now();
            }
        }
    }
}

pub async fn is_empty(group: &Group) -> bool {
    let group = group.clone();
    blocking(move || group.is_empty()).await.unwrap_or(false)
}

/// Returns `None` if the work panicked.
pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(work).await.ok()
}

/// Identifies the time since the computer was started.
pub fn boot_id() -> String {
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map(|id| id.trim().to_owned())
        .unwrap_or_default()
}
