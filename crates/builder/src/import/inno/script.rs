//! The form of the scripts: sections with settings or with one thing per line, and constants in braces.

use crate::import::preprocessor::Line;
use std::collections::HashMap;

/// One line of a section such as `[Files]`.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub line: String,
    /// Names are in lower case.
    pub values: Vec<(String, String)>,
}

impl Entry {
    pub fn get(&self, name: &str) -> &str {
        self.values.iter().find(|(n, _)| n == name).map_or("", |(_, value)| value)
    }

    pub fn has(&self, name: &str) -> bool {
        !self.get(name).is_empty()
    }

    pub fn flag(&self, name: &str) -> bool {
        self.get("flags").split_whitespace().any(|flag| flag.eq_ignore_ascii_case(name))
    }

    /// The command as people would write it.
    pub fn command(&self) -> String {
        format!("{} {}", self.get("filename"), self.get("parameters")).trim().to_owned()
    }
}

#[derive(Default)]
pub struct Script {
    /// `[Setup]`: the name in lower case, the value and the line.
    pub setup: Vec<(String, String, String)>,
    /// Sections with one thing per line. Their names are in lower case.
    pub entries: HashMap<String, Vec<Entry>>,
    /// `[CustomMessages]`: the language, if there is one, the name in lower case and the text.
    pub texts: Vec<(String, String, String)>,
    /// Lines that change texts of the wizard.
    pub messages: Vec<String>,
    pub code: Vec<Line>,
}

impl Script {
    pub fn new(lines: Vec<Line>) -> Script {
        let mut script = Script::default();
        let mut section = String::new();
        for Line { place, text } in lines {
            let clean = text.trim();
            if let Some(name) = clean.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
                section = name.trim().to_lowercase();
                continue;
            }
            if section == "code" {
                script.code.push(Line { place, text });
                continue;
            }
            if clean.is_empty() || clean.starts_with(';') {
                continue;
            }
            let setting =
                clean.split_once('=').map(|(name, value)| (name.trim().to_lowercase(), value.trim()));
            match (section.as_str(), setting) {
                ("setup", Some((name, value))) => {
                    let quoted = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
                    script.setup.push((name, quoted.unwrap_or(value).trim().to_owned(), place));
                }
                ("custommessages", Some((name, value))) => {
                    let (language, name) = name.split_once('.').unwrap_or(("", &name));
                    script.texts.push((language.to_owned(), name.to_owned(), value.to_owned()));
                }
                ("messages", Some(_)) => script.messages.push(place),
                ("setup" | "custommessages" | "messages" | "langoptions", _) => {}
                _ => {
                    let entry = Entry { line: place, values: parameters(clean) };
                    script.entries.entry(section.clone()).or_default().push(entry);
                }
            }
        }
        script
    }

    /// Every value outside of the code with its line.
    pub fn values(&self) -> impl Iterator<Item = (&str, &str)> {
        let settings = self.setup.iter().map(|(_, value, line)| (value.as_str(), line.as_str()));
        let entries = self.entries.values().flatten();
        settings
            .chain(entries.flat_map(|e| e.values.iter().map(|(_, value)| (value.as_str(), e.line.as_str()))))
    }
}

/// `Name: value; Other: "a; b"` with names in lower case.
fn parameters(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = text.trim_start();
    while let Some((name, after)) = rest.split_once(':') {
        let after = after.trim_start();
        let (value, next) = match after.strip_prefix('"') {
            Some(inner) => {
                // Two quotation marks stand for one.
                let mut value = String::new();
                let mut chars = inner.char_indices().peekable();
                let mut end = inner.len();
                while let Some((i, c)) = chars.next() {
                    if c != '"' {
                        value.push(c);
                    } else if chars.next_if(|(_, next)| *next == '"').is_some() {
                        value.push('"');
                    } else {
                        end = i + 1;
                        break;
                    }
                }
                (value, inner[end..].split_once(';').map_or("", |(_, next)| next))
            }
            None => {
                let (value, next) = after.split_once(';').unwrap_or((after, ""));
                (value.trim().to_owned(), next)
            }
        };
        out.push((name.trim().to_lowercase(), value));
        rest = next.trim_start();
    }
    out
}

/// Part of a text: either as it is, or a constant such as `{app}` without its braces.
#[derive(Debug, PartialEq)]
pub enum Piece<'a> {
    Text(&'a str),
    Constant(&'a str),
}

pub fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        if start > 0 {
            out.push(Piece::Text(&rest[..start]));
        }
        let inner = &rest[start + 1..];
        if let Some(after) = inner.strip_prefix('{') {
            out.push(Piece::Text("{"));
            rest = after;
            continue;
        }
        // Constants can contain others.
        let mut depth = 1;
        let end = inner.char_indices().find(|(_, c)| {
            depth += i32::from(*c == '{') - i32::from(*c == '}');
            depth == 0
        });
        let Some((end, _)) = end else {
            out.push(Piece::Text(&rest[start..]));
            return out;
        };
        out.push(Piece::Constant(&inner[..end]));
        rest = &inner[end + 1..];
    }
    if !rest.is_empty() {
        out.push(Piece::Text(rest));
    }
    out
}

/// Splits at every sign that is not inside of a constant.
pub fn split_outside(text: &str, sign: char) -> Vec<&str> {
    let mut depth = 0;
    text.split(|c: char| {
        depth += i32::from(c == '{') - i32::from(c == '}');
        c == sign && depth == 0
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_taken_apart() {
        let text = r#"Source: "a; ""b"".txt"; DestDir: {app} ; Flags: x Y;Empty: """#;
        let entry = Entry { line: "1".into(), values: parameters(text) };
        assert_eq!((entry.get("source"), entry.get("destdir")), ("a; \"b\".txt", "{app}"));
        assert!(entry.flag("y") && !entry.flag("z") && !entry.has("empty") && !entry.has("other"));
        assert_eq!(parameters("no parameter"), []);
    }

    #[test]
    fn constants_are_found() {
        use Piece::{Constant, Text};
        assert_eq!(pieces("{app}\\x"), [Constant("app"), Text("\\x")]);
        assert_eq!(pieces("{{GUID}"), [Text("{"), Text("GUID}")]);
        assert_eq!(pieces("a{cm:Name,{app},b}"), [Text("a"), Constant("cm:Name,{app},b")]);
        assert_eq!(pieces("{open"), [Text("{open")]);
        assert_eq!(split_outside("cm:Name,{cm:A,b},c", ','), ["cm:Name", "{cm:A,b}", "c"]);
    }
}
