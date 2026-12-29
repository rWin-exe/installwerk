//! Values in the registry. Many of them only tell Windows something for which a project has a setting of its own.

use super::{
    paths::{APP, is_program, join},
    sketch::{FileType, Link, Place, RegistryValue, Shortcut, Sketch, When},
};
use crate::arguments;
use installwerk_core::Text;

impl Sketch {
    /// The key for a project file. It only names a root if that does not depend on who gets the program.
    pub fn key(
        &mut self,
        root: &str,
        key: &str,
        is_narrow: bool,
        by_scope: bool,
        line: &str,
    ) -> Option<String> {
        let is_narrow = root.ends_with("32") || (is_narrow && !root.ends_with("64"));
        let root = match root.trim_end_matches("32").trim_end_matches("64") {
            "HKCR" | "HKEY_CLASSES_ROOT" => return Some(format!("Software\\Classes\\{key}")),
            "HKA" | "SHCTX" | "SHELL_CONTEXT" => "",
            _ if by_scope => "",
            "HKLM" | "HKEY_LOCAL_MACHINE" if self.scope == Some("machine") => "",
            "HKLM" | "HKEY_LOCAL_MACHINE" => "HKLM\\",
            "HKCU" | "HKEY_CURRENT_USER" if self.scope == Some("user") => "",
            "HKCU" | "HKEY_CURRENT_USER" => "HKCU\\",
            _ => return None,
        };
        // Programs for 32 bits have a part of their own, except for what they share with others.
        let lower = key.to_ascii_lowercase();
        let shared = ["software\\classes", "software\\microsoft\\windows\\", "software\\wow6432node"];
        let is_own = lower.starts_with("software\\") && !shared.iter().any(|start| lower.starts_with(start));
        if is_narrow && is_own && root.is_empty() {
            match self.scope {
                Some("machine") => {
                    return Some(format!("Software\\WOW6432Node\\{}", &key["software\\".len()..]));
                }
                Some("ask") => {
                    let text = "If the program is installed for everybody, programs for 32 bits do not find these values. They look \
                                in Software\\WOW6432Node";
                    self.note_about(line, text, key);
                }
                _ => {}
            }
        }
        Some(format!("{root}{key}"))
    }

    /// File types and links are single settings instead of many values in the registry.
    pub(super) fn classes(&mut self) {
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
                let named =
                    path.to_ascii_lowercase().ends_with("\\openwithprogids").then(|| value.name.clone());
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
            let path = path(&value).to_ascii_lowercase();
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
    pub(super) fn known_places(&mut self) {
        // Windows allows more than a project can say.
        let is_plain = |name: &str| name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        for value in std::mem::take(&mut self.registry) {
            let place = value.place();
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
            } else if (place == "environment" || place.ends_with("\\session manager\\environment"))
                && is_plain(&value.name)
            {
                if value.name.eq_ignore_ascii_case("path") {
                    self.search_path(&value);
                } else if !value.name.is_empty() {
                    if self.is_optional(&value.when) {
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
                    if self.is_optional(&value.when) {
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

    /// Whether people can decide about something.
    fn is_optional(&self, when: &When) -> bool {
        let is_required = |id: &String| self.components.iter().any(|part| part.id == *id && part.required);
        when.option.is_some() || when.component.as_ref().is_some_and(|id| !is_required(id))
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
}

/// The program of a command line, if it is one of the project, and its arguments.
fn own_program(command: &str) -> Option<(String, Vec<String>)> {
    let mut words = arguments::split(command).into_iter();
    let program = words.next()?.replace('\\', "/");
    Some((program.strip_prefix(APP)?.to_owned(), words.collect()))
}
