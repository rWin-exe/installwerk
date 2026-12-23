//! Messages about a project: what is wrong, where, and how to fix it.

use installwerk_core::placeholder::Mistake;
use serde::{Serialize, Serializer};
use std::{
    fmt::{self, Write},
    io,
};

/// A sentence with gaps (`{}`), so that the Studio can translate it as a whole.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Phrase {
    pub text: &'static str,
    pub values: Vec<String>,
}

/// Makes a [`Phrase`]: `say!("\"{}\" does not exist", name)`.
#[macro_export]
macro_rules! say {
    ($text:expr $(, $value:expr)* $(,)?) => {
        $crate::diagnostic::Phrase { text: $text, values: vec![$($value.to_string()),*] }
    };
}
pub(crate) use say;

impl Phrase {
    /// Fills the gaps of a translation. `{}` stands for the next value, `{1}` for the second one.
    pub fn fill(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut next = 0;
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let gap = rest[start + 1..].split_once('}').and_then(|(name, after)| {
                let position = if name.is_empty() { next } else { name.parse().ok()? };
                Some((self.values.get(position)?, after))
            });
            match gap {
                Some((value, after)) => {
                    out.push_str(value);
                    next += 1;
                    rest = after;
                }
                None => {
                    out.push('{');
                    rest = &rest[start + 1..];
                }
            }
        }
        out + rest
    }
}

impl fmt::Display for Phrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.fill(self.text))
    }
}

impl std::error::Error for Phrase {}

/// A failure with an explanation that the Studio can translate.
#[derive(Debug)]
struct Explained {
    message: Phrase,
    cause: anyhow::Error,
}

impl fmt::Display for Explained {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message.fmt(f)
    }
}

impl std::error::Error for Explained {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.cause.as_ref())
    }
}

/// Like `context` of `anyhow`, but the Studio can translate the explanation.
pub trait Explain<T> {
    fn explain(self, message: impl FnOnce() -> Phrase) -> anyhow::Result<T>;
}

impl<T, E: Into<anyhow::Error>> Explain<T> for Result<T, E> {
    fn explain(self, message: impl FnOnce() -> Phrase) -> anyhow::Result<T> {
        self.map_err(|e| Explained { message: message(), cause: e.into() }.into())
    }
}

/// What went wrong, from the outside to the inside, as far as possible in sentences that can be translated.
pub fn causes(error: &anyhow::Error) -> Vec<Phrase> {
    let phrase = |cause: &(dyn std::error::Error + 'static)| {
        if let Some(explained) = cause.downcast_ref::<Explained>() {
            return explained.message.clone();
        }
        // The systems say this only in their own language, if at all.
        match cause.downcast_ref::<io::Error>().map(io::Error::kind) {
            Some(io::ErrorKind::NotFound) => say!("it does not exist"),
            Some(io::ErrorKind::PermissionDenied) => say!("access denied"),
            Some(io::ErrorKind::ReadOnlyFilesystem) => say!("this place cannot be written to"),
            Some(io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded) => {
                say!("not enough space on the disk")
            }
            _ => cause.downcast_ref::<Phrase>().cloned().unwrap_or_else(|| say!("{}", cause)),
        }
    };
    error.chain().map(phrase).collect()
}

impl Serialize for Phrase {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

/// Explains a wrong placeholder.
pub fn mistake(mistake: &Mistake) -> Phrase {
    match mistake {
        Mistake::Unknown(name, text) => {
            say!("unknown placeholder {} in \"{}\"", format!("{{{name}}}"), text)
        }
        Mistake::NotClosed(text) => say!("a closing brace is missing in \"{}\"", text),
        Mistake::NotOpened(text) => {
            say!("an opening brace is missing in \"{}\"; write }} for a plain brace", text)
        }
        Mistake::Empty(text) => say!("a name is missing between the braces in \"{}\"", text),
    }
}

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
    pub message: Phrase,
    /// The setting it is about, for example `files[0].from`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub field: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<Phrase>,
    /// What to write into the file. Only interesting for people who see the text of the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notation: Option<Phrase>,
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
    pub title: Phrase,
    pub field: String,
    /// The new value as TOML, for example `"notes"` or `true`.
    pub value: String,
}

impl Diagnostic {
    pub fn new(severity: Severity, field: impl Into<String>, message: Phrase) -> Self {
        Diagnostic {
            severity,
            message,
            field: field.into(),
            help: None,
            notation: None,
            fix: None,
            place: None,
        }
    }

    pub fn error(field: impl Into<String>, message: Phrase) -> Self {
        Self::new(Severity::Error, field, message)
    }

    pub fn warning(field: impl Into<String>, message: Phrase) -> Self {
        Self::new(Severity::Warning, field, message)
    }

    pub fn hint(field: impl Into<String>, message: Phrase) -> Self {
        Self::new(Severity::Hint, field, message)
    }

    pub fn help(mut self, help: Phrase) -> Self {
        self.help = Some(help);
        self
    }

    pub fn notation(mut self, notation: Phrase) -> Self {
        self.notation = Some(notation);
        self
    }

    pub fn fix(mut self, title: Phrase, value: impl Into<String>) -> Self {
        self.fix = Some(Fix { title, field: self.field.clone(), value: value.into() });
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
        for help in self.help.iter().chain(&self.notation) {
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

    /// The command line shows failures in English, the Studio translates sentence by sentence.
    #[test]
    fn failures_consist_of_phrases() {
        let full = Err::<(), _>(io::Error::from(io::ErrorKind::StorageFull));
        let error =
            full.explain(|| say!("cannot write {}", "a.txt")).explain(|| say!("outside")).unwrap_err();
        assert_eq!(
            causes(&error),
            [say!("outside"), say!("cannot write {}", "a.txt"), say!("not enough space on the disk")]
        );
        assert!(format!("{error:#}").starts_with("outside: cannot write a.txt: "));
        let plain = anyhow::anyhow!(say!("the project contains errors"));
        assert_eq!(causes(&plain), [say!("the project contains errors")]);
        assert_eq!(causes(&anyhow::anyhow!("something else")), [say!("{}", "something else")]);
    }

    #[test]
    fn gaps_are_filled_in_any_order() {
        let phrase = say!("\"{}\" has {} files, write {{", "docs", 3);
        assert_eq!(phrase.to_string(), "\"docs\" has 3 files, write {{");
        assert_eq!(phrase.fill("{1} Dateien in {0}"), "3 Dateien in docs");
        assert_eq!(say!("{app} or {5}").to_string(), "{app} or {5}");
    }

    #[test]
    fn underlines_the_right_spot() {
        let mut d = Diagnostic::error("app.main", say!("not found")).help(say!("look again"));
        d.place = Some(Place { line: 2, column: 8, length: 7 });
        let expected = "error: not found\n --> x.toml:2:8\n  |\n2 | main = \"notes\"\n  |        ^^^^^^^\n  help: look again\n";
        assert_eq!(d.render("x.toml", "[app]\nmain = \"notes\"\n"), expected);
    }
}
