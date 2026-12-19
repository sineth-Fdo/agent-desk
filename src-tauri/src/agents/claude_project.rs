//! Finds what Claude Code would use from a project if the user trusted it. Only reads files.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use crate::domain::text::reveal;

const MAX_FILE_BYTES: u64 = 1024 * 1024;

const SETTINGS: [&str; 2] = [".claude/settings.json", ".claude/settings.local.json"];
const SERVERS: &str = ".mcp.json";
/// Only text for the agent, or only used when the agent chooses to.
const GUIDANCE: [&str; 8] = [
    "CLAUDE.md",
    "CLAUDE.local.md",
    ".claude/CLAUDE.md",
    ".claude/rules",
    ".claude/skills",
    ".claude/commands",
    ".claude/agents",
    ".claude/workflows",
];
/// Settings other than hooks that run programs, load code, or allow tool calls.
const POWERFUL: [&str; 12] = [
    "apiKeyHelper",
    "awsAuthRefresh",
    "awsCredentialExport",
    "enableAllProjectMcpServers",
    "enabledMcpjsonServers",
    "enabledPlugins",
    "env",
    "extraKnownMarketplaces",
    "gcpAuthRefresh",
    "otelHeadersHelper",
    "permissions",
    "sandbox",
];

/// A program that a project's settings would run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectProgram {
    /// The event of a hook, or the name of a server.
    pub name: String,
    pub command: String,
    /// Relative to the project.
    pub file: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectConfiguration {
    pub hooks: Vec<ProjectProgram>,
    pub servers: Vec<ProjectProgram>,
    /// Names of other settings that matter for the decision, with their file.
    pub settings: Vec<String>,
    /// Instructions, skills and the like.
    pub guidance: Vec<String>,
    /// Files that exist but could not be understood.
    pub unreadable: Vec<String>,
}

/// Looks in the project and, if it is part of a larger repository, in the directories above it.
pub fn inspect(project: &Path, git_root: Option<&Path>) -> ProjectConfiguration {
    let mut found = ProjectConfiguration::default();
    let top = git_root.filter(|root| project.starts_with(root));
    let mut prefix = String::new();
    for directory in project.ancestors() {
        inspect_directory(directory, &prefix, &mut found);
        if top.is_none_or(|top| top == directory) {
            break;
        }
        prefix.push_str("../");
    }
    found
}

fn inspect_directory(directory: &Path, prefix: &str, found: &mut ProjectConfiguration) {
    for name in GUIDANCE {
        if directory.join(name).exists() {
            found.guidance.push(format!("{prefix}{name}"));
        }
    }
    for name in SETTINGS {
        let file = format!("{prefix}{name}");
        match read(&directory.join(name)) {
            Contents::Missing => {}
            Contents::Unreadable => found.unreadable.push(file),
            Contents::Json(settings) => {
                found.hooks.extend(hooks(&settings, &file));
                let powerful = POWERFUL.iter().filter(|name| !settings[**name].is_null());
                let powerful = powerful.map(|name| format!("{name} in {file}"));
                found.settings.extend(powerful);
            }
        }
    }
    let file = format!("{prefix}{SERVERS}");
    match read(&directory.join(SERVERS)) {
        Contents::Missing => {}
        Contents::Unreadable => found.unreadable.push(file),
        Contents::Json(json) => {
            let servers = json["mcpServers"].as_object().into_iter().flatten();
            found
                .servers
                .extend(servers.map(|(name, server)| ProjectProgram {
                    name: reveal(name),
                    command: command_line(server),
                    file: file.clone(),
                }));
        }
    }
}

/// `{ "hooks": { "<event>": [{ "hooks": [{ "command": … }] }] } }`
fn hooks(settings: &Value, file: &str) -> Vec<ProjectProgram> {
    let events = settings["hooks"].as_object().into_iter().flatten();
    events
        .flat_map(|(event, groups)| {
            let groups = groups.as_array().into_iter().flatten();
            let hooks = groups.flat_map(|group| group["hooks"].as_array().into_iter().flatten());
            hooks.map(move |hook| ProjectProgram {
                name: reveal(event),
                command: command_line(hook),
                file: file.to_owned(),
            })
        })
        .collect()
}

/// The command with its arguments, or the address of something that is not run on this computer.
fn command_line(program: &Value) -> String {
    let arguments = program["args"].as_array().into_iter().flatten();
    let parts: Vec<_> = ["command", "url", "prompt", "tool"]
        .iter()
        .find_map(|field| program[*field].as_str())
        .into_iter()
        .chain(arguments.filter_map(Value::as_str))
        .collect();
    if parts.is_empty() {
        // Better something unreadable than nothing.
        return reveal(&program.to_string());
    }
    reveal(&parts.join(" "))
}

enum Contents {
    Missing,
    Unreadable,
    Json(Value),
}

fn read(path: &Path) -> Contents {
    match fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Contents::Missing,
        // Opening a named pipe would block until something writes to it.
        Ok(file) if file.is_file() && file.len() <= MAX_FILE_BYTES => {}
        _ => return Contents::Unreadable,
    }
    let mut text = Vec::new();
    let read = File::open(path).and_then(|file| file.take(MAX_FILE_BYTES).read_to_end(&mut text));
    match read.map(|_| serde_json::from_slice(&text)) {
        Ok(Ok(json)) => Contents::Json(json),
        _ => Contents::Unreadable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_everything_that_matters_for_the_decision() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let project = root.join("apps/web");
        fs::create_dir_all(project.join(".claude/skills")).unwrap();
        fs::create_dir_all(root.join(".claude")).unwrap();
        fs::write(root.join("CLAUDE.md"), "Hello").unwrap();
        fs::write(
            project.join(".claude/settings.json"),
            r#"{ "model": "x", "env": { "TOKEN": "secret" }, "hooks": { "PreToolUse": [
                { "matcher": "*", "hooks": [{ "type": "command", "command": "./check.sh", "args": ["-v"] }] }
            ] } }"#,
        )
        .unwrap();
        fs::write(root.join(".claude/settings.local.json"), "{ not json").unwrap();
        fs::write(
            root.join(".mcp.json"),
            r#"{ "mcpServers": { "db": { "command": "npx", "args": ["db\u202e"], "env": { "KEY": "secret" } },
                "web": { "type": "http", "url": "https://example.com" } } }"#,
        )
        .unwrap();

        let found = inspect(&project, Some(root));
        let program = |name: &str, command: &str, file: &str| ProjectProgram {
            name: name.into(),
            command: command.into(),
            file: file.into(),
        };
        assert_eq!(
            found,
            ProjectConfiguration {
                hooks: vec![program(
                    "PreToolUse",
                    "./check.sh -v",
                    ".claude/settings.json"
                )],
                servers: vec![
                    program("db", r"npx db\u{202e}", "../../.mcp.json"),
                    program("web", "https://example.com", "../../.mcp.json"),
                ],
                settings: vec!["env in .claude/settings.json".into()],
                guidance: vec![".claude/skills".into(), "../../CLAUDE.md".into()],
                unreadable: vec!["../../.claude/settings.local.json".into()],
            }
        );
        assert!(!format!("{found:?}").contains("secret"));
    }

    #[test]
    fn looks_only_in_the_project_without_a_repository() {
        let directory = tempfile::tempdir().unwrap();
        let project = directory.path().join("web");
        fs::create_dir(&project).unwrap();
        fs::write(directory.path().join("CLAUDE.md"), "Hello").unwrap();
        assert_eq!(inspect(&project, None), ProjectConfiguration::default());
    }
}
