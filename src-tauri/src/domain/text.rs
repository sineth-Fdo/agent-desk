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

/// Returns at most `max` characters. The last one is an ellipsis if something was left out.
pub fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let kept: String = text.chars().take(max - 1).collect();
    format!("{}\u{2026}", kept.trim_end())
}

/// Makes characters visible that could hide or reorder other text, so that what the user reads is
/// what would be run.
pub fn reveal(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for character in text.chars() {
        if is_invisible(character) {
            shown.push_str(&format!("\\u{{{:x}}}", u32::from(character)));
        } else {
            shown.push(character);
        }
    }
    shown
}

fn is_invisible(character: char) -> bool {
    matches!(
        character,
        '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{3164}' | '\u{feff}'
            | '\u{ffa0}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{e0000}'..='\u{e007f}'
    ) || (character.is_control() && !matches!(character, '\n' | '\t'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_shortened() {
        assert_eq!(shorten("abc", 3), "abc");
        assert_eq!(shorten("abcd", 3), "ab\u{2026}");
        assert_eq!(shorten("a bcd", 3), "a\u{2026}");
    }

    #[test]
    fn text_cannot_hide_what_it_says() {
        assert_eq!(reveal("a\n\tb \u{e9}"), "a\n\tb \u{e9}");
        assert_eq!(reveal("ls\r\u{202e}x\u{200b}"), r"ls\u{d}\u{202e}x\u{200b}");
        assert_eq!(reveal("\u{1b}[8mrm"), r"\u{1b}[8mrm");
    }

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
