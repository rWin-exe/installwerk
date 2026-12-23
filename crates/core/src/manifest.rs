//! The compiled description of one installer. The builder writes it, the runtime reads it.
//!
//! Paths use `/` and may contain placeholders; the runtime turns them into real paths.

use crate::{Platform, Text};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub app: App,
    pub platform: Option<Platform>,
    pub install: Install,
    pub design: Design,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<Text>,
    pub components: Vec<Component>,
    pub options: Vec<Choice>,
    pub entries: Vec<Entry>,
    pub groups: Vec<Group>,
    pub shortcuts: Vec<Shortcut>,
    /// Package that is attached to the uninstaller, so that it looks like the installer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uninstaller: Option<Data>,
    /// Languages offered in the wizard, the first one is used when nothing matches.
    pub languages: Vec<String>,
    /// Texts of the wizard that the project replaces: language, then key.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub texts: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    /// Permanent and readable, for example `com.example.notes`.
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub description: Text,
    pub website: String,
    pub support: String,
    pub copyright: String,
    /// The program that "Start now" opens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Only the current user, no administrator rights needed.
    #[default]
    User,
    /// Everybody who uses the computer.
    Machine,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Install {
    /// Allowed scopes; the first one is preselected.
    pub scopes: Vec<Scope>,
    pub user_folder: String,
    pub machine_folder: String,
    pub ask_folder: bool,
    pub allow_downgrade: bool,
}

impl Default for Install {
    fn default() -> Self {
        Install {
            scopes: vec![Scope::User],
            user_folder: "{programs}/{name}".into(),
            machine_folder: "{programs}/{name}".into(),
            ask_folder: true,
            allow_downgrade: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follows the setting of the operating system.
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Step by step, with an overview of all steps.
    #[default]
    Guided,
    /// One page with one button; details on request.
    Express,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Design {
    pub theme: Theme,
    pub style: Style,
    /// `#rrggbb`; empty means the default colour.
    pub accent: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<Image>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banner: Option<Image>,
}

/// Raw RGBA pixels, so that the runtime needs no image decoder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub data: Data,
}

/// A part of the program that can be left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Component {
    pub id: String,
    pub name: Text,
    pub description: Text,
    pub required: bool,
    pub selected: bool,
}

/// A yes/no question, for example "Create a desktop shortcut".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub id: String,
    pub label: Text,
    pub selected: bool,
}

/// Limits something to certain systems, components or options. Everything given must be true.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(default)]
pub struct When {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<Platform>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option: Option<String>,
}

impl When {
    pub fn is_always(&self) -> bool {
        self.only.is_empty() && self.component.is_none() && self.option.is_none()
    }

    pub fn allows(&self, on: Platform, components: &BTreeSet<String>, options: &BTreeSet<String>) -> bool {
        (self.only.is_empty() || self.only.iter().any(|p| p.applies_to(on)))
            && self.component.as_ref().is_none_or(|c| components.contains(c))
            && self.option.as_ref().is_none_or(|o| options.contains(o))
    }
}

/// A file, a symbolic link (`link` is set) or an empty folder (neither `link` nor `data`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Data>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub executable: bool,
    /// Belongs to the user once installed: never overwritten, never removed silently.
    #[serde(skip_serializing_if = "is_false")]
    pub keep: bool,
    #[serde(skip_serializing_if = "When::is_always")]
    pub when: When,
}

fn is_false(b: &bool) -> bool {
    !b
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// Start menu or list of applications.
    Menu,
    Desktop,
    /// Started together with the computer.
    Autostart,
}

/// A shortcut in exactly one place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shortcut {
    pub place: Place,
    pub name: Text,
    pub target: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "When::is_always")]
    pub when: When,
}

/// Where the contents of a file are found inside the package.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Data {
    pub group: usize,
    /// Position in the unpacked data of the group.
    pub offset: u64,
    pub size: u64,
    pub sha256: String,
}

/// Files that are always needed together, compressed as a sequence of independent blocks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub blocks: Vec<Block>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    /// Position of the compressed data, counted from the start of the package.
    pub offset: u64,
    pub size: u64,
    pub unpacked: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_must_all_hold() {
        let set = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        let when =
            When { only: vec!["linux".parse().unwrap()], component: Some("docs".into()), option: None };
        let linux = "linux-x64".parse().unwrap();
        assert!(when.allows(linux, &set(&["docs"]), &set(&[])));
        assert!(!when.allows(linux, &set(&[]), &set(&[])));
        assert!(!when.allows("windows".parse().unwrap(), &set(&["docs"]), &set(&[])));
        assert!(When::default().allows(linux, &set(&[]), &set(&[])));
    }
}
