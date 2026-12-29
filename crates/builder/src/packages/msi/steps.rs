//! The order in which Windows does everything, and what has to be fulfilled before.

use super::{
    Package,
    database::row,
    system,
    text::{APP, APP_TEXT, literal},
};
use crate::{diagnostic::say, packages::version};
use anyhow::{Context, Result, ensure};
use installwerk_core::{
    lang::{Language, Msg},
    manifest::{Occasion, Run},
};
use std::collections::BTreeSet;

/// Set if an older, the same or a newer version of the program is installed.
const OLDER: &str = "OLDVERSION";
const SAME: &str = "SAMEVERSION";
const NEWER: &str = "NEWVERSION";
/// The folder of the installed version, and how it is written in texts.
const FOLDER: &str = "OLDFOLDER";
const FOLDER_TEXT: &str = "OLDFOLDERTEXT";
/// Whether the program came with an installer, and its folder in this case.
const SETUP: &str = "OLDSETUP";
const SETUP_FOLDER: &str = "OLDSETUPFOLDER";
const BUILD: &str = "WINDOWSBUILD";

/// Kinds of actions: a command line that begins in a folder, or a new value for a property.
const COMMAND: i32 = 34;
const PROPERTY: i32 = 51;
/// Its result does not matter.
const OPTIONAL: i32 = 64;
/// Only runs if the installation is undone.
const UNDO: i32 = 256;
/// Runs together with all changes to the computer, and with the same rights.
const CHANGE: i32 = 1024 | 2048;

/// The steps of Windows and, for some of them, the table without which they have nothing to do.
const STEPS: [(&str, i32, &str); 34] = [
    ("FindRelatedProducts", 25, ""),
    ("AppSearch", 50, ""),
    ("LaunchConditions", 100, "LaunchCondition"),
    ("ValidateProductID", 700, ""),
    ("CostInitialize", 800, ""),
    ("FileCost", 900, ""),
    ("CostFinalize", 1000, ""),
    ("MigrateFeatureStates", 1200, ""),
    ("InstallValidate", 1400, ""),
    ("InstallInitialize", 1500, ""),
    // If the new version cannot be installed, the old one comes back.
    ("RemoveExistingProducts", 1501, ""),
    ("ProcessComponents", 1600, ""),
    ("UnpublishFeatures", 1800, ""),
    ("StopServices", 1900, "ServiceControl"),
    ("DeleteServices", 2000, "ServiceControl"),
    ("RemoveRegistryValues", 2600, ""),
    ("RemoveShortcuts", 3200, "Shortcut"),
    ("RemoveEnvironmentStrings", 3300, "Environment"),
    ("RemoveFiles", 3500, ""),
    ("RemoveFolders", 3600, "CreateFolder"),
    ("CreateFolders", 3700, "CreateFolder"),
    ("InstallFiles", 4000, ""),
    ("CreateShortcuts", 4500, "Shortcut"),
    ("WriteRegistryValues", 5000, ""),
    ("WriteEnvironmentStrings", 5200, "Environment"),
    ("InstallServices", 5800, "ServiceInstall"),
    ("StartServices", 5900, "ServiceControl"),
    ("RegisterUser", 6000, ""),
    ("RegisterProduct", 6100, ""),
    ("PublishFeatures", 6300, ""),
    ("PublishProduct", 6400, ""),
    ("InstallFinalize", 6600, ""),
    // Only for people who start the package with a double click.
    ("ExecuteAction", 1300, "InstallUISequence"),
    // Only for administrators who unpack it.
    ("InstallAdminPackage", 3900, "AdminExecuteSequence"),
];

/// The free numbers between the steps of Windows.
const FOLDERS: std::ops::Range<i32> = 51..99;
const REMOVED: std::ops::Range<i32> = 1601..1799;
const BEFORE: std::ops::Range<i32> = 3701..3999;
const AFTER: std::ops::Range<i32> = 6401..6599;

impl Package<'_> {
    /// `mentioned` are the folders whose paths are inside of files.
    pub(super) fn add_steps(&mut self, mentioned: &BTreeSet<String>) -> Result<()> {
        self.add_versions()?;
        self.add_conditions(mentioned)?;
        self.add_folder()?;
        self.add_commands()?;
        for (table, names) in [
            ("InstallExecuteSequence", None),
            (
                "InstallUISequence",
                Some(
                    &[
                        "FindRelatedProducts",
                        "AppSearch",
                        "LaunchConditions",
                        "ValidateProductID",
                        "CostInitialize",
                        "FileCost",
                        "CostFinalize",
                        "MigrateFeatureStates",
                        "ExecuteAction",
                    ][..],
                ),
            ),
            (
                "AdminExecuteSequence",
                Some(
                    &[
                        "CostInitialize",
                        "FileCost",
                        "CostFinalize",
                        "InstallValidate",
                        "InstallInitialize",
                        "InstallAdminPackage",
                        "InstallFiles",
                        "InstallFinalize",
                    ][..],
                ),
            ),
            ("AdminUISequence", Some(&["CostInitialize", "FileCost", "CostFinalize", "ExecuteAction"][..])),
            // For group policies, which announce a package before they install it.
            (
                "AdvtExecuteSequence",
                Some(
                    &[
                        "CostInitialize",
                        "CostFinalize",
                        "InstallValidate",
                        "InstallInitialize",
                        "CreateShortcuts",
                        "PublishFeatures",
                        "PublishProduct",
                        "InstallFinalize",
                    ][..],
                ),
            ),
        ] {
            for (name, number, only) in STEPS {
                let wanted = match names {
                    Some(names) => names.contains(&name),
                    None => !only.ends_with("Sequence"),
                };
                let useful = only.is_empty() || only.ends_with("Sequence") || self.database.has(only);
                if wanted && useful {
                    self.database.add(table, row![name, "", number]);
                }
            }
        }
        Ok(())
    }

    fn step(&mut self, name: &str, kind: i32, source: &str, target: &str, condition: &str, number: i32) {
        self.database.add("CustomAction", row![name, kind, source, target, ""]);
        self.database.add("InstallExecuteSequence", row![name, condition, number]);
    }

    /// Other versions of the program that are installed.
    fn add_versions(&mut self) -> Result<()> {
        let version = version::windows(&self.manifest.app.version)
            .with_context(|| say!("MSI packages cannot have the version {}", self.manifest.app.version))?;
        let code = self.upgrade_code();
        // Features stay as they were chosen.
        const KEEP: i32 = 1;
        const ONLY_LOOK: i32 = 2;
        // The limits themselves belong to it as well.
        const LOWEST: i32 = 256;
        const HIGHEST: i32 = 512;
        let newer = if self.manifest.install.allow_downgrade { KEEP } else { ONLY_LOOK };
        for (from, to, kind, property) in [
            ("0.0.0", version.as_str(), KEEP | LOWEST, OLDER),
            (&version, &version, KEEP | LOWEST | HIGHEST, SAME),
            (&version, "", newer, NEWER),
        ] {
            self.database.add("Upgrade", row![&code, from, to, "", kind, "", property]);
            self.public.push(property.into());
        }
        // Somebody may have used the installer before. Its uninstaller is always at this place, and keeps the settings.
        let id = literal(&self.manifest.app.id);
        let list = format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{id}");
        self.search(SETUP, &list, "UninstallString");
        self.search(SETUP_FOLDER, &list, "InstallLocation");
        let system = self.root("System64Folder");
        let target = format!("\"[CommonFiles64Folder]Installwerk\\{id}\\uninstall.exe\" --silent");
        let condition = format!("{SETUP} AND NOT Installed");
        self.step("RemoveSetup", COMMAND | CHANGE | OPTIONAL, &system, &target, &condition, 1510);
        Ok(())
    }

    fn add_conditions(&mut self, mentioned: &BTreeSet<String>) -> Result<()> {
        let m = self.manifest;
        let language = Language::new(self.language, &m.texts);
        let folder = self.usual_app()?;
        let mut add = |condition: String, text: &str| {
            self.database.add("LaunchCondition", row![format!("Installed OR {condition}"), text]);
        };
        if !m.install.allow_downgrade {
            // Nobody knows here which version it is, so the brackets around it go as well.
            let text = language.get(Msg::ErrorNewer);
            let brackets = [" ({old})", "（{old}）", "({old})", " {old}"];
            let text = brackets.iter().fold(text.to_owned(), |text, old| text.replace(old, ""));
            add(format!("NOT {NEWER}"), &literal(&text.replace("{version}", &m.app.version)));
        }
        if let Some(build) = m.requirements.windows {
            let name = if build >= 22000 { "Windows 11" } else { "Windows 10" };
            let text = language.fill(
                Msg::ErrorSystem,
                &[("needed", &format!("{name} ({build})")), ("found", "Windows (\u{1})")],
            );
            add(format!("{BUILD} >= {build}"), &literal(&text).replace('\u{1}', &format!("[{BUILD}]")));
        }
        // What was filled into a file cannot change any more, so these folders have to be the usual ones. Otherwise the
        // program would not find itself. The installation folder is known already.
        let mentions = |names: &[&str]| names.iter().any(|name| mentioned.contains(*name));
        let mut usual = Vec::new();
        if mentions(&["app", "programs", "bin"]) {
            usual.push("ProgramFiles64Folder = \"C:\\Program Files\\\"".to_owned());
        }
        if mentions(&["config", "data"]) {
            usual.push("CommonAppDataFolder = \"C:\\ProgramData\\\"".to_owned());
        }
        if mentions(&["app"]) {
            usual.push(format!("{APP} ~= \"{folder}\" OR {APP} ~= \"{folder}\\\""));
        }
        for condition in usual {
            add(condition, &literal(language.get(Msg::ErrorFolder)));
        }
        if m.requirements.windows.is_some() {
            // The property of Windows Installer for this stands still at Windows 8.
            self.search(BUILD, "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion", "CurrentBuildNumber");
        }
        Ok(())
    }

    /// The installation folder: the one that somebody has chosen, the one of the installed version, where the settings
    /// are, or the usual one.
    fn add_folder(&mut self) -> Result<()> {
        let usual = self.template(&self.manifest.install.machine_folder)?.path();
        self.search(FOLDER, &self.own_key(), system::FOLDER);
        self.search(FOLDER_TEXT, &self.own_key(), system::FOLDER_TEXT);
        self.public.push(APP_TEXT.into());
        for ((name, property, value, condition), number) in [
            ("KeepFolder", APP, format!("[{FOLDER}]"), format!("{FOLDER} AND NOT {APP}")),
            (
                "KeepFolderText",
                APP_TEXT,
                format!("[{FOLDER_TEXT}]"),
                format!("{FOLDER_TEXT} AND {APP} ~= {FOLDER}"),
            ),
            ("KeepSetupFolder", APP, format!("[{SETUP_FOLDER}]"), format!("{SETUP_FOLDER} AND NOT {APP}")),
            ("UsualFolder", APP, usual, format!("NOT {APP}")),
            ("FolderText", APP_TEXT, format!("[{APP}]"), format!("NOT {APP_TEXT} AND NOT ({APP} >> \"\\\")")),
            // Without the dot, the backslash at the end would protect quotation marks.
            ("FolderTextWithDot", APP_TEXT, format!("[{APP}]."), format!("NOT {APP_TEXT}")),
        ]
        .into_iter()
        .zip(FOLDERS)
        {
            self.step(name, PROPERTY, property, &value, &condition, number);
            self.database.add("InstallUISequence", row![name, condition, number]);
        }
        self.step("ShowFolder", PROPERTY, "ARPINSTALLLOCATION", &format!("[{APP_TEXT}]"), "", 1001);
        Ok(())
    }

    fn command_line(&self, run: &Run) -> Result<String> {
        let program = self.template(&run.program)?;
        // Windows finds its own programs by their name.
        let program = match program.place() {
            Some(_) => format!("\"{}\"", program.path()),
            None => program.argument(),
        };
        let args = run.args.iter().map(|a| Ok(self.template(a)?.argument())).collect::<Result<Vec<_>>>()?;
        Ok(std::iter::once(program).chain(args).collect::<Vec<_>>().join(" "))
    }

    fn add_commands(&mut self) -> Result<()> {
        let m = self.manifest;
        let system = self.root("System64Folder");
        let (mut before, mut after, mut removed) = (BEFORE, AFTER, REMOVED);
        // The last one is taken back first.
        let mut undone = Vec::new();
        for (i, c) in m.commands.iter().enumerate() {
            let Some(feature) = self.feature(&c.when) else { continue };
            let name = format!("Command{}", i + 1);
            // What will happen to the feature (&), and what it was before (!): 2 means that it is not there, and
            // everything above that it is. Without any change, the first one is a negative number.
            let (comes, was) = (format!("&{feature} > 2"), format!("!{feature} > 2"));
            let other = format!("({OLDER} OR {NEWER})");
            let new = format!("{comes} AND NOT ({was}) AND NOT {other} AND NOT {SAME}");
            let condition = match c.on {
                Occasion::Both => format!("{comes} OR ({was} AND NOT (&{feature} = 2))"),
                Occasion::Install => new.clone(),
                Occasion::Upgrade => format!("{comes} AND {other}"),
            };
            // The folder of the program may not exist yet.
            let folder = if c.before { system.as_str() } else { APP };
            let numbers = if c.before { &mut before } else { &mut after };
            let next = |numbers: &mut std::ops::Range<i32>| {
                numbers.next().with_context(|| say!("there are too many commands for an MSI package"))
            };
            let optional = if c.optional { OPTIONAL } else { 0 };
            let line = self.command_line(&c.run)?;
            if let Some(undo) = &c.undo {
                let undo = self.command_line(undo)?;
                let number = next(numbers)?;
                // Windows runs it if anything fails afterwards. After an upgrade, the effect was there before.
                self.step(
                    &format!("{name}Failed"),
                    COMMAND | CHANGE | UNDO | OPTIONAL,
                    folder,
                    &undo,
                    &new,
                    number,
                );
                let gone = format!("&{feature} = 2 AND {was} AND NOT UPGRADINGPRODUCTCODE");
                undone.push((format!("{name}Undo"), undo, gone));
            }
            let number = next(numbers)?;
            self.step(&name, COMMAND | CHANGE | optional, folder, &line, &condition, number);
        }
        ensure!(undone.len() <= removed.len(), say!("there are too many commands for an MSI package"));
        for ((name, line, condition), number) in undone.into_iter().rev().zip(&mut removed) {
            self.step(&name, COMMAND | CHANGE | OPTIONAL, APP, &line, &condition, number);
        }
        Ok(())
    }
}
