//! Messages about a project: what is wrong, where, and how to fix it.

use serde::Serialize;
use std::fmt::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Nothing can be built until this is solved.
    Error,
    /// The installer works, but probably not as intended.
    Warning,
    /// A suggestion.
    Hint,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Hint => "hint",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    /// The setting it is about, for example `files[0].from`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub field: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    /// Can be applied automatically.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}

/// Position in the project file, both counted from one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Place {
    pub line: usize,
    pub column: usize,
    /// Number of characters to underline.
    pub length: usize,
}

/// Sets one field to a new value.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Fix {
    pub title: String,
    pub field: String,
    /// The new value as TOML, for example `"notes"` or `true`.
    pub value: String,
}

impl Diagnostic {
    pub fn new(severity: Severity, field: impl Into<String>, message: impl Into<String>) -> Self {
        Diagnostic {
            severity,
            message: message.into(),
            field: field.into(),
            help: None,
            fix: None,
            place: None,
        }
    }

    pub fn error(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, field, message)
    }

    pub fn warning(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, field, message)
    }

    pub fn hint(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Hint, field, message)
    }

    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn fix(mut self, title: impl Into<String>, value: impl Into<String>) -> Self {
        self.fix = Some(Fix { title: title.into(), field: self.field.clone(), value: value.into() });
        self
    }

    /// The message with the affected line, ready for the terminal.
    pub fn render(&self, file: &str, text: &str) -> String {
        let mut out = format!("{}: {}\n", self.severity.label(), self.message);
        if let Some(place) = self.place {
            let line = text.lines().nth(place.line - 1).unwrap_or_default().trim_end();
            let gutter = " ".repeat(place.line.to_string().len());
            let _ = writeln!(out, "{gutter}--> {file}:{}:{}", place.line, place.column);
            let _ = writeln!(out, "{gutter} |\n{} | {line}", place.line);
            let left = line.chars().count().saturating_sub(place.column - 1).max(1);
            let marker = "^".repeat(place.length.clamp(1, left));
            let _ = writeln!(out, "{gutter} | {}{marker}", " ".repeat(place.column - 1));
        }
        if let Some(help) = &self.help {
            let _ = writeln!(out, "  help: {help}");
        }
        out
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.severity.label(), self.message)
    }
}

/// The most similar word, if there is one that could be a typing mistake.
pub fn similar<'a>(word: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let word = word.to_lowercase();
    candidates
        .into_iter()
        .map(|c| (distance(&word, &c.to_lowercase()), c))
        .min_by_key(|(d, _)| *d)
        .filter(|(d, c)| *d <= 1 + word.len().min(c.len()) / 4)
        .map(|(_, c)| c)
}

/// Number of single-letter changes between two words; swapped neighbours count as one.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut rows = vec![(0..=b.len()).collect::<Vec<_>>()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let change = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (rows[i - 1][j] + 1).min(row[j - 1] + 1).min(rows[i - 1][j - 1] + change);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            row.push(best);
        }
        rows.push(row);
    }
    rows[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_only_plausible_words() {
        let known = ["name", "version", "publisher"];
        assert_eq!(similar("verison", known), Some("version"));
        assert_eq!(similar("Name", known), Some("name"));
        assert_eq!(similar("colour", known), None);
    }

    #[test]
    fn underlines_the_right_spot() {
        let mut d = Diagnostic::error("app.main", "not found").help("look again");
        d.place = Some(Place { line: 2, column: 8, length: 7 });
        let expected = "error: not found\n --> x.toml:2:8\n  |\n2 | main = \"notes\"\n  |        ^^^^^^^\n  help: look again\n";
        assert_eq!(d.render("x.toml", "[app]\nmain = \"notes\"\n"), expected);
    }
}
