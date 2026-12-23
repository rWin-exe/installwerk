//! Placeholders such as `{app}` or `{answer:port}` in paths and texts.

use std::fmt;

/// What is wrong with a text that contains placeholders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mistake {
    /// Name of the placeholder and the whole text.
    Unknown(String, String),
    NotClosed(String),
    NotOpened(String),
    Empty(String),
}

impl fmt::Display for Mistake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Mistake::Unknown(name, text) => write!(f, "unknown placeholder {{{name}}} in \"{text}\""),
            Mistake::NotClosed(text) => write!(f, "a closing brace is missing in \"{text}\""),
            Mistake::NotOpened(text) => {
                write!(f, "an opening brace is missing in \"{text}\"; write }}}} for a plain brace")
            }
            Mistake::Empty(text) => write!(f, "empty placeholder {{}} in \"{text}\""),
        }
    }
}

impl std::error::Error for Mistake {}

type Result<T> = std::result::Result<T, Mistake>;

/// Folders that differ between systems and are known only on the target computer. The second value is the
/// explanation shown to authors of projects.
pub const FOLDERS: &[(&str, &str)] = &[
    ("app", "installation folder"),
    ("programs", "folder that contains all programs"),
    ("home", "personal folder of the user"),
    ("desktop", "desktop"),
    ("documents", "documents of the user"),
    ("config", "settings of programs"),
    ("data", "data of programs"),
    ("bin", "folder for commands"),
    ("temp", "temporary files"),
];

/// Replaces every placeholder using `lookup`. `{{` and `}}` stand for single braces.
pub fn expand(input: &str, mut lookup: impl FnMut(&str) -> Option<String>) -> Result<String> {
    let mut out = String::with_capacity(input.len());
    for part in parse(input)? {
        match part {
            Part::Literal(s) => out.push_str(&s),
            Part::Name(name) => match lookup(&name) {
                Some(value) => out.push_str(&value),
                None => return Err(Mistake::Unknown(name, input.to_owned())),
            },
        }
    }
    Ok(out)
}

/// Protects braces in a text that is inserted into a pattern.
pub fn escape(text: &str) -> String {
    text.replace('{', "{{").replace('}', "}}")
}

/// The names of all placeholders in a text, in order of appearance.
pub fn names(input: &str) -> Result<Vec<String>> {
    Ok(parse(input)?
        .into_iter()
        .filter_map(|p| match p {
            Part::Name(n) => Some(n),
            Part::Literal(_) => None,
        })
        .collect())
}

enum Part {
    Literal(String),
    Name(String),
}

fn parse(input: &str) -> Result<Vec<Part>> {
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                literal.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                literal.push('}');
            }
            '{' => {
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some('{') | None => return Err(Mistake::NotClosed(input.to_owned())),
                        Some(c) => name.push(c),
                    }
                }
                if name.trim().is_empty() {
                    return Err(Mistake::Empty(input.to_owned()));
                }
                if !literal.is_empty() {
                    parts.push(Part::Literal(std::mem::take(&mut literal)));
                }
                parts.push(Part::Name(name));
            }
            '}' => return Err(Mistake::NotOpened(input.to_owned())),
            c => literal.push(c),
        }
    }
    if !literal.is_empty() {
        parts.push(Part::Literal(literal));
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &str) -> Result<String> {
        expand(s, |n| match n {
            "app" => Some("/opt/notes".into()),
            "answer:port" => Some("8080".into()),
            _ => None,
        })
    }

    #[test]
    fn replaces_names_and_keeps_doubled_braces() {
        assert_eq!(run("{app}/bin?{answer:port}").unwrap(), "/opt/notes/bin?8080");
        assert_eq!(run("a {{literal}} brace").unwrap(), "a {literal} brace");
        assert_eq!(names("{a}/{b}").unwrap(), ["a", "b"]);
    }

    #[test]
    fn explains_mistakes() {
        assert!(run("{nope}").unwrap_err().to_string().contains("{nope}"));
        for broken in ["{app", "app}", "{}", "{a{b}}"] {
            assert!(run(broken).is_err(), "{broken}");
        }
    }
}
