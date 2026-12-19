use serde::Serialize;
use ts_rs::TS;

const MAX_NAME_LENGTH: usize = 100;

/// A registered directory. Everything except `id`, `name` and `path` is read from disk each time,
/// so it always describes the directory as it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub status: ProjectStatus,
    /// The repository's top directory. Differs from `path` when the project is part of a larger one.
    pub git_root: Option<String>,
    pub technologies: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ProjectStatus {
    Available,
    /// The directory was moved, deleted, or is on a disk that is not mounted.
    Missing,
    /// The directory exists, but this user cannot read it.
    Inaccessible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidName {
    #[error("Enter a name for the project.")]
    Empty,
    #[error("Use a name of at most {MAX_NAME_LENGTH} characters.")]
    TooLong,
    #[error("The name contains characters that cannot be displayed.")]
    ControlCharacter,
}

pub fn validate_name(name: &str) -> Result<String, InvalidName> {
    let name = name.trim();
    if name.is_empty() {
        Err(InvalidName::Empty)
    } else if name.chars().count() > MAX_NAME_LENGTH {
        Err(InvalidName::TooLong)
    } else if name.chars().any(char::is_control) {
        Err(InvalidName::ControlCharacter)
    } else {
        Ok(name.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_checked() {
        assert_eq!(
            validate_name("  FUSED Backend "),
            Ok("FUSED Backend".into())
        );
        assert_eq!(validate_name(" \t"), Err(InvalidName::Empty));
        assert_eq!(validate_name("a\nb"), Err(InvalidName::ControlCharacter));
        assert!(validate_name(&"é".repeat(MAX_NAME_LENGTH)).is_ok());
        assert_eq!(
            validate_name(&"a".repeat(MAX_NAME_LENGTH + 1)),
            Err(InvalidName::TooLong)
        );
    }
}
