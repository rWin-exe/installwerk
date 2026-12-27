//! Real paths behind placeholders such as `{programs}`.

use crate::sys;
use anyhow::{Result, ensure};
use installwerk_core::{manifest::Scope, placeholder, record::Choices};
use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

/// The folders of this computer for one scope.
#[derive(Clone, Debug)]
pub struct Folders {
    pub scope: Scope,
    /// Installation folder; unknown until the user has decided.
    pub app: PathBuf,
    /// The program that looks for updates and uninstalls, as soon as its place is known.
    pub updater: Option<PathBuf>,
    /// Answers to the questions of the project.
    answers: BTreeMap<String, String>,
}

impl Folders {
    pub fn new(scope: Scope, app: PathBuf) -> Self {
        Folders { scope, app, updater: None, answers: BTreeMap::new() }
    }

    pub fn of(choices: &Choices) -> Self {
        Folders { answers: choices.answers.clone(), ..Folders::new(choices.scope, choices.folder.clone()) }
    }

    /// The same answers and folders, but for another scope.
    pub fn with_scope(&self, scope: Scope) -> Self {
        Folders { scope, ..self.clone() }
    }

    /// The value of a single placeholder.
    pub fn value(&self, name: &str) -> Option<String> {
        if let Some(id) = name.strip_prefix("answer:") {
            return self.answers.get(id).cloned();
        }
        let folder = match name {
            "app" => Some(self.app.clone()),
            placeholder::UPDATER => self.updater.clone(),
            // Stays until somebody uninstalls the program and is asked.
            placeholder::DELETE_SETTINGS => return Some(format!("{{{name}}}")),
            other => sys::folder(other, self.scope),
        };
        folder.map(|f| f.to_string_lossy().into_owned())
    }

    /// Fills the placeholders of a text, for example of an argument.
    pub fn fill(&self, template: &str) -> Result<String> {
        Ok(placeholder::expand(template, |name| self.value(name))?)
    }

    /// Turns `{app}/bin/notes` into a path in the notation of this system.
    pub fn resolve(&self, template: &str) -> Result<PathBuf> {
        let text = self.fill(template)?;
        let path: PathBuf = Path::new(&text).components().collect();
        // A package must never be able to reach outside of the folders it names.
        ensure!(
            path.is_absolute() && !path.components().any(|c| c == Component::ParentDir),
            "the path \"{template}\" is not allowed"
        );
        Ok(path)
    }

    /// Where installations are remembered: record, uninstaller and, while working, the journal.
    pub fn state(&self, id: &str) -> PathBuf {
        match TEST_STATE.get() {
            Some(folder) => folder.join(id),
            None => sys::state_folder(self.scope).join(id),
        }
    }
}

/// Keeps tests away from real installations. It can only be set from code on purpose: a variable of the
/// environment would allow others to redirect an installation with administrator rights.
#[doc(hidden)]
pub static TEST_STATE: OnceLock<PathBuf> = OnceLock::new();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_filled_in_but_cannot_leave_their_place() {
        let mut choices = Choices { folder: std::env::temp_dir().join("notes"), ..Default::default() };
        choices.answers.insert("port".into(), "8080".into());
        choices.answers.insert("name".into(), "../../etc".into());
        let folders = Folders::of(&choices);
        assert_eq!(folders.fill("--port={answer:port}").unwrap(), "--port=8080");
        assert!(folders.fill("{answer:other}").is_err());
        assert!(folders.resolve("{app}/{answer:name}").is_err());
    }

    #[test]
    fn paths_stay_inside_known_folders() {
        let app = std::env::temp_dir().join("notes");
        let folders = Folders::new(Scope::User, app.clone());
        assert_eq!(folders.resolve("{app}/bin/x").unwrap(), app.join("bin").join("x"));
        for (name, _) in placeholder::FOLDERS {
            assert!(folders.resolve(&format!("{{{name}}}/x")).unwrap().is_absolute(), "{name}");
        }
        for bad in ["{app}/../x", "x/y", "{nope}/x"] {
            assert!(folders.resolve(bad).is_err(), "{bad}");
        }
    }
}
