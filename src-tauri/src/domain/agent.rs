use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::text::{InvalidText, validate_name};

/// They become one argument of a program, and Linux limits its length.
const MAX_INSTRUCTIONS_LENGTH: usize = 20_000;
const MAX_MODEL_LENGTH: usize = 100;

/// What an agent may do without asking. A mode that never asks is not offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PermissionMode {
    /// Asks before it changes files or runs commands that are not harmless.
    Default,
    /// Changes files in the project without asking.
    AcceptEdits,
    /// Reads and plans, but changes nothing.
    Plan,
}

impl PermissionMode {
    /// As stored in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::AcceptEdits => "acceptEdits",
            Self::Plan => "plan",
        }
    }

    /// The database allows no other values. If there is one anyway, asking is the safe choice.
    pub fn from_stored(text: &str) -> Self {
        match text {
            "acceptEdits" => Self::AcceptEdits,
            "plan" => Self::Plan,
            _ => Self::Default,
        }
    }
}

/// What the user enters about an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct AgentDetails {
    pub name: String,
    /// `None` leaves the choice to the runtime.
    pub model: Option<String>,
    /// Added to what the runtime tells the model by itself. Can be empty.
    pub instructions: String,
    pub permission_mode: PermissionMode,
}

/// A role that can be given to sessions, such as "Backend Developer".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Agent {
    pub id: String,
    #[serde(flatten)]
    pub details: AgentDetails,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidAgent {
    #[error(transparent)]
    Name(#[from] InvalidText),
    #[error("Enter a model name such as \u{201c}sonnet\u{201d}, or leave the field empty.")]
    Model,
    #[error("Use instructions of at most {MAX_INSTRUCTIONS_LENGTH} characters.")]
    InstructionsTooLong,
    #[error("The instructions contain characters that cannot be displayed.")]
    InstructionsControlCharacter,
}

impl AgentDetails {
    pub fn validated(self) -> Result<Self, InvalidAgent> {
        let name = validate_name(&self.name)?;
        let model = self.model.map(|model| model.trim().to_owned());
        let model = model.filter(|model| !model.is_empty());
        if model.as_deref().is_some_and(|model| !is_model_name(model)) {
            return Err(InvalidAgent::Model);
        }
        let instructions = self.instructions.trim().to_owned();
        if instructions.chars().count() > MAX_INSTRUCTIONS_LENGTH {
            return Err(InvalidAgent::InstructionsTooLong);
        }
        if instructions
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            return Err(InvalidAgent::InstructionsControlCharacter);
        }
        Ok(Self {
            name,
            model,
            instructions,
            permission_mode: self.permission_mode,
        })
    }
}

/// Model names become an argument, so one must not be mistaken for an option.
fn is_model_name(model: &str) -> bool {
    model.len() <= MAX_MODEL_LENGTH
        && model.starts_with(|first: char| first.is_ascii_alphanumeric())
        && model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._:/@[]".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details(model: Option<&str>, instructions: &str) -> AgentDetails {
        AgentDetails {
            name: " Backend Developer ".into(),
            model: model.map(Into::into),
            instructions: instructions.into(),
            permission_mode: PermissionMode::Default,
        }
    }

    #[test]
    fn details_are_trimmed() {
        let valid = details(Some("  "), " Write tests.\n\tAlways. \n")
            .validated()
            .unwrap();
        assert_eq!(valid.name, "Backend Developer");
        assert_eq!(valid.model, None);
        assert_eq!(valid.instructions, "Write tests.\n\tAlways.");
    }

    #[test]
    fn only_names_are_accepted_as_a_model() {
        for model in ["sonnet", "claude-haiku-5-5", "opus[1m]", "us.vendor/x:0"] {
            assert!(details(Some(model), "").validated().is_ok(), "{model}");
        }
        for model in ["--dangerously-skip-permissions", "a b", "a\nb", "é"] {
            let result = details(Some(model), "").validated();
            assert_eq!(result, Err(InvalidAgent::Model), "{model}");
        }
    }

    #[test]
    fn instructions_have_limits() {
        let long = "a".repeat(MAX_INSTRUCTIONS_LENGTH + 1);
        assert_eq!(
            details(None, &long).validated(),
            Err(InvalidAgent::InstructionsTooLong)
        );
        assert_eq!(
            details(None, "a\0b").validated(),
            Err(InvalidAgent::InstructionsControlCharacter)
        );
    }

    #[test]
    fn permission_modes_survive_storage() {
        use PermissionMode::{AcceptEdits, Default, Plan};
        for mode in [Default, AcceptEdits, Plan] {
            assert_eq!(PermissionMode::from_stored(mode.as_str()), mode);
        }
        assert_eq!(PermissionMode::from_stored("bypassPermissions"), Default);
    }
}
