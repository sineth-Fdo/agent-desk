//! Reads the `NAME=value` lines of environment files, the way most tools for such files do.
//!
//! A value can be quoted with `"`, `'` or `` ` ``, and can then have several lines. `${NAME}` is
//! replaced, except between `'` or `` ` ``. A `$` on its own is kept, because tools disagree about
//! it, and passwords can contain one.

/// A line that cannot be read. It is not shown, because it can contain a secret.
#[derive(Debug, PartialEq, Eq)]
pub struct InvalidLine {
    /// The last variable before the line.
    pub after: Option<String>,
}

/// `inherited` looks up variables that an earlier line did not set.
pub fn parse(
    text: &str,
    inherited: impl Fn(&str) -> Option<String>,
) -> Result<Vec<(String, String)>, InvalidLine> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut variables: Vec<(String, String)> = Vec::new();
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let (line, following) = split_line(rest);
        if is_blank(line) {
            rest = following;
            continue;
        }
        let Some((name, value)) = line.split_once('=').and_then(|(name, _)| {
            let value = &rest[name.len() + 1..];
            Some((variable_name(name)?, value))
        }) else {
            return Err(InvalidLine {
                after: variables.pop().map(|(name, _)| name),
            });
        };
        let lookup = |name: &str| {
            let mut earlier = variables.iter().rev();
            let value = earlier.find(|(known, _)| known == name);
            value.map_or_else(|| inherited(name), |(_, value)| Some(value.clone()))
        };
        let (value, after) = quoted(value, &lookup).unwrap_or_else(|| {
            let (value, after) = split_line(value);
            (expand(without_comment(value), false, &lookup), after)
        });
        variables.push((name.to_owned(), value));
        rest = after;
    }
    Ok(variables)
}

fn split_line(text: &str) -> (&str, &str) {
    text.split_once('\n').unwrap_or((text, ""))
}

fn is_blank(line: &str) -> bool {
    let line = line.trim_start();
    line.is_empty() || line.starts_with('#')
}

fn variable_name(text: &str) -> Option<&str> {
    let text = text.trim();
    let name = text
        .strip_prefix("export")
        .filter(|rest| rest.starts_with([' ', '\t']))
        .map_or(text, str::trim_start);
    let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
    let starts_well = !name.starts_with(|c: char| c.is_ascii_digit());
    (!name.is_empty() && starts_well && name.chars().all(valid)).then_some(name)
}

/// Returns the value and what follows its line, or `None` if the value is not quoted as a whole.
fn quoted<'a>(
    text: &'a str,
    lookup: &impl Fn(&str) -> Option<String>,
) -> Option<(String, &'a str)> {
    let text = text.trim_start_matches([' ', '\t']);
    let quote = text.chars().next().filter(|c| "\"'`".contains(*c))?;
    let content = &text[1..];
    let mut escaped = false;
    let end = content.find(|c| {
        let ends = c == quote && !escaped;
        escaped = quote == '"' && c == '\\' && !escaped;
        ends
    })?;
    let (line, following) = split_line(&content[end + 1..]);
    let content = &content[..end];
    let value = match quote {
        '"' => expand(content, true, lookup),
        _ => content.to_owned(),
    };
    is_blank(line).then_some((value, following))
}

/// A `#` begins a comment only after a space, so that colors and URLs stay complete.
fn without_comment(line: &str) -> &str {
    let comment = line
        .match_indices('#')
        .find(|(at, _)| line[..*at].ends_with([' ', '\t']));
    comment.map_or(line, |(at, _)| &line[..at]).trim()
}

/// Replaces `${NAME}`, and sequences such as `\n` if `escapes` is set. A name that is not set is
/// replaced by nothing.
fn expand(text: &str, escapes: bool, lookup: &impl Fn(&str) -> Option<String>) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['\\', '$']) {
        result.push_str(&rest[..at]);
        rest = &rest[at..];
        let mut characters = rest.chars();
        let first = characters.next();
        let second = characters.next();
        let replaced = match (first, second) {
            (Some('\\'), Some('$')) => Some('$'),
            (Some('\\'), Some('n')) if escapes => Some('\n'),
            (Some('\\'), Some('r')) if escapes => Some('\r'),
            (Some('\\'), Some('t')) if escapes => Some('\t'),
            (Some('\\'), Some(same @ ('\\' | '"'))) if escapes => Some(same),
            _ => None,
        };
        if let Some(replaced) = replaced {
            result.push(replaced);
            rest = &rest[2..];
        } else if let Some((name, after)) = rest
            .strip_prefix("${")
            .and_then(|reference| reference.split_once('}'))
            .filter(|(name, _)| variable_name(name) == Some(name))
        {
            result.push_str(&lookup(name).unwrap_or_default());
            rest = after;
        } else {
            result.extend(first);
            rest = &rest[1..];
        }
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Vec<(String, String)>, InvalidLine> {
        parse(text, |name| (name == "HOME").then(|| "/home/me".to_owned()))
    }

    fn value(text: &str) -> String {
        let variables = read(text).unwrap_or_else(|_| panic!("{text:?} was refused"));
        assert_eq!(variables.len(), 1, "{text:?}");
        assert_eq!(variables[0].0, "A");
        variables[0].1.clone()
    }

    #[test]
    fn values_are_read_as_written() {
        for (text, expected) in [
            ("A=1", "1"),
            ("export A = 1  ", "1"),
            ("A=", ""),
            ("A=a b", "a b"),
            ("A=a=b", "a=b"),
            ("A=it's", "it's"),
            ("A={\"k\": 1}", "{\"k\": 1}"),
            ("A=c:\\new", "c:\\new"),
            ("A=#fff", "#fff"),
            ("A=http://x/#top", "http://x/#top"),
            ("A=x # comment", "x"),
            ("A= # comment", ""),
            ("A=\u{e9}\u{20ac}", "\u{e9}\u{20ac}"),
        ] {
            assert_eq!(value(text), expected, "{text:?}");
        }
    }

    #[test]
    fn quotes_keep_spaces_comments_and_lines() {
        for (text, expected) in [
            ("A=' x # y ' # comment", " x # y "),
            ("A=\"one\ntwo\"", "one\ntwo"),
            ("A=\"one\\ntwo\\\\ \\\"x\\\"\"", "one\ntwo\\ \"x\""),
            ("A='one\\ntwo'", "one\\ntwo"),
            ("A=`it's \"x\"`", "it's \"x\""),
            // Not quoted as a whole.
            ("A=\"x\" y", "\"x\" y"),
            ("A='open", "'open"),
        ] {
            assert_eq!(value(text), expected, "{text:?}");
        }
    }

    #[test]
    fn only_names_in_braces_are_replaced() {
        for (text, expected) in [
            ("A=pa$word$", "pa$word$"),
            ("A=${HOME}/bin", "/home/me/bin"),
            ("A=\"${HOME}\"", "/home/me"),
            ("A='${HOME}'", "${HOME}"),
            ("A=\\${HOME}", "${HOME}"),
            ("A=x${ABSENT}y", "xy"),
            ("A=${HOME:-x}", "${HOME:-x}"),
            ("A=${", "${"),
        ] {
            assert_eq!(value(text), expected, "{text:?}");
        }
        let variables = read("PORT=1\nPORT=2\nHOME=x\nURL=:${PORT}${HOME}").unwrap();
        assert_eq!(variables[3].1, ":2x", "the latest line counts");
    }

    #[test]
    fn files_can_have_other_line_ends_comments_and_a_mark_at_the_start() {
        let variables = read("\u{feff}# first\r\n\r\nA=1\r\n  # second\r\nB='x\r\ny'\r\n").unwrap();
        let expected = [("A", "1"), ("B", "x\ny")];
        assert_eq!(
            variables,
            expected.map(|(k, v)| (k.to_owned(), v.to_owned()))
        );
    }

    #[test]
    fn an_invalid_line_is_located_but_not_shown() {
        for (text, after) in [
            ("hunter2", None),
            ("A=1\nhunter2", Some("A")),
            ("A=1\n1B=2", Some("A")),
            ("=1", None),
        ] {
            let after = after.map(str::to_owned);
            assert_eq!(read(text), Err(InvalidLine { after }), "{text:?}");
        }
    }
}
