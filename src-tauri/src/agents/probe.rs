//! Finds out whether a runtime is installed and signed in, by asking its own program.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use super::{AgentRuntime, RuntimeStatus};
use crate::process::environment::{Environment, find_program};

const LIMIT: Duration = Duration::from_secs(10);

pub fn find(runtime: &dyn AgentRuntime, environment: &Environment) -> Option<PathBuf> {
    let path = environment.variables.get(OsStr::new("PATH"))?;
    find_program(runtime.program(), path, Path::new("/"))
}

pub async fn status(runtime: &dyn AgentRuntime, environment: &Environment) -> RuntimeStatus {
    let program = find(runtime, environment);
    let mut status = RuntimeStatus {
        name: runtime.name().to_owned(),
        program: program.as_ref().map(|path| path.display().to_string()),
        version: None,
        support: None,
        account: None,
    };
    if let Some(program) = program {
        let (version, account) = tokio::join!(
            output(&program, runtime.version_arguments(), environment),
            output(&program, runtime.account_arguments(), environment),
        );
        if let Some(version) = version.and_then(|text| runtime.parse_version(&text)) {
            status.version = Some(version.text);
            status.support = Some(version.support);
        }
        status.account = account.and_then(|text| runtime.parse_account(&text));
    }
    status
}

/// Not logged, because it can contain personal data. The exit code does not matter: it is not 0
/// when nobody is signed in.
async fn output(program: &Path, arguments: &[&str], environment: &Environment) -> Option<String> {
    let output = Command::new(program)
        .args(arguments)
        .env_clear()
        .envs(&environment.variables)
        .current_dir("/")
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(LIMIT, output).await.ok()?.ok()?;
    String::from_utf8(output.stdout).ok()
}
