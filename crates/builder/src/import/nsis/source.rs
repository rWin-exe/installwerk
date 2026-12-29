//! The text of NSIS scripts: words, definitions, conditions for the compiler, included files and macros.
//!
//! What remains are statements in the order in which the compiler sees them. Names that the script does not define stay
//! as they are, for example `${If}` from a file that comes with NSIS, or `${VERSION}` from the command line.

use crate::{
    import::{decode, paths::join, year},
    scaffold::programs::details,
};
use installwerk_core::Os;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
};

/// Stands for the folder of NSIS, which is on the computer of the author.
pub const NSIS: &str = "{NSIS}";

/// Files that come with NSIS. The import knows what is in them.
const OWN_FILES: [&str; 24] = [
    "colors",
    "filefunc",
    "installoptions",
    "integration",
    "langfile",
    "library",
    "logiclib",
    "memento",
    "mui",
    "mui2",
    "multiuser",
    "nsdialogs",
    "sections",
    "strfunc",
    "textfunc",
    "ui",
    "util",
    "vb6runtime",
    "viaddversionkey",
    "winmessages",
    "winver",
    "wordfunc",
    "x64",
    "wincore",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    /// Its number, with the name of the file in front if that is an included one.
    pub line: String,
    pub words: Vec<String>,
    /// The folder in which files are looked for, relative to the one of the script.
    pub base: String,
}

impl Statement {
    /// The command in lower case.
    pub fn command(&self) -> String {
        self.words[0].to_ascii_lowercase()
    }

    pub fn word(&self, i: usize) -> &str {
        self.words.get(i).map_or("", String::as_str)
    }

    /// The way it is written in the script, but without its options.
    pub fn text(&self) -> String {
        self.words.join(" ")
    }
}

struct Macro {
    parameters: Vec<String>,
    /// Place and text.
    lines: Vec<(String, String)>,
}

#[derive(Default)]
pub struct Source {
    pub statements: Vec<Statement>,
    /// Place, text and what it is about.
    pub notes: Vec<(String, &'static str, String)>,
    /// `!define`, with names in lower case.
    pub names: HashMap<String, String>,
    /// Names whose value is in a file that is not there, with that file.
    pub missing: HashMap<String, String>,
    macros: HashMap<String, Macro>,
    folder: PathBuf,
    base: String,
    /// `!addincludedir`
    places: Vec<String>,
    /// Whether a comment is open that covers several lines.
    in_comment: bool,
    /// How deep files and macros are inside of each other.
    depth: usize,
}

const DEEPEST: usize = 20;

pub fn read(text: &str, folder: &Path, definitions: &BTreeMap<String, String>) -> Source {
    let mut source = Source { folder: folder.to_owned(), ..Default::default() };
    let known = [
        ("NSISDIR", NSIS),
        ("NSIS_UNICODE", ""),
        ("NSIS_CHAR_SIZE", "2"),
        ("NSIS_PACKEDVERSION", "0x0300A000"),
    ];
    for (name, value) in known {
        source.names.insert(name.to_lowercase(), value.into());
    }
    for (name, value) in definitions {
        source.names.insert(name.to_lowercase(), value.clone());
    }
    source.file(text, "");
    source
}

impl Source {
    fn file(&mut self, text: &str, name: &str) {
        let place =
            |number: usize| if name.is_empty() { number.to_string() } else { format!("{name}:{number}") };
        let mut lines = Vec::new();
        let mut open: Option<(String, String)> = None;
        for (i, line) in text.lines().enumerate() {
            let (place, mut all) = open.take().unwrap_or_else(|| (place(i + 1), String::new()));
            match line.trim_end().strip_suffix('\\') {
                Some(line) => {
                    all.push_str(line);
                    open = Some((place, all));
                }
                None => lines.push((place, all + line)),
            }
        }
        lines.extend(open);
        self.lines(&lines);
    }

    fn lines(&mut self, lines: &[(String, String)]) {
        self.depth += 1;
        // For each open condition: whether its lines count, and whether one of its branches has counted already.
        let mut open: Vec<(bool, bool)> = Vec::new();
        let mut recording: Option<(String, Macro)> = None;
        for (place, text) in lines {
            let was_in_comment = self.in_comment;
            let words = words(text, &mut self.in_comment);
            let Some(first) = words.first().map(|word| word.to_ascii_lowercase()) else { continue };
            if let Some((name, mut content)) = recording.take() {
                if first == "!macroend" {
                    self.macros.insert(name, content);
                } else {
                    content.lines.push((place.clone(), text.clone()));
                    recording = Some((name, content));
                }
                continue;
            }
            let active = open.iter().all(|(counts, _)| *counts);
            if first.starts_with("!if") {
                let holds = active && self.holds(&self.words_of(text, was_in_comment), place);
                open.push((holds, holds));
                continue;
            }
            match first.as_str() {
                "!else" => {
                    let outside = open.iter().rev().skip(1).all(|(counts, _)| *counts);
                    let done = open.last().is_none_or(|(_, done)| *done);
                    // `!else ifdef NAME`
                    let mut rest = self.words_of(text, was_in_comment).split_off(1);
                    let holds = outside
                        && !done
                        && (rest.is_empty() || {
                            rest[0] = format!("!{}", rest[0].trim_start_matches('!'));
                            self.holds(&rest, place)
                        });
                    if let Some(last) = open.last_mut() {
                        *last = (holds, done || holds);
                    }
                }
                "!endif" => drop(open.pop()),
                _ if !active => {}
                "!macro" => {
                    let parameters = words.iter().skip(2).cloned().collect();
                    let name = words.get(1).map(|name| name.to_lowercase()).unwrap_or_default();
                    recording = Some((name, Macro { parameters, lines: Vec::new() }));
                }
                _ => self.line(place, self.words_of(text, was_in_comment)),
            }
        }
        self.depth -= 1;
    }

    /// The words after names are replaced by what they stand for.
    fn words_of(&self, text: &str, mut in_comment: bool) -> Vec<String> {
        words(&self.expand(text), &mut in_comment)
    }

    fn line(&mut self, place: &str, words: Vec<String>) {
        let Some(first) = words.first().map(|word| word.to_ascii_lowercase()) else { return };
        let word = |i: usize| words.get(i).map_or("", String::as_str);
        match first.as_str() {
            "!define" => self.define(&words[1..], place),
            "!undef" => drop(self.names.remove(&word(1).to_lowercase())),
            "!include" => {
                let name = words[1..].iter().find(|word| !word.starts_with('/')).cloned().unwrap_or_default();
                self.include(&name, place);
            }
            "!addincludedir" => self.places.push(word(1).replace('\\', "/")),
            "!cd" => self.base = join(&self.base, &word(1).replace('\\', "/")),
            "!insertmacro" => {
                let name = word(1).to_lowercase();
                match self.macros.remove(&name) {
                    Some(content) if self.depth < DEEPEST => {
                        let arguments = content
                            .parameters
                            .iter()
                            .zip(words.iter().skip(2).cloned().chain(std::iter::repeat(String::new())));
                        let before: Vec<_> = arguments
                            .map(|(parameter, value)| {
                                let parameter = parameter.to_lowercase();
                                let old = self.names.insert(parameter.clone(), value);
                                (parameter, old)
                            })
                            .collect();
                        self.lines(&content.lines);
                        for (parameter, old) in before {
                            match old {
                                Some(old) => self.names.insert(parameter, old),
                                None => self.names.remove(&parameter),
                            };
                        }
                        self.macros.entry(name).or_insert(content);
                    }
                    // Those of NSIS itself are understood by whoever reads the statements.
                    _ => self.push(place, words),
                }
            }
            "!searchparse" => self.search(&words[1..]),
            "!searchreplace" => {
                let options = words.iter().skip(1).take_while(|word| word.starts_with('/')).count();
                let value = word(options + 2).replace(word(options + 3), word(options + 4));
                self.names.insert(word(options + 1).to_lowercase(), value);
            }
            "!getdllversion" => {
                let options = words.iter().skip(1).take_while(|word| word.starts_with('/')).count();
                let file = self.path(word(options + 1));
                let name = |i: usize| format!("{}{i}", word(options + 2).to_lowercase());
                if file.is_file() {
                    let version = details(&file, Os::Windows).version;
                    let parts = version.split('.').chain(std::iter::repeat("0"));
                    self.names.extend((1..=4).map(name).zip(parts.map(str::to_owned)));
                } else {
                    self.missing.extend((1..=4).map(|i| (name(i), word(options + 1).to_owned())));
                }
            }
            "!finalize" | "!uninstfinalize" => {
                let text = "The finished installers can be signed as well: see [signing]";
                self.notes.push((place.to_owned(), text, String::new()));
            }
            "!system" | "!execute" | "!makensis" => {
                let text =
                    "This runs while the script is compiled. Do it before Installwerk builds the installer";
                self.notes.push((place.to_owned(), text, word(1).to_owned()));
            }
            "!error" => {
                self.notes.push((
                    place.to_owned(),
                    "The compiler of the script would stop here",
                    words[1..].join(" "),
                ));
            }
            directive if directive.starts_with('!') => {}
            label if label.len() > 1 && label.ends_with(':') && !label.contains("::") => {
                self.push(place, vec![words[0].clone()]);
                self.line(place, words[1..].to_vec());
            }
            _ => self.push(place, words),
        }
    }

    fn push(&mut self, place: &str, words: Vec<String>) {
        self.statements.push(Statement { line: place.to_owned(), words, base: self.base.clone() });
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.join(&self.base).join(name.replace('\\', "/"))
    }

    fn define(&mut self, words: &[String], place: &str) {
        let options: Vec<String> =
            words.iter().take_while(|word| word.starts_with('/')).map(|word| word.to_lowercase()).collect();
        let is = |option: &str| options.iter().any(|o| o == option);
        let rest = &words[options.len()..];
        let Some(name) = rest.first().map(|name| name.to_lowercase()) else { return };
        if is("/ifndef") && self.names.contains_key(&name) {
            return;
        }
        let word = |i: usize| rest.get(i).map_or("", String::as_str);
        let value = if is("/date") || is("/utcdate") {
            // Only the year matters, for a copyright notice.
            word(1).replace("%Y", &year().to_string())
        } else if is("/file") || is("/file_noerr") {
            match fs::read(self.path(word(1))) {
                Ok(bytes) => decode(&bytes).trim_end().to_owned(),
                Err(_) => {
                    self.notes.push((place.to_owned(), "This file is missing", word(1).to_owned()));
                    return;
                }
            }
        } else if is("/math") {
            let number = |i: usize| word(i).trim().parse::<i64>().unwrap_or(0);
            let (a, b) = (number(1), number(3));
            let value = match word(2) {
                "+" => a.wrapping_add(b),
                "-" => a.wrapping_sub(b),
                "*" => a.wrapping_mul(b),
                "/" => a.checked_div(b).unwrap_or(0),
                _ => a.checked_rem(b).unwrap_or(0),
            };
            value.to_string()
        } else {
            word(1).to_owned()
        };
        self.names.insert(name, value);
    }

    /// Whether the lines after a condition count.
    fn holds(&mut self, words: &[String], place: &str) -> bool {
        let is_defined = |name: &String| self.names.contains_key(&name.to_lowercase());
        let command = words[0].to_ascii_lowercase();
        let rest = &words[1..];
        // `A & B` or `A | B`
        let combine = |is: &dyn Fn(&String) -> bool| {
            let names: Vec<bool> = rest.iter().filter(|word| !word.starts_with(['&', '|'])).map(is).collect();
            let all = rest.iter().any(|word| word.starts_with('&'));
            if all { names.iter().all(|on| *on) } else { names.iter().any(|on| *on) }
        };
        match command.as_str() {
            "!ifdef" => return combine(&is_defined),
            "!ifndef" => return !combine(&is_defined),
            "!ifmacrodef" => return combine(&|name| self.macros.contains_key(&name.to_lowercase())),
            "!ifmacrondef" => return !combine(&|name| self.macros.contains_key(&name.to_lowercase())),
            _ => {}
        }
        let (negated, rest) = match rest.first().map(String::as_str) {
            Some("!") => (true, &rest[1..]),
            _ => (false, rest),
        };
        if let Some((_, name)) =
            rest.first().zip(rest.get(1)).filter(|(o, _)| o.eq_ignore_ascii_case("/fileexists"))
        {
            return self.path(name).exists() != negated;
        }
        if let Some(open) = rest.iter().find(|word| word.contains("${")) {
            let text = "This condition counts as not met, because it depends on values from outside";
            self.notes.push((place.to_owned(), text, open.clone()));
            return false;
        }
        let word = |i: usize| rest.get(i).map_or("", String::as_str);
        let is_true = |text: &str| !text.is_empty() && text != "0";
        let number = |text: &str| text.trim().parse::<f64>().unwrap_or(0.0);
        let (a, b) = (word(0), word(2));
        let holds = match word(1).to_ascii_lowercase().as_str() {
            "" => is_true(a),
            "==" => a.eq_ignore_ascii_case(b),
            "!=" => !a.eq_ignore_ascii_case(b),
            "s==" => a == b,
            "s!=" => a != b,
            "=" => number(a) == number(b),
            "<>" => number(a) != number(b),
            "<" => number(a) < number(b),
            "<=" => number(a) <= number(b),
            ">" => number(a) > number(b),
            ">=" => number(a) >= number(b),
            "&&" | "&" => is_true(a) && is_true(b),
            "||" | "|" => is_true(a) || is_true(b),
            _ => false,
        };
        holds != negated
    }

    fn include(&mut self, name: &str, place: &str) {
        let clean = name.replace('\\', "/");
        let short = clean.rsplit('/').next().unwrap_or_default().to_lowercase();
        let places = self.places.iter().map(|place| join(place, &clean));
        let found =
            std::iter::once(clean.clone()).chain(places).find_map(|name| fs::read(self.path(&name)).ok());
        match found {
            Some(bytes) if self.depth < DEEPEST => self.file(&decode(&bytes), &clean),
            _ if OWN_FILES.contains(&short.trim_end_matches(".nsh")) || clean.starts_with(NSIS) => {}
            _ => self.notes.push((place.to_owned(), "This included file is missing", name.to_owned())),
        }
    }

    /// `!searchparse /file version.h '#define VERSION "' VERSION '"'` takes a value out of a text.
    fn search(&mut self, words: &[String]) {
        let options = words.iter().take_while(|word| word.starts_with('/')).count();
        let is_file = words[..options].iter().any(|option| option.eq_ignore_ascii_case("/file"));
        let Some((source, rest)) = words[options..].split_first() else { return };
        let text = if is_file {
            fs::read(self.path(source)).map(|bytes| decode(&bytes)).unwrap_or_default()
        } else {
            source.clone()
        };
        for line in text.lines() {
            let mut left = line;
            let mut found = Vec::new();
            for pair in rest.chunks(2) {
                let Some((before, after)) = left.split_once(pair[0].as_str()).filter(|_| !pair[0].is_empty())
                else {
                    // The last text may be missing at the end of a line.
                    if !pair[0].is_empty() || found.is_empty() {
                        found.clear();
                    }
                    break;
                };
                if let Some((_, value)) = found.last_mut() {
                    *value = before;
                }
                left = after;
                if let Some(name) = pair.get(1).filter(|name| !name.is_empty()) {
                    found.push((name.to_lowercase(), after));
                }
            }
            if !found.is_empty() {
                self.names.extend(found.into_iter().map(|(name, value)| (name, value.to_owned())));
                return;
            }
        }
    }

    /// Replaces `${NAME}`. Unknown names stay.
    fn expand(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text.to_owned();
        // Names could contain themselves.
        for _ in 0..1000 {
            let Some(end) = rest.find("${").and_then(|start| Some(start + rest[start..].find('}')?)) else {
                break;
            };
            // Names can be made of others, so the innermost one comes first: `${FILE_${KIND}}`
            let start = rest[..end].rfind("${").unwrap_or_default();
            match self.names.get(&rest[start + 2..end].to_lowercase()) {
                Some(value) => rest = format!("{}{value}{}", &rest[..start], &rest[end + 1..]),
                None => {
                    out.push_str(&rest[..=end]);
                    rest = rest.split_off(end + 1);
                }
            }
        }
        out + &rest
    }
}

/// The words of a line. Three kinds of quotation marks keep them together, and `$\` in front protects them.
fn words(text: &str, in_comment: &mut bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    loop {
        if *in_comment {
            let Some(end) = rest.find("*/") else { return out };
            rest = &rest[end + 2..];
            *in_comment = false;
        }
        rest = rest.trim_start();
        let Some(first) = rest.chars().next().filter(|c| ![';', '#'].contains(c)) else { return out };
        if let Some(comment) = rest.strip_prefix("/*") {
            *in_comment = true;
            rest = comment;
            continue;
        }
        let quote = Some(first).filter(|c| ['"', '\'', '`'].contains(c));
        let mut word = String::new();
        let mut end = rest.len();
        let mut chars = rest.char_indices().skip(usize::from(quote.is_some())).peekable();
        while let Some((i, c)) = chars.next() {
            if c == '$' && chars.next_if(|(_, next)| *next == '\\').is_some() {
                word.push_str("$\\");
                word.extend(chars.next().map(|(_, protected)| protected));
                continue;
            }
            if quote.map_or(c.is_whitespace(), |quote| c == quote) {
                end = i + c.len_utf8();
                break;
            }
            word.push(c);
        }
        out.push(word);
        rest = &rest[end..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> Source {
        read(text, Path::new("/nowhere"), &BTreeMap::from([("Channel".to_owned(), "beta".to_owned())]))
    }

    fn lines(source: &Source) -> Vec<String> {
        source.statements.iter().map(Statement::text).collect()
    }

    #[test]
    fn words_are_taken_apart() {
        let read = |text: &str| words(text, &mut false);
        assert_eq!(read(r#"File /r "a b\*" 'c "d"' ; comment"#), ["File", "/r", r"a b\*", r#"c "d""#]);
        assert_eq!(read(r#"Exec "$\"$INSTDIR\x.exe$\" #1" # x"#), ["Exec", r#"$\"$INSTDIR\x.exe$\" #1"#]);
        assert_eq!(read(r#"Name "" /* a */ b"#), ["Name", "", "b"]);
        assert_eq!(read("  ; only a comment"), Vec::<String>::new());
        let mut open = false;
        assert_eq!(words("a /* b", &mut open), ["a"]);
        assert!(open && words("c */ d", &mut open) == ["d"] && !open);
    }

    #[test]
    fn definitions_macros_and_conditions_are_followed() {
        let source = run(r#"
!define NAME "Acme Notes"
!define /ifndef name "other"
!define FULL "${NAME} ${VERSION}"
!define VERSION 1.2
!define KIND x64
!define FILE_x64 "notes64.exe"
!macro Copy FILE FOLDER
  SetOutPath "${FOLDER}"
  File "${FILE}"
!macroend
!define Copy "!insertmacro Copy"
!ifdef Channel & NAME
  Name "${full}"
!else
  wrong
!endif
!if ${VERSION} >= 1.1
  !ifndef OTHER
    ${Copy} "dist\${FILE_${KIND}}" \
      "$INSTDIR"
  !endif
!else if ${VERSION} == 1.2
  wrong
!endif
Start: Exec "${UNKNOWN}"
!insertmacro MUI_LANGUAGE "German"
"#);
        assert_eq!(
            lines(&source),
            [
                "Name Acme Notes 1.2",
                "SetOutPath $INSTDIR",
                r"File dist\notes64.exe",
                "Start:",
                "Exec ${UNKNOWN}",
                "!insertmacro MUI_LANGUAGE German",
            ]
        );
        assert_eq!(source.notes, []);
        assert_eq!(source.statements[0].line, "14");
    }

    #[test]
    fn values_come_from_other_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("version.h"), "// x\n#define VERSION \"3.4\" // y\n").unwrap();
        fs::create_dir(dir.path().join("parts")).unwrap();
        fs::write(dir.path().join("parts/more.nsh"), "Name \"${V}\"\n").unwrap();
        let text = "!addincludedir parts\n!searchparse /file version.h '#define VERSION \"' V '\"'\n!include more.nsh\n!include MUI2.nsh\n!include gone.nsh";
        let source = read(text, dir.path(), &BTreeMap::new());
        assert_eq!(lines(&source), ["Name 3.4"]);
        assert_eq!(source.statements[0].line, "more.nsh:1");
        assert_eq!(source.notes.len(), 1);
        assert_eq!(source.notes[0].2, "gone.nsh");
    }

    #[test]
    fn nothing_leads_to_an_endless_loop() {
        run("!define A ${B}\n!define B ${A}\nName ${A}\n!macro M\n!insertmacro M\n!macroend\n!insertmacro M");
        run("!else\n!endif\n!macro\n!macroend\n!insertmacro\n!searchparse\n!define\n!if\n${\n${${}\n:\n!cd");
    }
}
