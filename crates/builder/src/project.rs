//! The project file `installwerk.toml`.
//!
//! The comments in this file are more than documentation: they become the help texts in editors (through
//! the JSON Schema) and in the Studio. Write them for people who have never built an installer.

use installwerk_core::{
    Platform, Text,
    manifest::{Style, Theme, When},
};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, de};
use std::collections::BTreeMap;

/// Describes how to build installers for a program.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// Your program.
    pub app: App,
    /// How and where the program gets installed.
    #[serde(default)]
    pub install: Install,
    /// The files to install.
    #[serde(default)]
    pub files: Vec<Files>,
    /// Parts of the program that people can leave out.
    #[serde(default)]
    pub components: Vec<Component>,
    /// Additional yes/no questions.
    #[serde(default)]
    pub options: Vec<Choice>,
    /// Where the main program can be started from.
    #[serde(default)]
    pub shortcuts: Shortcuts,
    /// Look and languages of the installer.
    #[serde(default)]
    pub design: Design,
    /// What to build.
    #[serde(default)]
    pub build: Build,
    /// Replaces texts of the wizard, per language: `[texts.en]`.
    #[serde(default)]
    pub texts: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct App {
    /// Permanent ID such as `com.example.notes`. It connects new versions with installed ones, so never
    /// change it after the first release.
    pub id: Option<String>,
    /// Name of the program as people see it.
    pub name: String,
    /// Version number, for example `1.4.0`. Use `{env:NAME}` to take it from an environment variable.
    pub version: String,
    /// Person or company that publishes the program.
    #[serde(default)]
    pub publisher: String,
    /// One sentence that says what the program does.
    #[schemars(with = "Option<TextSchema>")]
    pub description: Option<Text>,
    /// Address of the website.
    #[serde(default)]
    pub website: String,
    /// Address where people get help.
    #[serde(default)]
    pub support: String,
    /// Copyright notice, for example `© 2026 Example Ltd`.
    #[serde(default)]
    pub copyright: String,
    /// The program that is started from the menu, relative to the installation folder. Endings such as
    /// `.exe` or `.app` are found automatically.
    pub main: Option<PerSystem>,
    /// Icon as PNG file, square, ideally 1024 × 1024 pixels.
    pub icon: Option<String>,
    /// Text file with licence terms that have to be accepted. One file or one per language.
    #[schemars(with = "Option<TextSchema>")]
    pub license: Option<Text>,
}

/// One value for all systems or a separate one for each: `{ windows = "Notes.exe", linux = "notes" }`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, expecting = "expected a text or a table with windows, macos and linux")]
pub enum PerSystem {
    Same(String),
    Each(EachSystem),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EachSystem {
    pub windows: Option<String>,
    pub macos: Option<String>,
    pub linux: Option<String>,
}

impl Default for PerSystem {
    fn default() -> Self {
        PerSystem::Same(String::new())
    }
}

impl PerSystem {
    pub fn get(&self, os: installwerk_core::Os) -> Option<&str> {
        use installwerk_core::Os;
        match self {
            PerSystem::Same(s) => Some(s),
            PerSystem::Each(e) => match os {
                Os::Windows => e.windows.as_deref(),
                Os::Macos => e.macos.as_deref(),
                Os::Linux => e.linux.as_deref(),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Install {
    /// Who gets the program.
    pub scope: Scope,
    /// Installation folder. The default fits the conventions of each system.
    pub folder: Option<PerSystem>,
    /// Let people choose another folder.
    pub ask_folder: bool,
    /// Allow replacing a newer version with an older one.
    pub allow_downgrade: bool,
}

impl Default for Install {
    fn default() -> Self {
        Install { scope: Scope::User, folder: None, ask_folder: true, allow_downgrade: false }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Only for the current user. Needs no administrator rights.
    #[default]
    User,
    /// For everybody who uses the computer. Needs administrator rights.
    Machine,
    /// Let people decide.
    Ask,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Files {
    /// A folder (its contents are installed), a single file, or a pattern such as `docs/**/*.pdf`.
    /// `{os}`, `{arch}` and `{target}` stand for the system being built for.
    pub from: String,
    /// Folder on the target computer.
    #[serde(default = "app_folder")]
    pub to: String,
    /// Files to leave out, for example `["*.pdb", "logs/**"]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    /// New name; possible only when `from` is a single file.
    pub rename: Option<String>,
    /// Settings that belong to the user: installed once, never overwritten or removed silently.
    #[serde(default)]
    pub keep: bool,
    /// Mark as program on macOS and Linux. Usually detected automatically.
    pub executable: Option<bool>,
    /// Only on these systems, for example `"windows"` or `["macos", "linux-x64"]`.
    #[serde(default, skip_serializing_if = "Systems::is_empty")]
    pub only: Systems,
    /// Only if this component is selected.
    pub component: Option<String>,
    /// Only if this option is ticked.
    pub option: Option<String>,
}

fn app_folder() -> String {
    "{app}".into()
}

/// Combines the three conditions that many entries have; everything given must be true.
pub fn when(only: &Systems, component: &Option<String>, option: &Option<String>) -> When {
    When { only: only.list(), component: component.clone(), option: option.clone() }
}

/// One system or a list of them.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Systems {
    One(#[schemars(with = "PlatformSchema")] Platform),
    Several(#[schemars(with = "Vec<PlatformSchema>")] Vec<Platform>),
}

impl Default for Systems {
    fn default() -> Self {
        Systems::Several(Vec::new())
    }
}

impl<'de> Deserialize<'de> for Systems {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged, expecting = "expected a system such as \"windows\" or a list of systems")]
        enum Raw {
            One(String),
            Several(Vec<String>),
        }
        Ok(match Raw::deserialize(d)? {
            Raw::One(s) => Systems::One(s.parse().map_err(de::Error::custom)?),
            Raw::Several(v) => Systems::Several(
                v.iter().map(|s| s.parse()).collect::<Result<_, _>>().map_err(de::Error::custom)?,
            ),
        })
    }
}

impl Systems {
    pub fn list(&self) -> Vec<Platform> {
        match self {
            Systems::One(p) => vec![*p],
            Systems::Several(v) => v.clone(),
        }
    }

    fn is_empty(&self) -> bool {
        matches!(self, Systems::Several(v) if v.is_empty())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Component {
    /// Short name used elsewhere in this file, for example `docs`.
    pub id: String,
    /// Name shown in the installer.
    #[schemars(with = "TextSchema")]
    pub name: Text,
    #[schemars(with = "Option<TextSchema>")]
    pub description: Option<Text>,
    /// Always installed; people see it but cannot remove it.
    #[serde(default)]
    pub required: bool,
    /// Whether it is ticked at the beginning.
    #[serde(default = "yes")]
    pub selected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// Short name used elsewhere in this file, for example `examples`.
    pub id: String,
    /// The text next to the checkbox.
    #[schemars(with = "TextSchema")]
    pub label: Text,
    /// Whether it is ticked at the beginning.
    #[serde(default)]
    pub selected: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Shortcuts {
    /// Entry in the start menu or application list.
    pub menu: Offer,
    /// Icon on the desktop.
    pub desktop: Offer,
    /// Start together with the computer.
    pub autostart: Offer,
    /// Further shortcuts, for example to a manual or a second program.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<Shortcut>,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Shortcuts {
            menu: Offer::Fixed(true),
            desktop: Offer::Asked(Asked::Optional),
            autostart: Offer::Fixed(false),
            extra: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shortcut {
    /// The text under the icon.
    #[schemars(with = "TextSchema")]
    pub name: Text,
    /// The file to open, relative to the installation folder.
    pub target: PerSystem,
    /// Arguments passed to the program.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Entry in the start menu or application list.
    #[serde(default = "Offer::always")]
    pub menu: Offer,
    /// Icon on the desktop.
    #[serde(default)]
    pub desktop: Offer,
    /// Start together with the computer.
    #[serde(default)]
    pub autostart: Offer,
    /// Only on these systems, for example `"windows"` or `["macos", "linux-x64"]`.
    #[serde(default, skip_serializing_if = "Systems::is_empty")]
    pub only: Systems,
    /// Only if this component is selected.
    pub component: Option<String>,
    /// Only if this option is ticked.
    pub option: Option<String>,
}

/// `true`, `false`, `"optional"` (people can tick it) or `"suggested"` (ticked, people can remove it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, expecting = "expected true, false, \"optional\" or \"suggested\"")]
pub enum Offer {
    Fixed(bool),
    Asked(Asked),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Asked {
    Optional,
    Suggested,
}

impl Offer {
    pub const fn always() -> Self {
        Offer::Fixed(true)
    }
}

impl Default for Offer {
    fn default() -> Self {
        Offer::Fixed(false)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Design {
    /// Light or dark; `auto` follows the setting of the computer.
    #[schemars(with = "ThemeSchema")]
    pub theme: Theme,
    /// `guided` leads through several pages, `express` needs a single click.
    #[schemars(with = "StyleSchema")]
    pub style: Style,
    /// Colour of buttons and highlights, for example `#2f6fed`.
    pub accent: Option<String>,
    /// PNG image shown at the side of the first page.
    pub banner: Option<String>,
    /// Languages offered, for example `["en", "de"]`. Default: all that Installwerk knows.
    pub languages: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Build {
    /// Folder for the finished installers.
    pub output: String,
    /// File name without ending.
    pub name: String,
    /// Systems to build for, for example `["windows-x64", "macos", "linux-x64"]`. Default: the system you
    /// are using.
    #[schemars(with = "Vec<PlatformSchema>")]
    pub targets: Vec<Platform>,
    /// `small` for publishing, `fast` for trying things out.
    pub compression: Compression,
}

impl Default for Build {
    fn default() -> Self {
        Build {
            output: "out".into(),
            name: "{name}-Setup-{version}-{target}".into(),
            targets: Vec::new(),
            compression: Compression::Small,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Compression {
    #[default]
    Small,
    Fast,
}

/// The JSON Schema that gives editors completion and help for project files.
pub fn schema() -> serde_json::Value {
    let mut schema = serde_json::to_value(schemars::schema_for!(Project)).expect("the schema is plain data");
    schema["title"] = "Installwerk project".into();
    schema
}

// Types of the core crate as they appear in the schema.

/// One text for everybody or one per language: `{ en = "Notes", de = "Notizen" }`.
#[derive(JsonSchema)]
#[serde(untagged)]
#[allow(dead_code)]
enum TextSchema {
    Same(String),
    PerLanguage(BTreeMap<String, String>),
}

#[derive(JsonSchema)]
#[allow(dead_code)]
enum PlatformSchema {
    #[serde(rename = "windows")]
    Windows,
    #[serde(rename = "windows-x64")]
    WindowsX64,
    #[serde(rename = "windows-arm64")]
    WindowsArm64,
    #[serde(rename = "macos")]
    Macos,
    #[serde(rename = "macos-x64")]
    MacosX64,
    #[serde(rename = "macos-arm64")]
    MacosArm64,
    #[serde(rename = "linux")]
    Linux,
    #[serde(rename = "linux-x64")]
    LinuxX64,
    #[serde(rename = "linux-arm64")]
    LinuxArm64,
}

#[derive(JsonSchema)]
#[serde(rename_all = "lowercase")]
#[allow(dead_code)]
enum ThemeSchema {
    Auto,
    Light,
    Dark,
}

#[derive(JsonSchema)]
#[serde(rename_all = "lowercase")]
#[allow(dead_code)]
enum StyleSchema {
    Guided,
    Express,
}
