//! The environment services run in.
//!
//! Applications started from the desktop do not see what shell startup files set up, such as the
//! `PATH` entries of nvm or bun. So the login shell is asked once. The values can be secrets: they
//! stay in memory and are never logged or sent to the UI.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use uuid::Uuid;

use super::containment::Containment;

const MAX_OUTPUT_BYTES: u64 = 4 * 1024 * 1024;

/// Describe the shell that was asked, not the user's environment.
const SHELL_INTERNAL: &[&str] = &["_", "OLDPWD", "PWD", "SHLVL", "AGENTDESK_RUN_ID"];

/// Has no `Debug` on purpose, so that it cannot be logged by accident.
#[derive(Clone)]
pub struct Environment {
    pub variables: HashMap<OsString, OsString>,
    /// Why the login shell could not be used. The variables are then AgentDesk's own.
    pub problem: Option<String>,
}

impl Environment {
    pub fn inherited(problem: Option<String>) -> Self {
        Self {
            variables: without_internal(std::env::vars_os()),
            problem,
        }
    }

    pub async fn from_login_shell(containment: &Containment, limit: Duration) -> Self {
        match std::env::var_os("SHELL") {
            Some(shell) => Self::from_shell(Path::new(&shell), containment, limit).await,
            None => Self::inherited(Some("No login shell is configured.".to_owned())),
        }
    }

    async fn from_shell(shell: &Path, containment: &Containment, limit: Duration) -> Self {
        let name = shell.display();
        match ask(shell, containment, limit).await {
            Ok(variables) => Self {
                variables,
                problem: None,
            },
            Err(problem) => {
                tracing::warn!(shell = %name, problem, "using the inherited environment");
                Self::inherited(Some(format!("The login shell {name} {problem}.")))
            }
        }
    }
}

async fn ask(
    shell: &Path,
    containment: &Containment,
    limit: Duration,
) -> Result<HashMap<OsString, OsString>, &'static str> {
    // Startup files can print anything, so the part that matters is put between two markers.
    let id = Uuid::now_v7().to_string();
    // Not the run ID, because that is part of the environment.
    let marker = Uuid::now_v7().to_string();
    let script = format!("printf '%s' '{marker}'; /usr/bin/env -0; printf '%s' '{marker}'");
    // An interactive shell tries to take over the terminal, which would suspend it if AgentDesk
    // was started from one. In a session of its own it has no terminal.
    let arguments = ["-w", &shell.to_string_lossy(), "-ilc", &script].map(str::to_owned);
    let own: Vec<_> = std::env::vars_os().collect();
    let environment = own.iter().map(|(k, v)| (k.as_os_str(), v.as_os_str()));
    let mut child = containment
        .command(&id, Path::new("/usr/bin/setsid"), &arguments, environment)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "could not be started")?;

    let output = child.stdout.take().ok_or("could not be read")?;
    let result = tokio::time::timeout(limit, read_between(output, marker.as_bytes()))
        .await
        .unwrap_or(Err("did not finish in time"));
    // Startup files can leave something running in the background, such as a stuck command.
    let group = containment.group(&id);
    let leader = child.id();
    let _ = tokio::task::spawn_blocking(move || group.kill(leader)).await;
    let _ = child.wait().await;
    result.map(|entries| parse(&entries))
}

/// Returns as soon as the second marker was read. The shell can take longer to end, or never do so.
async fn read_between(
    output: impl AsyncRead + Unpin,
    marker: &[u8],
) -> Result<Vec<u8>, &'static str> {
    let find = |text: &[u8]| text.windows(marker.len()).position(|part| part == marker);
    let mut output = output.take(MAX_OUTPUT_BYTES);
    let mut text = Vec::new();
    loop {
        let read = output.read_buf(&mut text).await.unwrap_or(0);
        if let Some(start) = find(&text) {
            let entries = &text[start + marker.len()..];
            if let Some(end) = find(entries) {
                return Ok(entries[..end].to_vec());
            }
        }
        if read == 0 {
            return Err("did not return its environment");
        }
    }
}

fn parse(entries: &[u8]) -> HashMap<OsString, OsString> {
    without_internal(entries.split(|byte| *byte == 0).filter_map(|entry| {
        let separator = entry.iter().position(|byte| *byte == b'=')?;
        let (name, value) = (&entry[..separator], &entry[separator + 1..]);
        (!name.is_empty()).then(|| {
            (
                OsStr::from_bytes(name).to_owned(),
                OsStr::from_bytes(value).to_owned(),
            )
        })
    }))
}

fn without_internal(
    variables: impl Iterator<Item = (OsString, OsString)>,
) -> HashMap<OsString, OsString> {
    variables
        .filter(|(name, _)| !SHELL_INTERNAL.iter().any(|internal| name == internal))
        .collect()
}

/// Finds a program the way a shell does: a name is looked up in `path`, and anything with a slash
/// is relative to `directory`.
pub fn find_program(program: &str, path: &OsStr, directory: &Path) -> Option<PathBuf> {
    let is_program = |candidate: &PathBuf| {
        candidate
            .metadata()
            .is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
    };
    if program.contains('/') {
        return Some(directory.join(program)).filter(is_program);
    }
    std::env::split_paths(path)
        .map(|entry| directory.join(entry).join(program))
        .find(is_program)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Instant;

    use super::*;

    /// A shell that does something before it runs the script, as startup files do.
    fn ask_shell(startup: &str, limit: Duration) -> (Environment, Duration) {
        let directory = tempfile::tempdir().unwrap();
        let shell = directory.path().join("shell");
        fs::write(&shell, format!("#!/bin/bash\n{startup}\neval \"$2\"\n")).unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o700)).unwrap();
        let started = Instant::now();
        let environment = tauri::async_runtime::block_on(Environment::from_shell(
            &shell,
            &Containment::Marker,
            limit,
        ));
        (environment, started.elapsed())
    }

    fn value(environment: &Environment, name: &str) -> Option<OsString> {
        environment.variables.get(OsStr::new(name)).cloned()
    }

    #[test]
    fn startup_files_can_set_variables_and_print_anything() {
        let startup = "echo Welcome; export ADDED=$'two\\nlines'; export PATH=/opt/tools:$PATH";
        let (environment, _) = ask_shell(startup, Duration::from_secs(10));
        assert_eq!(environment.problem, None);
        assert_eq!(value(&environment, "ADDED"), Some("two\nlines".into()));
        let path = value(&environment, "PATH").unwrap();
        assert!(path.to_str().unwrap().starts_with("/opt/tools:"));
        assert_eq!(value(&environment, "SHLVL"), None);
        assert_eq!(value(&environment, "AGENTDESK_RUN_ID"), None);
    }

    #[test]
    fn a_background_process_does_not_delay_the_result() {
        let (environment, elapsed) = ask_shell("sleep 30 &", Duration::from_secs(10));
        assert_eq!(environment.problem, None);
        assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    }

    #[test]
    fn a_shell_that_hangs_or_fails_is_reported() {
        let (hanging, elapsed) = ask_shell("sleep 30", Duration::from_millis(300));
        assert!(hanging.problem.unwrap().contains("did not finish in time"));
        assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
        // AgentDesk's own environment is used instead.
        assert!(hanging.variables.contains_key(OsStr::new("PATH")));

        let (failing, _) = ask_shell("exit 1", Duration::from_secs(10));
        assert!(failing.problem.unwrap().contains("did not return"));
    }

    #[test]
    fn programs_are_found_like_in_a_shell() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("tool");
        fs::write(&file, "").unwrap();
        let path = directory.path().as_os_str();
        let find = |program| find_program(program, path, directory.path());
        assert_eq!(find("tool"), None, "not executable");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(find("tool").as_deref(), Some(&*file));
        assert!(find("./tool").is_some());
        assert_eq!(find("absent"), None);
    }
}
