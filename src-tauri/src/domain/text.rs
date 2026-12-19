//! Rules for text that the user enters.

const MAX_NAME_LENGTH: usize = 100;
const MAX_DESCRIPTION_LENGTH: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidText {
    #[error("Enter a name.")]
    NoName,
    #[error("Use a name of at most {MAX_NAME_LENGTH} characters.")]
    NameTooLong,
    #[error("Use a description of at most {MAX_DESCRIPTION_LENGTH} characters.")]
    DescriptionTooLong,
    #[error("The text contains characters that cannot be displayed.")]
    ControlCharacter,
}

/// Returns the name without surrounding spaces.
pub fn validate_name(name: &str) -> Result<String, InvalidText> {
    let name = name.trim();
    if name.is_empty() {
        Err(InvalidText::NoName)
    } else if name.chars().count() > MAX_NAME_LENGTH {
        Err(InvalidText::NameTooLong)
    } else if name.chars().any(char::is_control) {
        Err(InvalidText::ControlCharacter)
    } else {
        Ok(name.to_owned())
    }
}

/// Returns the description without surrounding space. It can be empty and have several lines.
pub fn validate_description(description: &str) -> Result<String, InvalidText> {
    let description = description.trim();
    if description.chars().count() > MAX_DESCRIPTION_LENGTH {
        Err(InvalidText::DescriptionTooLong)
    } else if description
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        Err(InvalidText::ControlCharacter)
    } else {
        Ok(description.to_owned())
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
        assert_eq!(validate_name(" \t"), Err(InvalidText::NoName));
        assert_eq!(validate_name("a\nb"), Err(InvalidText::ControlCharacter));
        assert!(validate_name(&"é".repeat(MAX_NAME_LENGTH)).is_ok());
        assert_eq!(
            validate_name(&"a".repeat(MAX_NAME_LENGTH + 1)),
            Err(InvalidText::NameTooLong)
        );
    }

    #[test]
    fn descriptions_can_be_empty_or_have_several_lines() {
        assert_eq!(validate_description("  \n"), Ok(String::new()));
        assert_eq!(validate_description(" a\n\tb "), Ok("a\n\tb".into()));
        assert_eq!(
            validate_description("a\u{1b}[31m"),
            Err(InvalidText::ControlCharacter)
        );
        assert_eq!(
            validate_description(&"a".repeat(MAX_DESCRIPTION_LENGTH + 1)),
            Err(InvalidText::DescriptionTooLong)
        );
    }
}
