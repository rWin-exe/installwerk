//! The compiled description of one installer. The builder writes it, the runtime reads it.
//!
//! Paths use `/` and may contain placeholders; the runtime turns them into real paths.

use crate::{
    Platform, Text,
    lang::{Msg, Texts},
    placeholder,
    update::Updates,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub app: App,
    pub platform: Option<Platform>,
    pub install: Install,
    pub requirements: Requirements,
    pub design: Design,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<Text>,
    pub components: Vec<Component>,
    pub options: Vec<Choice>,
    /// Pages with questions of the project itself.
    pub forms: Vec<Form>,
    pub entries: Vec<Entry>,
    pub groups: Vec<Group>,
    pub shortcuts: Vec<Shortcut>,
    pub file_types: Vec<FileType>,
    pub url_schemes: Vec<UrlScheme>,
    /// Programs that can be used in the terminal.
    pub terminal: Vec<Terminal>,
    pub variables: Vec<Variable>,
    pub registry: Vec<RegistryValue>,
    pub services: Vec<Service>,
    pub commands: Vec<Command>,
    /// Icon in the format that the desktop of the system needs as a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_file: Option<Data>,
    /// Package that is attached to the uninstaller, so that it looks like the installer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uninstaller: Option<Data>,
    /// Signature of the uninstaller on Windows: its two fields in the head, then what is appended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uninstaller_signature: Option<Data>,
    /// Licences of the libraries that the installer itself contains.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notices: Option<Data>,
    /// Where to look for new versions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updates: Option<Updates>,
    /// Languages offered in the wizard, the first one is used when nothing matches.
    pub languages: Vec<String>,
    /// Texts of the wizard, except for those in English that the project has not changed.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub texts: Texts,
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

/// What the computer has to offer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Requirements {
    /// Oldest build of Windows that works, for example 19045.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub windows: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub macos: Option<String>,
    /// Oldest version of the C library that works; the best measure for the age of a Linux system.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glibc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freebsd: Option<String>,
    /// In bytes. Less memory is a reason to warn, not to refuse.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub software: Vec<Software>,
}

/// Software of others that the program needs. If it is missing, its own installer is started first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Software {
    pub name: String,
    /// Any of them tells that it is there already.
    pub found: Vec<Sign>,
    /// Name of its installer. The ending decides how it is started.
    pub file: String,
    /// The installer itself if it is a part of the package.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Data>,
    /// Otherwise its address.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    /// The organisation that has to have signed it, for downloads whose contents change.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub publisher: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(skip_serializing_if = "When::is_always")]
    pub when: When,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sign {
    /// A file or folder. A star at the end of the name stands for anything.
    Path(String),
    /// A program that can be started by its name.
    Command(String),
    /// A value in the registry that is not empty and, if given, at least this version.
    Registry {
        key: String,
        name: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        version: String,
    },
}

/// A page with questions of the project itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    pub title: Text,
    pub text: Text,
    pub questions: Vec<Question>,
    #[serde(skip_serializing_if = "When::is_always")]
    pub when: When,
}

/// The answer is available as `{answer:id}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Question {
    pub id: String,
    pub label: Text,
    pub help: Text,
    pub kind: Kind,
    /// The suggested answer; may contain folders such as `{documents}`.
    pub default: String,
    #[serde(skip_serializing_if = "is_false")]
    pub required: bool,
    /// Smallest number or, for texts, the least number of letters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Alternative>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Text,
    Number,
    /// Never written into logs, records or answer files.
    Password,
    Choice,
    Folder,
    /// A file that exists.
    File,
    /// `true` or `false`.
    Checkbox,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Alternative {
    pub value: String,
    pub label: Text,
}

impl Manifest {
    pub fn questions(&self) -> impl Iterator<Item = &Question> {
        self.forms.iter().flat_map(|f| &f.questions)
    }
}

impl Question {
    /// Why an answer cannot be accepted, with the value that the text mentions.
    pub fn problem(&self, answer: &str) -> Option<(Msg, String)> {
        let answer = answer.trim();
        if answer.is_empty() {
            return self.required.then(|| (Msg::AnswerMissing, String::new()));
        }
        let limits = |value: i64, low: Msg, high: Msg| {
            let too_low = self.min.filter(|min| value < *min).map(|min| (low, min.to_string()));
            too_low.or_else(|| self.max.filter(|max| value > *max).map(|max| (high, max.to_string())))
        };
        match self.kind {
            Kind::Text | Kind::Password => {
                limits(answer.chars().count() as i64, Msg::AnswerShort, Msg::AnswerLong)
            }
            Kind::Number => match answer.parse() {
                Ok(number) => limits(number, Msg::AnswerSmall, Msg::AnswerLarge),
                Err(_) => Some((Msg::AnswerNumber, String::new())),
            },
            Kind::Choice => {
                let known = self.choices.iter().any(|c| c.value == answer);
                (!known).then(|| (Msg::AnswerChoice, String::new()))
            }
            Kind::Folder => {
                let path = std::path::Path::new(answer);
                (!path.is_absolute() || path.is_file()).then(|| (Msg::AnswerFolder, String::new()))
            }
            Kind::File => (!std::path::Path::new(answer).is_file()).then(|| (Msg::AnswerFile, String::new())),
            Kind::Checkbox => {
                (!["true", "false"].contains(&answer)).then(|| (Msg::AnswerChoice, String::new()))
            }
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
    /// Placeholders inside of the file are filled in while installing.
    #[serde(skip_serializing_if = "is_false")]
    pub fill: bool,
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

/// Files with this ending are opened with the program.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileType {
    /// Without the dot.
    pub extension: String,
    pub name: Text,
    pub mime: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "When::is_always")]
    pub when: When,
}

/// Links such as `acme-notes://…` are opened with the program.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UrlScheme {
    pub scheme: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "When::is_always")]
    pub when: When,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Terminal {
    /// What people type.
    pub name: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "When::is_always")]
    pub when: When,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "When::is_always")]
    pub when: When,
}

/// A value in the Windows registry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegistryValue {
    /// `HKCU\…`, `HKLM\…`, or without root for the one that fits the scope.
    pub key: String,
    /// Empty for the default value of the key.
    pub name: String,
    pub data: RegistryData,
    #[serde(default, skip_serializing_if = "When::is_always")]
    pub when: When,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RegistryData {
    Number(u32),
    Text(String),
    List(Vec<String>),
}

/// A program that runs in the background without anybody being logged in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Service {
    /// Technical name, unique on the computer.
    pub name: String,
    pub label: String,
    pub description: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Start together with the computer.
    pub automatic: bool,
    #[serde(default, skip_serializing_if = "When::is_always")]
    pub when: When,
}

/// When a command runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Occasion {
    /// For a new installation, an upgrade and a repair.
    #[default]
    Both,
    /// Only for a new installation. A component or an option that is chosen later is new as well.
    Install,
    /// Only when another version replaces the installed one, not for a repair.
    Upgrade,
}

impl Occasion {
    pub fn is_both(&self) -> bool {
        matches!(self, Occasion::Both)
    }
}

/// A program that runs as part of the installation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub run: Run,
    /// When it runs.
    #[serde(default, skip_serializing_if = "Occasion::is_both")]
    pub on: Occasion,
    /// Run before any file is copied instead of afterwards.
    #[serde(default, skip_serializing_if = "is_false")]
    pub before: bool,
    /// Continue even if it fails.
    #[serde(default, skip_serializing_if = "is_false")]
    pub optional: bool,
    /// Takes the effect back; used when uninstalling and when the installation fails.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<Run>,
    #[serde(default, skip_serializing_if = "When::is_always")]
    pub when: When,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Run {
    /// A path with placeholders or the name of a program that belongs to the system.
    pub program: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
}

impl Run {
    /// Whether the command wants to know if settings are deleted as well.
    pub fn asks_about_settings(&self) -> bool {
        let answer = format!("{{{}}}", placeholder::DELETE_SETTINGS);
        self.args.iter().any(|a| a.contains(&answer))
    }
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

impl Data {
    /// Sorted by this, all files come out of the package in one go. An empty file has the same position as the next
    /// one. It goes first, so that identical files stay next to each other.
    pub fn order(&self) -> (usize, u64, u64) {
        (self.group, self.offset, self.size)
    }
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
    fn answers_are_checked() {
        let question = |kind, required, min, max| Question {
            kind,
            required,
            min,
            max,
            choices: vec![Alternative { value: "a".into(), label: "A".into() }],
            ..Default::default()
        };
        let port = question(Kind::Number, true, Some(1), Some(65535));
        let name = question(Kind::Text, false, Some(3), None);
        for (question, answer, expected) in [
            (&port, "8080", None),
            (&port, " ", Some((Msg::AnswerMissing, ""))),
            (&port, "x", Some((Msg::AnswerNumber, ""))),
            (&port, "0", Some((Msg::AnswerSmall, "1"))),
            (&port, "70000", Some((Msg::AnswerLarge, "65535"))),
            (&name, "", None),
            (&name, "äö", Some((Msg::AnswerShort, "3"))),
            (&question(Kind::Choice, true, None, None), "b", Some((Msg::AnswerChoice, ""))),
            (&question(Kind::Folder, true, None, None), "relative", Some((Msg::AnswerFolder, ""))),
            (&question(Kind::File, true, None, None), "/no/such/file", Some((Msg::AnswerFile, ""))),
            (&question(Kind::Checkbox, true, None, None), "true", None),
        ] {
            let problem = question.problem(answer);
            assert_eq!(problem.as_ref().map(|(m, v)| (*m, v.as_str())), expected, "{answer:?}");
        }
    }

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
