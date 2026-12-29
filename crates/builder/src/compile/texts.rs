//! Placeholders in paths, arguments and files.

use super::{Compiler, names::folder_name};
use crate::{
    diagnostic::{Diagnostic, mistake, say, similar},
    edit::quoted,
    files,
    project::Updating,
};
use installwerk_core::{Os, manifest, placeholder};
use std::path::Path;

impl Compiler<'_> {
    /// Fills in what is known while building and makes sure that a path starts in a known folder.
    pub(super) fn path(&mut self, path: &str, field: &str) -> String {
        let folder = |name: &str| self.is_place(name);
        let clean = path.trim().replace('\\', "/");
        let clean = clean.trim_end_matches('/');
        let app = &self.loaded.project.app;
        let filled = placeholder::refine(clean, |name| match name {
            "name" => Some(placeholder::escape(&folder_name(&app.name))),
            "id" => Some(self.id.clone()),
            "publisher" => Some(placeholder::escape(&folder_name(&app.publisher))),
            n if folder(n) || self.is_answer(n) => Some(format!("{{{n}}}")),
            n => files::build_value(n, self.target, &self.version).map(|v| placeholder::escape(&v)),
        });
        let filled = match filled {
            Ok(filled) => filled,
            Err(e) => {
                if let Some(d) = self.unknown_answer(clean, field) {
                    self.messages.push(d);
                    return "{app}".into();
                }
                let names = || placeholder::FOLDERS.iter().map(|(n, _)| *n);
                let wrong = placeholder::names(clean).unwrap_or_default();
                let best = wrong.iter().filter(|w| !folder(w)).find_map(|w| similar(w, names()));
                let d = Diagnostic::error(field, mistake(&e));
                self.messages.push(match best {
                    Some(best) => d.help(say!("did you mean {{}}?", best)),
                    None => d.help(say!(
                        "possible folders: {}",
                        names().map(|n| format!("{{{n}}}")).collect::<Vec<_>>().join(", ")
                    )),
                });
                return "{app}".into();
            }
        };
        let known = filled.starts_with('{') && !filled.starts_with("{{");
        let absolute = known || (self.target.os != Os::Windows && filled.starts_with('/'));
        let drive = self.target.os == Os::Windows && filled.get(1..3) == Some(":/");
        if !absolute && !drive {
            let better = format!("{{app}}/{}", filled.trim_start_matches("./"));
            self.messages.push(
                Diagnostic::error(field, say!("\"{}\" does not say where the folder is", path))
                    .help(say!("for a folder inside the installation folder write \"{}\"", better))
                    .fix(say!("Place it inside the installation folder"), quoted(&better)),
            );
        }
        if filled.split('/').any(|p| p == ".." || p == ".") {
            self.messages.push(Diagnostic::error(field, say!("a path must not contain \"..\" or \".\"")));
        }
        filled
    }

    pub(super) fn fill_all(&mut self, list: &[String], field: &str) -> Vec<String> {
        list.iter().map(|t| self.fill(t, field)).collect()
    }

    /// Fills in what is known while building and checks the rest.
    pub(super) fn fill(&mut self, text: &str, field: &str) -> String {
        let folder = |name: &str| self.is_place(name);
        let app = &self.loaded.project.app;
        let filled = placeholder::refine(text, |name| match name {
            "name" => Some(placeholder::escape(&app.name)),
            "id" => Some(self.id.clone()),
            "publisher" => Some(placeholder::escape(&app.publisher)),
            n if folder(n) || self.is_answer(n) => Some(format!("{{{n}}}")),
            n @ placeholder::DELETE_SETTINGS if field.ends_with(".undo.args") => Some(format!("{{{n}}}")),
            n => files::build_value(n, self.target, &self.version).map(|v| placeholder::escape(&v)),
        });
        filled.unwrap_or_else(|e| {
            if let Some(d) = self.unknown_answer(text, field) {
                self.messages.push(d);
                return String::new();
            }
            let names: Vec<String> = placeholder::FOLDERS.iter().map(|(n, _)| format!("{{{n}}}")).collect();
            self.messages.push(Diagnostic::error(field, mistake(&e)).help(say!(
                "possible are {} and {name}, {version}, {id}; write {{ for a brace",
                names.join(", ")
            )));
            String::new()
        })
    }

    /// Whether a placeholder becomes a path on the computer.
    pub(super) fn is_place(&self, name: &str) -> bool {
        let updates = self.loaded.project.publish.updates != Updating::Off;
        placeholder::FOLDERS.iter().any(|(n, _)| *n == name) || (name == placeholder::UPDATER && updates)
    }

    /// Whether a placeholder such as `answer:port` belongs to a question of the project.
    pub(super) fn is_answer(&self, name: &str) -> bool {
        name.strip_prefix("answer:").is_some_and(|id| self.answers().any(|known| known == id))
    }

    pub(super) fn answers(&self) -> impl Iterator<Item = &str> {
        self.loaded.project.pages.iter().flat_map(|p| &p.fields).map(|f| f.id.as_str())
    }

    /// Explains a placeholder for an answer that does not exist.
    pub(super) fn unknown_answer(&self, text: &str, field: &str) -> Option<Diagnostic> {
        let names = placeholder::names(text).ok()?;
        let wrong = names.iter().filter_map(|n| n.strip_prefix("answer:"));
        let wrong = wrong.into_iter().find(|id| !self.answers().any(|known| known == *id))?;
        let d = Diagnostic::error(field, say!("there is no question with the short name \"{}\"", wrong));
        Some(match similar(wrong, self.answers()) {
            Some(best) => d.help(say!("did you mean \"{}\"?", best)),
            None => d
                .help(say!("add a page with this question"))
                .notation(say!("pages are written as [[pages]], questions as [[pages.fields]]")),
        })
    }

    /// Checks a file whose placeholders are filled in while installing.
    pub(super) fn template(&mut self, file: &Path, field: &str) {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let small = file.metadata().is_ok_and(|m| m.len() < 4 << 20);
        let text = Some(()).filter(|()| small).and_then(|()| std::fs::read_to_string(file).ok());
        let Some(text) = text else {
            self.messages.push(
                Diagnostic::error(format!("{field}.fill"), say!("\"{}\" is not a small text file", name))
                    .help(say!("placeholders can only be replaced in texts")),
            );
            return;
        };
        for piece in text.split("{answer:").skip(1) {
            let id = piece.split('}').next().unwrap_or_default();
            if let Some(d) = self.unknown_answer(&format!("{{answer:{id}}}"), &format!("{field}.fill")) {
                self.messages.push(d);
            }
        }
    }

    /// Whether a text contains the answer to a question for a password.
    pub(super) fn mentions_password(&self, text: &str) -> bool {
        let secret = |name: &String| {
            let mut fields = self.loaded.project.pages.iter().flat_map(|p| &p.fields);
            let id = name.strip_prefix("answer:");
            fields.any(|f| Some(f.id.as_str()) == id && f.kind == manifest::Kind::Password)
        };
        placeholder::names(text).is_ok_and(|names| names.iter().any(secret))
    }

    /// Some places can be read by everybody on the computer, for as long as the program is installed.
    pub(super) fn refuse_passwords<'a>(&mut self, field: &str, texts: impl IntoIterator<Item = &'a String>) {
        if texts.into_iter().any(|t| self.mentions_password(t)) {
            self.messages.push(
                Diagnostic::error(field, say!("others on the computer could read this password"))
                    .help(say!("the program could read it from a file in which placeholders are filled in"))
                    .notation(say!("use a section [[files]] with fill = true")),
            );
        }
    }
}
