//! Reading a project file and explaining what is wrong with it.

use crate::{
    diagnostic::{Diagnostic, Place, say, similar},
    project::{self, Project},
};
use anyhow::{Context, Result};
use std::{
    ops::Range,
    path::{Path, PathBuf},
};
use toml_edit::{Document, Item, TableLike};

pub const FILE_NAME: &str = "installwerk.toml";

/// A project together with its source text, so that messages can point to the right line.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub project: Project,
    /// The folder that relative paths refer to.
    pub folder: PathBuf,
    pub file: PathBuf,
    pub text: String,
    /// Puts the results into another folder than the project wants, for example to try something out.
    pub other_output: Option<PathBuf>,
    /// Only a part of the project is built this time, so what it lacks may well be built at another time.
    pub partial: bool,
}

impl Loaded {
    /// Opens a project file or the one inside a folder. The outer error means the file cannot be read,
    /// the inner one that its contents are wrong.
    pub fn open(path: &Path) -> Result<Result<Loaded, Problem>> {
        let file = if path.is_dir() { path.join(FILE_NAME) } else { path.to_owned() };
        let text = std::fs::read_to_string(&file).with_context(|| {
            format!("cannot read {}; create a project with \"installwerk new\"", file.display())
        })?;
        Ok(Self::from_text(&file, text))
    }

    pub fn from_text(file: &Path, text: String) -> Result<Loaded, Problem> {
        let folder = match file.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_owned(),
            _ => PathBuf::from("."),
        };
        match parse(&text) {
            Ok(project) => Ok(Loaded {
                project,
                folder,
                file: file.to_owned(),
                text,
                other_output: None,
                partial: false,
            }),
            Err(diagnostic) => Err(Problem { file: file.to_owned(), text, diagnostic: Box::new(diagnostic) }),
        }
    }

    /// The folder for the results.
    pub fn output(&self) -> PathBuf {
        self.other_output.clone().unwrap_or_else(|| self.folder.join(&self.project.build.output))
    }

    /// What belongs to Installwerk and not to the program: the project file and the finished installers.
    pub fn own_files(&self) -> [PathBuf; 2] {
        [self.file.clone(), self.folder.join(&self.project.build.output)]
    }

    /// Adds line and column to messages that only know the name of the field.
    pub fn locate(&self, diagnostics: &mut [Diagnostic]) {
        let Ok(document) = Document::parse(self.text.as_str()) else { return };
        for d in diagnostics.iter_mut().filter(|d| d.place.is_none() && !d.field.is_empty()) {
            d.place = find(document.as_item(), &d.field).map(|span| place(&self.text, span));
        }
    }
}

/// A file that is not a valid project.
#[derive(Clone, Debug)]
pub struct Problem {
    pub file: PathBuf,
    pub text: String,
    pub diagnostic: Box<Diagnostic>,
}

pub fn parse(text: &str) -> Result<Project, Diagnostic> {
    toml::from_str(text).map_err(|e| {
        let mut d = explain(e.message(), e.span().map(|s| &text[s]).unwrap_or_default());
        d.place = e.span().map(|s| place(text, s));
        d
    })
}

/// Turns messages of the TOML reader into something helpful.
fn explain(message: &str, source: &str) -> Diagnostic {
    let words: Vec<&str> = message.split('`').skip(1).step_by(2).collect();
    let list = |w: &[&str]| w.join(", ");
    // The first part of a list was taken for the first setting of the section.
    if source.starts_with("[[") && !message.starts_with("missing field") {
        let name = source.trim_start_matches('[').split(']').next().unwrap_or_default();
        return Diagnostic::error("", say!("there can only be one section of this kind"))
            .help(say!("write it with single brackets: [{}]", name));
    }
    if message.starts_with("unknown field") && !words.is_empty() {
        let (name, known) = (words[0], &words[1..]);
        let d = Diagnostic::error("", say!("\"{}\" is not a known setting here", name));
        return if let Some(best) = similar(name, known.iter().copied()) {
            d.help(say!("did you mean \"{}\"?", best))
        } else if let Some(section) = section_of(name) {
            d.help(say!("\"{}\" belongs into the section [{}]", name, section))
        } else {
            d.help(say!("possible settings: {}", list(known)))
        };
    }
    if message.starts_with("unknown variant") && !words.is_empty() {
        return Diagnostic::error("", say!("\"{}\" is not possible here", words[0]))
            .help(say!("possible values: {}", list(&words[1..])));
    }
    if message.starts_with("missing field") && !words.is_empty() {
        let d = Diagnostic::error("", say!("\"{}\" is missing", words[0]));
        return match words[0] {
            "app" => d.help(say!("a project starts with [app], followed by name and version")),
            "version" => d.help(say!("add a line such as version = \"1.0.0\"")),
            "name" => d.help(say!("add a line such as name = \"My program\"")),
            name => d.help(say!("add a line with {} = …", name)),
        };
    }
    if message.contains("expected a string") && !source.starts_with('"') {
        let d = Diagnostic::error("", say!("a text is expected here"));
        return if source.starts_with(['{', '[']) {
            d.help(say!("only a single text is possible here, for example \"Notes\""))
        } else {
            d.help(say!("put it in quotes: \"{}\"", source.trim()))
        };
    }
    if message.contains("expected a boolean") {
        return Diagnostic::error("", say!("true or false is expected here"));
    }
    if message.contains("expected a sequence") {
        let d = Diagnostic::error("", say!("a list is expected here"));
        return d.help(say!("put it in square brackets: [{}]", source.trim()));
    }
    if ["expected u", "expected i", "expected an integer"].iter().any(|e| message.contains(e)) {
        return Diagnostic::error("", say!("a whole number is expected here"));
    }
    if message.contains("duplicate key") {
        return Diagnostic::error("", say!("this setting appears twice"))
            .help(say!("remove one of the two lines"));
    }
    match message.lines().next().map(str::trim).filter(|m| !m.is_empty()) {
        Some(message) => Diagnostic::error("", say!("this is not written correctly: {}", message)),
        None => Diagnostic::error("", say!("this is not written correctly")),
    }
}

/// The section a setting belongs to, for people who put it in the wrong one.
fn section_of(name: &str) -> Option<String> {
    let schema = project::schema();
    schema["properties"].as_object()?.iter().find_map(|(section, item)| {
        let reference = item["$ref"].as_str().or_else(|| item["items"]["$ref"].as_str())?;
        let definition = &schema["$defs"][reference.rsplit('/').next()?];
        definition["properties"].get(name).map(|_| section.clone())
    })
}

/// Finds the text range of `files[2].from`. If the setting does not exist, its surroundings are used.
fn find(root: &Item, field: &str) -> Option<Range<usize>> {
    let mut item = root;
    let mut best = None;
    for part in field.split('.') {
        let (name, index) = match part.split_once('[') {
            Some((name, rest)) => (name, rest.trim_end_matches(']').parse::<usize>().ok()),
            None => (part, None),
        };
        let table: &dyn TableLike = item.as_table_like()?;
        let Some((key, value)) = table.get_key_value(name) else { return best };
        best = value.span().or_else(|| key.span()).or(best);
        item = value;
        if let Some(i) = index {
            if let Some(tables) = item.as_array_of_tables() {
                let table = tables.get(i)?;
                best = table.span().or(best);
                let Some(next) = field.split_once(part).and_then(|(_, rest)| rest.strip_prefix('.')) else {
                    return best;
                };
                return table
                    .get_key_value(next.split(['.', '[']).next()?)
                    .and_then(|(key, value)| value.span().or_else(|| key.span()))
                    .or(best);
            }
            return item.as_array().and_then(|a| a.get(i)).and_then(|v| v.span()).or(best);
        }
    }
    best
}

fn place(text: &str, span: Range<usize>) -> Place {
    let start = span.start.min(text.len());
    let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let end = text[start..].find('\n').map_or(text.len(), |i| start + i).min(span.end.max(start));
    Place {
        line: text[..start].matches('\n').count() + 1,
        column: text[line_start..start].chars().count() + 1,
        length: text[start..end].chars().count().max(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "[app]\nname = \"Notes\"\nversion = \"1.0\"\n";

    fn problem(text: &str) -> (usize, String) {
        let d = parse(text).unwrap_err();
        (
            d.place.map_or(0, |p| p.line),
            format!("{} | {}", d.message, d.help.map(|h| h.to_string()).unwrap_or_default()),
        )
    }

    #[test]
    fn the_smallest_project_is_enough() {
        let project = parse(HEAD).unwrap();
        assert_eq!(project.app.name, "Notes");
        assert!(project.install.ask_folder);
        assert_eq!(project.build.output, "out");
    }

    #[test]
    fn mistakes_are_explained() {
        for (text, line, expected) in [
            ("[app]\nname = \"Notes\"\nverison = \"1.0\"\n".to_owned(), 3, "did you mean \"version\"?"),
            (format!("{HEAD}scope = \"user\"\n"), 4, "belongs into the section [install]"),
            (format!("{HEAD}colour = \"red\"\n"), 4, "possible settings: id, name"),
            (format!("{HEAD}[install]\nscope = \"all\"\n"), 5, "possible values: user, machine, ask"),
            (format!("{HEAD}[install]\nask_folder = [1]\n"), 5, "true or false is expected here"),
            (format!("{HEAD}[build]\ntargets = true\n"), 5, "a list is expected here"),
            (format!("{HEAD}[[requirements]]\nwindows = \"10\"\n"), 4, "single brackets: [requirements]"),
            (format!("{HEAD}[requirements]\nmemory = \"2\"\n"), 5, "a whole number is expected here"),
            (format!("{HEAD}[install]\nfolder = 1\n"), 5, "expected a text or a table"),
            ("[app]\nversion = \"1.0\"\n".to_owned(), 1, "\"name\" is missing"),
            ("[app]\nname = \"Notes\"\nversion = 1.0\n".to_owned(), 3, "put it in quotes: \"1.0\""),
            (
                format!("{HEAD}[[files]]\nfrom = \"dist\"\nonly = \"win32\"\n"),
                6,
                "use windows, macos, linux or freebsd",
            ),
            (format!("{HEAD}[shortcuts]\ndesktop = \"maybe\"\n"), 5, "\"optional\" or \"suggested\""),
            (format!("{HEAD}name = \"Again\"\n"), 4, "appears twice"),
        ] {
            let (found_line, message) = problem(&text);
            assert!(message.contains(expected), "expected {expected:?} in {message:?}");
            assert_eq!(found_line, line, "{message}");
        }
    }

    #[test]
    fn finds_the_line_of_a_setting() {
        let text = format!(
            "{HEAD}[[files]]\nfrom = \"a\"\n[[files]]\nfrom = \"b\"\nexclude = [\"x\", \"y\"]\n[build]\ntargets = [\"linux\"]\n"
        );
        let loaded = Loaded::from_text(Path::new("x.toml"), text).unwrap();
        for (field, line, column) in [
            ("app.name", 2, 8),
            ("files[1].from", 7, 8),
            ("files[1].exclude", 8, 11),
            ("files[1].to", 6, 1),
            ("build.targets[0]", 10, 12),
            ("app.icon", 1, 1),
        ] {
            let mut d = [Diagnostic::error(field, say!("test"))];
            loaded.locate(&mut d);
            let place = d[0].place.unwrap_or_else(|| panic!("{field} not found"));
            assert_eq!((place.line, place.column), (line, column), "{field}");
        }
    }
}
