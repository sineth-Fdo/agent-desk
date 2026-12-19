use std::collections::HashSet;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::text::{InvalidText, validate_name};

const STARTUP_TIMEOUT_MS: std::ops::RangeInclusive<u32> = 1_000..=3_600_000;
const STOP_TIMEOUT_MS: std::ops::RangeInclusive<u32> = 1_000..=300_000;

/// A command that runs in a project, as shown in lists. It leaves out the variables, because a
/// value belongs only in the form that edits it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Service {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub command: String,
    pub expected_port: Option<u16>,
    /// Only services of registered projects.
    pub depends_on: Vec<String>,
}

// No `Debug` on purpose: a variable can be a secret, and must not reach a log by accident.
/// Everything the user can edit. It is saved as a whole.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ServiceDetails {
    pub name: String,
    /// One line with quotes where needed, as in a terminal. No shell interprets it.
    pub command: String,
    /// Relative to the project. Empty for the project directory itself.
    pub working_subdir: String,
    /// Relative to the project.
    pub env_file: Option<String>,
    pub env: Vec<EnvVariable>,
    pub expected_port: Option<u16>,
    pub startup_timeout_ms: u32,
    pub stop_timeout_ms: u32,
    pub depends_on: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct EnvVariable {
    pub name: String,
    pub source: EnvSource,
    /// The value itself, or the name of the variable to copy.
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum EnvSource {
    Literal,
    /// Copied from the user's login environment when the service starts, and never stored.
    Inherit,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InvalidService {
    #[error(transparent)]
    Text(#[from] InvalidText),
    #[error("Enter a command.")]
    NoCommand,
    #[error("The command has a quote that is not closed.")]
    UnclosedQuote,
    #[error(
        "The command runs without a shell, so \u{201c}{0}\u{201d} has no effect. To use it, enter: bash -c '\u{2026}'"
    )]
    ShellSyntax(String),
    #[error("Enter \u{201c}{0}\u{201d} under Variables instead of in front of the command.")]
    VariableInCommand(String),
    #[error("The text contains characters that cannot be used in a command or variable.")]
    ControlCharacter,
    #[error("Enter the {0} relative to the project, without \u{201c}..\u{201d}.")]
    OutsideProject(&'static str),
    #[error(
        "\u{201c}{0}\u{201d} is not a variable name. Use letters, digits and underscores, and do not start with a digit."
    )]
    VariableName(String),
    #[error("The variable {0} is listed twice.")]
    DuplicateVariable(String),
    #[error("Enter a port from 1 to 65535.")]
    Port,
    #[error("Enter a startup time limit from 1 second to 1 hour.")]
    StartupTimeout,
    #[error("Enter a stop time limit from 1 second to 5 minutes.")]
    StopTimeout,
}

impl ServiceDetails {
    /// Checks the rules that do not need the project directory, which can be missing right now.
    pub fn validated(mut self) -> Result<Self, InvalidService> {
        self.name = validate_name(&self.name)?;
        self.command = join_command(&split_command(&self.command)?);
        self.working_subdir = inside_project(&self.working_subdir, "directory")?;
        self.env_file = match self.env_file.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(path) => Some(inside_project(path, "environment file")?),
        };
        let mut names = HashSet::new();
        for variable in &mut self.env {
            variable.name = variable_name(&variable.name)?;
            match variable.source {
                EnvSource::Inherit => variable.value = variable_name(&variable.value)?,
                EnvSource::Literal if variable.value.contains('\0') => {
                    return Err(InvalidService::ControlCharacter);
                }
                EnvSource::Literal => {}
            }
            if !names.insert(variable.name.clone()) {
                return Err(InvalidService::DuplicateVariable(variable.name.clone()));
            }
        }
        if self.expected_port == Some(0) {
            return Err(InvalidService::Port);
        }
        if !STARTUP_TIMEOUT_MS.contains(&self.startup_timeout_ms) {
            return Err(InvalidService::StartupTimeout);
        }
        if !STOP_TIMEOUT_MS.contains(&self.stop_timeout_ms) {
            return Err(InvalidService::StopTimeout);
        }
        self.depends_on.sort();
        self.depends_on.dedup();
        Ok(self)
    }
}

/// Splits a command into the program and its arguments, which are never passed to a shell.
pub fn split_command(command: &str) -> Result<Vec<String>, InvalidService> {
    if command.chars().any(char::is_control) {
        return Err(InvalidService::ControlCharacter);
    }
    let parts = shell_words::split(command).map_err(|_| InvalidService::UnclosedQuote)?;
    let program = parts.first().filter(|program| !program.is_empty());
    let program = program.ok_or(InvalidService::NoCommand)?;
    if let Some((name, _)) = program.split_once('=')
        && variable_name(name).is_ok()
    {
        return Err(InvalidService::VariableInCommand(program.clone()));
    }
    match parts.iter().find(|part| is_shell_operator(part)) {
        Some(operator) => Err(InvalidService::ShellSyntax(operator.clone())),
        None => Ok(parts),
    }
}

/// Without this check, `build && start` would silently pass "&&" and "start" to `build`.
fn is_shell_operator(part: &str) -> bool {
    let is_redirection = part
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .starts_with(['>', '<']);
    matches!(part, "&&" | "||" | "|" | "&") || part.ends_with(';') || is_redirection
}

pub fn join_command(parts: &[String]) -> String {
    shell_words::join(parts)
}

/// Removes redundant parts from a relative path. Symlinks are checked when the service starts.
fn inside_project(path: &str, what: &'static str) -> Result<String, InvalidService> {
    let mut parts = Vec::new();
    for part in Path::new(path.trim()).components() {
        match part {
            Component::Normal(part) => parts.extend(part.to_str()),
            Component::CurDir => {}
            _ => return Err(InvalidService::OutsideProject(what)),
        }
    }
    if path.contains(char::is_control) {
        return Err(InvalidService::ControlCharacter);
    }
    Ok(parts.join("/"))
}

fn variable_name(name: &str) -> Result<String, InvalidService> {
    let name = name.trim();
    let valid = !name.is_empty()
        && !name.starts_with(|first: char| first.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if valid {
        Ok(name.to_owned())
    } else {
        Err(InvalidService::VariableName(name.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details() -> ServiceDetails {
        ServiceDetails {
            name: "Web".into(),
            command: "bun run dev".into(),
            working_subdir: String::new(),
            env_file: None,
            env: Vec::new(),
            expected_port: None,
            startup_timeout_ms: 60_000,
            stop_timeout_ms: 10_000,
            depends_on: Vec::new(),
        }
    }

    fn error(change: impl FnOnce(&mut ServiceDetails)) -> InvalidService {
        let mut details = details();
        change(&mut details);
        details.validated().err().unwrap()
    }

    #[test]
    fn commands_become_a_program_and_arguments() {
        let split = |command| split_command(command);
        assert_eq!(
            split("  npm run dev -- --port '30 00' \"$HOME\" "),
            Ok(["npm", "run", "dev", "--", "--port", "30 00", "$HOME"]
                .map(String::from)
                .to_vec())
        );
        assert_eq!(split(" "), Err(InvalidService::NoCommand));
        assert_eq!(split("''"), Err(InvalidService::NoCommand));
        assert_eq!(split("echo 'a"), Err(InvalidService::UnclosedQuote));
        assert_eq!(split("echo \0"), Err(InvalidService::ControlCharacter));
        assert_eq!(
            split("npm run build && npm start"),
            Err(InvalidService::ShellSyntax("&&".into()))
        );
        for (command, operator) in [
            ("npm run build; npm start", "build;"),
            ("npm start 2>&1", "2>&1"),
            ("npm start >out.log", ">out.log"),
            ("sort <in.txt", "<in.txt"),
        ] {
            assert_eq!(
                split(command),
                Err(InvalidService::ShellSyntax(operator.into()))
            );
        }
        assert!(split("npm install 'left-pad@>1'").is_ok());
        assert_eq!(
            split("PORT=1 npm start"),
            Err(InvalidService::VariableInCommand("PORT=1".into()))
        );
        assert!(split("bash -c 'a && b | c'").is_ok());
    }

    #[test]
    fn a_saved_command_reads_back_the_same() {
        for command in ["bun run dev", "bash -c 'a && b'", "x 'it'\\''s'"] {
            let parts = split_command(command).unwrap();
            assert_eq!(split_command(&join_command(&parts)).unwrap(), parts);
        }
        assert_eq!(
            join_command(&split_command("bun run dev").unwrap()),
            "bun run dev"
        );
    }

    #[test]
    fn paths_must_stay_in_the_project() {
        let mut valid = details();
        valid.working_subdir = "./apps//web/".into();
        valid.env_file = Some("  ".into());
        let valid = valid.validated().ok().unwrap();
        assert_eq!(valid.working_subdir, "apps/web");
        assert_eq!(valid.env_file, None);

        for path in ["/etc", "..", "apps/../../x"] {
            assert_eq!(
                error(|details| details.working_subdir = path.into()),
                InvalidService::OutsideProject("directory")
            );
            assert_eq!(
                error(|details| details.env_file = Some(path.into())),
                InvalidService::OutsideProject("environment file")
            );
        }
    }

    #[test]
    fn variables_need_unique_valid_names() {
        let variable = |name: &str, source, value: &str| EnvVariable {
            name: name.into(),
            source,
            value: value.into(),
        };
        let literal = |name: &str| variable(name, EnvSource::Literal, "x");
        for name in ["", "1A", "A-B", "A=B", "É"] {
            assert_eq!(
                error(|details| details.env = vec![literal(name)]),
                InvalidService::VariableName(name.into())
            );
        }
        assert_eq!(
            error(|details| details.env = vec![literal("A"), literal(" A ")]),
            InvalidService::DuplicateVariable("A".into())
        );
        assert_eq!(
            error(|details| details.env = vec![variable("A", EnvSource::Inherit, "not a name")]),
            InvalidService::VariableName("not a name".into())
        );
    }

    #[test]
    fn numbers_have_limits() {
        assert_eq!(
            error(|details| details.expected_port = Some(0)),
            InvalidService::Port
        );
        assert_eq!(
            error(|details| details.startup_timeout_ms = 0),
            InvalidService::StartupTimeout
        );
        assert_eq!(
            error(|details| details.stop_timeout_ms = 300_001),
            InvalidService::StopTimeout
        );
    }
}
