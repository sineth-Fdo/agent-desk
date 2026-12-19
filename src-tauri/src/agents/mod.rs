//! Runs coding agents. A runtime knows one agent program: how to start it, and what its output
//! means. Everything else is the same for all of them: processes, states, approvals and records.

mod activity;
mod approvals;
pub mod bridge;
pub mod claude_code;
pub mod claude_project;
pub mod probe;
mod session_run;
pub mod sessions;
pub mod terminal;

use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

pub use activity::ActivityBatch;
use claude_project::ProjectConfiguration;

use crate::domain::session::{Activity, Decision, RunError, RunErrorCode, RunRequest, RuntimeInfo};

/// Describes an agent program. Does not start anything, so that every runtime gets the same
/// containment and shutdown, and can be tested with recorded output.
pub trait AgentRuntime: Send + Sync {
    /// For messages to the user.
    fn name(&self) -> &'static str;
    /// Looked up in the `PATH` of the login environment.
    fn program(&self) -> &'static str;
    fn version_arguments(&self) -> &'static [&'static str];
    fn parse_version(&self, output: &str) -> Option<Version>;
    fn account_arguments(&self) -> &'static [&'static str];
    /// Keeps only what AgentDesk needs. The output can contain personal data.
    fn parse_account(&self, output: &str) -> Option<Account>;
    /// Runs in the user's terminal.
    fn sign_in_arguments(&self) -> &'static [&'static str];
    /// `bridge` is the command that forwards a permission request to AgentDesk.
    fn build_run(&self, request: &RunRequest, bridge: &[String]) -> RunCommand;
    /// Returns nothing for lines that do not matter or are not understood.
    fn parse_line(&self, line: &str) -> Vec<AgentEvent>;
    fn parse_approval(&self, request: &Value) -> Option<ToolCall>;
    /// What the bridge has to print for this decision.
    fn answer(&self, decision: Decision) -> String;
    /// What would be used from the project if the user trusted it. Reads files.
    fn inspect_project(&self, project: &Path, git_root: Option<&Path>) -> ProjectConfiguration;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunCommand {
    pub arguments: Vec<String>,
    /// The prompt goes to the standard input, because arguments are visible to other users.
    pub input: String,
    /// Variables that must not be passed on.
    pub without: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    /// From now on, the conversation exists.
    Started(RuntimeInfo),
    Activity(Activity),
    /// Why the run is about to fail.
    Problem(RunErrorCode),
    Finished(Finished),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    pub error: Option<RunError>,
    pub text: Option<String>,
    pub cost_usd: Option<f64>,
}

/// A tool call that needs the user's permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub tool: String,
    pub summary: String,
    pub detail: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub text: String,
    pub support: VersionSupport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum VersionSupport {
    Supported,
    /// Newer than the latest one that AgentDesk was tested with.
    Newer,
    /// Lacks something that AgentDesk needs.
    Older,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Account {
    pub signed_in: bool,
    /// How the runtime is signed in, in its own words. Decides who pays for the usage.
    pub method: Option<String>,
}

/// Whether agents can be run, for the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RuntimeStatus {
    pub name: String,
    /// Where the program is. `None` if it was not found.
    pub program: Option<String>,
    pub version: Option<String>,
    pub support: Option<VersionSupport>,
    /// `None` if it could not be found out.
    pub account: Option<Account>,
}
