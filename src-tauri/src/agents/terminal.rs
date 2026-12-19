//! Opens the user's terminal, for things that a runtime has to settle with the user directly.

use std::ffi::OsStr;
use std::path::Path;
use std::process::Stdio;

use tokio::process::Command;

use crate::process::environment::{Environment, find_program};

/// Terminals and the arguments that come before the command. The first one follows the user's
/// choice on systems that have it.
const TERMINALS: &[(&str, &[&str])] = &[
    ("xdg-terminal-exec", &[]),
    ("x-terminal-emulator", &["-e"]),
    ("gnome-terminal", &["--"]),
    ("ptyxis", &["--"]),
    ("konsole", &["-e"]),
    ("xfce4-terminal", &["-x"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("foot", &[]),
    ("wezterm", &["start", "--"]),
    ("xterm", &["-e"]),
];

/// Returns `false` if no terminal could be started. The terminal belongs to the user, so AgentDesk
/// does not stop it.
pub async fn open(environment: &Environment, program: &Path, arguments: &[&str]) -> bool {
    let variables = &environment.variables;
    let path = variables
        .get(OsStr::new("PATH"))
        .cloned()
        .unwrap_or_default();
    for (terminal, before) in TERMINALS {
        let Some(terminal) = find_program(terminal, &path, Path::new("/")) else {
            continue;
        };
        let started = Command::new(terminal)
            .args(*before)
            .arg(program)
            .args(arguments)
            .env_clear()
            .envs(variables)
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn();
        match started {
            Ok(mut child) => {
                // Only collects it when it ends.
                tauri::async_runtime::spawn(async move { child.wait().await });
                return true;
            }
            Err(error) => tracing::warn!(%error, "a terminal could not be started"),
        }
    }
    false
}
