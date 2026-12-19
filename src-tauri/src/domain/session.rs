//! Conversations with agents. A session consists of runs, one for each prompt.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::agent::PermissionMode;

const MAX_PROMPT_LENGTH: usize = 100_000;
const MAX_TITLE_LENGTH: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SessionState {
    /// There is no process. A prompt can be sent.
    Idle,
    Running,
    /// The agent waits for the user's decision.
    AwaitingApproval,
    Stopping,
    /// The last run failed. A prompt can still be sent.
    Failed,
    /// A process of an earlier AgentDesk session still runs. All that can be done is to stop it.
    Unknown,
}

impl SessionState {
    /// Whether the session has, or is about to have, a process.
    pub fn is_active(self) -> bool {
        !matches!(self, Self::Idle | Self::Failed)
    }

    pub fn can_become(self, next: Self) -> bool {
        use SessionState::{AwaitingApproval, Failed, Idle, Running, Stopping, Unknown};
        matches!(
            (self, next),
            (Idle | Failed, Running)
                | (Running, AwaitingApproval | Stopping | Idle | Failed)
                | (AwaitingApproval, Running | Stopping | Idle | Failed)
                // Failed: the rest of a run that ended badly had to be stopped first.
                | (Stopping, Idle | Failed)
                // Failed: what the processes did until they ended is not known.
                | (Unknown, Stopping | Failed)
                // Only when AgentDesk starts and finds what an earlier session left.
                | (Idle, Unknown)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum RunOutcome {
    Completed,
    Failed,
    /// The user stopped it, or closed AgentDesk.
    Stopped,
    /// AgentDesk was not there to see how it ended.
    Lost,
}

impl RunOutcome {
    /// As stored in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
            Self::Lost => "lost",
        }
    }

    /// The database allows no other values.
    pub fn from_stored(text: &str) -> Self {
        match text {
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "stopped" => Self::Stopped,
            _ => Self::Lost,
        }
    }
}

/// Why a run failed, where the UI can offer something other than trying again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RunErrorCode {
    NotInstalled,
    SpawnError,
    SignInRequired,
    /// The runtime no longer has the conversation, so it cannot be continued.
    ConversationNotFound,
    /// The runtime reported an error.
    AgentError,
    /// The process ended without a result.
    Exited,
    Lost,
}

impl RunErrorCode {
    const ALL: [Self; 7] = [
        Self::NotInstalled,
        Self::SpawnError,
        Self::SignInRequired,
        Self::ConversationNotFound,
        Self::AgentError,
        Self::Exited,
        Self::Lost,
    ];

    /// As stored in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotInstalled => "not_installed",
            Self::SpawnError => "spawn_error",
            Self::SignInRequired => "sign_in_required",
            Self::ConversationNotFound => "conversation_not_found",
            Self::AgentError => "agent_error",
            Self::Exited => "exited",
            Self::Lost => "lost",
        }
    }

    pub fn from_stored(text: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|code| code.as_str() == text)
            .unwrap_or(Self::AgentError)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct RunError {
    pub code: RunErrorCode,
    /// Written for the user.
    pub message: String,
}

impl RunError {
    pub fn new(code: RunErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn lost() -> Self {
        Self::new(
            RunErrorCode::Lost,
            "AgentDesk ended while this was running, so the result is not known. Check the project, then send a new prompt to continue.",
        )
    }
}

/// A tool call that the agent may make only if the user agrees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Approval {
    pub id: String,
    pub tool: String,
    /// One line: a command or a file path.
    pub summary: String,
    /// Everything that the tool was called with, for the user to judge. Never stored.
    pub detail: String,
    /// `detail` was too long to show completely.
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Decision {
    Allow,
    Deny,
}

/// What the runtime says about itself at the start of a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RuntimeInfo {
    pub model: String,
    pub version: String,
    /// Can differ from what was asked for, if the runtime does not allow it.
    pub permission_mode: String,
}

/// What is known about a session right now. It is never stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionStatus {
    pub session_id: String,
    pub state: SessionState,
    /// Grows with every change, so that a late message cannot replace a newer one.
    #[ts(type = "number")]
    pub version: u64,
    /// Set only in the `failed` state.
    pub error: Option<RunError>,
    pub approvals: Vec<Approval>,
    pub runtime: Option<RuntimeInfo>,
    /// When the agent was last heard of, in Unix milliseconds.
    #[ts(type = "number | null")]
    pub last_activity_at: Option<i64>,
}

impl SessionStatus {
    pub fn new(session_id: &str, state: SessionState) -> Self {
        Self {
            session_id: session_id.to_owned(),
            state,
            version: 0,
            error: None,
            approvals: Vec::new(),
            runtime: None,
            last_activity_at: None,
        }
    }
}

/// One step of a run, as shown to the user. Kept in memory only, because it can contain source code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
#[ts(export)]
pub enum Activity {
    Text {
        text: String,
        /// Set if a subagent did this. It is the `id` of the tool call that started it.
        parent: Option<String>,
    },
    ToolStarted {
        id: String,
        tool: String,
        summary: String,
        parent: Option<String>,
    },
    ToolFinished {
        id: String,
        failed: bool,
    },
    /// Something the user should know about the run itself, such as a retry.
    Notice {
        text: String,
    },
}

/// A conversation with an agent about a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Session {
    pub id: String,
    pub agent_id: String,
    pub agent_name: String,
    /// No new prompts can be sent, because the agent was deleted.
    pub agent_deleted: bool,
    pub project_id: String,
    pub title: String,
    /// Unix milliseconds.
    #[ts(type = "number")]
    pub last_activity_at: i64,
    /// How the latest run ended. `None` while there is none that ended.
    pub last_outcome: Option<RunOutcome>,
}

/// One prompt and what came of it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentRun {
    pub id: String,
    pub prompt: String,
    /// `None` while it runs.
    pub outcome: Option<RunOutcome>,
    pub error: Option<RunError>,
    /// The agent's final answer.
    pub result: Option<String>,
    #[ts(type = "number")]
    pub started_at: i64,
    #[ts(type = "number | null")]
    pub ended_at: Option<i64>,
}

/// Everything that is needed to run an agent once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRequest {
    /// The runtime's name for the conversation. A UUID.
    pub conversation_id: String,
    /// The conversation exists already.
    pub resume: bool,
    pub prompt: String,
    pub model: Option<String>,
    pub instructions: String,
    pub permission_mode: PermissionMode,
    /// The user agreed that the project's own agent settings are used.
    pub trusted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidPrompt {
    #[error("Enter what the agent should do.")]
    Empty,
    #[error("Use a prompt of at most {MAX_PROMPT_LENGTH} characters.")]
    TooLong,
}

/// Returns the prompt without surrounding space.
pub fn validate_prompt(prompt: &str) -> Result<String, InvalidPrompt> {
    let prompt = prompt.trim();
    if prompt.is_empty() {
        Err(InvalidPrompt::Empty)
    } else if prompt.chars().count() > MAX_PROMPT_LENGTH {
        Err(InvalidPrompt::TooLong)
    } else {
        Ok(prompt.to_owned())
    }
}

/// A session is named after its first prompt.
pub fn title_of(prompt: &str) -> String {
    let line = prompt.lines().map(str::trim).find(|line| !line.is_empty());
    super::text::shorten(line.unwrap_or_default(), MAX_TITLE_LENGTH)
}

#[cfg(test)]
mod tests {
    use super::SessionState::{self, *};
    use super::*;

    #[test]
    fn only_documented_transitions_are_possible() {
        let all = [Idle, Running, AwaitingApproval, Stopping, Failed, Unknown];
        let next = |state: SessionState| -> Vec<_> {
            all.into_iter()
                .filter(|next| state.can_become(*next))
                .collect()
        };
        assert_eq!(next(Idle), [Running, Unknown]);
        assert_eq!(next(Running), [Idle, AwaitingApproval, Stopping, Failed]);
        assert_eq!(next(AwaitingApproval), [Idle, Running, Stopping, Failed]);
        assert_eq!(next(Stopping), [Idle, Failed]);
        assert_eq!(next(Failed), [Running]);
        assert_eq!(next(Unknown), [Stopping, Failed]);
    }

    #[test]
    fn prompts_must_say_something() {
        assert_eq!(validate_prompt(" \n"), Err(InvalidPrompt::Empty));
        assert_eq!(validate_prompt(" a\nb "), Ok("a\nb".into()));
        let long = "a".repeat(MAX_PROMPT_LENGTH + 1);
        assert_eq!(validate_prompt(&long), Err(InvalidPrompt::TooLong));
    }

    #[test]
    fn a_title_is_the_first_line() {
        assert_eq!(title_of("\n  Fix the build \nIt fails."), "Fix the build");
        assert_eq!(title_of(&"é".repeat(200)).chars().count(), MAX_TITLE_LENGTH);
    }

    #[test]
    fn stored_names_can_be_read_again() {
        for code in RunErrorCode::ALL {
            assert_eq!(RunErrorCode::from_stored(code.as_str()), code);
        }
        use RunOutcome::{Completed, Failed, Lost, Stopped};
        for outcome in [Completed, Failed, Stopped, Lost] {
            assert_eq!(RunOutcome::from_stored(outcome.as_str()), outcome);
        }
    }
}
