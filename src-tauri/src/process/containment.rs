//! Keeps track of every process that a run starts, including ones that detach from it.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
use serde::Serialize;
use tokio::process::Command;
use ts_rs::TS;
use uuid::Uuid;

use super::environment::find_program;

const CGROUP_ROOT: &str = "/sys/fs/cgroup";
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
/// Set for every managed process. Children inherit it.
const MARKER: &str = "AGENTDESK_RUN_ID";
/// Without it, systemd writes the whole command line to the system log, with any secret in it.
const DESCRIPTION: &str = "--description=AgentDesk run";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ContainmentKind {
    /// Each run has its own systemd scope. The kernel keeps track of its processes.
    Scope,
    /// Without a systemd user session, processes are found by an environment variable. One that
    /// clears its environment is missed.
    Marker,
}

#[derive(Debug, Clone)]
pub enum Containment {
    Scope {
        systemd_run: PathBuf,
        /// Newer versions need this so that they never replace `$` in arguments.
        options: &'static [&'static str],
        /// The cgroup directory in which the scopes of this user are created.
        parent: PathBuf,
    },
    Marker,
}

impl Containment {
    /// Starts a trivial command in a scope to find out whether and where scopes work.
    pub async fn detect() -> Self {
        let systemd_run = std::env::var_os("PATH")
            .and_then(|path| find_program("systemd-run", &path, Path::new("/")));
        if let Some(systemd_run) = systemd_run {
            for options in [&["--expand-environment=no"][..], &[]] {
                if let Some(parent) = probe(&systemd_run, options).await {
                    return Self::Scope {
                        systemd_run,
                        options,
                        parent,
                    };
                }
            }
        }
        tracing::warn!("systemd scopes are not available, so containment is reduced");
        Self::Marker
    }

    pub fn kind(&self) -> ContainmentKind {
        match self {
            Self::Scope { .. } => ContainmentKind::Scope,
            Self::Marker => ContainmentKind::Marker,
        }
    }

    /// A command that runs `program` as part of the run. Environment variables of the program must
    /// be set before this is called on a fresh command, so they are passed here.
    pub fn command<'a>(
        &self,
        run_id: &str,
        program: &Path,
        arguments: &[String],
        environment: impl IntoIterator<Item = (&'a OsStr, &'a OsStr)>,
    ) -> Command {
        let mut command = match self {
            Self::Scope {
                systemd_run,
                options,
                ..
            } => {
                let mut command = Command::new(systemd_run);
                command
                    .args(["--user", "--scope", "--collect", "--quiet"])
                    .args(*options)
                    .arg(format!("--unit={}", unit_name(run_id)))
                    .arg(DESCRIPTION)
                    .arg("--")
                    .arg(program);
                command
            }
            Self::Marker => Command::new(program),
        };
        command
            .args(arguments)
            .env_clear()
            .envs(environment)
            .env(MARKER, run_id)
            // Ctrl+C in the terminal that AgentDesk was started from must not reach the service.
            .process_group(0);
        command
    }

    pub fn group(&self, run_id: &str) -> Group {
        match self {
            Self::Scope { parent, .. } => Group::Cgroup(parent.join(unit_name(run_id))),
            Self::Marker => Group::marked(run_id),
        }
    }

    /// Finds processes of an earlier run. Checks both ways, because the earlier AgentDesk session
    /// may have used the other one.
    pub fn find_survivors(&self, run_id: &str) -> Option<Group> {
        [self.group(run_id), Group::marked(run_id)]
            .into_iter()
            .find(|group| !group.is_empty())
    }
}

async fn probe(systemd_run: &Path, options: &[&str]) -> Option<PathBuf> {
    let unit = unit_name(&format!("probe-{}", Uuid::now_v7()));
    let output = Command::new(systemd_run)
        .args(["--user", "--scope", "--collect", "--quiet"])
        .args(options)
        .args([&format!("--unit={unit}"), DESCRIPTION])
        .args(["--", "cat", "/proc/self/cgroup"])
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(PROBE_TIMEOUT, output)
        .await
        .ok()?
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let parent = unified_cgroup(&text)?
        .strip_suffix(&unit)?
        .trim_matches('/');
    let parent = Path::new(CGROUP_ROOT).join(parent);
    // Added in Linux 5.14. Without it, there is no way to kill all processes at once.
    parent.join("cgroup.kill").exists().then_some(parent)
}

fn unit_name(run_id: &str) -> String {
    format!("agentdesk-{run_id}.scope")
}

/// The cgroup v2 path in the contents of `/proc/<pid>/cgroup`.
fn unified_cgroup(text: &str) -> Option<&str> {
    text.lines().find_map(|line| line.strip_prefix("0::"))
}

/// All processes of one run. The methods read `/proc` or `/sys`, so call them from a blocking
/// thread if there can be many processes.
#[derive(Debug, Clone)]
pub enum Group {
    Cgroup(PathBuf),
    /// The exact environment entry that marks the processes.
    Marker(Vec<u8>),
}

impl Group {
    fn marked(run_id: &str) -> Self {
        Self::Marker(format!("{MARKER}={run_id}").into_bytes())
    }

    /// Whether the process that was started is in the group. systemd moves it there a moment after
    /// the start. If it ended before that, its scope would stay behind empty.
    pub fn is_entered(&self) -> bool {
        match self {
            Self::Cgroup(_) => !self.is_empty(),
            Self::Marker(_) => true,
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            // Includes nested groups and ignores processes that ended but were not collected.
            Self::Cgroup(path) => match fs::read_to_string(path.join("cgroup.events")) {
                Ok(events) => events.lines().any(|line| line == "populated 0"),
                // systemd removes the scope when it is empty.
                Err(error) => {
                    matches!(
                        error.raw_os_error(),
                        Some(code) if code == rustix::io::Errno::NODEV.raw_os_error()
                    ) || error.kind() == ErrorKind::NotFound
                }
            },
            Self::Marker(_) => self.members().is_empty(),
        }
    }

    pub fn members(&self) -> BTreeSet<i32> {
        let mut members = BTreeSet::new();
        match self {
            Self::Cgroup(path) => collect_members(path, &mut members),
            Self::Marker(_) => {
                members.extend(all_processes().filter(|pid| self.contains(*pid)));
            }
        }
        members
    }

    pub fn contains(&self, pid: i32) -> bool {
        match self {
            Self::Cgroup(path) => fs::read_to_string(format!("/proc/{pid}/cgroup"))
                .ok()
                .and_then(|text| {
                    let cgroup = unified_cgroup(&text)?.trim_start_matches('/');
                    Some(Path::new(CGROUP_ROOT).join(cgroup).starts_with(path))
                })
                .unwrap_or(false),
            Self::Marker(marker) => fs::read(format!("/proc/{pid}/environ")).is_ok_and(|environ| {
                environ
                    .split(|byte| *byte == 0)
                    .any(|entry| entry == marker)
            }),
        }
    }

    /// Asks only the process that AgentDesk started to stop what it is doing.
    pub fn interrupt(&self, leader: Option<u32>) {
        self.send(Signal::INT, leader, std::iter::empty());
    }

    /// Asks every process to end.
    pub fn terminate(&self, leader: Option<u32>) {
        self.send(Signal::TERM, leader, self.members());
    }

    /// Ends every process immediately. Call it until the group is empty: with a marker, a process
    /// that is being started right now can be missed.
    pub fn kill(&self, leader: Option<u32>) {
        if let Self::Cgroup(path) = self {
            match fs::write(path.join("cgroup.kill"), "1") {
                Ok(()) => return,
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => tracing::warn!(%error, "could not kill a scope"),
            }
        }
        self.send(Signal::KILL, leader, self.members());
    }

    /// `leader` is the process that AgentDesk started, if it was not collected yet. Its ID cannot
    /// have been reused, so it needs no check.
    fn send(&self, signal: Signal, leader: Option<u32>, targets: impl IntoIterator<Item = i32>) {
        let leader = leader.and_then(|pid| i32::try_from(pid).ok());
        let mut targets: BTreeSet<i32> = targets.into_iter().collect();
        targets.extend(leader);
        for pid in targets {
            // Opened before the check: if the process ends and its ID is reused, the handle still
            // refers to the old process, and nothing else can be hit.
            let Some(handle) = Pid::from_raw(pid)
                .and_then(|process| pidfd_open(process, PidfdFlags::empty()).ok())
            else {
                continue;
            };
            if leader == Some(pid) || self.contains(pid) {
                let _ = pidfd_send_signal(handle, signal);
            }
        }
    }
}

fn collect_members(cgroup: &Path, members: &mut BTreeSet<i32>) {
    let text = fs::read_to_string(cgroup.join("cgroup.procs")).unwrap_or_default();
    members.extend(text.lines().filter_map(|line| line.parse::<i32>().ok()));
    for entry in fs::read_dir(cgroup).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            collect_members(&entry.path(), members);
        }
    }
}

pub fn all_processes() -> impl Iterator<Item = i32> {
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
}
