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

/// The program that looks for updates. It only exists if the project offers them.
pub const UPDATER: &str = "updater";

/// Whether people want to delete their settings as well: `true` or `false`. Nobody knows that before uninstalling,
/// so only commands that take something back can use it.
pub const DELETE_SETTINGS: &str = "delete_settings";

/// Replaces every placeholder using `lookup`. `{{` and `}}` stand for single braces.
pub fn expand(input: &str, lookup: impl FnMut(&str) -> Option<String>) -> Result<String> {
    build(input, lookup, str::to_owned)
}

/// Like [`expand`], but the result is a pattern again: doubled braces stay doubled, and `lookup` may return placeholders
/// that somebody else replaces later.
pub fn refine(input: &str, lookup: impl FnMut(&str) -> Option<String>) -> Result<String> {
    build(input, lookup, escape)
}

fn build(
    input: &str,
    mut lookup: impl FnMut(&str) -> Option<String>,
    literal: impl Fn(&str) -> String,
) -> Result<String> {
    let mut out = String::with_capacity(input.len());
    for part in parse(input)? {
        match part {
            Part::Literal(s) => out.push_str(&literal(&s)),
            Part::Name(name) => match lookup(&name) {
                Some(value) => out.push_str(&value),
                None => return Err(Mistake::Unknown(name, input.to_owned())),
            },
        }
    }
    Ok(out)
}

/// A pattern for people: placeholders stay as they are, and doubled braces become single ones.
pub fn readable(pattern: &str) -> String {
    expand(pattern, |name| Some(format!("{{{name}}}"))).unwrap_or_else(|_| pattern.to_owned())
}

/// The real name of a file inside of the installation folder, for example `bin/notes` for `{app}/bin/notes`.
pub fn inside_app(pattern: &str) -> Option<String> {
    pattern.strip_prefix("{app}/").map(readable)
}

/// Replaces only the placeholders that `lookup` knows. All other braces stay, because the text may be a file
/// in which braces have a meaning of their own.
pub fn expand_known(input: &str, mut lookup: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let name = rest[1..].split_once('}').map(|(name, _)| name);
        let valid = |c: char| c.is_ascii_alphanumeric() || ":_-".contains(c);
        match name.filter(|n| !n.is_empty() && n.chars().all(valid)).and_then(|n| Some((n, lookup(n)?))) {
            Some((name, value)) => {
                out.push_str(&value);
                rest = &rest[name.len() + 2..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// Paths on Windows contain backslashes, and people may answer with quotes. Both must not break the file.
pub fn escape_for(ending: &str, value: &str) -> String {
    match ending {
        "json" | "toml" | "yaml" | "yml" | "js" => {
            let quoted = serde_json::to_string(value).unwrap_or_default();
            quoted[1..quoted.len() - 1].to_owned()
        }
        "xml" | "config" | "html" | "plist" => {
            let pairs = [("&", "&amp;"), ("<", "&lt;"), (">", "&gt;"), ("\"", "&quot;")];
            pairs.iter().fold(value.to_owned(), |text, (from, to)| text.replace(from, to))
        }
        _ => value.to_owned(),
    }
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
    fn braces_in_names_survive_several_steps() {
        let name = "my {app} {{x}}.txt";
        let pattern = format!("{{app}}/{}", escape(name));
        let step = refine(&pattern, |n| Some(format!("{{{n}}}"))).unwrap();
        assert_eq!(step, pattern);
        assert_eq!(run(&step).unwrap(), format!("/opt/notes/{name}"));
        assert_eq!((readable(&step), inside_app(&step)), (format!("{{app}}/{name}"), Some(name.to_owned())));
        assert_eq!(inside_app("{config}/x"), None);
    }

    #[test]
    fn values_fit_the_format_of_the_file() {
        assert_eq!(escape_for("json", "C:\\a \"b\""), "C:\\\\a \\\"b\\\"");
        assert_eq!(escape_for("xml", "a & <b>"), "a &amp; &lt;b&gt;");
        assert_eq!(escape_for("ini", "C:\\a"), "C:\\a");
    }

    #[test]
    fn files_keep_their_own_braces() {
        let lookup = |n: &str| match n {
            "app" => Some("/opt/notes".to_owned()),
            "answer:port" => Some("8080".to_owned()),
            _ => None,
        };
        for (text, expected) in [
            ("{ \"port\": {answer:port}, \"x\": {} }", "{ \"port\": 8080, \"x\": {} }"),
            ("a {b} {{app}} {app", "a {b} {/opt/notes} {app"),
            ("fn main() { {answer:port} }", "fn main() { 8080 }"),
        ] {
            assert_eq!(expand_known(text, lookup), expected);
        }
    }

    #[test]
    fn explains_mistakes() {
        assert!(run("{nope}").unwrap_err().to_string().contains("{nope}"));
        for broken in ["{app", "app}", "{}", "{a{b}}"] {
            assert!(run(broken).is_err(), "{broken}");
        }
    }
}
