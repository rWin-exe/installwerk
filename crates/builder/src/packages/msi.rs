//! Packages for Windows Installer, with which companies distribute programs to many computers.
//!
//! Everything is described in tables, and Windows does all the work: installing, repairing, upgrading and removing. So
//! nothing of Installwerk is in such a package. Like all other packages it is for everyone who uses the computer, and
//! it asks nothing. But components and options become features, among which an administrator can choose.

mod cabinet;
mod compound;
mod database;
mod names;
mod steps;
mod system;
mod text;

use super::{DATE, Suggested, checksum, copy, fill, placeholder, publisher, version};
use crate::{
    build,
    compile::Compiled,
    diagnostic::{Diagnostic, say},
    windows,
};
use anyhow::{Context, Result, ensure};
use cabinet::Item;
use compound::Compound;
use database::{About, Database, row};
use installwerk_core::{
    Arch, Manifest, Platform,
    container::{Content, hex},
    manifest::When,
};
use names::{Ids, both, guid};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    io::Cursor,
    path::Path,
};
use text::{APP, Template};

/// The feature with everything that nobody can leave out.
const MAIN: &str = "Main";
/// In the table of all files
const ICON: &str = "app.ico";

/// The attributes of components: where the registry of 64-bit programs is used, where the key is a value in it, and
/// what belongs to the user as soon as it is there: it is never replaced and never removed.
const WIDE: i32 = 256;
const KEY_IN_REGISTRY: i32 = 4;
const SETTINGS: i32 = 16 | 128;

/// The part of the registry for everyone, and the one of a single person.
const MACHINE: i32 = 2;
const PERSON: i32 = 1;

/// A package that is being put together.
struct Package<'a> {
    manifest: &'a Manifest,
    suggested: Suggested<'a>,
    /// Windows shows the texts of a package in one language only: the first one of the project.
    language: &'a str,
    icon: bool,
    database: Database,
    ids: Ids,
    /// The rows of folders, found by the folder that contains them and their name.
    folders: BTreeMap<(String, String), String>,
    /// Features that are really needed, found by their component and their option.
    features: BTreeMap<(Option<String>, Option<String>), String>,
    /// For each feature, the component with everything that is not a file.
    extras: BTreeMap<String, String>,
    /// The components of files, found by their path in lower case. With the feature that they belong to.
    files: BTreeMap<String, (String, String)>,
    contents: Vec<(String, Content)>,
    /// Properties that an administrator or a search can set.
    public: Vec<String>,
}

pub fn write(
    path: &Path,
    compiled: &Compiled,
    target: Platform,
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let mut manifest = compiled.manifest.clone();
    // Companies decide themselves when a program is updated.
    manifest.shortcuts.retain(|s| !s.target.contains(placeholder::UPDATER));
    let mut package = Package::new(&manifest, compiled.icon.is_some());
    package.add_app()?;
    let mentioned = package.add_files(compiled)?;
    package.add_system()?;
    package.add_steps(&mentioned)?;
    package.add_properties(compiled)?;

    let Package { mut database, contents, .. } = package;
    let mut sum = Sha256::new();
    let mut items = Vec::new();
    for (i, (name, content)) in contents.iter().enumerate() {
        let size = cabinet::size_of(content, name)?;
        sum.update(checksum::<Sha256>(content)?);
        let row = &mut database.table("File")[i];
        (row[3], row[7]) = ((size as i32).into(), (i as i32 + 1).into());
        items.push(Item { name: name.clone(), size, content });
    }
    let total: u64 = items.iter().map(|item| item.size).sum();
    ensure!(
        items.len() <= cabinet::MOST,
        say!("an MSI package cannot contain more than {} files", cabinet::MOST)
    );
    let cabinet = (!items.is_empty()).then_some("#files.cab");
    database.add("Media", row![1, items.len() as i32, "", cabinet, "", ""]);
    // Whatever changes, it is another package. The same contents always have the same numbers.
    sum.update(database.contents());
    let sum = hex(&sum.finalize());
    let app = &manifest.app;
    database.add("Property", row!["ProductCode", guid(&["product", &sum])]);
    let processor = if target.arch == Some(Arch::Arm64) { "Arm64" } else { "x64" };
    let about = About {
        name: app.name.clone(),
        publisher: publisher(&manifest),
        comment: app.description.get(manifest.languages.first().map_or("en", String::as_str)).to_owned(),
        // No language in particular. Group policies would skip a package in another one than that of Windows.
        template: format!("{processor};0"),
        // Processors by ARM are known since version 5.
        needs: if processor == "x64" { 200 } else { 500 },
        code: guid(&["package", &sum]),
        date: DATE,
    };

    let mut out = Compound::new(build::create(path)?)?;
    let mut done = 0;
    let mut step = |size: u64| {
        done += size;
        progress(done, total);
    };
    if total < 1 << 20 {
        let mut memory = Cursor::new(Vec::new());
        cabinet::write(&mut memory, &items, small, &mut step)?;
        if cabinet.is_some() {
            out.add(&database::stream_name("files.cab", false), &memory.into_inner())?;
        }
    } else {
        let name = database::stream_name("files.cab", false);
        out.add_large(&name, |out| cabinet::write(out, &items, small, &mut step))?;
    }
    database.write(&mut out, &about)?;
    build::finish(out.finish()?)
}

impl<'a> Package<'a> {
    fn new(manifest: &'a Manifest, icon: bool) -> Self {
        let mut package = Package {
            manifest,
            suggested: Suggested::new(manifest),
            language: manifest.languages.first().map_or("en", String::as_str),
            icon,
            database: Database::default(),
            ids: Ids::default(),
            folders: BTreeMap::new(),
            features: BTreeMap::new(),
            extras: BTreeMap::new(),
            files: BTreeMap::new(),
            contents: Vec::new(),
            public: vec![APP.into()],
        };
        // Tables that every package has to have.
        for name in ["Component", "FeatureComponents", "File"] {
            package.database.table(name);
        }
        package.database.add("Directory", row!["TARGETDIR", "", "SourceDir"]);
        let name = package.ids.make("", MAIN, 38);
        package.features.insert((None, None), name);
        package
    }

    /// The row of the installation folder.
    fn add_app(&mut self) -> Result<()> {
        match self.template(&self.manifest.install.machine_folder)?.place() {
            Some((root, mut parts)) if !parts.is_empty() => {
                let name = parts.pop().unwrap_or_default();
                let place = self.place(root, &parts);
                let place =
                    place.with_context(|| say!("the installation folder is not possible in packages"))?;
                self.folder(&place, &name, Some(APP));
            }
            // A fixed path. A step sets it before Windows needs it.
            _ => {
                self.folder("TARGETDIR", "Program", Some(APP));
            }
        }
        Ok(())
    }

    fn template(&self, text: &str) -> Result<Template> {
        Template::new(text, &self.suggested.choices.answers)
    }

    /// The row of a folder that Windows knows.
    fn root(&mut self, name: &'static str) -> String {
        self.folder("TARGETDIR", name, Some(name))
    }

    /// The row of a folder inside of another one.
    fn folder(&mut self, parent: &str, name: &str, id: Option<&str>) -> String {
        let key = (parent.to_owned(), name.to_lowercase());
        if let Some(id) = self.folders.get(&key) {
            return id.clone();
        }
        let id = match id {
            Some(id) => id.to_owned(),
            None => self.ids.make("dir_", name, 72),
        };
        self.database.add("Directory", row![&id, parent, both(name, parent)]);
        self.folders.insert(key, id.clone());
        id
    }

    /// The row of the folder with this path. `None` if it is not at the same place on every computer.
    fn place(&mut self, folder: &str, parts: &[String]) -> Option<String> {
        let mut row = match folder {
            "app" => APP.to_owned(),
            "programs" => self.root("ProgramFiles64Folder"),
            "config" | "data" => self.root("CommonAppDataFolder"),
            "desktop" => self.root("DesktopFolder"),
            "bin" => {
                let common = self.root("CommonFiles64Folder");
                let ours = self.folder(&common, "Installwerk", None);
                self.folder(&ours, "bin", None)
            }
            _ => return None,
        };
        for part in parts {
            row = self.folder(&row, part, None);
        }
        Some(row)
    }

    /// The feature for things that are not always installed. `None` if they are not for this system.
    fn feature(&mut self, when: &When) -> Option<String> {
        if !(When { component: None, option: None, ..when.clone() }).allows(
            self.suggested.platform,
            &Default::default(),
            &Default::default(),
        ) {
            return None;
        }
        let m = self.manifest;
        let component = when.component.as_ref().map(|id| m.components.iter().find(|c| c.id == *id));
        // Whatever nobody can leave out belongs to the program itself.
        let component = component.flatten().filter(|c| !c.required).map(|c| c.id.clone());
        let mut feature = self.features[&(None, None)].clone();
        for key in [(component.clone(), None), (component, when.option.clone())] {
            if key.0.is_none() && key.1.is_none() {
                continue;
            }
            if !self.features.contains_key(&key) {
                let name = [key.0.as_deref(), key.1.as_deref()].into_iter().flatten().collect::<Vec<_>>();
                let id = self.ids.make("", &name.join("_").replace('.', "_"), 38);
                self.features.insert(key.clone(), id);
            }
            feature = self.features[&key].clone();
        }
        Some(feature)
    }

    /// All features in the order of the project.
    fn add_features(&mut self) {
        let m = self.manifest;
        let components: Vec<&String> = m.components.iter().map(|c| &c.id).collect();
        let options: Vec<&String> = m.options.iter().map(|o| &o.id).collect();
        let place = |id: &Option<String>, all: &[&String]| {
            id.as_ref().map(|id| all.iter().position(|other| *other == id))
        };
        let mut features: Vec<_> = self.features.iter().collect();
        features
            .sort_by_key(|((component, option), _)| (place(component, &components), place(option, &options)));
        for (number, ((component, option), id)) in features.into_iter().enumerate() {
            let own = component.as_ref().and_then(|id| m.components.iter().find(|c| c.id == *id));
            let choice = option.as_ref().and_then(|id| m.options.iter().find(|o| o.id == *id));
            let name = |text: &str, longest: usize| text.trim().chars().take(longest).collect::<String>();
            let (title, description, selected) = match (own, choice) {
                (_, Some(choice)) => (choice.label.get(self.language), "", choice.selected),
                (Some(own), None) => {
                    (own.name.get(self.language), own.description.get(self.language), own.selected)
                }
                (None, None) => (m.app.name.as_str(), m.app.description.get(self.language), true),
            };
            let parent = match (component, option) {
                (None, None) => None,
                (Some(_), Some(_)) => self.features.get(&(component.clone(), None)),
                _ => self.features.get(&(None, None)),
            };
            // Up to level 1, everything is installed unless somebody chooses something else.
            let level = if selected { 1 } else { 1000 };
            // Nothing is installed later on demand, and nobody can leave out the program itself.
            let attributes = if parent.is_none() { 8 | 16 } else { 8 };
            let folder = parent.is_none().then_some(APP);
            let texts = (name(title, 64), name(&description.replace(['\r', '\n'], " "), 255));
            self.database.add(
                "Feature",
                row![id, parent, texts.0, texts.1, 2 * number as i32 + 1, level, folder, attributes],
            );
        }
    }

    fn component(&mut self, kind: &str, name: &str, path: &str) -> (String, String) {
        let id = self.ids.make(kind, name, 72);
        // The same place has the same number in all versions, so Windows knows that nothing has to be removed.
        (id, guid(&["component", &self.manifest.app.id, kind, &path.to_lowercase()]))
    }

    /// Copies the files. Returns the folders whose paths were filled into one of them.
    fn add_files(&mut self, compiled: &Compiled) -> Result<BTreeSet<String>> {
        let m = self.manifest;
        let mut contents: BTreeMap<usize, &Content> = BTreeMap::new();
        contents.extend(compiled.groups.iter().flatten().map(|(i, source)| (*i, &source.content)));
        let mentioned = RefCell::new(BTreeSet::new());
        let app = self.usual_app()?;
        for (i, entry) in m.entries.iter().enumerate() {
            let Some(feature) = self.feature(&entry.when) else { continue };
            let Some((folder, mut parts)) = self.template(&entry.path)?.place() else { continue };
            let path = path_of(folder, &parts);
            let Some(content) = contents.get(&i) else {
                let Some(row) = self.place(folder, &parts) else { continue };
                let (id, number) = self.component("folder_", &path, &path);
                self.database.add("Component", row![&id, number, &row, WIDE, "", ""]);
                self.database.add("FeatureComponents", row![feature, &id]);
                self.database.add("CreateFolder", row![row, id]);
                continue;
            };
            let Some(name) = parts.pop() else { continue };
            let Some(row) = self.place(folder, &parts) else { continue };
            let content = if entry.fill {
                // Nothing can be filled in while installing, so the usual answers and folders have to do.
                let value = |name: &str| match name.strip_prefix("answer:") {
                    Some(id) => self.suggested.choices.answers.get(id).cloned(),
                    None => {
                        let folder = usual_folder(name, &app)?;
                        mentioned.borrow_mut().insert(name.to_owned());
                        Some(folder)
                    }
                };
                fill(content, &path, &value)?
            } else {
                (*content).clone()
            };
            // `bin/notes.exe` is easier to recognise than a number.
            let label = path.split_once('/').map_or(path.as_str(), |(_, rest)| rest);
            let (id, number) = self.component("has_", label, &path);
            let file = self.ids.make("file_", label, 72);
            let attributes = WIDE | if entry.keep { SETTINGS } else { 0 };
            self.database.add("Component", row![&id, number, &row, attributes, "", &file]);
            self.database.add("FeatureComponents", row![&feature, &id]);
            let (version, language) = file_version(&content, &name)?.unzip();
            // The installation fails if this file cannot be written.
            const VITAL: i32 = 512;
            self.database.add(
                "File",
                row![&file, &id, both(&name, &row), 0, version, language.map(|l| l.to_string()), VITAL, 0],
            );
            self.files.insert(path.to_lowercase(), (id, feature));
            self.contents.push((file, content));
        }
        Ok(mentioned.into_inner())
    }

    /// The installation folder on almost every computer.
    fn usual_app(&self) -> Result<String> {
        let folder =
            placeholder::expand(&self.manifest.install.machine_folder, |name| usual_folder(name, ""));
        Ok(folder
            .map_err(|_| say!("the installation folder is not possible in packages"))?
            .replace('/', "\\"))
    }

    fn add_properties(&mut self, compiled: &Compiled) -> Result<()> {
        self.add_features();
        let app = &self.manifest.app;
        let version = version::windows(&app.version).context("the version was checked before")?;
        if let Some(icon) = &compiled.icon {
            self.database.add("Icon", row![ICON, windows::icon(icon)?]);
        }
        self.public.sort_unstable();
        self.public.dedup();
        let public = self.public.join(";");
        for (name, value) in [
            // For everyone
            ("ALLUSERS", "1"),
            ("ARPCOMMENTS", app.description.get(self.language)),
            ("ARPHELPLINK", &app.support),
            // Features can only be chosen with commands.
            ("ARPNOMODIFY", "1"),
            ("ARPPRODUCTICON", if compiled.icon.is_some() { ICON } else { "" }),
            ("ARPURLINFOABOUT", &app.website),
            ("Manufacturer", &publisher(self.manifest)),
            ("ProductLanguage", "0"),
            ("ProductName", &app.name),
            ("ProductVersion", &version),
            // Without this, Windows would compare every file of the new version with the one that is about to be
            // removed, and leave out those with a lower version.
            ("REINSTALLMODE", "amus"),
            ("SecureCustomProperties", &public),
            ("UpgradeCode", &self.upgrade_code()),
        ] {
            let value = value.replace(['\r', '\n'], " ");
            if !value.trim().is_empty() {
                self.database.add("Property", row![name, value.trim()]);
            }
        }
        Ok(())
    }

    /// All versions of a program have the same.
    fn upgrade_code(&self) -> String {
        guid(&["upgrade", &self.manifest.app.id])
    }
}

/// A path that begins with the name of a folder: `app/bin/notes.exe`.
fn path_of(folder: &str, parts: &[String]) -> String {
    std::iter::once(folder).chain(parts.iter().map(String::as_str)).collect::<Vec<_>>().join("/")
}

/// Windows compares versions before it replaces programs and libraries.
fn file_version(content: &Content, name: &str) -> Result<Option<(String, u16)>> {
    let ending = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    if !["exe", "dll", "ocx", "sys", "drv", "cpl", "scr"].contains(&ending.as_str()) {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    copy(content, &mut |part| {
        bytes.extend_from_slice(part);
        Ok(())
    })?;
    Ok(windows::file_version(&bytes))
}

/// Where these folders are on almost every computer.
fn usual_folder(name: &str, app: &str) -> Option<String> {
    let folder = match name {
        "app" if !app.is_empty() => app,
        "programs" => "C:\\Program Files",
        "config" | "data" => "C:\\ProgramData",
        "desktop" => "C:\\Users\\Public\\Desktop",
        "bin" => "C:\\Program Files\\Common Files\\Installwerk\\bin",
        _ => return None,
    };
    Some(folder.to_owned())
}

/// Points out what such a package cannot do.
pub fn check(compiled: &Compiled) -> Vec<Diagnostic> {
    let m = &compiled.manifest;
    let mut messages = Vec::new();
    if version::windows(&m.app.version).is_none() {
        messages.push(
            Diagnostic::error("app.version", say!("MSI packages cannot have the version {}", m.app.version))
                .help(say!("Windows only knows three numbers, up to 255.255.65535")),
        );
    }
    let is_personal = |path: &str| ["{home}", "{documents}", "{temp}"].iter().any(|f| path.starts_with(f));
    let personal = m.entries.iter().filter(|e| is_personal(&e.path)).count();
    if personal > 0 {
        messages.push(
            Diagnostic::warning("build.formats", say!("the MSI package lacks {} files", personal)).help(
                say!("it is for everyone, so it cannot put anything into the folder of a single person"),
            ),
        );
    }
    // The installer is started by a person, but companies distribute packages while nobody is there.
    let own = m.registry.iter().filter(|r| r.key.starts_with("HKCU\\")).count();
    if own > 0 {
        messages.push(
            Diagnostic::hint(
                "registry",
                say!("{} values in the registry only reach the person who installs the MSI package", own),
            )
            .help(say!(
                "companies distribute it while nobody is logged in, so let your program set them when it starts"
            )),
        );
    }
    let choice = |when: &When| {
        let required = |id: &String| m.components.iter().any(|c| c.id == *id && c.required);
        (when.component.clone().filter(|id| !required(id)), when.option.clone())
    };
    for service in &m.services {
        let program = m.entries.iter().find(|e| e.path.eq_ignore_ascii_case(&service.target));
        if program.is_some_and(|program| choice(&program.when) != choice(&service.when)) {
            messages.push(
                Diagnostic::hint(
                    "services",
                    say!("administrators cannot choose the service {} in an MSI package", service.name),
                )
                .help(say!(
                    "Windows ties it to its program: it comes along if you suggest it, and is left out otherwise"
                )),
            );
        }
    }
    if !m.requirements.software.is_empty() {
        let names: Vec<&str> = m.requirements.software.iter().map(|s| s.name.as_str()).collect();
        messages.push(
            Diagnostic::hint(
                "requirements.software",
                say!("the MSI package cannot install other software: {}", names.join(", ")),
            )
            .help(say!(
                "Windows only runs one installation at a time, so it has to be distributed separately"
            )),
        );
    }
    messages
}
