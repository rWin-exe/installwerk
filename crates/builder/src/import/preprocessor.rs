//! The preprocessor of Inno Setup: definitions, conditions and included files.
//!
//! Some values are only known when the script is compiled, for example those from the command line. They stay in the
//! text as `{?NAME}` if an environment variable can take their place, or as `{!reason}` if nothing can.

mod expression;

use expression::{Value, function, unknown, version};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
};

/// One line of the script after everything is filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Its number, with the name of the file in front if that is an included one.
    pub place: String,
    pub text: String,
}

#[derive(Clone, Debug)]
struct Macro {
    /// Names with their usual values. `None`: it is a plain name.
    parameters: Option<Vec<(String, String)>>,
    body: Body,
}

#[derive(Clone, Debug)]
enum Body {
    Value(Value),
    Expression(String),
}

#[derive(Default)]
pub struct Preprocessor {
    names: HashMap<String, Macro>,
    pub lines: Vec<Line>,
    /// Place, text and what it is about.
    pub notes: Vec<(String, &'static str, String)>,
    /// Folders of the included files that are open at the moment.
    places: Vec<PathBuf>,
    /// How deep files include each other and macros call each other.
    depth: usize,
}

const DEEPEST: usize = 20;

impl Preprocessor {
    pub fn new(folder: &Path, definitions: &BTreeMap<String, String>) -> Self {
        let mut names = HashMap::new();
        let mut define = |name: &str, value: Value| {
            names.insert(name.to_lowercase(), Macro { parameters: None, body: Body::Value(value) });
        };
        for name in ["UNICODE", "WINDOWS", "__WIN32__", "ISPP_INVOKED", "True", "Yes"] {
            define(name, Value::Number(1));
        }
        for name in ["False", "No"] {
            define(name, Value::Number(0));
        }
        for name in ["Ver", "PREPROCVER"] {
            define(name, Value::Number(version(&[6, 4, 0, 0])));
        }
        define("SourcePath", Value::Text(format!("{}\\", folder.display())));
        for name in [
            "CompanyName",
            "FileDescription",
            "FileVersion",
            "LegalCopyright",
            "ProductName",
            "ProductVersion",
        ] {
            // `ProductVersion` is known as `PRODUCT_VERSION`.
            let second = name.rfind(|c: char| c.is_ascii_uppercase()).unwrap_or(0);
            define(&format!("{}_{}", &name[..second], &name[second..]), Value::Text(name.into()));
        }
        define("NewLine", Value::Text("\n".into()));
        define("Tab", Value::Text("\t".into()));
        for (name, value) in definitions {
            define(name, value.parse().map_or_else(|_| Value::Text(value.clone()), Value::Number));
        }
        Preprocessor { names, ..Default::default() }
    }

    /// Reads a script. `name` is empty for the first one, and `folder` is where it is.
    pub fn read(&mut self, text: &str, name: &str, folder: &Path) {
        // For each open condition: whether its lines count, and whether one of its branches has counted already.
        let mut open: Vec<(bool, bool)> = Vec::new();
        let mut skipping_procedure = false;
        let mut lines = text.lines().enumerate();
        while let Some((number, line)) = lines.next() {
            let place =
                if name.is_empty() { (number + 1).to_string() } else { format!("{name}:{}", number + 1) };
            let mut line = line.trim_end().to_owned();
            while line.ends_with(" \\") || line.ends_with("\t\\") {
                line.pop();
                let Some((_, next)) = lines.next() else { break };
                line.push_str(next.trim());
            }
            let active = open.iter().all(|(counts, _)| *counts);
            let Some(directive) = line.trim_start().strip_prefix('#').map(str::trim) else {
                if active && !skipping_procedure && !line.trim_start().starts_with("//") {
                    let text = self.fill(&line, folder);
                    self.lines.push(Line { place, text });
                }
                continue;
            };
            let end =
                directive.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(directive.len());
            let (word, rest) = (directive[..end].to_lowercase(), directive[end..].trim());
            match word.as_str() {
                "if" | "ifdef" | "ifndef" | "ifexist" | "ifnexist" => {
                    let holds = active && self.holds(&word, rest, folder, &place);
                    open.push((holds, holds));
                }
                "elif" => {
                    let outside = open.iter().rev().skip(1).all(|(counts, _)| *counts);
                    let done = open.last().is_none_or(|(_, done)| *done);
                    let holds = outside && !done && self.holds("if", rest, folder, &place);
                    if let Some(last) = open.last_mut() {
                        *last = (holds, done || holds);
                    }
                }
                "else" => {
                    if let Some((counts, done)) = open.last_mut() {
                        (*counts, *done) = (!*done, true);
                    }
                }
                "endif" => drop(open.pop()),
                _ if !active => {}
                "endsub" => skipping_procedure = false,
                _ if skipping_procedure => {}
                "sub" => {
                    skipping_procedure = true;
                    self.notes.push((
                        place,
                        "This procedure of the preprocessor is left out",
                        rest.to_owned(),
                    ));
                }
                "define" | "undef" => self.define(word == "undef", rest, folder),
                "include" => self.include(rest, folder, &place),
                "error" => {
                    let reason = self.evaluate(rest, folder).text();
                    self.notes.push((place, "The compiler of the script would stop here", reason));
                }
                "emit" => {
                    let text = self.evaluate(rest, folder).text();
                    self.lines.push(Line { place, text });
                }
                "for" | "call" | "dim" | "redim" | "insert" | "append" => {
                    let text = "The preprocessor does more here than the import can follow";
                    self.notes.push((place, text, format!("#{directive}")));
                }
                _ => {}
            }
        }
    }

    fn holds(&mut self, word: &str, rest: &str, folder: &Path, place: &str) -> bool {
        let is_defined = |names: &HashMap<String, Macro>| names.contains_key(&rest.trim().to_lowercase());
        match word {
            "ifdef" => is_defined(&self.names),
            "ifndef" => !is_defined(&self.names),
            "ifexist" | "ifnexist" => {
                let exists = exists(folder, &self.evaluate(rest, folder).text());
                exists == (word == "ifexist")
            }
            _ => {
                let value = self.evaluate(rest, folder);
                if let Some(name) = value.unknown() {
                    let text = "This condition counts as not met, because it depends on values from outside";
                    self.notes.push((place.to_owned(), text, name));
                    return false;
                }
                value.is_true()
            }
        }
    }

    fn define(&mut self, remove: bool, rest: &str, folder: &Path) {
        let mut rest = rest;
        for word in ["public", "protected", "private"] {
            rest =
                rest.strip_prefix(word).filter(|r| r.starts_with([' ', '\t'])).unwrap_or(rest).trim_start();
        }
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(rest.len());
        let (name, value) = (rest[..end].to_lowercase(), &rest[end..]);
        if remove {
            self.names.remove(&name);
            return;
        }
        // Only a bracket right behind the name begins parameters.
        let entry = match value.strip_prefix('(').and_then(|inner| Some((inner, closing(inner)?))) {
            Some((inner, end)) => {
                let parameters = split(&inner[..end]).into_iter().map(|parameter| {
                    let (name, usual) = parameter.split_once('=').unwrap_or((&parameter, ""));
                    let name = name.split_whitespace().last().unwrap_or_default().trim_start_matches('*');
                    (name.to_lowercase(), usual.trim().to_owned())
                });
                let body = Body::Expression(inner[end + 1..].trim().to_owned());
                Macro { parameters: Some(parameters.collect()), body }
            }
            None if value.trim().is_empty() => Macro { parameters: None, body: Body::Value(Value::Null) },
            None => Macro { parameters: None, body: Body::Value(self.evaluate(value, folder)) },
        };
        self.names.insert(name, entry);
    }

    fn include(&mut self, rest: &str, folder: &Path, place: &str) {
        let system = rest.starts_with('<');
        let name =
            if system { rest.trim_matches(['<', '>']).into() } else { self.evaluate(rest, folder).text() };
        let name = name.replace('\\', "/");
        // The folder of the file that includes it comes first, and then the one of the script.
        let own = self.places.last().map(|place| place.join(&name));
        let files = [own, Some(folder.join(&name))];
        let found = files.into_iter().flatten().find_map(|file| Some((fs::read(&file).ok()?, file)));
        match found {
            Some((bytes, file)) if !system && self.depth < DEEPEST => {
                self.depth += 1;
                self.places.push(file.parent().unwrap_or(folder).to_owned());
                self.read(&super::decode(&bytes), &name, folder);
                self.places.pop();
                self.depth -= 1;
            }
            _ => self.notes.push((place.to_owned(), "This included file is missing", name)),
        }
    }

    /// Replaces every `{#…}` in a line.
    fn fill(&mut self, line: &str, folder: &Path) -> String {
        let mut out = String::new();
        let mut rest = line;
        while let Some(start) = rest.find("{#") {
            out.push_str(&rest[..start]);
            let inner = &rest[start + 2..];
            let Some(end) = ending(inner) else { break };
            let expression = inner[..end].trim();
            let mut words = expression.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
            let word = words.next().unwrap_or_default().to_lowercase();
            let expression = match word.as_str() {
                "emit" | "file" => expression[word.len()..].trim(),
                _ => expression,
            };
            out.push_str(&self.evaluate(expression, folder).text());
            rest = &inner[end + 1..];
        }
        out + rest
    }

    fn evaluate(&mut self, expression: &str, folder: &Path) -> Value {
        if self.depth > DEEPEST {
            return unknown(&format!("!{expression}"));
        }
        self.depth += 1;
        let value = expression::evaluate(self, expression, folder);
        self.depth -= 1;
        value
    }

    fn call(&mut self, name: &str, args: Vec<Value>, folder: &Path) -> Value {
        let known = self.names.get(name).cloned();
        let Some(Macro { parameters: Some(parameters), body: Body::Expression(body) }) = known else {
            return function(name, &args, folder);
        };
        let mut before = Vec::new();
        for (i, (parameter, usual)) in parameters.iter().enumerate() {
            let value = args.get(i).cloned().unwrap_or_else(|| self.evaluate(usual, folder));
            let entry = Macro { parameters: None, body: Body::Value(value) };
            before.push((parameter.clone(), self.names.insert(parameter.clone(), entry)));
        }
        let result = self.evaluate(&body, folder);
        for (parameter, old) in before {
            match old {
                Some(old) => self.names.insert(parameter, old),
                None => self.names.remove(&parameter),
            };
        }
        result
    }
}

fn exists(folder: &Path, name: &str) -> bool {
    !name.contains(['?', '!']) && folder.join(name.replace('\\', "/")).exists()
}

/// Where the bracket ends that was open at the beginning of the text.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0;
    outside_of_quotes(text).find_map(|(i, c)| {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(i),
            ')' => depth -= 1,
            _ => {}
        }
        None
    })
}

/// Where the brace ends that was open at the beginning of the text.
fn ending(text: &str) -> Option<usize> {
    outside_of_quotes(text).find(|(_, c)| *c == '}').map(|(i, _)| i)
}

/// The parts of a list with commas.
fn split(text: &str) -> Vec<String> {
    let mut depth = 0;
    let commas = outside_of_quotes(text).filter(|(_, c)| {
        depth += i32::from(*c == '(') - i32::from(*c == ')');
        *c == ',' && depth == 0
    });
    let mut start = 0;
    let mut parts = Vec::new();
    for (i, _) in commas {
        parts.push(text[start..i].trim().to_owned());
        start = i + 1;
    }
    parts.push(text[start..].trim().to_owned());
    parts.retain(|part| !part.is_empty());
    parts
}

fn outside_of_quotes(text: &str) -> impl Iterator<Item = (usize, char)> {
    let mut quote = None;
    text.char_indices().filter(move |(_, c)| match quote {
        Some(open) if open == *c => {
            quote = None;
            false
        }
        Some(_) => false,
        None if matches!(c, '"' | '\'') => {
            quote = Some(*c);
            false
        }
        None => true,
    })
}

/// Reads a script together with everything that it includes.
pub fn preprocess(text: &str, folder: &Path, definitions: &BTreeMap<String, String>) -> Preprocessor {
    let mut preprocessor = Preprocessor::new(folder, definitions);
    preprocessor.read(text, "", folder);
    preprocessor
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> (Vec<String>, Vec<(String, &'static str, String)>) {
        let definitions = BTreeMap::from([("Channel".to_owned(), "beta".to_owned())]);
        let done = preprocess(text, Path::new("/nowhere"), &definitions);
        (done.lines.into_iter().map(|line| line.text).collect(), done.notes)
    }

    #[test]
    fn names_are_filled_in_and_conditions_decide() {
        let (lines, notes) = run("\
#define Name \"Acme \" + 'Notes'
#define public Version \"1.\" + Str(2 + 1)
#define Program(str Base, Ending = \".exe\") LowerCase(Base) + Ending
#ifndef Channel
#error \"never\"
#elif Channel == \"beta\" && !defined(Other)
Name={#Name} {#Version}
#else
wrong
#endif
#if Ver < EncodeVer(6,0,0)
wrong
#elif defined Name
File={#Program(\"NOTES\")} {#emit Program(\"A\", \".b\")}
#endif
// a comment
Long=one, \\
  two {#StringChange(Name, \" \", \"-\")} {#Copy(Name, 1, 4)} {#ExtractFileName(\"a\\b.c\")}
{#Format('%s-%s', Name, Version)}
");
        assert_eq!(
            lines,
            [
                "Name=Acme Notes 1.3",
                "File=notes.exe a.b",
                "Long=one, two Acme-Notes Acme b.c",
                "Acme Notes-1.3"
            ]
        );
        assert_eq!(notes, []);
    }

    #[test]
    fn what_nobody_knows_yet_stays_visible() {
        let (lines, notes) = run("\
#define Full \"Notes \" + BuildNumber
Version={#Full}
Env={#GetEnv(\"VERSION\")}
File={#GetVersionNumbersString(\"dist\\notes.exe\")}
#if BuildNumber > 3
wrong
#endif
#sub Loop
wrong
#endsub
#include \"missing.iss\"
");
        assert_eq!(
            lines,
            [
                "Version=Notes {?BuildNumber}",
                "Env={?VERSION}",
                "File={!the file dist/notes.exe, which is not there yet}"
            ]
        );
        let about: Vec<(&str, &str)> =
            notes.iter().map(|(line, _, thing)| (line.as_str(), thing.as_str())).collect();
        assert_eq!(about, [("5", "BuildNumber"), ("8", "Loop"), ("11", "missing.iss")]);
    }

    #[test]
    fn nothing_leads_to_an_endless_loop() {
        let (lines, _) = run("#define A(x) A(x)\n#define B B\n{#A(1)} {#B}\n");
        assert_eq!(lines.len(), 1);
    }
}
