//! The project file `installwerk.toml`.
//!
//! The comments in this file are more than documentation: they become the help texts in editors (through
//! the JSON Schema) and in the Studio. Write them for people who have never built an installer. The first
//! paragraph explains the thing itself; how to write it down belongs into a second one, which the Studio
//! leaves out.

use installwerk_core::{
    Arch, Os, Platform, Text,
    manifest::{Kind, RegistryData, Style, Theme, When},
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
    /// Files that are opened with your program. On macOS they are written into the Info.plist of the
    /// application bundle.
    #[serde(default)]
    pub file_types: Vec<FileType>,
    /// Links that open your program, for example `acme-notes://…`. On macOS they are written into the
    /// Info.plist of the application bundle.
    #[serde(default)]
    pub links: Vec<Link>,
    /// Terminal commands and environment variables.
    #[serde(default)]
    pub environment: Environment,
    /// Values in the Windows registry. Your program only needs this for things that others look up there.
    #[serde(default)]
    pub registry: Vec<RegistryValue>,
    /// Programs that run in the background, even if nobody is logged in.
    #[serde(default)]
    pub services: Vec<Service>,
    /// Programs that run as part of the installation, for everything that has no section of its own.
    #[serde(default)]
    pub commands: Vec<Command>,
    /// What the computer has to offer.
    #[serde(default)]
    pub requirements: Requirements,
    /// Software of others that your program needs. If it is missing, its own installer runs first.
    #[serde(default)]
    pub software: Vec<Software>,
    /// Pages with questions of your own. The answers can be used in files, arguments and values.
    #[serde(default)]
    pub pages: Vec<Page>,
    /// Look and languages of the installer.
    #[serde(default)]
    pub design: Design,
    /// What to build.
    #[serde(default)]
    pub build: Build,
    /// How the finished files get to people.
    #[serde(default)]
    pub publish: Publish,
    /// Programs that sign the finished files. Without a signature, the systems warn about unknown software.
    #[serde(default)]
    pub signing: Signing,
    /// Replaces texts of the installer.
    ///
    /// Per language: `[texts.en]`. The command `installwerk texts` lists all of them.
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
    /// The program that is started from the menu. Endings such as `.exe` or `.app` are found automatically.
    ///
    /// The path is relative to the installation folder.
    pub main: Option<PerSystem>,
    /// Icon as PNG or ICO file, square, ideally 1024 × 1024 pixels.
    pub icon: Option<String>,
    /// Text file with licence terms that have to be accepted.
    ///
    /// One file or one per language: `{ en = "license.en.txt", de = "license.de.txt" }`.
    #[schemars(with = "Option<TextSchema>")]
    pub license: Option<Text>,
}

/// One value for all systems or a separate one for each: `{ windows = "Notes.exe", linux = "notes" }`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, expecting = "expected a text or a table with windows, macos, linux and freebsd")]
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
    pub freebsd: Option<String>,
}

impl Default for PerSystem {
    fn default() -> Self {
        PerSystem::Same(String::new())
    }
}

impl PerSystem {
    pub fn get(&self, os: Os) -> Option<&str> {
        match self {
            PerSystem::Same(s) => Some(s),
            PerSystem::Each(e) => match os {
                Os::Windows => e.windows.as_deref(),
                Os::Macos => e.macos.as_deref(),
                Os::Linux => e.linux.as_deref(),
                Os::Freebsd => e.freebsd.as_deref(),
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
    ///
    /// The project file and the folder with the finished installers are left out automatically.
    pub from: String,
    /// Folder on the target computer.
    #[serde(default = "app_folder")]
    pub to: String,
    /// Files to leave out, for example `*.pdb` or `logs/**`.
    ///
    /// A list: `["*.pdb", "logs/**"]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    /// Installs the file under another name.
    ///
    /// Possible only when `from` is a single file.
    pub rename: Option<String>,
    /// Settings that belong to the user: installed once, never overwritten or removed silently.
    #[serde(default)]
    pub keep: bool,
    /// Mark as program on macOS, Linux and FreeBSD. Usually detected automatically.
    pub executable: Option<bool>,
    /// Replace placeholders such as `{app}` or `{answer:port}` inside of the file, for example in a
    /// configuration file.
    #[serde(default)]
    pub fill: bool,
    /// The systems this is meant for.
    ///
    /// For example `"windows"` or `["macos", "linux-x64"]`. Default: all.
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
    /// Short name for the project file, for example `docs`.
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
    /// Short name for the project file, for example `examples`.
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
    /// The systems this is meant for.
    ///
    /// For example `"windows"` or `["macos", "linux-x64"]`. Default: all.
    #[serde(default, skip_serializing_if = "Systems::is_empty")]
    pub only: Systems,
    /// Only if this component is selected.
    pub component: Option<String>,
    /// Only if this option is ticked.
    pub option: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileType {
    /// Ending without the dot, for example `note`.
    pub extension: String,
    /// Description, for example `Acme note`.
    #[schemars(with = "TextSchema")]
    pub name: Text,
    /// The program that opens the files. Defaults to the main program.
    pub open_with: Option<PerSystem>,
    /// Technical name of the type, for example `application/x-acme-note`. Only needed if there is an
    /// official one.
    pub mime: Option<String>,
    /// The systems this is meant for.
    ///
    /// For example `"windows"` or `["macos", "linux-x64"]`. Default: all.
    #[serde(default, skip_serializing_if = "Systems::is_empty")]
    pub only: Systems,
    /// Only if this component is selected.
    pub component: Option<String>,
    /// Only if this option is ticked.
    pub option: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Link {
    /// The part before the colon, for example `acme-notes`.
    pub scheme: String,
    /// The program that opens the links. Defaults to the main program.
    pub open_with: Option<PerSystem>,
    /// The systems this is meant for.
    ///
    /// For example `"windows"` or `["macos", "linux-x64"]`. Default: all.
    #[serde(default, skip_serializing_if = "Systems::is_empty")]
    pub only: Systems,
    /// Only if this component is selected.
    pub component: Option<String>,
    /// Only if this option is ticked.
    pub option: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Environment {
    /// Programs that people can start in the terminal by their name.
    ///
    /// For example `["notes"]`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<PerSystem>,
    /// Variables of the system that other programs can read.
    ///
    /// For example `{ ACME_HOME = "{app}" }`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub variables: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegistryValue {
    /// The key, for example `Software\Acme\Notes`. It belongs to the user or to the computer, depending on who
    /// the program is installed for. Start with `HKCU\` or `HKLM\` to decide yourself.
    ///
    /// Inside of quotes, every backslash has to be written twice.
    pub key: String,
    /// Name of the value. Without a name, it is the default value of the key.
    #[serde(default)]
    pub name: String,
    /// A text, a number or a list of texts.
    #[schemars(with = "RegistryDataSchema")]
    pub value: RegistryData,
    /// Only if this component is selected.
    pub component: Option<String>,
    /// Only if this option is ticked.
    pub option: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Service {
    /// Technical name without spaces, for example `acme-sync`.
    pub name: String,
    /// Name shown to people. Defaults to the technical name.
    #[serde(default)]
    pub label: String,
    /// One sentence that says what it does.
    #[serde(default)]
    pub description: String,
    /// The program, relative to the installation folder.
    pub program: PerSystem,
    /// Arguments passed to the program.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// When it starts.
    #[serde(default)]
    pub start: Start,
    /// The systems this is meant for.
    ///
    /// For example `"windows"` or `["macos", "linux-x64"]`. Default: all.
    #[serde(default, skip_serializing_if = "Systems::is_empty")]
    pub only: Systems,
    /// Only if this component is selected.
    pub component: Option<String>,
    /// Only if this option is ticked.
    pub option: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Start {
    /// Right after the installation and then together with the computer.
    #[default]
    Automatic,
    /// Only when somebody starts it.
    Manual,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Command {
    /// One of your programs, or a program of the system such as `systemctl`.
    pub run: PerSystem,
    /// Arguments passed to the program.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// When the command runs.
    #[serde(default)]
    pub on: Occasion,
    /// Before or after the files are copied.
    #[serde(default)]
    pub moment: Moment,
    /// Continue even if the command fails. Otherwise a failure undoes the installation.
    #[serde(default)]
    pub optional: bool,
    /// Takes the effect back when uninstalling, or when the component is deselected later.
    ///
    /// For example `{ run = "notes", args = ["--cleanup"] }`.
    pub undo: Option<Undo>,
    /// The systems this is meant for.
    ///
    /// For example `"windows"` or `["macos", "linux-x64"]`. Default: all.
    #[serde(default, skip_serializing_if = "Systems::is_empty")]
    pub only: Systems,
    /// Only if this component is selected.
    pub component: Option<String>,
    /// Only if this option is ticked.
    pub option: Option<String>,
}

/// When a command runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Moment {
    /// Before anything is copied. Only programs of the system can be used then.
    Before,
    /// When all files are in place.
    #[default]
    After,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Undo {
    /// One of your programs, or a program of the system.
    pub run: PerSystem,
    /// Arguments passed to the program.
    ///
    /// `{delete_settings}` becomes `true` or `false`, depending on whether people want to get rid of their
    /// settings as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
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
pub struct Requirements {
    /// Oldest version of Windows that works.
    ///
    /// For example `"10"`, `"11 24H2"` or a build number such as `"19045"`.
    pub windows: Option<String>,
    /// Oldest version of macOS that works, for example `13`. Usually taken from your application.
    pub macos: Option<String>,
    /// Oldest Linux that works, measured by its C library, for example `2.35`. Usually taken from your program.
    pub glibc: Option<String>,
    /// Oldest version of FreeBSD that works, for example `14.3`. Usually taken from your program.
    pub freebsd: Option<String>,
    /// Memory in gigabytes. People with less are warned but can go on.
    pub memory: Option<u32>,
    /// Common software that your program needs on Windows. If it is missing, it is loaded from its publisher.
    ///
    /// For example `["vcredist", "dotnet-desktop-10"]`. Known are `vcredist`, `webview2` and, with any version
    /// at the end, `dotnet-10`, `dotnet-desktop-10` and `aspnetcore-10`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub software: Vec<String>,
    /// Packages that Debian and Ubuntu have to install as well, for example `ffmpeg`.
    ///
    /// Only for `deb`. The common libraries that your programs use are found automatically.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub deb: Vec<String>,
    /// Packages that Fedora, openSUSE and Red Hat have to install as well, for example `ffmpeg`.
    ///
    /// Only for `rpm`. The libraries that your programs use are found automatically.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rpm: Vec<String>,
    /// Packages that Arch Linux has to install as well, for example `ffmpeg`.
    ///
    /// Only for `pacman`. The common libraries that your programs use are found automatically.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pacman: Vec<String>,
    /// Packages that Void Linux has to install as well, for example `ffmpeg`.
    ///
    /// Only for `xbps`. The common libraries that your programs use are found automatically.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub xbps: Vec<String>,
    /// Packages that Solus has to install as well, for example `ffmpeg`.
    ///
    /// Only for `eopkg`. The common libraries that your programs use are found automatically.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub eopkg: Vec<String>,
    /// Packages that PisiLinux has to install as well, for example `ffmpeg`.
    ///
    /// Only for `pisi`. The common libraries that your programs use are found automatically.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pisi: Vec<String>,
    /// Packages that Gentoo has to install as well, for example `media-video/ffmpeg`.
    ///
    /// Only for `gpkg`. The common libraries that your programs use are found automatically.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gpkg: Vec<String>,
    /// Packages that have to be there on Slackware as well, for example `ffmpeg`.
    ///
    /// Only for `slackware`, which installs nothing by itself. The package names those that are missing, and also the
    /// libraries that your programs use.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub slackware: Vec<String>,
    /// Packages that Alpine Linux has to install as well, for example `ffmpeg`.
    ///
    /// Only for `apk`. The libraries that your programs use are found automatically.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub apk: Vec<String>,
    /// Packages that FreeBSD has to install as well, for example `ffmpeg`.
    ///
    /// Only for `pkg`. The libraries that your programs use are found automatically.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pkg: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Software {
    /// Name of the software as people know it.
    pub name: String,
    /// How to recognise that it is installed already.
    ///
    /// For example `{ path = "C:/Acme/driver.dll" }`, `{ command = "acme" }` or
    /// `{ registry = "HKLM\\Software\\Acme\\Version", version = "2.1" }`.
    pub found: Found,
    /// Its installer as a file of your project. It becomes a part of your installer.
    pub from: Option<String>,
    /// The address of its installer, if it is not a part of yours. It is only loaded when it is needed.
    pub url: Option<String>,
    /// Checksum (SHA-256) of the loaded file, so that nobody can replace it.
    pub sha256: Option<String>,
    /// Arguments that make it install without questions, for example `/quiet`.
    ///
    /// A list: `["/quiet", "/norestart"]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// The systems this is meant for.
    ///
    /// For example `"windows"` or `["macos", "linux-x64"]`. Default: all.
    #[serde(default, skip_serializing_if = "Systems::is_empty")]
    pub only: Systems,
    /// Only if this component is selected.
    pub component: Option<String>,
    /// Only if this option is ticked.
    pub option: Option<String>,
}

/// Any of these is enough to know that a program is there.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Found {
    /// A file or folder. A star at the end stands for anything, for example `{programs}/Acme/2.*`.
    pub path: Option<String>,
    /// A program that can be started by its name.
    pub command: Option<String>,
    /// A value in the Windows registry: the key and, after the last backslash, the name of the value.
    pub registry: Option<String>,
    /// Oldest version that works. The registry value has to contain a version then.
    pub version: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Page {
    /// Heading of the page.
    #[schemars(with = "TextSchema")]
    pub title: Text,
    /// Explanation below the heading.
    #[schemars(with = "Option<TextSchema>")]
    pub text: Option<Text>,
    /// The questions on this page.
    #[serde(default)]
    pub fields: Vec<Field>,
    /// The systems this is meant for.
    ///
    /// For example `"windows"` or `["macos", "linux-x64"]`. Default: all.
    #[serde(default, skip_serializing_if = "Systems::is_empty")]
    pub only: Systems,
    /// Only if this component is selected.
    pub component: Option<String>,
    /// Only if this option is ticked.
    pub option: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Field {
    /// Short name, for example `port`. Use the answer as `{answer:port}`.
    pub id: String,
    /// The question or the name of the field.
    #[schemars(with = "TextSchema")]
    pub label: Text,
    /// Explanation below the field.
    #[schemars(with = "Option<TextSchema>")]
    pub help: Option<Text>,
    /// What can be entered.
    #[serde(default, rename = "type")]
    #[schemars(with = "KindSchema")]
    pub kind: Kind,
    /// The suggested answer.
    #[serde(default)]
    pub default: Answer,
    /// Nobody can go on without an answer.
    #[serde(default)]
    pub required: bool,
    /// Smallest number or, for texts, the least number of letters.
    pub min: Option<i64>,
    /// Largest number or, for texts, the greatest number of letters.
    pub max: Option<i64>,
    /// The alternatives if the type is `choice`.
    ///
    /// For example `["small", "large"]` or `[{ value = "s", label = "Small" }]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Alternative>,
}

/// A text, a number or `true` and `false`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, expecting = "expected a text, a number, true or false")]
pub enum Answer {
    Flag(bool),
    Number(i64),
    Text(String),
}

impl Default for Answer {
    fn default() -> Self {
        Answer::Text(String::new())
    }
}

impl std::fmt::Display for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Answer::Flag(on) => on.fmt(f),
            Answer::Number(number) => number.fmt(f),
            Answer::Text(text) => text.fmt(f),
        }
    }
}

/// A word, or a value together with the text that people see.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, expecting = "expected a text or a table with value and label")]
pub enum Alternative {
    Same(String),
    Named {
        value: String,
        #[schemars(with = "TextSchema")]
        label: Text,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Design {
    /// Whether the installer appears light or dark.
    #[schemars(with = "ThemeSchema")]
    pub theme: Theme,
    /// How people get through the installation.
    #[schemars(with = "StyleSchema")]
    pub style: Style,
    /// Colour of buttons and highlights, for example `#2f6fed`.
    pub accent: Option<String>,
    /// PNG image shown at the side of the first page.
    pub banner: Option<String>,
    /// PNG image behind the icons of a disk image for macOS, best with 1280 x 800 pixels.
    ///
    /// Only for `dmg`. Without one, an arrow in your colour shows where to drag the application.
    pub background: Option<String>,
    /// Languages that people can choose from. The one of their computer is suggested.
    ///
    /// For example `["en", "de"]`. Default: all that Installwerk knows.
    pub languages: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Build {
    /// Folder for the finished installers.
    pub output: String,
    /// File name without ending. Packages get the name that their package manager expects instead.
    pub name: String,
    /// What to build for each system.
    ///
    /// For example `["installer", "portable", "deb"]`. Default: `["installer"]`.
    pub formats: Vec<Format>,
    /// Systems to build for. Without a choice, it is the system you are using.
    ///
    /// For example `["windows-x64", "macos", "linux-x64"]`.
    #[schemars(with = "Vec<PlatformSchema>")]
    pub targets: Vec<Platform>,
    /// How thoroughly the files are compressed.
    pub compression: Compression,
}

impl Default for Build {
    fn default() -> Self {
        Build {
            output: "out".into(),
            name: "{name}-Setup-{version}-{target}".into(),
            formats: Vec::new(),
            targets: Vec::new(),
            compression: Compression::Small,
        }
    }
}

/// `{file}` stands for the file to be signed. Passwords belong into environment variables, for example
/// `{env:CERTIFICATE_PASSWORD}`. For several steps, call a script of your own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Signing {
    /// Command that signs programs for Windows. The installer and the uninstaller get a signature.
    ///
    /// For example `signtool sign /a /fd sha256 /tr http://timestamp.digicert.com /td sha256 "{file}"`.
    pub windows: Option<String>,
    /// Command that signs applications and disk images for macOS.
    ///
    /// For example `codesign --force --options runtime --timestamp --sign "Developer ID" "{file}"`.
    pub macos: Option<String>,
    /// Command that signs the files for Linux.
    ///
    /// For example `gpg --batch --detach-sign "{file}"`.
    pub linux: Option<String>,
    /// Command that signs the files for FreeBSD.
    ///
    /// For example `gpg --batch --detach-sign "{file}"`.
    pub freebsd: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Publish {
    /// Address of the folder on the web into which you upload the finished files.
    ///
    /// For example `https://acme.example/downloads`. `{version}` is replaced, which suits download pages with
    /// a folder for each version.
    pub url: Option<String>,
    /// Package managers that get a description of your program. It only has to be handed in there.
    ///
    /// For example `["winget", "homebrew"]`. The files are in folders of the same name next to the installers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub managers: Vec<Manager>,
    /// Whether installed programs can update themselves.
    ///
    /// `"off"`, `"manual"` or `"daily"`. A file ending in `.update.json` is written next to the installers;
    /// upload it together with them.
    pub updates: Updating,
    /// Text file that tells what is new. People see it before they update.
    ///
    /// One file or one per language: `{ en = "news.en.txt", de = "news.de.txt" }`.
    #[schemars(with = "Option<TextSchema>")]
    pub news: Option<Text>,
    /// Address of the file that tells about updates. Usually it is in the folder with the downloads.
    ///
    /// Only needed if the address for downloads contains `{version}`. It is found automatically for download
    /// pages of GitHub.
    pub feed: Option<String>,
    /// Public half of the key that protects updates. The other half stays on your computer.
    ///
    /// The command `installwerk key` creates it.
    pub key: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Updating {
    /// New versions have to be installed by hand.
    #[default]
    Off,
    /// Your program or the people themselves start the search.
    Manual,
    /// Once a day after logging in. People are only bothered if there is something new, and can switch it off.
    Daily,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Manager {
    /// Comes with Windows. Needs the installer.
    Winget,
    /// The usual one on macOS. Needs a disk image, a portable archive or the installer.
    Homebrew,
    /// For Windows, without administrator rights. Needs the portable archive.
    Scoop,
}

impl Manager {
    pub const ALL: [Manager; 3] = [Manager::Winget, Manager::Homebrew, Manager::Scoop];

    pub fn key(self) -> &'static str {
        match self {
            Manager::Winget => "winget",
            Manager::Homebrew => "homebrew",
            Manager::Scoop => "scoop",
        }
    }

    /// The name in the usual spelling.
    pub fn label(self) -> &'static str {
        match self {
            Manager::Winget => "WinGet",
            Manager::Homebrew => "Homebrew",
            Manager::Scoop => "Scoop",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// The installer with its wizard.
    Installer,
    /// An archive that only has to be unpacked. Nothing gets installed.
    Portable,
    /// A disk image for macOS. An application is dragged into the folder of all applications; if there is
    /// more to set up, the image contains the installer.
    Dmg,
    /// A package for Debian, Ubuntu and their relatives.
    Deb,
    /// A package for Fedora, openSUSE, Red Hat and their relatives.
    Rpm,
    /// A package for Arch Linux, Manjaro and their relatives.
    Pacman,
    /// A package for Void Linux.
    Xbps,
    /// A package for Solus, which only exists for Intel and AMD processors.
    Eopkg,
    /// A package for PisiLinux, which only exists for Intel and AMD processors.
    Pisi,
    /// A package for Gentoo, which its users install without compiling anything.
    Gpkg,
    /// A package for Slackware and its relatives.
    Slackware,
    /// A package for Alpine Linux. Its C library differs from that of the others, so it needs programs that were
    /// built for it.
    Apk,
    /// A package for FreeBSD.
    Pkg,
}

impl Format {
    pub const ALL: [Format; 13] = [
        Format::Installer,
        Format::Portable,
        Format::Dmg,
        Format::Deb,
        Format::Rpm,
        Format::Pacman,
        Format::Xbps,
        Format::Eopkg,
        Format::Pisi,
        Format::Gpkg,
        Format::Slackware,
        Format::Apk,
        Format::Pkg,
    ];

    pub fn fits(self, target: Platform) -> bool {
        match self {
            Format::Installer | Format::Portable => true,
            Format::Dmg => target.os == Os::Macos,
            Format::Eopkg | Format::Pisi => target.os == Os::Linux && target.arch != Some(Arch::Arm64),
            Format::Pkg => target.os == Os::Freebsd,
            _ => target.os == Os::Linux,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Format::Installer => "installer",
            Format::Portable => "portable",
            Format::Dmg => "dmg",
            Format::Deb => "deb",
            Format::Rpm => "rpm",
            Format::Pacman => "pacman",
            Format::Xbps => "xbps",
            Format::Eopkg => "eopkg",
            Format::Pisi => "pisi",
            Format::Gpkg => "gpkg",
            Format::Slackware => "slackware",
            Format::Apk => "apk",
            Format::Pkg => "pkg",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Compression {
    /// Small files for publishing. Takes a little longer.
    #[default]
    Small,
    /// Larger files, but finished sooner. Good for trying things out.
    Fast,
}

/// The JSON Schema that gives editors completion and help for project files.
pub fn schema() -> serde_json::Value {
    let mut schema = serde_json::to_value(schemars::schema_for!(Project)).expect("the schema is plain data");
    schema["title"] = "Installwerk project".into();
    schema
}

/// One setting with its explanation, taken from the comments in this file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setting {
    /// For example `files.from`. A whole section has a name without dot.
    pub path: String,
    /// What it is good for.
    pub help: String,
    /// How to write it into the file, if that is not obvious.
    pub notation: String,
    /// The words that can be chosen, with their explanations.
    pub values: Vec<(String, String)>,
    pub required: bool,
    pub default: serde_json::Value,
    /// There can be several of them.
    pub list: bool,
}

/// All settings of a project file in their usual order.
pub fn settings() -> Vec<Setting> {
    let schema = schema();
    let mut all = Vec::new();
    collect_settings(&schema, &schema, "", &mut all);
    all
}

fn collect_settings(
    schema: &serde_json::Value,
    table: &serde_json::Value,
    prefix: &str,
    all: &mut Vec<Setting>,
) {
    let text = |item: &serde_json::Value| {
        let (help, notation) =
            item["description"].as_str().map(|t| t.split_once("\n\n").unwrap_or((t, "")))?;
        Some((help.replace('\n', " "), notation.replace('\n', " ")))
    };
    for (key, item) in table["properties"].as_object().into_iter().flatten() {
        let (kind, list) = resolve(schema, item);
        let path = format!("{prefix}{key}");
        let values = kind["oneOf"].as_array().into_iter().flatten();
        let (help, notation) = text(item).or_else(|| text(kind)).unwrap_or_default();
        all.push(Setting {
            help,
            notation,
            values: values
                .filter_map(|v| Some((v["const"].as_str()?.to_owned(), text(v).unwrap_or_default().0)))
                .collect(),
            required: table["required"].as_array().is_some_and(|r| r.iter().any(|v| v == key)),
            default: item["default"].clone(),
            list,
            path: path.clone(),
        });
        // Values that differ between systems are one setting, not three.
        if !item.to_string().contains("PerSystem") {
            collect_settings(schema, kind, &format!("{path}."), all);
        }
    }
}

/// Follows references; the flag says whether it is a list.
fn resolve<'a>(schema: &'a serde_json::Value, item: &'a serde_json::Value) -> (&'a serde_json::Value, bool) {
    if let Some(reference) = item["$ref"].as_str() {
        return (&schema["$defs"][reference.rsplit('/').next().unwrap_or_default()], false);
    }
    if item["items"].is_object() {
        return (resolve(schema, &item["items"]).0, true);
    }
    match item["anyOf"].as_array().and_then(|a| a.first()) {
        Some(first) if first["$ref"].is_string() => resolve(schema, first),
        _ => (item, false),
    }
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
#[serde(untagged)]
#[allow(dead_code)]
enum RegistryDataSchema {
    Number(u32),
    Text(String),
    List(Vec<String>),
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
    #[serde(rename = "freebsd")]
    Freebsd,
    #[serde(rename = "freebsd-x64")]
    FreebsdX64,
    #[serde(rename = "freebsd-arm64")]
    FreebsdArm64,
}

#[derive(JsonSchema)]
#[serde(rename_all = "lowercase")]
#[allow(dead_code)]
enum KindSchema {
    /// Any text.
    Text,
    /// A whole number.
    Number,
    /// Hidden while typing and never stored anywhere.
    Password,
    /// One of several alternatives.
    Choice,
    /// A folder on the computer.
    Folder,
    /// A file that exists on the computer.
    File,
    /// Yes or no; the answer is `true` or `false`.
    Checkbox,
}

#[derive(JsonSchema)]
#[serde(rename_all = "lowercase")]
#[allow(dead_code)]
enum ThemeSchema {
    /// Follows the setting of the computer.
    Auto,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

#[derive(JsonSchema)]
#[serde(rename_all = "lowercase")]
#[allow(dead_code)]
enum StyleSchema {
    /// Leads through several pages and explains every step.
    Guided,
    /// A single click is enough. Whoever wants to know more can open the details.
    Express,
}
