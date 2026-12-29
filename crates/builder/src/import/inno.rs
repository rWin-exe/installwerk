//! Scripts of Inno Setup.

mod contents;
mod parts;
mod programs;
mod script;
mod texts;

use super::{
    condition::Truth,
    preprocessor::preprocess,
    sketch::{APP, Old, Place, Sketch, is_program},
};
use installwerk_core::Text;
use script::{Entry, Script};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};
use texts::shown;

/// Functions of `[Code]` that the installer calls by itself, and what does the same here.
const EVENTS: [(&str, &str); 10] = [
    ("InitializeSetup", "[requirements] and [[software]]"),
    ("InitializeWizard", "[[pages]]"),
    ("NextButtonClick", "required, min and max of the questions in [[pages]]"),
    ("ShouldSkipPage", "component and option in [[pages]]"),
    ("CurPageChanged", "[[pages]]"),
    ("PrepareToInstall", "[[commands]] with moment = \"before\""),
    ("CurStepChanged", "[[commands]]"),
    ("NeedRestart", "nothing: Windows is only asked to restart if a file is in use"),
    ("InitializeUninstall", "undo in [[commands]]"),
    ("CurUninstallStepChanged", "undo in [[commands]]"),
];

struct Reader<'a> {
    script: Script,
    sketch: Sketch,
    folder: &'a Path,
    /// `SourceDir`, relative to the folder of the script.
    base: String,
    /// Whether the installer works like a program for 32 bits.
    is_narrow: bool,
    /// Names of languages in the script and their codes.
    languages: Vec<(String, &'static str)>,
    components: HashMap<String, Truth>,
    /// Each task with the component that it needs.
    tasks: HashMap<String, (Truth, Option<String>)>,
    /// Files that are only unpacked while installing: their name in lower case and where they are.
    temporary: Vec<(String, String)>,
    /// Programs that people can start on the last page, and the lines that say so.
    offered: Vec<(String, String)>,
}

pub fn read(text: &str, folder: &Path, definitions: &BTreeMap<String, String>) -> Sketch {
    let done = preprocess(text, folder, definitions);
    let mut reader = Reader {
        script: Script::new(done.lines),
        sketch: Sketch::default(),
        folder,
        base: String::new(),
        is_narrow: false,
        languages: Vec::new(),
        components: HashMap::new(),
        tasks: HashMap::new(),
        temporary: Vec::new(),
        offered: Vec::new(),
    };
    for (line, text, thing) in done.notes {
        reader.sketch.note_about(&line, text, &thing);
    }
    if let Some((base, line)) = reader.directive("sourcedir") {
        reader.base = reader.source(&base, &line).filter(|base| base != ".").unwrap_or_default();
    }
    reader.languages();
    reader.unknown_names();
    reader.about();
    reader.install();
    reader.build();
    reader.parts();
    reader.files();
    reader.icons();
    reader.registry();
    reader.programs();
    reader.main();
    reader.rest();
    reader.code();
    reader.sketch
}

impl Reader<'_> {
    /// A setting of `[Setup]` and its line.
    fn directive(&self, name: &str) -> Option<(String, String)> {
        let found = self.script.setup.iter().rev().find(|(n, value, _)| n == name && !value.is_empty());
        found.map(|(_, value, line)| (value.clone(), line.clone()))
    }

    /// The line of a setting if it is switched on or off as described.
    fn switched(&self, name: &str, on: bool) -> Option<String> {
        let (value, line) = self.directive(name)?;
        (["yes", "true", "1"].contains(&value.to_lowercase().as_str()) == on).then_some(line)
    }

    fn entries(&mut self, section: &str) -> Vec<Entry> {
        self.script.entries.remove(section).unwrap_or_default()
    }

    /// What the program is called and who made it.
    fn about(&mut self) {
        self.sketch.name = self.text("appname");
        self.sketch.publisher = self.text("apppublisher");
        self.sketch.copyright = self.text("appcopyright");
        self.sketch.description = Some(Text::Same(self.text("appcomments"))).filter(|text| !text.is_empty());
        let mut urls: Vec<String> = ["apppublisherurl", "appsupporturl", "appupdatesurl"]
            .iter()
            .map(|name| self.text(name))
            .collect();
        urls.retain(|url| url.starts_with("http://") || url.starts_with("https://"));
        urls.dedup();
        let mut urls = urls.into_iter();
        self.sketch.website = urls.next().unwrap_or_default();
        self.sketch.support = urls.next().unwrap_or_default();

        // `Acme Notes 1.2` contains the version as well.
        let from_name = || {
            let name = self.text("appvername");
            let word = name.split_whitespace().last()?.to_owned();
            let is_version = word.trim_start_matches(['v', 'V']).starts_with(|c: char| c.is_ascii_digit());
            is_version.then_some((word, String::new()))
        };
        let version = self.directive("appversion").or_else(from_name);
        if let Some((version, line)) = version.or_else(|| self.directive("versioninfoversion")) {
            self.sketch.version = self.value(&version, &line).unwrap_or_else(|what| {
                let text = format!("The version depends on {}. Enter it in [app].", shown(&what));
                self.sketch.note(&line, text);
                "1.0.0".into()
            });
        }
        if let Some((icon, line)) = self.directive("setupiconfile") {
            self.sketch.icon = self.fixed_source(&icon, &line);
        }
        let license = self.directive("licensefile");
        if let (None, Some((file, line))) = (&self.sketch.license, &license) {
            self.sketch.license = self.fixed_source(file, line).map(Text::Same);
        }
        let files = self.sketch.license.as_ref().map(Text::variants).unwrap_or_default();
        if let Some(file) = files.into_iter().find(|file| file.to_lowercase().ends_with(".rtf")) {
            let text = "The licence is shown as plain text. Save it as a text file and change app.license";
            let (line, file) = (license.map_or(String::new(), |(_, line)| line), file.to_owned());
            self.sketch.note_about(&line, text, &file);
        }
        // Without an ID of its own, the program is known by its name.
        let id = self.directive("appid").map_or(self.sketch.name.clone(), |(id, _)| id);
        self.sketch.old = self
            .plain(&id)
            .ok()
            .filter(|id| !id.is_empty())
            .map(|id| Old { key: id + "_is1", args: "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART" });
    }

    /// Where the program goes and who gets it.
    fn install(&mut self) {
        let rights =
            self.directive("privilegesrequired").map_or(String::new(), |(value, _)| value.to_lowercase());
        let choice = self.directive("privilegesrequiredoverridesallowed");
        self.sketch.scope = Some(match rights.as_str() {
            _ if choice.is_some_and(|(value, _)| value.to_lowercase().contains("dialog")) => "ask",
            "lowest" => "user",
            _ => "machine",
        });
        if let Some((folder, line)) = self.directive("defaultdirname") {
            match self.target(&folder, &line) {
                Ok(folder) => self.sketch.folder = Some(folder),
                Err(what) => {
                    let text = format!(
                        "The folder of the program depends on {}. It gets the usual one.",
                        shown(&what)
                    );
                    self.sketch.note(&line, text);
                }
            }
        }
        self.sketch.fixed_folder = self.switched("disabledirpage", true).is_some();
        let oldest = self.directive("minversion").map(|(version, _)| version);
        let oldest = oldest.filter(|version| windows_build(version) > 10240);
        self.sketch.windows = oldest.map(|v| v.rsplit(',').next().unwrap_or_default().trim().to_owned());

        let text = |name: &str| self.directive(name).map_or(String::new(), |(value, _)| value.to_lowercase());
        let (allowed, native) = (text("architecturesallowed"), text("architecturesinstallin64bitmode"));
        self.is_narrow = native.is_empty();
        let all = allowed + " " + &native;
        let words: Vec<&str> = all.split(|c: char| !c.is_ascii_alphanumeric()).collect();
        let arm = words.contains(&"arm64");
        if !arm || words.iter().any(|word| word.starts_with("x64") || word.starts_with("x86")) {
            self.sketch.targets.push("windows-x64");
        }
        if arm {
            self.sketch.targets.push("windows-arm64");
        }
    }

    /// What the finished installer looks like.
    fn build(&mut self) {
        if let Some((style, _)) = self.directive("wizardstyle") {
            let is = |word: &str| style.split_whitespace().any(|w| w.eq_ignore_ascii_case(word));
            self.sketch.theme = ["dark", "light"].into_iter().find(|theme| is(theme));
        }
        if let Some((compression, _)) = self.directive("compression") {
            let compression = compression.to_lowercase();
            self.sketch.fast =
                compression == "none" || compression.starts_with("zip") || compression.contains("fast");
        }
        if let Some((output, line)) = self.directive("outputdir") {
            // Everything in this folder is left out of the installer, so it cannot be the one of the project.
            let output = self.fixed_source(&output, &line);
            self.sketch.output = output.filter(|output| output != "." && !output.contains(".."));
        }
        if let Some((name, line)) = self.directive("outputbasefilename")
            && let Ok(name) = self.value(&name, &line)
        {
            let name = name.replace(&self.sketch.version, "{version}");
            let is_same = self.sketch.targets.len() == 1;
            self.sketch.file_name = Some(if is_same { name } else { name + "-{arch}" });
        }
        for (name, text) in [
            ("password", "Installers of Installwerk cannot be protected by a password."),
            (
                "infobeforefile",
                "This text is shown before installing. A page of your own can do that: see [[pages]].",
            ),
            ("infoafterfile", "This text is shown after installing. Installwerk has no such page."),
            (
                "wizardimagefile",
                "The picture of the wizard has another shape here. Save one as PNG and enter it as design.banner.",
            ),
            ("signtool", "The finished installers can be signed as well: see [signing]."),
        ] {
            if let Some((_, line)) = self.directive(name) {
                self.sketch.note(&line, text);
            }
        }
        for (name, on, text) in [
            (
                "createappdir",
                false,
                "The installer needs no folder for the program. Installwerk always has one.",
            ),
            (
                "uninstallable",
                false,
                "The program cannot be uninstalled. With Installwerk, that is always possible.",
            ),
            ("userinfopage", true, "The installer asks for a name and a serial number: see [[pages]]."),
            ("diskspanning", true, "Installers of Installwerk always are a single file."),
            ("alwaysrestart", true, "Windows is only asked to restart if a file is in use."),
        ] {
            if let Some(line) = self.switched(name, on) {
                self.sketch.note(&line, text);
            }
        }
    }

    /// Finds the program that people start.
    fn main(&mut self) {
        let icon = self.directive("uninstalldisplayicon").and_then(|(icon, line)| {
            let icon = self.target(icon.split(',').next()?, &line).ok()?;
            icon.strip_prefix(APP).filter(|icon| is_program(icon)).map(str::to_owned)
        });
        let mut shortcuts: Vec<_> = self.sketch.shortcuts.iter().filter(|s| is_program(&s.target)).collect();
        shortcuts.sort_by_key(|s| (!s.args.is_empty(), s.place != Place::Desktop));
        let offered = std::mem::take(&mut self.offered);
        // Something that says it twice is right.
        let named: Vec<&String> = offered.iter().map(|(program, _)| program).chain(&icon).collect();
        let twice = named.iter().find(|program| shortcuts.iter().any(|s| s.target == ***program));
        let main = twice.copied().or(shortcuts.first().map(|s| &s.target)).or(named.first().copied());
        let main = main.cloned();
        for (program, line) in offered.iter().filter(|(program, _)| Some(program) != main.as_ref()) {
            self.sketch.note_about(line, "The last page does not offer to open this", program);
        }
        self.sketch.main = main;
    }

    /// Sections without a counterpart.
    fn rest(&mut self) {
        for entry in self.entries("dirs") {
            let name = entry.get("name");
            if entry.has("permissions") {
                self.sketch.note_about(&entry.line, "Installwerk does not change who may write here", name);
            } else if !name.eq_ignore_ascii_case("{app}") {
                let text = "Empty folders are not created. Your program can do that when it needs them";
                self.sketch.note_about(&entry.line, text, name);
            }
        }
        for (section, thing, text) in [
            (
                "ini",
                "filename",
                "Installwerk does not change single lines of a file. [[files]] with fill = true writes it as a whole",
            ),
            (
                "installdelete",
                "name",
                "Files that a new version no longer has disappear by themselves, if Installwerk has installed them",
            ),
            (
                "uninstalldelete",
                "name",
                "When uninstalling, Installwerk only deletes what it has installed. More is possible with the undo of a command",
            ),
        ] {
            for entry in self.entries(section) {
                self.sketch.note_about(&entry.line, text, entry.get(thing));
            }
        }
        for line in std::mem::take(&mut self.script.messages) {
            self.sketch.note(
                &line,
                "The wizard has texts of its own. They can be changed in sections such as [texts.en].",
            );
        }
    }

    fn code(&mut self) {
        let length = self.script.code.iter().filter(|line| !line.text.trim().is_empty()).count();
        if length > 0 {
            let text = format!(
                "The script contains code of its own ({length} lines). Installwerk has settings instead."
            );
            self.sketch.note("", text);
        }
        for line in &self.script.code {
            let text = line.text.trim().to_lowercase();
            let function = ["function ", "procedure "].iter().find_map(|word| text.strip_prefix(word));
            let name = function.and_then(|rest| rest.split(|c: char| !c.is_ascii_alphanumeric()).next());
            let event =
                EVENTS.iter().find(|(event, _)| name.is_some_and(|name| event.eq_ignore_ascii_case(name)));
            if let Some((event, instead)) = event {
                self.sketch.note(&line.place, format!("What {event} does may be possible with {instead}."));
            }
        }
    }
}

fn is_address(text: &str) -> bool {
    text.contains("://") || text.starts_with("mailto:")
}

/// The build number of a version of Windows. The oldest one that Installwerk supports is 10240.
fn windows_build(version: &str) -> u32 {
    // In old scripts, the version for Windows 95 is in front.
    let version = version.rsplit(',').next().unwrap_or_default().trim();
    let mut parts = version.split('.').map(|part| {
        let digits = part.find(|c: char| !c.is_ascii_digit()).unwrap_or(part.len());
        part[..digits].parse::<u32>().unwrap_or(0)
    });
    match (parts.next().unwrap_or(0), parts.nth(1).unwrap_or(0)) {
        (..10, _) => 0,
        (_, build) => build.max(10240),
    }
}
