//! Claude Code, run as `claude -p`. Based on its documented options and on output that was recorded
//! with the version below. See docs/ARCHITECTURE.md, section 5.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::claude_project::{self, ProjectConfiguration};
use super::{
    Account, AgentEvent, AgentRuntime, Finished, RunCommand, ToolCall, Version, VersionSupport,
};
use crate::domain::session::{Activity, Decision, RunError, RunErrorCode, RunRequest, RuntimeInfo};
use crate::domain::text::{reveal, shorten};

/// The latest version that AgentDesk was tested with.
const TESTED: [u32; 3] = [2, 1, 351];
/// The first one that denies a tool call if the bridge fails.
const OLDEST: [u32; 3] = [2, 1, 295];

/// In seconds. How long a permission request can wait for the user.
const APPROVAL_TIMEOUT: u32 = 24 * 60 * 60;
const MAX_SUMMARY_LENGTH: usize = 300;
const MAX_DETAIL_LENGTH: usize = 50_000;
const MAX_TEXT_LENGTH: usize = 50_000;

/// Set by Claude Code for the programs it runs. If AgentDesk was started by one of them, an agent
/// would otherwise take itself for a part of that session.
const PARENT_SESSION: &[&str] = &[
    "AI_AGENT",
    "CLAUDECODE",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SSE_PORT",
    "CLAUDE_EFFORT",
    "CLAUDE_PID",
];

pub struct ClaudeCode;

impl AgentRuntime for ClaudeCode {
    fn name(&self) -> &'static str {
        "Claude Code"
    }

    fn program(&self) -> &'static str {
        "claude"
    }

    fn version_arguments(&self) -> &'static [&'static str] {
        &["--version"]
    }

    /// The output is "2.1.351 (Claude Code)".
    fn parse_version(&self, output: &str) -> Option<Version> {
        let text = output.split_whitespace().next()?;
        let mut parts = text.split('.').map(|part| part.parse::<u32>().ok());
        let number = [parts.next()??, parts.next()??, parts.next()??];
        Some(Version {
            text: text.to_owned(),
            support: if number > TESTED {
                VersionSupport::Newer
            } else if number < OLDEST {
                VersionSupport::Older
            } else {
                VersionSupport::Supported
            },
        })
    }

    fn account_arguments(&self) -> &'static [&'static str] {
        &["auth", "status"]
    }

    fn parse_account(&self, output: &str) -> Option<Account> {
        let status: Value = serde_json::from_str(output).ok()?;
        let signed_in = status["loggedIn"].as_bool()?;
        Some(Account {
            signed_in,
            method: text(&status["authMethod"]).filter(|_| signed_in),
        })
    }

    fn sign_in_arguments(&self) -> &'static [&'static str] {
        &["auth", "login"]
    }

    /// Passes everything again for each run, because most of it is not restored with the
    /// conversation.
    fn build_run(&self, request: &RunRequest, bridge: &[String]) -> RunCommand {
        let (program, arguments) = bridge
            .split_first()
            .map_or(("", &[][..]), |(program, rest)| (program.as_str(), rest));
        let settings = json!({ "hooks": { "PermissionRequest": [{
            "matcher": "*",
            "hooks": [{
                "type": "command",
                "command": program,
                "args": arguments,
                "timeout": APPROVAL_TIMEOUT,
                "onFailure": "block",
            }],
        }]}});
        let conversation = if request.resume {
            "--resume"
        } else {
            "--session-id"
        };
        let sources = if request.trusted {
            "user,project,local"
        } else {
            "user"
        };
        let mut arguments: Vec<String> = [
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            conversation,
            &request.conversation_id,
            "--permission-mode",
            request.permission_mode.as_str(),
            "--setting-sources",
            sources,
            "--settings",
            &settings.to_string(),
        ]
        .map(str::to_owned)
        .into();
        // Written as one argument, so that the text cannot be taken for another option.
        if let Some(model) = &request.model {
            arguments.push(format!("--model={model}"));
        }
        if !request.instructions.is_empty() {
            arguments.push(format!("--append-system-prompt={}", request.instructions));
        }
        RunCommand {
            arguments,
            input: request.prompt.clone(),
            without: PARENT_SESSION,
        }
    }

    fn parse_line(&self, line: &str) -> Vec<AgentEvent> {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        match (message["type"].as_str(), message["subtype"].as_str()) {
            (Some("system"), Some("init")) => vec![AgentEvent::Started(RuntimeInfo {
                model: text(&message["model"]).unwrap_or_default(),
                version: text(&message["claude_code_version"]).unwrap_or_default(),
                permission_mode: text(&message["permissionMode"]).unwrap_or_default(),
            })],
            (Some("system"), Some("api_retry")) => vec![notice(retry_text(&message))],
            (Some("assistant"), _) => assistant(&message),
            (Some("user"), _) => tool_results(&message),
            (Some("result"), _) => vec![AgentEvent::Finished(finished(&message))],
            _ => Vec::new(),
        }
    }

    fn parse_approval(&self, request: &Value) -> Option<ToolCall> {
        let tool = text(&request["tool_name"])?;
        let empty = Map::new();
        let input = request["tool_input"].as_object().unwrap_or(&empty);
        let detail = reveal(&describe_input(&tool, input));
        let shown = shorten(&detail, MAX_DETAIL_LENGTH);
        Some(ToolCall {
            summary: summarize(&tool, &request["tool_input"]),
            truncated: shown != detail,
            detail: shown,
            tool: reveal(&tool),
        })
    }

    fn answer(&self, decision: Decision) -> String {
        let decision = match decision {
            Decision::Allow => json!({ "behavior": "allow" }),
            Decision::Deny => json!({
                "behavior": "deny",
                "message": "The user denied this.",
            }),
        };
        json!({ "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": decision,
        }})
        .to_string()
    }

    fn inspect_project(&self, project: &Path, git_root: Option<&Path>) -> ProjectConfiguration {
        claude_project::inspect(project, git_root)
    }
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn notice(text: String) -> AgentEvent {
    AgentEvent::Activity(Activity::Notice { text })
}

fn retry_text(message: &Value) -> String {
    let reason = match message["error"].as_str() {
        Some("rate_limit") => "A usage limit was reached.",
        Some("overloaded") => "The service is overloaded.",
        _ => "A request failed.",
    };
    let attempt = message["attempt"].as_u64().unwrap_or(1);
    format!("{reason} Trying again (attempt {attempt}).")
}

fn assistant(message: &Value) -> Vec<AgentEvent> {
    if let Some(error) = message["error"].as_str() {
        // The text comes again with the result.
        return match error {
            "authentication_failed" => vec![AgentEvent::Problem(RunErrorCode::SignInRequired)],
            _ => Vec::new(),
        };
    }
    let parent = text(&message["parent_tool_use_id"]);
    let blocks = message["message"]["content"].as_array();
    let steps = blocks
        .into_iter()
        .flatten()
        .filter_map(|block| match block["type"].as_str()? {
            "text" => {
                let text = block["text"].as_str()?.trim();
                (!text.is_empty()).then(|| Activity::Text {
                    text: shorten(text, MAX_TEXT_LENGTH),
                    parent: parent.clone(),
                })
            }
            "tool_use" => {
                let tool = text(&block["name"])?;
                Some(Activity::ToolStarted {
                    id: text(&block["id"])?,
                    summary: summarize(&tool, &block["input"]),
                    tool: reveal(&tool),
                    parent: parent.clone(),
                })
            }
            _ => None,
        });
    steps.map(AgentEvent::Activity).collect()
}

fn tool_results(message: &Value) -> Vec<AgentEvent> {
    let blocks = message["message"]["content"].as_array();
    let results = blocks.into_iter().flatten().filter_map(|block| {
        (block["type"] == "tool_result").then_some(())?;
        Some(Activity::ToolFinished {
            id: text(&block["tool_use_id"])?,
            failed: block["is_error"].as_bool().unwrap_or(false),
        })
    });
    results.map(AgentEvent::Activity).collect()
}

/// `subtype` is "success" even if the API reported an error, so only `is_error` counts.
fn finished(message: &Value) -> Finished {
    let failed = message["is_error"].as_bool().unwrap_or(false);
    let answer = text(&message["result"]).filter(|text| !text.trim().is_empty());
    let error = failed.then(|| {
        if message["startup_failure_reason"] == "resume_target_not_found" {
            return RunError::new(
                RunErrorCode::ConversationNotFound,
                "Claude Code no longer has this conversation. It deletes conversations after some time, 30 days by default. Start a new session to continue the work.",
            );
        }
        let errors = message["errors"].as_array().into_iter().flatten();
        let errors: Vec<_> = errors
            .filter_map(Value::as_str)
            // Meant for the developers of Claude Code.
            .filter(|error| !error.starts_with("[ede_diagnostic]"))
            .collect();
        let message = answer.clone().unwrap_or_else(|| errors.join("\n"));
        RunError::new(
            RunErrorCode::AgentError,
            if message.is_empty() {
                "Claude Code reported an error without saying which.".to_owned()
            } else {
                shorten(&message, MAX_TEXT_LENGTH)
            },
        )
    });
    Finished {
        text: answer.filter(|_| !failed),
        cost_usd: message["total_cost_usd"].as_f64(),
        error,
    }
}

/// The part of a tool's input that says most about what it does.
fn main_field(tool: &str) -> Option<&'static str> {
    Some(match tool {
        "Bash" | "Monitor" => "command",
        "Read" | "Edit" | "Write" => "file_path",
        "NotebookEdit" => "notebook_path",
        "Glob" | "Grep" => "pattern",
        "WebFetch" => "url",
        "WebSearch" => "query",
        "Skill" => "skill",
        "Task" | "Agent" => "description",
        _ => return None,
    })
}

/// One line about a tool call.
fn summarize(tool: &str, input: &Value) -> String {
    let main = main_field(tool).and_then(|field| input[field].as_str());
    let first_line = main.unwrap_or_default().trim().lines().next();
    let line = reveal(first_line.unwrap_or_default());
    let is_complete = main.is_none_or(|main| main.trim().lines().count() <= 1);
    let line = shorten(&line, MAX_SUMMARY_LENGTH);
    if is_complete {
        line
    } else {
        format!("{line} \u{2026}")
    }
}

/// Everything that the tool was called with. The most important part comes first.
fn describe_input(tool: &str, input: &Map<String, Value>) -> String {
    let main = main_field(tool);
    let mut parts = Vec::new();
    if let Some(value) = main.and_then(|field| input.get(field)) {
        parts.push(plain(value));
    }
    for (name, value) in input {
        if Some(name.as_str()) == main {
            continue;
        }
        let value = plain(value);
        parts.push(if value.contains('\n') {
            format!("{name}:\n{value}")
        } else {
            format!("{name}: {value}")
        });
    }
    parts.join("\n\n")
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}
