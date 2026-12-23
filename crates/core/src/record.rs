//! What is remembered about an installation. Upgrading, repairing and uninstalling depend on it.
//!
//! Newer installers have to understand the records of older ones: fields may be added with a default, but
//! never renamed or removed.

use crate::{
    Manifest,
    manifest::{App, Run, Scope},
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    io,
    path::{Path, PathBuf},
};

/// What people decided in the wizard or on the command line.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    pub scope: Scope,
    pub folder: PathBuf,
    pub components: BTreeSet<String>,
    pub options: BTreeSet<String>,
    pub language: String,
}

impl Choices {
    /// The decisions of the last time or, for a first installation, the suggestions of the project.
    pub fn suggested(manifest: &Manifest, previous: Option<&Record>) -> Choices {
        let mut choices = Choices {
            scope: manifest.install.scopes.first().copied().unwrap_or_default(),
            components: manifest.components.iter().filter(|c| c.selected).map(|c| c.id.clone()).collect(),
            options: manifest.options.iter().filter(|o| o.selected).map(|o| o.id.clone()).collect(),
            ..Default::default()
        };
        if let Some(record) = previous {
            let old = &record.choices;
            choices.scope = old.scope;
            choices.folder = old.folder.clone();
            // Parts that did not exist last time keep the suggestion.
            choices.components.retain(|c| !record.known.contains(c));
            choices.components.extend(old.components.iter().cloned());
            choices.options.retain(|o| !record.known.contains(o));
            choices.options.extend(old.options.iter().cloned());
        }
        choices.components.retain(|c| manifest.components.iter().any(|m| m.id == *c));
        choices.components.extend(manifest.components.iter().filter(|c| c.required).map(|c| c.id.clone()));
        choices.options.retain(|o| manifest.options.iter().any(|m| m.id == *o));
        choices
    }
}

/// What is being done at the moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Prepare,
    Files,
    System,
    Cleanup,
    Undo,
}

/// One thing that was created and has to disappear when uninstalling.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Item {
    Folder(PathBuf),
    File(PathBuf),
    /// Belongs to the user: stays unless they agree to delete it.
    Keep(PathBuf),
    /// A value in the Windows registry.
    Registry {
        key: String,
        name: String,
    },
    /// A key that was created for such values.
    RegistryKey(String),
    /// A folder that was added to the search path for programs.
    SearchPath {
        folder: PathBuf,
        everyone: bool,
    },
    /// A line that was added to a text file of the system.
    Line {
        file: PathBuf,
        text: String,
    },
    Service {
        name: String,
        everyone: bool,
    },
    /// Takes the effect of a command back.
    Undo(Run),
}

impl Item {
    /// The place on the disk, if it is a file or folder of its own.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Item::Folder(p) | Item::File(p) | Item::Keep(p) => Some(p),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub app: App,
    pub choices: Choices,
    /// All components and options of that version, to recognise new ones when upgrading.
    pub known: BTreeSet<String>,
    pub installed_at: String,
    /// In the order of creation.
    pub items: Vec<Item>,
}

pub const RECORD_FILE: &str = "record.json";

impl Record {
    /// Reads the record of an installed program. `None` if it is not installed.
    pub fn load(state: &Path) -> Result<Option<Record>> {
        let path = state.join(RECORD_FILE);
        match std::fs::read(&path) {
            Ok(bytes) => {
                let record = serde_json::from_slice(&bytes);
                Ok(Some(record.with_context(|| format!("{} is damaged", path.display()))?))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).expect("a record is plain data")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{Choice, Component};

    #[test]
    fn upgrades_remember_decisions_and_suggest_new_parts() {
        let part = |id: &str, selected, required| Component {
            id: id.into(),
            selected,
            required,
            ..Default::default()
        };
        let set = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        let manifest = Manifest {
            components: vec![part("core", true, true), part("docs", true, false), part("new", true, false)],
            options: vec![Choice { id: "desktop".into(), ..Default::default() }],
            ..Default::default()
        };
        let first = Choices::suggested(&manifest, None);
        assert_eq!(first.components, set(&["core", "docs", "new"]));

        // Last time "docs" was removed, "desktop" was chosen, and "gone" still existed.
        let record = Record {
            known: set(&["core", "docs", "gone", "desktop"]),
            choices: Choices {
                folder: "/somewhere".into(),
                components: set(&["core", "gone"]),
                options: set(&["desktop"]),
                ..Default::default()
            },
            ..Default::default()
        };
        let again = Choices::suggested(&manifest, Some(&record));
        assert_eq!(again.components, set(&["core", "new"]));
        assert_eq!(again.options, set(&["desktop"]));
        assert_eq!(again.folder, PathBuf::from("/somewhere"));
    }

    #[test]
    fn records_with_missing_fields_can_be_read() {
        let old: Record =
            serde_json::from_str(r#"{"app":{"id":"x","version":"1"},"items":[{"file":"/a"}]}"#).unwrap();
        assert_eq!(old.items, [Item::File("/a".into())]);
    }
}
