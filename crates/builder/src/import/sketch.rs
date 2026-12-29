//! What a script of another installer says, in the terms of Installwerk. Every reader fills one of these. Then it is
//! tidied up here: much of what others have to write down one by one is a single setting in a project.

use super::{Imported, Note, writer};
use crate::{arguments, compile::slug, files::patterns};
use installwerk_core::Text;
use std::collections::BTreeMap;

/// Folder of the program in the notation of project files.
pub const APP: &str = "{app}/";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct When {
    pub component: Option<String>,
    pub option: Option<String>,
    /// A system such as `windows-arm64`.
    pub only: Option<&'static str>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files {
    pub from: String,
    pub to: String,
    pub rename: Option<String>,
    pub exclude: Vec<String>,
    pub keep: bool,
    pub when: When,
}

/// A component or an option.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub id: String,
    pub name: Text,
    pub description: Option<Text>,
    pub required: bool,
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Menu,
    Desktop,
    Autostart,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut {
    pub place: Place,
    pub name: Text,
    /// Relative to the folder of the program.
    pub target: String,
    pub args: Vec<String>,
    pub when: When,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    Text(String),
    Number(u32),
    List(Vec<String>),
}

impl Data {
    fn text(&self) -> &str {
        match self {
            Data::Text(text) => text,
            _ => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegistryValue {
    /// With `HKCU\` or `HKLM\` in front only if it does not depend on who gets the program.
    pub key: String,
    pub name: String,
    pub data: Data,
    pub when: When,
    pub line: String,
}

impl RegistryValue {
    /// The key in lower case without its root.
    fn place(&self) -> String {
        let key = self.key.to_lowercase();
        key.trim_start_matches("hkcu\\").trim_start_matches("hklm\\").to_owned()
    }
}

/// A kind of file that belongs to the program.
#[derive(Clone, Debug, PartialEq)]
pub struct FileType {
    pub extension: String,
    pub name: String,
    pub open_with: String,
    pub mime: Option<String>,
    pub when: When,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub scheme: String,
    pub open_with: String,
    pub when: When,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Command {
    pub run: Run,
    pub undo: Option<Run>,
    pub optional: bool,
    pub when: When,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Service {
    pub name: String,
    pub label: String,
    pub description: String,
    pub program: String,
    pub args: Vec<String>,
    pub manual: bool,
}

/// How to get rid of a program that was installed with the script.
#[derive(Clone, Debug, PartialEq)]
pub struct Old {
    /// Its name in the list of installed programs of the registry.
    pub key: String,
    /// What its uninstaller needs to ask no questions.
    pub args: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct Sketch {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub description: Option<Text>,
    pub website: String,
    pub support: String,
    pub copyright: String,
    pub icon: Option<String>,
    pub license: Option<Text>,
    /// The program that people start, relative to its folder and with its ending.
    pub main: Option<String>,
    pub scope: Option<&'static str>,
    pub folder: Option<String>,
    pub fixed_folder: bool,
    pub files: Vec<Files>,
    pub components: Vec<Part>,
    pub options: Vec<Part>,
    pub shortcuts: Vec<Shortcut>,
    pub file_types: Vec<FileType>,
    pub links: Vec<Link>,
    pub registry: Vec<RegistryValue>,
    pub variables: BTreeMap<String, String>,
    /// Programs that can be started in a terminal.
    pub terminal: Vec<String>,
    pub services: Vec<Service>,
    pub commands: Vec<Command>,
    /// Common software such as `vcredist`.
    pub software: Vec<String>,
    pub windows: Option<String>,
    pub theme: Option<&'static str>,
    pub languages: Vec<String>,
    pub targets: Vec<&'static str>,
    pub output: Option<String>,
    pub file_name: Option<String>,
    pub fast: bool,
    pub old: Option<Old>,
    pub notes: Vec<Note>,
}

impl Sketch {
    /// Something that needs the attention of the author.
    pub fn note(&mut self, line: &str, text: impl Into<String>) {
        self.note_about(line, text, "");
    }

    /// The same remark about several things is only made once.
    pub fn note_about(&mut self, line: &str, text: impl Into<String>, thing: &str) {
        let text = text.into();
        let at = self.notes.iter().position(|note| note.text == text).unwrap_or_else(|| {
            self.notes.push(Note { lines: Vec::new(), text, things: Vec::new() });
            self.notes.len() - 1
        });
        let note = &mut self.notes[at];
        for (list, new) in [(&mut note.lines, line), (&mut note.things, thing.trim())] {
            if !new.is_empty() && !list.iter().any(|known| known == new) {
                list.push(new.to_owned());
            }
        }
    }

    /// Writes the project file. `source` is the name of the script.
    pub fn finish(mut self, source: &str) -> Imported {
        self.complete();
        self.classes();
        self.known_places();
        self.drop_duplicates();
        self.drop_parts();
        self.notes.iter_mut().for_each(|note| note.lines.sort_by_key(|line| Note::order(Some(line))));
        self.notes.sort_by_key(|note| Note::order(note.lines.first()));
        let text = writer::write(&self, source);
        Imported { text, notes: self.notes }
    }

    /// Without a name and a version there is no project.
    fn complete(&mut self) {
        if self.name.trim().is_empty() {
            self.name = "My program".into();
            self.note("", "The script does not say what the program is called. Enter the name in [app].");
        }
        if self.version.trim().is_empty() {
            self.version = "1.0.0".into();
            self.note("", "The script does not say which version it is. Enter it in [app].");
        }
        if self.targets.is_empty() {
            self.targets.push("windows-x64");
        }
        if self.main.is_none() {
            let programs = self.shortcuts.iter().filter(|s| s.args.is_empty() && is_program(&s.target));
            self.main = programs.min_by_key(|s| s.place != Place::Menu).map(|s| s.target.clone());
        }
    }

    /// File types and links are single settings instead of many values in the registry.
    fn classes(&mut self) {
        const CLASSES: &str = "software\\classes\\";
        let all = std::mem::take(&mut self.registry);
        let (classes, rest): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|value| value.place().starts_with(CLASSES));
        self.registry = rest;
        let path = |value: &RegistryValue| -> String {
            let start = value.key.len() - value.place().len() + CLASSES.len();
            value.key[start..].trim_end_matches('\\').to_owned()
        };
        let find = |wanted: &str, name: &str| {
            let mut values = classes.iter();
            values.find(|v| path(v).eq_ignore_ascii_case(wanted) && v.name.eq_ignore_ascii_case(name))
        };
        let text = |wanted: &str, name: &str| {
            find(wanted, name).map(|value| value.data.text().to_owned()).filter(|text| !text.is_empty())
        };
        // `"{app}\Notes.exe" "%1"` names the program.
        let opener =
            |class: &str| own_program(&text(&format!("{class}\\shell\\open\\command"), "")?).map(|own| own.0);
        let mut done = Vec::<String>::new();
        for value in &classes {
            let path = path(value);
            let class = path.split('\\').next().unwrap_or_default().to_owned();
            if done.iter().any(|d| d.eq_ignore_ascii_case(&class)) {
                continue;
            }
            if let Some(extension) = class.strip_prefix('.') {
                let named = path.to_lowercase().ends_with("\\openwithprogids").then(|| value.name.clone());
                let kind = named.filter(|kind| !kind.is_empty()).or_else(|| text(&class, ""));
                let Some((kind, open_with)) = kind.and_then(|kind| Some((kind.clone(), opener(&kind)?)))
                else {
                    continue;
                };
                self.file_types.push(FileType {
                    extension: extension.to_owned(),
                    name: text(&kind, "").unwrap_or_else(|| format!("{} {extension}", self.name)),
                    open_with,
                    mime: text(&class, "Content Type"),
                    when: value.when.clone(),
                });
                done.extend([class, kind]);
            } else if find(&class, "URL Protocol").is_some()
                && let Some(open_with) = opener(&class)
            {
                self.links.push(Link { scheme: class.clone(), open_with, when: value.when.clone() });
                done.push(class);
            }
        }
        // What Windows needs to open a file is made anew. Everything else around it would not fit any more.
        let usual =
            ["", "\\defaulticon", "\\shell", "\\shell\\open", "\\shell\\open\\command", "\\openwithprogids"];
        for value in classes {
            let path = path(&value).to_lowercase();
            let class = path.split('\\').next().unwrap_or_default();
            if !done.iter().any(|d| d.eq_ignore_ascii_case(class)) {
                self.registry.push(value);
            } else if !usual.contains(&&path[class.len()..]) {
                self.note_about(
                    &value.line,
                    "Installwerk describes file types itself, and leaves out this",
                    &value.key,
                );
            }
        }
    }

    /// Some places in the registry have settings of their own.
    fn known_places(&mut self) {
        for value in std::mem::take(&mut self.registry) {
            let place = value.place();
            let is_free = value.when == When::default();
            if place.contains("\\currentversion\\uninstall") {
                // Every installer enters its program there.
            } else if place.ends_with("\\currentversion\\run") {
                match own_program(value.data.text()) {
                    Some((target, args)) => {
                        // The name in the registry is for Windows, not for people.
                        let name = Text::from(self.name.as_str());
                        self.shortcuts.push(Shortcut {
                            place: Place::Autostart,
                            name,
                            target,
                            args,
                            when: value.when,
                        });
                    }
                    None => self.registry.push(value),
                }
            } else if place == "environment" || place.ends_with("\\session manager\\environment") {
                if value.name.eq_ignore_ascii_case("path") {
                    self.search_path(&value);
                } else if !value.name.is_empty() {
                    if !is_free {
                        self.note_about(&value.line, "The variable is always set now", &value.name);
                    }
                    self.variables.insert(value.name.clone(), value.data.text().to_owned());
                }
            } else {
                self.registry.push(value);
            }
        }
    }

    /// Installwerk adds the folders of all programs that are meant for the terminal.
    fn search_path(&mut self, value: &RegistryValue) {
        let text = value.data.text().replace('\\', "/");
        let folders = text.split(';').filter_map(|folder| folder.trim().strip_prefix("{app}"));
        let folders: Vec<String> = folders.map(|folder| folder.trim_matches('/').to_owned()).collect();
        if folders.is_empty() {
            self.note(
                &value.line,
                "This change of the search path is not taken over: see environment.commands.",
            );
        }
        for folder in folders {
            match self.program_in(&folder) {
                Some(program) if self.terminal.contains(&program) => {}
                Some(program) => {
                    if value.when != When::default() {
                        let text = "The program can always be started in a terminal now. The script made that optional.";
                        self.note(&value.line, text);
                    }
                    self.terminal.push(program);
                }
                None => self.note_about(
                    &value.line,
                    "This folder belongs to the search path. Name one of its programs in environment.commands",
                    &join("{app}", &folder),
                ),
            }
        }
    }

    /// Any program that is installed directly into this folder.
    fn program_in(&self, folder: &str) -> Option<String> {
        let files = self.files.iter().filter(|file| !file.from.contains('*'));
        let files = files.filter_map(|file| {
            let name = file.rename.as_deref().unwrap_or(file.from.rsplit('/').next()?);
            join(&file.to, name).strip_prefix(APP).map(str::to_owned)
        });
        let shortcuts = self.shortcuts.iter().map(|shortcut| shortcut.target.clone());
        let mut all = self.main.clone().into_iter().chain(shortcuts).chain(files);
        let is_there = |path: &String| path.rsplit_once('/').map_or("", |(place, _)| place) == folder;
        all.find(|path| is_program(path) && !path.contains('{') && is_there(path))
    }

    /// Scripts often name the program on its own and then once more with everything else in its folder.
    fn drop_duplicates(&mut self) {
        let mut files: Vec<Files> = Vec::new();
        for file in std::mem::take(&mut self.files) {
            if !files.contains(&file) {
                files.push(file);
            }
        }
        let whole: Vec<Files> = files.iter().filter(|file| !file.keep).cloned().collect();
        files.retain(|file| {
            let is_single = !file.from.contains(['*', '?']) && file.rename.is_none() && !file.keep;
            let is_covered = |by: &Files| {
                let (folder, deep) =
                    by.from.strip_suffix("/*").map_or((by.from.as_str(), true), |folder| (folder, false));
                let Some(inside) = file.from.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/'))
                else {
                    return false;
                };
                let place = inside.rsplit_once('/').map_or("", |(place, _)| place);
                by.when == file.when
                    && (deep || place.is_empty())
                    && join(&by.to, place) == file.to
                    && patterns(&by.exclude).is_ok_and(|excluded| !excluded.is_match(inside))
            };
            !(is_single && whole.iter().any(is_covered))
        });
        self.files = files;
        let mut shortcuts: Vec<Shortcut> = Vec::new();
        for shortcut in std::mem::take(&mut self.shortcuts) {
            if !shortcuts.contains(&shortcut) {
                shortcuts.push(shortcut);
            }
        }
        self.shortcuts = shortcuts;
    }

    /// Whatever nothing depends on would be a question without a consequence.
    fn drop_parts(&mut self) {
        let uses = |part: fn(&When) -> &Option<String>| -> Vec<String> {
            let shortcuts = self.shortcuts.iter().map(|shortcut| &shortcut.when);
            self.whens().chain(shortcuts).filter_map(|when| part(when).clone()).collect()
        };
        let (components, options) = (uses(|when| &when.component), uses(|when| &when.option));
        let mut dropped = Vec::new();
        for (parts, used) in [(&mut self.components, components), (&mut self.options, options)] {
            let (kept, unused) = std::mem::take(parts).into_iter().partition(|part| used.contains(&part.id));
            *parts = kept;
            dropped.extend::<Vec<Part>>(unused);
        }
        for part in dropped.iter().filter(|part| !part.required) {
            let text = "Nothing in the project file depends on these questions, so they are left out";
            self.note_about("", text, &part.id);
        }
        // Nobody has to look at a list in which there is nothing to choose.
        if self.components.iter().all(|part| part.required) {
            self.components.clear();
            let files = self.files.iter_mut().map(|x| &mut x.when);
            let registry = self.registry.iter_mut().map(|x| &mut x.when);
            let commands = self.commands.iter_mut().map(|x| &mut x.when);
            let types = self.file_types.iter_mut().map(|x| &mut x.when);
            let links = self.links.iter_mut().map(|x| &mut x.when);
            let shortcuts = self.shortcuts.iter_mut().map(|x| &mut x.when);
            let all = files.chain(registry).chain(commands).chain(types).chain(links).chain(shortcuts);
            all.for_each(|when| when.component = None);
        }
    }

    /// Every condition except for those of shortcuts.
    fn whens(&self) -> impl Iterator<Item = &When> {
        let files = self.files.iter().map(|x| &x.when);
        let registry = self.registry.iter().map(|x| &x.when);
        let commands = self.commands.iter().map(|x| &x.when);
        let types = self.file_types.iter().map(|x| &x.when);
        files.chain(registry).chain(commands).chain(types).chain(self.links.iter().map(|x| &x.when))
    }

    /// The place of the shortcuts if an option decides about nothing else. Installwerk asks such questions itself, in
    /// every language.
    pub fn asked_place(&self, option: &str) -> Option<Place> {
        if self.whens().any(|when| when.option.as_deref() == Some(option)) {
            return None;
        }
        let shortcuts = self.shortcuts.iter().filter(|s| s.when.option.as_deref() == Some(option));
        let mut places = shortcuts.map(|s| s.place);
        let first = places.next()?;
        places.all(|place| place == first).then_some(first)
    }
}

/// The program of a command line, if it is one of the project, and its arguments.
fn own_program(command: &str) -> Option<(String, Vec<String>)> {
    let mut words = arguments::split(command).into_iter();
    let program = words.next()?.replace('\\', "/");
    Some((program.strip_prefix(APP)?.to_owned(), words.collect()))
}

pub fn is_program(path: &str) -> bool {
    [".exe", ".bat", ".cmd"].iter().any(|ending| path.to_lowercase().ends_with(ending))
}

pub fn join(folder: &str, name: &str) -> String {
    match (folder, name) {
        (folder, "") => folder.to_owned(),
        ("", name) => name.to_owned(),
        (folder, name) => format!("{folder}/{name}"),
    }
}

/// A short name for the project file that no other part has.
pub fn short_id(name: &str, taken: &[Part]) -> String {
    let base = Some(slug(name)).filter(|base| !base.is_empty()).unwrap_or_else(|| "part".into());
    let numbered = (2..).map(|i| format!("{base}-{i}"));
    let mut names = std::iter::once(base.clone()).chain(numbered);
    names.find(|id| taken.iter().all(|part| part.id != *id)).unwrap_or(base)
}
