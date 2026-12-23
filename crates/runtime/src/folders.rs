//! Real paths behind placeholders such as `{programs}`.

use crate::sys;
use anyhow::{Result, ensure};
use installwerk_core::{manifest::Scope, placeholder};
use std::{
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

/// The folders of this computer for one scope.
#[derive(Clone, Debug)]
pub struct Folders {
    pub scope: Scope,
    /// Installation folder; unknown until the user has decided.
    pub app: PathBuf,
}

impl Folders {
    pub fn new(scope: Scope, app: PathBuf) -> Self {
        Folders { scope, app }
    }

    /// Fills the placeholders of a text, for example of an argument.
    pub fn fill(&self, template: &str) -> Result<String> {
        Ok(placeholder::expand(template, |name| {
            let folder = if name == "app" { Some(self.app.clone()) } else { sys::folder(name, self.scope) };
            folder.map(|f| f.to_string_lossy().into_owned())
        })?)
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
