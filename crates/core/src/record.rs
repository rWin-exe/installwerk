//! What is remembered about an installation. Upgrading, repairing and uninstalling depend on it.
//!
//! Newer installers have to understand the records of older ones: fields may be added with a default, but
//! never renamed or removed.

use crate::{
    Manifest,
    manifest::{App, Kind, Run, Scope},
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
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
    /// Answers to the questions of the project: ID and text.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub answers: BTreeMap<String, String>,
}

impl Choices {
    /// The decisions of the last time or, for a first installation, the suggestions of the project.
    pub fn suggested(manifest: &Manifest, previous: Option<&Record>) -> Choices {
        let mut choices = Choices {
            scope: manifest.install.scopes.first().copied().unwrap_or_default(),
            components: manifest.components.iter().filter(|c| c.selected).map(|c| c.id.clone()).collect(),
            options: manifest.options.iter().filter(|o| o.selected).map(|o| o.id.clone()).collect(),
            answers: manifest.questions().map(|q| (q.id.clone(), q.default.clone())).collect(),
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
        for question in manifest.questions() {
            let old = previous.and_then(|r| r.choices.answers.get(&question.id));
            if let Some(old) = old.filter(|a| question.problem(a).is_none()) {
                choices.answers.insert(question.id.clone(), old.clone());
            }
        }
        choices.components.retain(|c| manifest.components.iter().any(|m| m.id == *c));
        choices.components.extend(manifest.components.iter().filter(|c| c.required).map(|c| c.id.clone()));
        choices.options.retain(|o| manifest.options.iter().any(|m| m.id == *o));
        choices
    }

    /// The same without passwords, for everything that is written down.
    pub fn without_secrets(&self, manifest: &Manifest) -> Choices {
        let secret = |id: &String| manifest.questions().any(|q| q.id == *id && q.kind == Kind::Password);
        let answers = self.answers.iter().filter(|(id, _)| !secret(id));
        Choices { answers: answers.map(|(k, v)| (k.clone(), v.clone())).collect(), ..self.clone() }
    }
}

/// What is being done at the moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Prepare,
    /// Software of others that is needed as well.
    Download,
    Software,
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

    /// The place on the disk, if it is a folder.
    pub fn folder(&self) -> Option<&Path> {
        if let Item::Folder(path) = self { Some(path) } else { None }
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
    /// Those of the commands in `items` that take back something that upgrades do not do again.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub once: Vec<Run>,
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

    /// The records of all programs next to the one in `state`. What several of them have on their lists has to stay
    /// until the last one is gone. Those that cannot be read do not count.
    pub fn others(state: &Path) -> Vec<Record> {
        let ignores_case = cfg!(any(windows, target_os = "macos"));
        let is_own = |folder: &Path| match (folder.file_name(), state.file_name()) {
            (Some(name), Some(own)) if ignores_case => name.eq_ignore_ascii_case(own),
            (name, own) => name == own,
        };
        let entries = state.parent().and_then(|shared| std::fs::read_dir(shared).ok()).into_iter().flatten();
        let folders = entries.flatten().map(|entry| entry.path()).filter(|folder| !is_own(folder));
        folders.filter_map(|folder| Record::load(&folder).ok()?).collect()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).expect("a record is plain data")
    }

    /// Whether something stays on the computer unless people agree to delete it.
    pub fn has_settings(&self) -> bool {
        self.items.iter().any(|item| match item {
            Item::Keep(_) => true,
            Item::Undo(run) => run.asks_about_settings(),
            _ => false,
        })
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
    fn only_files_of_the_user_and_certain_commands_are_settings() {
        let run = |arg: &str| Item::Undo(Run { program: "notes".into(), args: vec![arg.into()] });
        let has_settings = |item: Item| Record { items: vec![item], ..Default::default() }.has_settings();
        assert!(has_settings(Item::Keep("notes.ini".into())));
        assert!(has_settings(run("--delete-data={delete_settings}")));
        assert!(!has_settings(run("--clean-up")));
        assert!(!has_settings(Item::File("notes".into())));
    }

    #[test]
    fn answers_are_remembered_except_for_passwords() {
        use crate::manifest::{Form, Question};
        let question = |id: &str, kind, default: &str| Question {
            id: id.into(),
            kind,
            default: default.into(),
            ..Default::default()
        };
        let questions = vec![
            question("port", Kind::Number, "80"),
            question("host", Kind::Text, "localhost"),
            question("secret", Kind::Password, ""),
        ];
        let forms = vec![Form { questions, ..Default::default() }];
        let manifest = Manifest { forms, ..Default::default() };
        let mut choices = Choices::suggested(&manifest, None);
        assert_eq!(choices.answers["port"], "80");
        choices.answers.insert("host".into(), "example.org".into());
        choices.answers.insert("secret".into(), "hush".into());
        choices.answers.insert("port".into(), "not a number".into());
        let record = Record { choices: choices.without_secrets(&manifest), ..Default::default() };
        assert!(!String::from_utf8(record.to_bytes()).unwrap().contains("hush"));
        let again = Choices::suggested(&manifest, Some(&record));
        assert_eq!((again.answers["host"].as_str(), again.answers["port"].as_str()), ("example.org", "80"));
    }

    #[test]
    fn records_with_missing_fields_can_be_read() {
        let old: Record =
            serde_json::from_str(r#"{"app":{"id":"x","version":"1"},"items":[{"file":"/a"}]}"#).unwrap();
        assert_eq!(old.items, [Item::File("/a".into())]);
    }
}
