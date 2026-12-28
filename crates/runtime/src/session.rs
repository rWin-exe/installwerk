//! Everything about one run of the installer or uninstaller, whether in a window or in a terminal.

use crate::{
    engine::{Installer, Observer},
    log::Log,
};
use anyhow::Context;
use installwerk_core::{
    container::Package,
    lang::Language,
    record::{Choices, Record},
};
use std::path::PathBuf;

/// What window and terminal need to know about this run.
pub struct Session {
    pub package: Package,
    pub exe: PathBuf,
    pub previous: Option<Record>,
    pub choices: Choices,
    pub log: Log,
    /// This is the uninstaller.
    pub removing: bool,
    /// Start without questions; people have agreed to the update already.
    pub at_once: bool,
    /// Where to write all answers, so that they can be used again.
    pub save_answers: Option<PathBuf>,
}

impl Session {
    /// The chosen language with the texts of this program.
    pub fn language(&self) -> Language {
        Language::new(&self.choices.language, &self.package.manifest.texts)
    }

    pub fn installer<'a>(&'a self, observer: &'a dyn Observer) -> Installer<'a> {
        Installer { package: &self.package, runtime: &self.exe, observer, log: &self.log }
    }

    pub fn save_answers(&self, choices: &Choices) -> anyhow::Result<()> {
        let Some(file) = &self.save_answers else { return Ok(()) };
        let choices = choices.without_secrets(&self.package.manifest);
        std::fs::write(file, serde_json::to_vec_pretty(&choices)?)
            .with_context(|| format!("cannot write {}", file.display()))
    }
}
