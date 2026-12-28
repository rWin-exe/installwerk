//! From the project file to the description of one installer, checking everything on the way.

mod needs;

use crate::{
    diagnostic::{Diagnostic, Severity, mistake, say, similar},
    edit::quoted,
    files::{self, Kind},
    load::Loaded,
    picture,
    project::{self, Asked, Offer, PerSystem, Updating},
    scaffold,
};
use image::RgbaImage;
use installwerk_core::{
    Arch, Manifest, Os, Platform, Text,
    container::{Content, Source, hex},
    lang::{self, Msg},
    manifest::{self, Entry, Place, RegistryData, Scope, Shortcut, When},
    placeholder,
    update::Updates,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// An installer that only lacks the compressed files.
#[derive(Clone)]
pub struct Compiled {
    pub manifest: Manifest,
    pub icon: Option<RgbaImage>,
    pub banner: Option<RgbaImage>,
    /// Behind the icons of a disk image.
    pub background: Option<RgbaImage>,
    /// What is new in this version.
    pub news: Option<Text>,
    /// Files that are installed under the same condition: position in `manifest.entries` and contents.
    pub groups: Vec<Vec<(usize, Source)>>,
    /// Installers of other software: position in `manifest.requirements.software` and file.
    pub software: Vec<(usize, PathBuf)>,
}

/// Every system an installer can be built for.
pub const TARGETS: [Platform; 9] = [
    Platform::new(Os::Windows, Some(Arch::X64)),
    Platform::new(Os::Windows, Some(Arch::Arm64)),
    Platform::new(Os::Macos, None),
    Platform::new(Os::Macos, Some(Arch::Arm64)),
    Platform::new(Os::Macos, Some(Arch::X64)),
    Platform::new(Os::Linux, Some(Arch::X64)),
    Platform::new(Os::Linux, Some(Arch::Arm64)),
    Platform::new(Os::Freebsd, Some(Arch::X64)),
    Platform::new(Os::Freebsd, Some(Arch::Arm64)),
];

/// The systems a project is built for; without an entry that is the current one.
pub fn targets(loaded: &Loaded) -> Vec<Platform> {
    let mut list: Vec<Platform> = loaded.project.build.targets.iter().map(|t| complete(*t)).collect();
    if list.is_empty() {
        list.push(Platform::current());
    }
    let mut seen = BTreeSet::new();
    list.retain(|t| seen.insert(*t));
    list
}

/// Without an architecture, macOS means both and the other systems mean x64.
pub fn complete(target: Platform) -> Platform {
    let arch = if target.os == Os::Macos { target.arch } else { target.arch.or(Some(Arch::X64)) };
    Platform::new(target.os, arch)
}

/// Messages that end with the system they are about.
const FOR_SYSTEM: [&str; 2] =
    ["\"{}\" is not among the files for {}", "\"{}\" does not exist (needed for {})"];

/// Checks a project for all its targets. The list is sorted by position and free of repetitions.
pub fn check(loaded: &Loaded) -> Vec<Diagnostic> {
    let targets = targets(loaded);
    let mut all: Vec<(Diagnostic, usize)> = Vec::new();
    let mut files = Vec::new();
    for target in &targets {
        let (compiled, messages) = compile(loaded, *target);
        files.extend(compiled.iter().flat_map(|compiled| crate::build::outputs(loaded, compiled, *target)));
        for new in messages {
            let same = |old: &Diagnostic| {
                let (old_values, values) = (&old.message.values, &new.message.values);
                let count = values.len() - usize::from(FOR_SYSTEM.contains(&new.message.text));
                old.field == new.field
                    && old.message.text == new.message.text
                    && old_values[..count] == values[..count]
            };
            let Some((old, count)) = all.iter_mut().find(|(old, _)| same(old)) else {
                all.push((new, 1));
                continue;
            };
            *count += 1;
            if let (Some(systems), Some(system)) = (old.message.values.last_mut(), new.message.values.last())
                && FOR_SYSTEM.contains(&new.message.text)
                && !systems.split(", ").any(|s| s == system)
            {
                *systems = format!("{systems}, {system}");
            }
            if old.fix != new.fix {
                old.fix = None;
            }
        }
    }
    // Where the old value is right, a new one would be wrong.
    let fix = |(mut d, count): (Diagnostic, usize)| {
        if FOR_SYSTEM.contains(&d.message.text) && count < targets.len() {
            d.fix = None;
        }
        d
    };
    let mut list: Vec<Diagnostic> = all.into_iter().map(fix).collect();
    list.extend(crate::publish::check(loaded));
    list.extend(crate::signing::check(loaded));
    let mut names = BTreeSet::new();
    if !files.iter().all(|file| names.insert(file)) {
        list.push(
            Diagnostic::warning("build.name", say!("the same file name is used for several systems"))
                .help(say!("they would overwrite each other; include {target} in the name"))
                .notation(say!("for example name = \"{name}-Setup-{version}-{target}\"")),
        );
    }
    tidy(loaded, list)
}

fn tidy(loaded: &Loaded, mut list: Vec<Diagnostic>) -> Vec<Diagnostic> {
    loaded.locate(&mut list);
    list.sort_by_key(|d| (d.severity, d.place.map_or(usize::MAX, |p| p.line)));
    list
}

/// Prepares the installer for one system. There is no result if any message is an error.
pub fn compile(loaded: &Loaded, target: Platform) -> (Option<Compiled>, Vec<Diagnostic>) {
    let (compiled, messages) = draft(loaded, target);
    let failed = messages.iter().any(|d| d.severity == Severity::Error);
    ((!failed).then_some(compiled), messages)
}

/// As much of the installer as possible, even if the project contains errors. Good enough for a preview.
pub fn draft(loaded: &Loaded, target: Platform) -> (Compiled, Vec<Diagnostic>) {
    let mut c = Compiler { loaded, target, version: String::new(), id: String::new(), messages: Vec::new() };
    let compiled = c.run();
    c.messages.extend(crate::packages::check(&compiled, &loaded.project));
    (compiled, c.messages)
}

struct Compiler<'a> {
    loaded: &'a Loaded,
    target: Platform,
    version: String,
    id: String,
    messages: Vec<Diagnostic>,
}

impl Compiler<'_> {
    fn run(&mut self) -> Compiled {
        let project = &self.loaded.project;
        let mut m = Manifest { platform: Some(self.target), ..Default::default() };
        self.app(&mut m);
        self.design(&mut m);
        self.parts(&mut m);
        let mut groups = self.files(&mut m);

        if let Some(main) = &project.app.main {
            m.app.main = self.program(&m, main, "app.main");
        }
        self.install(&mut m);
        self.shortcuts(&mut m);
        self.integration(&mut m);
        self.pages(&mut m);
        let software = self.requirements(&mut m, &groups);
        if self.target.os == Os::Macos {
            self.macos_metadata(&m, &mut groups);
        }
        self.unused_parts(&mut m);
        let icon = project.app.icon.as_ref().and_then(|name| self.picture(name, "app.icon", 1024, 1024));
        let banner =
            project.design.banner.as_ref().and_then(|name| self.picture(name, "design.banner", 960, 2400));
        self.updates(&mut m);
        let news = project.publish.news.as_ref().and_then(|n| self.long_text(n, "publish.news"));
        let background = project
            .design
            .background
            .as_ref()
            .and_then(|name| self.picture(name, "design.background", 1280, 1280));
        Compiled { manifest: m, icon, banner, background, news, groups, software }
    }

    fn app(&mut self, m: &mut Manifest) {
        let app = &self.loaded.project.app;
        if app.name.trim().is_empty() {
            self.messages.push(Diagnostic::error("app.name", say!("the name is empty")));
        }
        match placeholder::expand(&app.version, |n| files::build_value(n, self.target, "")) {
            Ok(v) => self.version = v.trim().to_owned(),
            Err(e) => self.messages.push(
                Diagnostic::error("app.version", mistake(&e))
                    .help(say!("with {env:NAME} the environment variable must be set while building")),
            ),
        }
        if !self.version.trim_start_matches(['v', 'V']).starts_with(|c: char| c.is_ascii_digit()) {
            let d = Diagnostic::error("app.version", say!("a version starts with a number"))
                .help(say!("for example \"1.0.0\"; only then can Installwerk tell which one is newer"));
            if !self.messages.iter().any(|m| m.field == "app.version") {
                self.messages.push(d);
            }
        }

        let suggestion = suggested_id(&app.publisher, &app.name);
        match &app.id {
            Some(id) => {
                let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
                if id.is_empty()
                    || !id.chars().all(valid)
                    || !id.starts_with(|c: char| c.is_ascii_alphanumeric())
                {
                    self.messages.push(
                        Diagnostic::error("app.id", say!("\"{}\" cannot be used as ID", id))
                            .help(say!("allowed are letters, digits, dots and hyphens"))
                            .fix(say!("Use a valid ID"), quoted(&suggestion)),
                    );
                }
                self.id = id.clone();
            }
            None if suggestion.is_empty() => self.messages.push(
                Diagnostic::error("app.id", say!("please give the program an ID"))
                    .help(say!("for example \"com.example.notes\"")),
            ),
            None => {
                self.messages.push(
                    Diagnostic::hint("app.id", say!("the project has no permanent ID yet"))
                        .help(say!("with an ID, updates find the program even after you rename it"))
                        .notation(say!("add id = \"{}\" to [app]", suggestion))
                        .fix(say!("Add an ID"), quoted(&suggestion)),
                );
                self.id = suggestion;
            }
        }
        if app.publisher.trim().is_empty() {
            self.messages.push(
                Diagnostic::hint("app.publisher", say!("the project does not say who publishes the program"))
                    .help(say!("the name is shown in the list of installed programs"))
                    .notation(say!("add publisher = \"…\" to [app]")),
            );
        }
        for (field, url) in [("app.website", &app.website), ("app.support", &app.support)] {
            if !url.is_empty() && !url.starts_with("https://") && !url.starts_with("http://") {
                self.messages.push(
                    Diagnostic::error(field, say!("a web address starts with https://"))
                        .fix(say!("Add https://"), quoted(&format!("https://{url}"))),
                );
            }
        }

        m.app = manifest::App {
            id: self.id.clone(),
            name: app.name.trim().to_owned(),
            version: self.version.clone(),
            publisher: app.publisher.trim().to_owned(),
            description: app.description.clone().unwrap_or_default(),
            website: app.website.clone(),
            support: app.support.clone(),
            copyright: app.copyright.clone(),
            main: None,
        };
        m.license = app.license.as_ref().and_then(|l| self.long_text(l, "app.license"));
        if let Some(icon) = &app.icon {
            self.image(icon, "app.icon", true);
        }
    }

    /// Reads a text that is a file of its own, maybe one for each language.
    pub(crate) fn long_text(&mut self, files: &Text, field: &str) -> Option<Text> {
        let folder = &self.loaded.folder;
        let mut read = |name: &str| match std::fs::read(folder.join(name)) {
            Err(e) => {
                let reason = if e.kind() == std::io::ErrorKind::NotFound {
                    say!("\"{}\" does not exist", name)
                } else {
                    say!("\"{}\" cannot be read", name)
                };
                self.messages.push(Diagnostic::error(field, reason));
                None
            }
            Ok(bytes) if bytes.starts_with(b"{\\rtf") => {
                self.messages.push(
                    Diagnostic::error(field, say!("\"{}\" is a formatted document", name))
                        .help(say!("save it as plain text (.txt)")),
                );
                None
            }
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => Some(reflow(text.trim_start_matches('\u{feff}'))),
                Err(_) => {
                    self.messages.push(
                        Diagnostic::error(field, say!("\"{}\" contains unreadable characters", name))
                            .help(say!("save the file with the encoding UTF-8")),
                    );
                    None
                }
            },
        };
        match files {
            Text::Same(name) => read(name).map(Text::Same),
            Text::PerLanguage(map) => {
                let texts: BTreeMap<_, _> =
                    map.iter().filter_map(|(l, name)| Some((l.clone(), read(name)?))).collect();
                (!texts.is_empty()).then_some(Text::PerLanguage(texts))
            }
        }
    }

    /// Checks an image without decoding it.
    fn image(&mut self, name: &str, field: &str, is_icon: bool) {
        let d = match picture::examine(&self.loaded.folder.join(name)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Diagnostic::error(field, say!("\"{}\" does not exist", name))
            }
            Err(_) => Diagnostic::error(field, say!("\"{}\" cannot be read", name)),
            Ok(Some((picture::Kind::Png, ..))) if !is_icon => return,
            Ok(Some((_, width, height))) if is_icon => {
                if width != height {
                    Diagnostic::error(field, say!("the icon is not square ({} × {})", width, height))
                } else if width < 256 {
                    Diagnostic::warning(field, say!("the icon is only {} × {} pixels", width, height))
                        .help(say!("use at least 256 × 256, better 1024 × 1024, so that it stays sharp"))
                } else {
                    return;
                }
            }
            Ok(_) => {
                let message = if is_icon {
                    say!("\"{}\" is neither a PNG nor an ICO image", name)
                } else {
                    say!("\"{}\" is not a PNG image", name)
                };
                Diagnostic::error(field, message).help(say!("save the image as PNG"))
            }
        };
        self.messages.push(d);
    }

    fn picture(&mut self, name: &str, field: &str, width: u32, height: u32) -> Option<RgbaImage> {
        if self.messages.iter().any(|m| m.field == field && m.severity == Severity::Error) {
            return None;
        }
        match picture::load(&self.loaded.folder.join(name), width, height) {
            Ok(image) => Some(image),
            Err(e) => {
                self.messages.push(Diagnostic::error(field, say!("\"{}\" cannot be read: {}", name, e)));
                None
            }
        }
    }

    fn design(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        let design = &project.design;
        m.design.theme = design.theme;
        m.design.style = design.style;
        if let Some(accent) = &design.accent {
            if accent.len() == 7
                && accent.starts_with('#')
                && accent[1..].chars().all(|c| c.is_ascii_hexdigit())
            {
                m.design.accent = accent.to_lowercase();
            } else {
                self.messages.push(
                    Diagnostic::error("design.accent", say!("\"{}\" is not a colour", accent))
                        .help(say!("write it like \"#2f6fed\": two digits each for red, green and blue")),
                );
            }
        }
        if let Some(banner) = &design.banner {
            self.image(banner, "design.banner", false);
        }
        m.languages = if design.languages.is_empty() {
            lang::LANGUAGES.iter().map(|(c, _)| (*c).to_owned()).collect()
        } else {
            design.languages.clone()
        };
        let known = || lang::LANGUAGES.iter().map(|(c, _)| *c);
        for (i, code) in design.languages.iter().enumerate() {
            if !lang::is_known(code) {
                self.messages.push(
                    Diagnostic::error(
                        format!("design.languages[{i}]"),
                        say!("the language \"{}\" is not available", code),
                    )
                    .help(say!("available: {}", known().collect::<Vec<_>>().join(", "))),
                );
            }
        }
        let keys = || Msg::ALL.iter().map(|m| m.key());
        for (code, texts) in &project.texts {
            if !lang::is_known(code) {
                let d = Diagnostic::error(
                    format!("texts.{code}"),
                    say!("the language \"{}\" is not available", code),
                );
                self.messages.push(d.help(say!("available: {}", known().collect::<Vec<_>>().join(", "))));
            }
            for key in texts.keys().filter(|k| !keys().any(|known| known == k.as_str())) {
                let d = Diagnostic::error(
                    format!("texts.{code}.{key}"),
                    say!("there is no text called \"{}\"", key),
                );
                self.messages.push(match similar(key, keys()) {
                    Some(best) => d.help(say!("did you mean \"{}\"?", best)),
                    None => d.help(say!("\"installwerk texts\" lists all of them")),
                });
            }
        }
        m.texts = project.texts.clone();
    }

    /// Components and options.
    fn parts(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        let ids = project.components.iter().enumerate().map(|(i, c)| (format!("components[{i}].id"), &c.id));
        let ids =
            ids.chain(project.options.iter().enumerate().map(|(i, o)| (format!("options[{i}].id"), &o.id)));
        let mut seen = BTreeSet::new();
        for (field, id) in ids {
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                self.messages.push(
                    Diagnostic::error(field, say!("\"{}\" cannot be used as short name", id))
                        .help(say!("use letters, digits and hyphens, for example \"docs\"")),
                );
            } else if !seen.insert(id.as_str()) {
                self.messages.push(Diagnostic::error(field, say!("\"{}\" is used twice", id)));
            }
        }
        m.components = project
            .components
            .iter()
            .map(|c| manifest::Component {
                id: c.id.clone(),
                name: c.name.clone(),
                description: c.description.clone().unwrap_or_default(),
                required: c.required,
                selected: c.selected || c.required,
            })
            .collect();
        m.options = project
            .options
            .iter()
            .map(|o| manifest::Choice { id: o.id.clone(), label: o.label.clone(), selected: o.selected })
            .collect();
    }

    /// Checks the names used in conditions.
    fn condition(&mut self, when: &When, field: &str) {
        let project = &self.loaded.project;
        let components: Vec<&str> = project.components.iter().map(|c| c.id.as_str()).collect();
        let options: Vec<&str> = project.options.iter().map(|o| o.id.as_str()).collect();
        for (kind, name, known) in
            [("component", &when.component, components), ("option", &when.option, options)]
        {
            let Some(name) = name else { continue };
            if known.contains(&name.as_str()) {
                continue;
            }
            let message = if kind == "component" {
                say!("there is no component called \"{}\"", name)
            } else {
                say!("there is no option called \"{}\"", name)
            };
            let d = Diagnostic::error(format!("{field}.{kind}"), message);
            self.messages.push(match similar(name, known.iter().copied()) {
                Some(best) => {
                    d.help(say!("did you mean \"{}\"?", best)).fix(say!("Use \"{}\"", best), quoted(best))
                }
                None => d.notation(say!("add a section [[{}s]] with id = \"{}\"", kind, name)),
            });
        }
    }

    fn files(&mut self, m: &mut Manifest) -> Vec<Vec<(usize, Source)>> {
        let project = &self.loaded.project;
        if project.files.is_empty() {
            self.messages.push(
                Diagnostic::error("files", say!("the project does not contain any files"))
                    .help(say!("add the folder with your finished program"))
                    .notation(say!("write a section [[files]] with a line such as from = \"dist\"")),
            );
        }
        // A later section wins over an earlier one, so a single file can get special treatment.
        let mut found: BTreeMap<String, (Entry, Option<Source>)> = BTreeMap::new();
        for (i, section) in project.files.iter().enumerate() {
            let field = format!("files[{i}]");
            let when = project::when(&section.only, &section.component, &section.option);
            self.condition(&when, &field);
            if !when.only.is_empty() && !when.only.iter().any(|p| p.applies_to(self.target)) {
                continue;
            }
            let section =
                project::Files { to: self.path(&section.to, &format!("{field}.to")), ..section.clone() };
            match files::collect(self.loaded, &section, &field, self.target, &self.version) {
                Err(d) => self.messages.push(d),
                Ok(list) => {
                    self.separate(&section.from);
                    for item in list {
                        let mut entry = Entry {
                            path: item.path.clone(),
                            keep: section.keep,
                            fill: section.fill,
                            when: self.narrow(&when),
                            ..Default::default()
                        };
                        let source = match item.kind {
                            Kind::File { source, executable } => {
                                entry.executable = executable;
                                if section.fill {
                                    self.template(&source, &field);
                                }
                                Some(Source { name: item.path.clone(), content: Content::File(source) })
                            }
                            Kind::Link { target } => {
                                entry.link = Some(target);
                                None
                            }
                            Kind::Folder => None,
                        };
                        self.valid_name(&item.path, &field);
                        found.insert(self.compare_key(&item.path), (entry, source));
                    }
                }
            }
        }

        let mut groups: BTreeMap<When, Vec<(usize, Source)>> = BTreeMap::new();
        for (entry, source) in found.into_values() {
            if let Some(source) = source {
                groups.entry(entry.when.clone()).or_default().push((m.entries.len(), source));
            }
            m.entries.push(entry);
        }
        groups.into_values().collect()
    }

    /// Finished installers in the folder with the program would be packed by the next one.
    fn separate(&mut self, from: &str) {
        let known = |name: &str| files::build_value(name, self.target, &self.version);
        let real = |path: &str| self.loaded.folder.join(path).canonicalize().ok();
        let from = placeholder::expand(from, known).ok().and_then(|f| real(&f));
        if from.is_some() && from == real(&self.loaded.project.build.output) {
            self.messages.push(
                Diagnostic::warning(
                    "build.output",
                    say!("the finished installers end up in the folder with your program"),
                )
                .help(say!("the next installer would contain them; choose another folder"))
                .fix(say!("Use \"{}\"", scaffold::OTHER_OUTPUT), quoted(scaffold::OTHER_OUTPUT)),
            );
        }
    }

    /// Drops the system from a condition when the target already answers it.
    fn narrow(&self, when: &When) -> When {
        let decided = self.target.arch.is_some() || when.only.iter().any(|p| p.arch.is_none());
        When { only: if decided { Vec::new() } else { when.only.clone() }, ..when.clone() }
    }

    /// Windows and macOS do not distinguish upper and lower case in file names.
    fn compare_key(&self, path: &str) -> String {
        match self.target.os {
            Os::Windows | Os::Macos => path.to_lowercase(),
            Os::Linux | Os::Freebsd => path.to_owned(),
        }
    }

    fn valid_name(&mut self, path: &str, field: &str) {
        if self.target.os != Os::Windows {
            return;
        }
        const RESERVED: [&str; 22] = [
            "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
            "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
        ];
        for part in placeholder::readable(path).split('/').skip(1) {
            let stem = part.split('.').next().unwrap_or_default().trim_end_matches(' ').to_lowercase();
            if part.contains(['<', '>', ':', '"', '|', '?', '*', '\\'])
                || part.ends_with(['.', ' '])
                || RESERVED.contains(&stem.as_str())
            {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.from"),
                        say!("Windows does not allow the name \"{}\"", part),
                    )
                    .help(say!("rename the file or leave it out"))
                    .notation(say!("files are left out with exclude = [\"…\"]")),
                );
            }
        }
    }

    /// Fills in what is known while building and makes sure that a path starts in a known folder.
    fn path(&mut self, path: &str, field: &str) -> String {
        let folder = |name: &str| self.is_place(name);
        let clean = path.trim().replace('\\', "/");
        let clean = clean.trim_end_matches('/');
        let app = &self.loaded.project.app;
        let filled = placeholder::refine(clean, |name| match name {
            "name" => Some(placeholder::escape(&folder_name(&app.name))),
            "id" => Some(self.id.clone()),
            "publisher" => Some(placeholder::escape(&folder_name(&app.publisher))),
            n if folder(n) || self.is_answer(n) => Some(format!("{{{n}}}")),
            n => files::build_value(n, self.target, &self.version).map(|v| placeholder::escape(&v)),
        });
        let filled = match filled {
            Ok(filled) => filled,
            Err(e) => {
                if let Some(d) = self.unknown_answer(clean, field) {
                    self.messages.push(d);
                    return "{app}".into();
                }
                let names = || placeholder::FOLDERS.iter().map(|(n, _)| *n);
                let wrong = placeholder::names(clean).unwrap_or_default();
                let best = wrong.iter().filter(|w| !folder(w)).find_map(|w| similar(w, names()));
                let d = Diagnostic::error(field, mistake(&e));
                self.messages.push(match best {
                    Some(best) => d.help(say!("did you mean {{}}?", best)),
                    None => d.help(say!(
                        "possible folders: {}",
                        names().map(|n| format!("{{{n}}}")).collect::<Vec<_>>().join(", ")
                    )),
                });
                return "{app}".into();
            }
        };
        let known = filled.starts_with('{') && !filled.starts_with("{{");
        let absolute = known || (self.target.os != Os::Windows && filled.starts_with('/'));
        let drive = self.target.os == Os::Windows && filled.get(1..3) == Some(":/");
        if !absolute && !drive {
            let better = format!("{{app}}/{}", filled.trim_start_matches("./"));
            self.messages.push(
                Diagnostic::error(field, say!("\"{}\" does not say where the folder is", path))
                    .help(say!("for a folder inside the installation folder write \"{}\"", better))
                    .fix(say!("Place it inside the installation folder"), quoted(&better)),
            );
        }
        if filled.split('/').any(|p| p == ".." || p == ".") {
            self.messages.push(Diagnostic::error(field, say!("a path must not contain \"..\" or \".\"")));
        }
        filled
    }

    /// Finds the file that a name such as `notes` refers to.
    fn program(&mut self, m: &Manifest, name: &PerSystem, field: &str) -> Option<String> {
        let os = self.target.os;
        let wanted = name.get(os)?;
        let clean = wanted.replace('\\', "/");
        let clean = clean.trim_start_matches("{app}/").trim_start_matches("./").trim_end_matches('/');
        let endings: &[&str] = match os {
            Os::Windows => &[".exe", ".bat", ".cmd", ""],
            Os::Macos => &[".app", ""],
            Os::Linux | Os::Freebsd => &[""],
        };
        let exists = |path: &str| {
            let (path, inside) = (self.compare_key(path), self.compare_key(&format!("{path}/")));
            m.entries.iter().any(|e| {
                let e = self.compare_key(&e.path);
                e == path || e.starts_with(&inside)
            })
        };
        // Nobody expects that braces have to be doubled in the name of a program.
        let names = [clean.to_owned(), placeholder::escape(clean)];
        let paths = names.iter().flat_map(|name| endings.iter().map(move |e| format!("{{app}}/{name}{e}")));
        if let Some(path) = paths.into_iter().find(|p| exists(p)) {
            return Some(path);
        }
        if m.entries.is_empty() {
            return None; // There is already a message about the missing files.
        }
        let mut programs: Vec<String> = programs(m).iter().map(|p| short(p)).collect();
        programs.dedup();
        let d = Diagnostic::error(field, say!("\"{}\" is not among the files for {}", wanted, os.label()));
        let simple = |p: &str| p.replace([' ', '_'], "-");
        let simple_names: Vec<String> = programs.iter().map(|p| simple(p)).collect();
        let best = similar(&simple(&short(clean)), simple_names.iter().map(String::as_str))
            .and_then(|best| programs.iter().zip(&simple_names).find(|(_, s)| *s == best))
            .map(|(program, _)| program.clone());
        let each = |name: &str| say!("write one name for each system: { {} = \"{}\" }", os.key(), name);
        self.messages.push(match best {
            Some(best) if matches!(name, PerSystem::Same(_)) => d
                .help(say!("did you mean \"{}\"?", best))
                .notation(each(&best))
                .fix(say!("Use \"{}\"", best), quoted(&best)),
            Some(best) => d.help(say!("did you mean \"{}\"?", best)),
            None if programs.is_empty() => d.help(say!("none of the files is a program")),
            None => {
                programs.truncate(6);
                d.help(say!("programs found: {}. Each system can have its own name", programs.join(", ")))
                    .notation(each(&programs[0]))
            }
        });
        None
    }

    fn install(&mut self, m: &mut Manifest) {
        let install = &self.loaded.project.install;
        m.install.scopes = match install.scope {
            project::Scope::User => vec![Scope::User],
            project::Scope::Machine => vec![Scope::Machine],
            project::Scope::Ask => vec![Scope::User, Scope::Machine],
        };
        m.install.ask_folder = install.ask_folder;
        m.install.allow_downgrade = install.allow_downgrade;
        let folder = match install.folder.as_ref().and_then(|f| f.get(self.target.os)) {
            Some(folder) => self.path(folder, "install.folder"),
            None => {
                let name = &self.loaded.project.app.name;
                match self.target.os {
                    // Application bundles sit directly next to each other.
                    Os::Macos if m.app.main.as_ref().is_some_and(|p| p.ends_with(".app")) => {
                        "{programs}".into()
                    }
                    Os::Linux | Os::Freebsd => format!("{{programs}}/{}", short_name(name, &self.id)),
                    _ => format!("{{programs}}/{}", placeholder::escape(&some(folder_name(name), "App"))),
                }
            }
        };
        if folder.contains("{app}") {
            self.messages.push(
                Diagnostic::error("install.folder", say!("the installation folder cannot be inside itself"))
                    .help(say!("start with {programs}, for example \"{programs}/My program\"")),
            );
        }
        m.install.user_folder = folder.clone();
        m.install.machine_folder = folder;
    }

    fn shortcuts(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        let main = &project.shortcuts;
        if let Some(target) = m.app.main.clone() {
            let name = Text::from(m.app.name.as_str());
            for (place, offer) in
                [(Place::Menu, main.menu), (Place::Desktop, main.desktop), (Place::Autostart, main.autostart)]
            {
                self.shortcut(m, place, offer, name.clone(), &target, &[], &When::default());
            }
        } else if project.app.main.is_none() && *main != project::Shortcuts::default() {
            self.messages.push(
                Diagnostic::warning("shortcuts", say!("shortcuts need a program to open"))
                    .help(say!("choose the main program of the app"))
                    .notation(say!("add main = \"…\" to [app]")),
            );
        } else if project.app.main.is_none() && main.extra.is_empty() {
            let programs = programs(m);
            if let Some(first) = programs.first().map(|p| short(p)) {
                let hint =
                    Diagnostic::hint("app.main", say!("the project does not say which program people start"))
                        .help(say!("the main program gets an entry in the start menu"))
                        .notation(say!("add main = \"…\" to [app]"));
                // With several programs, only the author knows which one it is.
                let fix = (say!("Use \"{}\"", first), quoted(&first));
                self.messages.push(if programs.len() == 1 { hint.fix(fix.0, fix.1) } else { hint });
            }
        }
        for (i, s) in main.extra.iter().enumerate() {
            let field = format!("shortcuts.extra[{i}]");
            let when = project::when(&s.only, &s.component, &s.option);
            self.condition(&when, &field);
            if !when.only.is_empty() && !when.only.iter().any(|p| p.applies_to(self.target)) {
                continue;
            }
            let Some(target) = self.program(m, &s.target, &format!("{field}.target")) else { continue };
            for (place, offer) in
                [(Place::Menu, s.menu), (Place::Desktop, s.desktop), (Place::Autostart, s.autostart)]
            {
                self.shortcut(m, place, offer, s.name.clone(), &target, &s.args, &self.narrow(&when));
            }
        }
    }

    /// Whether a text contains the answer to a question for a password.
    fn mentions_password(&self, text: &str) -> bool {
        let secret = |name: &String| {
            let mut fields = self.loaded.project.pages.iter().flat_map(|p| &p.fields);
            let id = name.strip_prefix("answer:");
            fields.any(|f| Some(f.id.as_str()) == id && f.kind == manifest::Kind::Password)
        };
        placeholder::names(text).is_ok_and(|names| names.iter().any(secret))
    }

    /// Some places can be read by everybody on the computer, for as long as the program is installed.
    fn refuse_passwords<'a>(&mut self, field: &str, texts: impl IntoIterator<Item = &'a String>) {
        if texts.into_iter().any(|t| self.mentions_password(t)) {
            self.messages.push(
                Diagnostic::error(field, say!("others on the computer could read this password"))
                    .help(say!("the program could read it from a file in which placeholders are filled in"))
                    .notation(say!("use a section [[files]] with fill = true")),
            );
        }
    }

    /// Installed programs look for new versions themselves.
    fn updates(&mut self, m: &mut Manifest) {
        let publish = &self.loaded.project.publish;
        let feed = crate::publish::feed(self.loaded).filter(|_| publish.updates != Updating::Off);
        // What is missing is reported once for all systems.
        let (Some(feed), Some(key)) = (feed, publish.key.clone()) else { return };
        m.updates = Some(Updates { feed, key });
        if publish.updates == Updating::Daily {
            let id = "update-check";
            let label = lang::everywhere(Msg::NewsOption, &m.languages, &m.texts);
            m.options.push(manifest::Choice { id: id.into(), label, selected: true });
            m.shortcuts.push(Shortcut {
                place: Place::Autostart,
                name: Text::from(format!("{} Updates", m.app.name).as_str()),
                target: format!("{{{}}}", placeholder::UPDATER),
                args: vec!["--offer-update".into()],
                when: When { option: Some(id.into()), ..Default::default() },
            });
        }
    }

    /// Whether a placeholder becomes a path on the computer.
    fn is_place(&self, name: &str) -> bool {
        let updates = self.loaded.project.publish.updates != Updating::Off;
        placeholder::FOLDERS.iter().any(|(n, _)| *n == name) || (name == placeholder::UPDATER && updates)
    }

    #[allow(clippy::too_many_arguments)]
    fn shortcut(
        &mut self,
        m: &mut Manifest,
        place: Place,
        offer: Offer,
        name: Text,
        target: &str,
        args: &[String],
        when: &When,
    ) {
        // macOS lists everything in the applications folder by itself.
        if offer == Offer::Fixed(false) || (self.target.os == Os::Macos && place == Place::Menu) {
            return;
        }
        let mut when = when.clone();
        if let Offer::Asked(asked) = offer {
            let (id, label) = match place {
                Place::Menu => ("shortcut-menu", Msg::OptionMenu),
                Place::Desktop => ("shortcut-desktop", Msg::OptionDesktop),
                Place::Autostart => ("shortcut-autostart", Msg::OptionAutostart),
            };
            if when.option.is_none() {
                when.option = Some(id.into());
                let selected = asked == Asked::Suggested;
                match m.options.iter_mut().find(|o| o.id == id) {
                    Some(option) => option.selected |= selected,
                    None => m.options.push(manifest::Choice {
                        id: id.into(),
                        label: lang::everywhere(label, &m.languages, &m.texts),
                        selected,
                    }),
                }
            }
        }
        m.shortcuts.push(Shortcut { place, name, target: target.into(), args: args.to_vec(), when });
    }

    /// File types, links, environment, registry, services and commands.
    fn integration(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        let main = m.app.main.clone();
        for (i, t) in project.file_types.iter().enumerate() {
            let field = format!("file_types[{i}]");
            let Some(when) = self.applies(&field, &t.only, &t.component, &t.option) else { continue };
            let extension = t.extension.trim_start_matches('.').to_lowercase();
            if extension.is_empty()
                || !extension.chars().all(|c| c.is_ascii_alphanumeric() || "_+-".contains(c))
            {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.extension"),
                        say!("\"{}\" is not a file ending", t.extension),
                    )
                    .help(say!("write only the part behind the last dot, for example \"note\"")),
                );
            }
            let mime = t.mime.clone().unwrap_or_else(|| {
                format!("application/x-{}-{extension}", some(slug(&project.app.name), "file"))
            });
            let Some(target) = self.opener(m, &t.open_with, &main, &when, &field) else { continue };
            m.file_types.push(manifest::FileType { extension, name: t.name.clone(), mime, target, when });
        }
        for (i, l) in project.links.iter().enumerate() {
            let field = format!("links[{i}]");
            let Some(when) = self.applies(&field, &l.only, &l.component, &l.option) else { continue };
            let scheme = l.scheme.trim_end_matches("://").trim_end_matches(':').to_lowercase();
            let valid = scheme.starts_with(|c: char| c.is_ascii_lowercase())
                && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c));
            if !valid {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.scheme"),
                        say!("\"{}\" cannot be used for links", l.scheme),
                    )
                    .help(say!("use letters, digits and hyphens, for example \"acme-notes\"")),
                );
            } else if ["http", "https", "file", "mailto", "ftp", "tel", "javascript", "data"]
                .contains(&scheme.as_str())
            {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.scheme"),
                        say!("\"{}\" belongs to other programs", scheme),
                    )
                    .help(say!("choose a name of your own, for example \"acme-notes\"")),
                );
            }
            let Some(target) = self.opener(m, &l.open_with, &main, &when, &field) else { continue };
            m.url_schemes.push(manifest::UrlScheme { scheme, target, when });
        }
        for (i, command) in project.environment.commands.iter().enumerate() {
            let field = format!("environment.commands[{i}]");
            let Some(target) = self.program(m, command, &field) else { continue };
            let name = placeholder::readable(target.rsplit('/').next().unwrap_or(&target));
            let endings = [".exe", ".bat", ".cmd"];
            let name = endings.iter().fold(name.as_str(), |n, e| n.strip_suffix(e).unwrap_or(n));
            m.terminal.push(manifest::Terminal {
                name: name.to_owned(),
                target: target.clone(),
                when: When::default(),
            });
        }
        for (name, value) in &project.environment.variables {
            let field = format!("environment.variables.{name}");
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                self.messages.push(
                    Diagnostic::error(&field, say!("\"{}\" cannot be the name of a variable", name))
                        .help(say!("use letters, digits and underscores, for example ACME_HOME")),
                );
            }
            if name.eq_ignore_ascii_case("PATH") {
                self.messages.push(
                    Diagnostic::error(&field, say!("PATH must not be replaced"))
                        .help(say!("add your programs to the terminal commands instead"))
                        .notation(say!("list them in environment.commands")),
                );
            }
            self.refuse_passwords(&field, [value]);
            let value = self.fill(value, &field);
            m.variables.push(manifest::Variable { name: name.clone(), value, when: When::default() });
        }
        if self.target.os == Os::Windows {
            for (i, r) in project.registry.iter().enumerate() {
                let field = format!("registry[{i}]");
                let when = project::when(&project::Systems::default(), &r.component, &r.option);
                self.condition(&when, &field);
                let key = r.key.replace('/', "\\").trim_matches('\\').to_owned();
                let root = key.split('\\').next().unwrap_or_default();
                if root.to_uppercase().starts_with("HK") && !["HKCU", "HKLM"].contains(&root) {
                    self.messages.push(
                        Diagnostic::error(format!("{field}.key"), say!("\"{}\" is not possible here", root))
                            .help(say!("start with HKCU\\, HKLM\\ or directly with Software\\")),
                    );
                }
                if root == "HKLM" && project.install.scope != project::Scope::Machine {
                    self.messages.push(
                        Diagnostic::error(format!("{field}.key"), say!("HKLM needs administrator rights"))
                            .help(say!(
                                "leave the beginning out, so that the key fits whoever the program is installed for, or install for everyone"
                            ))
                            .notation(say!("set scope = \"machine\" in the section [install]")),
                    );
                }
                // Only what belongs to one person is hidden from the others.
                if root != "HKCU" && project.install.scope != project::Scope::User {
                    let texts: Vec<&String> = match &r.value {
                        RegistryData::Text(text) => vec![text],
                        RegistryData::List(list) => list.iter().collect(),
                        RegistryData::Number(_) => Vec::new(),
                    };
                    self.refuse_passwords(&format!("{field}.value"), texts);
                }
                let data = match &r.value {
                    RegistryData::Text(t) => RegistryData::Text(self.fill(t, &format!("{field}.value"))),
                    RegistryData::List(l) => RegistryData::List(
                        l.iter().map(|t| self.fill(t, &format!("{field}.value"))).collect(),
                    ),
                    RegistryData::Number(n) => RegistryData::Number(*n),
                };
                m.registry.push(manifest::RegistryValue { key, name: r.name.clone(), data, when });
            }
        }
        for (i, s) in project.services.iter().enumerate() {
            let field = format!("services[{i}]");
            let Some(when) = self.applies(&field, &s.only, &s.component, &s.option) else { continue };
            if s.name.is_empty() || !s.name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.name"),
                        say!("\"{}\" cannot be the name of a service", s.name),
                    )
                    .help(say!("use letters, digits and hyphens, for example \"acme-sync\"")),
                );
            }
            // Packages for package managers are always installed for everyone.
            let formats = &project.build.formats;
            let installer = formats.is_empty() || formats.contains(&project::Format::Installer);
            let strict = match self.target.os {
                Os::Windows => true,
                Os::Freebsd => installer,
                Os::Macos | Os::Linux => false,
            };
            if strict && project.install.scope != project::Scope::Machine {
                let system = self.target.os.label();
                self.messages.push(
                    Diagnostic::error(
                        &field,
                        say!("{} allows background services only with administrator rights", system),
                    )
                    .help(say!("install the program for everyone"))
                    .notation(say!("set scope = \"machine\" in the section [install]")),
                );
            }
            self.refuse_passwords(&format!("{field}.args"), &s.args);
            let Some(target) = self.program(m, &s.program, &format!("{field}.program")) else { continue };
            m.services.push(manifest::Service {
                name: s.name.clone(),
                label: some(s.label.clone(), &s.name),
                description: s.description.clone(),
                target,
                args: self.fill_all(&s.args, &format!("{field}.args")),
                automatic: s.start == project::Start::Automatic,
                when,
            });
        }
        for (i, c) in project.commands.iter().enumerate() {
            let field = format!("commands[{i}]");
            let Some(when) = self.applies(&field, &c.only, &c.component, &c.option) else { continue };
            let before = c.moment == project::Moment::Before;
            let Some(run) = self.command(m, &c.run, &c.args, &field) else { continue };
            if before && run.program.starts_with("{app}/") {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.moment"),
                        say!("your own programs do not exist before the files are copied"),
                    )
                    .help(say!("run it after the files are copied, or use a program of the system")),
                );
            }
            if c.args.iter().any(|a| self.mentions_password(a)) {
                self.messages.push(
                    Diagnostic::warning(
                        format!("{field}.args"),
                        say!("others on the computer can see this password while the program runs"),
                    )
                    .help(say!("the program could read it from a file in which placeholders are filled in"))
                    .notation(say!("use a section [[files]] with fill = true")),
                );
            }
            if c.undo.iter().flat_map(|u| &u.args).any(|a| self.mentions_password(a)) {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.undo"),
                        say!("a password is not known when uninstalling"),
                    )
                    .help(say!("passwords are never stored, so do without it here")),
                );
            }
            let undo =
                c.undo.as_ref().and_then(|u| self.command(m, &u.run, &u.args, &format!("{field}.undo")));
            let on = match c.on {
                project::Occasion::Both => manifest::Occasion::Both,
                project::Occasion::Install => manifest::Occasion::Install,
                project::Occasion::Upgrade => manifest::Occasion::Upgrade,
            };
            m.commands.push(manifest::Command { run, on, before, optional: c.optional, undo, when });
        }
    }

    /// The condition of an entry, or nothing if it is not meant for this system.
    fn applies(
        &mut self,
        field: &str,
        only: &project::Systems,
        component: &Option<String>,
        option: &Option<String>,
    ) -> Option<When> {
        let when = project::when(only, component, option);
        self.condition(&when, field);
        let fits = when.only.is_empty() || when.only.iter().any(|p| p.applies_to(self.target));
        fits.then(|| self.narrow(&when))
    }

    /// Writes file types and link schemes into the Info.plist of the application bundle on macOS.
    fn macos_metadata(&mut self, m: &Manifest, groups: &mut [Vec<(usize, Source)>]) {
        if m.file_types.is_empty() && m.url_schemes.is_empty() {
            return;
        }
        let mut bundles: BTreeMap<String, (Vec<manifest::FileType>, Vec<manifest::UrlScheme>)> =
            BTreeMap::new();
        for file_type in &m.file_types {
            if let Some(bundle) = application_bundle(&file_type.target) {
                bundles.entry(bundle).or_default().0.push(file_type.clone());
            }
        }
        for scheme in &m.url_schemes {
            if let Some(bundle) = application_bundle(&scheme.target) {
                bundles.entry(bundle).or_default().1.push(scheme.clone());
            }
        }
        for (bundle, (types, schemes)) in bundles {
            let field = if types.is_empty() { "links" } else { "file_types" };
            let bundle = bundle.to_ascii_lowercase();
            let signature = format!("{bundle}/contents/_codesignature");
            let signed = m.entries.iter().any(|e| e.path.to_ascii_lowercase().starts_with(&signature));
            let wanted = format!("{bundle}/contents/info.plist");
            let mut problem = Some(
                Diagnostic::warning(field, say!("the application bundle has no Contents/Info.plist"))
                    .help(say!("build the application as a complete .app bundle")),
            );
            let sources = groups.iter_mut().flatten().map(|(_, source)| source);
            for source in sources.filter(|s| s.name.to_ascii_lowercase() == wanted) {
                let original = match &source.content {
                    Content::File(path) => std::fs::read(path).map_err(anyhow::Error::from),
                    Content::Bytes(bytes) => Ok(bytes.clone()),
                };
                let added = original.and_then(|o| crate::macos::add_metadata(&o, &m.app, &types, &schemes));
                problem = match added {
                    // The author has already taken care of everything.
                    Ok(None) => None,
                    Ok(Some(_)) if signed => Some(
                        Diagnostic::warning(
                            field,
                            say!("the application bundle is signed, so its Info.plist was not changed"),
                        )
                        .help(say!("add the file types and links to the application before signing it")),
                    ),
                    Ok(Some(changed)) => {
                        source.content = Content::Bytes(changed);
                        None
                    }
                    Err(e) => Some(
                        Diagnostic::warning(
                            field,
                            say!("the Info.plist of the application cannot be changed"),
                        )
                        .help(say!("{}", format!("{e:#}"))),
                    ),
                };
            }
            self.messages.extend(problem);
        }
    }

    /// The program for file types and links.
    fn opener(
        &mut self,
        m: &Manifest,
        own: &Option<PerSystem>,
        main: &Option<String>,
        when: &When,
        field: &str,
    ) -> Option<String> {
        if self.target.os == Os::Macos {
            return self.bundle(m, own, main, when, field);
        }
        if let Some(own) = own {
            return self.program(m, own, &format!("{field}.open_with"));
        }
        if main.is_none() && self.loaded.project.app.main.is_none() {
            self.messages.push(
                Diagnostic::error(field, say!("it is not clear which program to open"))
                    .help(say!("choose the main program of the app, or one for this entry"))
                    .notation(say!("add main = \"…\" to [app] or open_with = \"…\" here")),
            );
        }
        main.clone()
    }

    /// On macOS, only applications can open files and links. Many projects have none, but are right for all other
    /// systems, so that is no mistake.
    fn bundle(
        &mut self,
        m: &Manifest,
        own: &Option<PerSystem>,
        main: &Option<String>,
        when: &When,
        field: &str,
    ) -> Option<String> {
        let count = self.messages.len();
        let program = own.as_ref().map_or_else(|| main.clone(), |own| self.program(m, own, field));
        self.messages.truncate(count);
        let Some((program, bundle)) = program.and_then(|p| application_bundle(&p).map(|bundle| (p, bundle)))
        else {
            self.messages.push(
                Diagnostic::hint(field, say!("on macOS this needs an application bundle"))
                    .help(say!("set the main program or open_with to the .app bundle"))
                    .notation(say!("add only = [\"windows\", \"linux\"] if they are not meant for macOS")),
            );
            return None;
        };
        // Everybody gets the same application, unless all of it depends on the same choice.
        let info = format!("{bundle}/Contents/Info.plist");
        let application = m.entries.iter().find(|e| e.path.eq_ignore_ascii_case(&info)).map(|e| &e.when);
        let required = |id: &String| self.loaded.project.components.iter().any(|c| c.required && c.id == *id);
        let by_choice = application.is_some_and(|its| {
            let component = when.component.as_ref().filter(|id| !required(id));
            component.is_some() && component != its.component.as_ref()
                || when.option.is_some() && when.option != its.option
        });
        if by_choice {
            self.messages.push(
                Diagnostic::hint(field, say!("on macOS this cannot depend on a choice"))
                    .help(say!("the application is the same for everybody, and so is what it opens"))
                    .notation(say!("leave out component and option, or add only = [\"windows\", \"linux\"]")),
            );
            return None;
        }
        Some(program)
    }

    /// A program of the project or, if there is none of that name, one of the system.
    fn command(
        &mut self,
        m: &Manifest,
        run: &PerSystem,
        args: &[String],
        field: &str,
    ) -> Option<manifest::Run> {
        let name = run.get(self.target.os)?.to_owned();
        let count = self.messages.len();
        let program = match self.program(m, run, &format!("{field}.run")) {
            Some(program) => program,
            None => {
                self.messages.truncate(count);
                if name.contains('{') { self.path(&name, &format!("{field}.run")) } else { name }
            }
        };
        Some(manifest::Run { program, args: self.fill_all(args, &format!("{field}.args")) })
    }

    fn fill_all(&mut self, list: &[String], field: &str) -> Vec<String> {
        list.iter().map(|t| self.fill(t, field)).collect()
    }

    /// Fills in what is known while building and checks the rest.
    fn fill(&mut self, text: &str, field: &str) -> String {
        let folder = |name: &str| self.is_place(name);
        let app = &self.loaded.project.app;
        let filled = placeholder::refine(text, |name| match name {
            "name" => Some(placeholder::escape(&app.name)),
            "id" => Some(self.id.clone()),
            "publisher" => Some(placeholder::escape(&app.publisher)),
            n if folder(n) || self.is_answer(n) => Some(format!("{{{n}}}")),
            n @ placeholder::DELETE_SETTINGS if field.ends_with(".undo.args") => Some(format!("{{{n}}}")),
            n => files::build_value(n, self.target, &self.version).map(|v| placeholder::escape(&v)),
        });
        filled.unwrap_or_else(|e| {
            if let Some(d) = self.unknown_answer(text, field) {
                self.messages.push(d);
                return String::new();
            }
            let names: Vec<String> = placeholder::FOLDERS.iter().map(|(n, _)| format!("{{{n}}}")).collect();
            self.messages.push(Diagnostic::error(field, mistake(&e)).help(say!(
                "possible are {} and {name}, {version}, {id}; write {{ for a brace",
                names.join(", ")
            )));
            String::new()
        })
    }

    /// Whether a placeholder such as `answer:port` belongs to a question of the project.
    fn is_answer(&self, name: &str) -> bool {
        name.strip_prefix("answer:").is_some_and(|id| self.answers().any(|known| known == id))
    }

    fn answers(&self) -> impl Iterator<Item = &str> {
        self.loaded.project.pages.iter().flat_map(|p| &p.fields).map(|f| f.id.as_str())
    }

    /// Explains a placeholder for an answer that does not exist.
    fn unknown_answer(&self, text: &str, field: &str) -> Option<Diagnostic> {
        let names = placeholder::names(text).ok()?;
        let wrong = names.iter().filter_map(|n| n.strip_prefix("answer:"));
        let wrong = wrong.into_iter().find(|id| !self.answers().any(|known| known == *id))?;
        let d = Diagnostic::error(field, say!("there is no question with the short name \"{}\"", wrong));
        Some(match similar(wrong, self.answers()) {
            Some(best) => d.help(say!("did you mean \"{}\"?", best)),
            None => d
                .help(say!("add a page with this question"))
                .notation(say!("pages are written as [[pages]], questions as [[pages.fields]]")),
        })
    }

    /// Checks a file whose placeholders are filled in while installing.
    fn template(&mut self, file: &Path, field: &str) {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let small = file.metadata().is_ok_and(|m| m.len() < 4 << 20);
        let text = Some(()).filter(|()| small).and_then(|()| std::fs::read_to_string(file).ok());
        let Some(text) = text else {
            self.messages.push(
                Diagnostic::error(format!("{field}.fill"), say!("\"{}\" is not a small text file", name))
                    .help(say!("placeholders can only be replaced in texts")),
            );
            return;
        };
        for piece in text.split("{answer:").skip(1) {
            let id = piece.split('}').next().unwrap_or_default();
            if let Some(d) = self.unknown_answer(&format!("{{answer:{id}}}"), &format!("{field}.fill")) {
                self.messages.push(d);
            }
        }
    }

    /// Components without any files for this system would only confuse people.
    fn unused_parts(&mut self, m: &mut Manifest) {
        let whens = || {
            let entries = m.entries.iter().map(|e| &e.when).chain(m.shortcuts.iter().map(|s| &s.when));
            let types = m.file_types.iter().map(|t| &t.when).chain(m.url_schemes.iter().map(|s| &s.when));
            let registry = m.registry.iter().map(|r| &r.when).chain(m.services.iter().map(|s| &s.when));
            let needs =
                m.forms.iter().map(|f| &f.when).chain(m.requirements.software.iter().map(|s| &s.when));
            entries.chain(types).chain(registry).chain(needs).chain(m.commands.iter().map(|c| &c.when))
        };
        let components: BTreeSet<String> = whens().filter_map(|w| w.component.clone()).collect();
        let options: BTreeSet<String> = whens().filter_map(|w| w.option.clone()).collect();
        // Entries may be wrong or meant for another system; they still name the component.
        let p = &self.loaded.project;
        let mut named: Vec<&Option<String>> = p.files.iter().map(|e| &e.component).collect();
        named.extend(p.shortcuts.extra.iter().map(|e| &e.component));
        named.extend(p.file_types.iter().map(|e| &e.component));
        named.extend(p.links.iter().map(|e| &e.component));
        named.extend(p.registry.iter().map(|e| &e.component));
        named.extend(p.services.iter().map(|e| &e.component));
        named.extend(p.commands.iter().map(|e| &e.component));
        named.extend(p.software.iter().map(|e| &e.component));
        named.extend(p.pages.iter().map(|e| &e.component));
        let named: BTreeSet<&String> = named.into_iter().flatten().collect();
        for (i, c) in p.components.iter().enumerate() {
            if !named.contains(&c.id) && !c.id.is_empty() {
                self.messages.push(
                    Diagnostic::warning(
                        format!("components[{i}]"),
                        say!("the component \"{}\" is not used anywhere", c.id),
                    )
                    .help(say!("choose it at the files, shortcuts, commands or other entries it belongs to"))
                    .notation(say!("add component = \"{}\" to an entry", c.id)),
                );
            }
        }
        m.components.retain(|c| components.contains(&c.id));
        m.options.retain(|o| options.contains(&o.id));
    }
}

/// Licence files usually break their lines after 70 or 80 letters. In a window that looks ragged, so lines
/// that obviously belong together are joined.
fn reflow(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut joinable = false;
    for line in text.lines().map(str::trim_end) {
        let continues = joinable && line.starts_with(|c: char| c.is_alphanumeric() || "\"'(„“".contains(c));
        // "2. Conditions" and "a) …" start something new.
        let numbered = line.split([' ', '\t']).next().is_some_and(|w| w.len() < 5 && w.ends_with(['.', ')']));
        match out.last_mut() {
            Some(last) if continues && !numbered => {
                last.push(' ');
                last.push_str(line);
            }
            _ => out.push(line.to_owned()),
        }
        joinable = line.chars().count() >= 55;
    }
    out.join("\n").trim_end().to_owned()
}

/// Names of all programs among the files, relative to the installation folder.
pub fn programs(m: &Manifest) -> Vec<String> {
    let os = m.platform.map_or(Os::current(), |p| p.os);
    let mut programs: Vec<String> = m
        .entries
        .iter()
        .filter_map(|e| {
            let path = placeholder::inside_app(&e.path)?;
            match os {
                Os::Windows => {
                    let ending = path.rsplit('.').next().unwrap_or_default().to_lowercase();
                    ["exe", "bat", "cmd"].contains(&ending.as_str()).then_some(path)
                }
                Os::Macos if path.contains(".app/") => {
                    path.split_once(".app/").map(|(bundle, _)| format!("{bundle}.app"))
                }
                _ => e.executable.then_some(path),
            }
        })
        .collect();
    programs.dedup();
    programs
}

/// The `.app` folder that an entry belongs to, if it is inside an application bundle.
fn application_bundle(target: &str) -> Option<String> {
    let lower = target.to_ascii_lowercase();
    if lower.ends_with(".app") {
        return Some(target.to_owned());
    }
    let end = lower.find(".app/")? + 4;
    Some(target[..end].to_owned())
}

/// The name of a program without its ending, which is found automatically.
fn short(program: &str) -> String {
    let endings = [".exe", ".bat", ".cmd", ".app"];
    endings.iter().find_map(|e| program.strip_suffix(e)).unwrap_or(program).to_owned()
}

fn some(text: String, otherwise: &str) -> String {
    if text.is_empty() { otherwise.into() } else { text }
}

/// A short name for files and folders. Names in other alphabets have none, but every project has an ID.
pub fn short_name(name: &str, id: &str) -> String {
    [slug(name), slug(id)].into_iter().find(|short| !short.is_empty()).unwrap_or_else(|| "app".into())
}

/// The ID for a new project. A name in another alphabet becomes a number, which stays the same for the same name.
pub fn suggested_id(publisher: &str, name: &str) -> String {
    let short = match slug(name) {
        short if short.is_empty() && !name.trim().is_empty() => {
            format!("app-{}", &hex(&Sha256::digest(name.trim()))[..8])
        }
        short => short,
    };
    match slug(publisher) {
        publisher if publisher.is_empty() || publisher == short || short.is_empty() => short,
        publisher => format!("{publisher}.{short}"),
    }
}

/// Lower-case letters, digits and hyphens: `Ä & B Notes` becomes `ae-b-notes`.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        match c {
            'a'..='z' | '0'..='9' => out.push(c),
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            'à' | 'á' | 'â' | 'ã' | 'å' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ø' => out.push('o'),
            'ù' | 'ú' | 'û' => out.push('u'),
            'ñ' => out.push('n'),
            'ç' => out.push('c'),
            _ if !out.is_empty() && !out.ends_with('-') => out.push('-'),
            _ => {}
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// A name that is allowed as folder on every system.
fn folder_name(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c)).collect();
    clean.trim().trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Creates files and a project in a temporary folder and checks it.
    fn run(files: &[&str], toml: &str, target: &str) -> (Option<Compiled>, Vec<Diagnostic>) {
        let dir = tempfile::tempdir().unwrap();
        for f in files {
            let path = dir.path().join(f);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("#!{f}")).unwrap();
        }
        let loaded = Loaded::from_text(&dir.path().join("installwerk.toml"), toml.into())
            .unwrap_or_else(|p| panic!("{}", p.diagnostic));
        compile(&loaded, target.parse().unwrap())
    }

    const APP: &str =
        "[app]\nid = \"acme.notes\"\nname = \"Acme Notes\"\nversion = \"1.0\"\npublisher = \"Acme\"\n";

    fn errors(files: &[&str], toml: &str, target: &str) -> String {
        let (compiled, messages) = run(files, toml, target);
        assert!(compiled.is_none(), "should have failed");
        messages
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| {
                let help =
                    d.help.iter().chain(&d.notation).map(ToString::to_string).collect::<Vec<_>>().join("; ");
                format!("{}: {} | {help}\n", d.field, d.message)
            })
            .collect()
    }

    #[test]
    fn a_short_project_becomes_a_complete_installer() {
        let toml = format!("{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n");
        let (compiled, messages) = run(&["dist/notes", "dist/lib/a.so"], &toml, "linux-x64");
        assert_eq!(messages, []);
        let m = compiled.unwrap().manifest;
        assert_eq!(m.app.main.as_deref(), Some("{app}/notes"));
        assert_eq!(m.install.user_folder, "{programs}/acme-notes");
        assert_eq!(m.entries.len(), 2);
        let places: Vec<_> = m.shortcuts.iter().map(|s| (s.place, s.when.option.as_deref())).collect();
        assert_eq!(places, [(Place::Menu, None), (Place::Desktop, Some("shortcut-desktop"))]);
        assert_eq!(m.options.len(), 1);
        assert_eq!(m.options[0].label.get("de"), "Symbol auf dem Desktop anlegen");
    }

    #[test]
    fn programs_are_found_by_their_short_name() {
        let toml = format!("{APP}main = \"notes\"\n[[files]]\nfrom = \"dist/{{os}}\"\n");
        let files =
            ["dist/windows/Notes.exe", "dist/macos/Notes.app/Contents/MacOS/Notes", "dist/linux/notes"];
        for (target, main, folder) in [
            ("windows-x64", "{app}/notes.exe", "{programs}/Acme Notes"),
            ("macos", "{app}/notes.app", "{programs}"),
            ("linux-arm64", "{app}/notes", "{programs}/acme-notes"),
        ] {
            let (compiled, messages) = run(&files, &toml, target);
            let m = compiled.unwrap_or_else(|| panic!("{target}: {messages:?}")).manifest;
            assert_eq!(m.app.main.as_deref(), Some(main));
            assert_eq!(m.install.user_folder, folder);
        }
    }

    #[test]
    fn a_later_section_overrides_an_earlier_one() {
        let toml =
            format!("{APP}[[files]]\nfrom = \"dist\"\n[[files]]\nfrom = \"dist/app.ini\"\nkeep = true\n");
        let m = run(&["dist/app.ini", "dist/x"], &toml, "linux").0.unwrap().manifest;
        let keep: Vec<_> = m.entries.iter().map(|e| (e.path.as_str(), e.keep)).collect();
        assert_eq!(keep, [("{app}/app.ini", true), ("{app}/x", false)]);
    }

    #[test]
    fn components_without_files_for_a_system_disappear() {
        let toml = format!(
            "{APP}[[files]]\nfrom = \"dist/x\"\n[[files]]\nfrom = \"dist/driver\"\nonly = \"windows\"\ncomponent = \"driver\"\n\
             [[components]]\nid = \"driver\"\nname = \"Driver\"\n"
        );
        let files = ["dist/x", "dist/driver"];
        let get = |target| run(&files, &toml, target).0.unwrap();
        assert_eq!(get("windows").manifest.components.len(), 1);
        assert_eq!(get("windows").groups.len(), 2);
        assert_eq!(get("linux").manifest.components.len(), 0);
        assert_eq!(get("linux").groups.len(), 1);
    }

    #[test]
    fn mistakes_name_the_remedy() {
        let files = ["dist/acme-notes", "dist/b.txt"];
        for (toml, expected) in [
            (
                format!("{APP}main = \"acme-note\"\n[[files]]\nfrom = \"dist\"\n"),
                "did you mean \"acme-notes\"?",
            ),
            (format!("{APP}main = \"editor\"\n[[files]]\nfrom = \"dist\"\n"), "programs found: acme-notes"),
            (APP.to_string(), "write a section [[files]]"),
            (format!("{APP}[[files]]\nfrom = \"dist\"\nto = \"bin\"\n"), "write \"{app}/bin\""),
            (format!("{APP}[[files]]\nfrom = \"dist\"\nto = \"{{ap}}/bin\"\n"), "did you mean {app}?"),
            (format!("{APP}[[files]]\nfrom = \"dist\"\nto = \"{{app}}/../x\"\n"), "must not contain \"..\""),
            (format!("{APP}[[files]]\nfrom = \"dist\"\ncomponent = \"docs\"\n"), "id = \"docs\""),
            (
                format!("{APP}icon = \"dist/b.txt\"\n[[files]]\nfrom = \"dist\"\n"),
                "neither a PNG nor an ICO image",
            ),
            (
                format!("{APP}website = \"acme.example\"\n[[files]]\nfrom = \"dist\"\n"),
                "starts with https://",
            ),
            (format!("{APP}[[files]]\nfrom = \"dist\"\n[design]\naccent = \"blue\"\n"), "#2f6fed"),
            (format!("{APP}[[files]]\nfrom = \"dist\"\n[design]\nlanguages = [\"xx\"]\n"), "available: en"),
            (
                format!("{APP}[[files]]\nfrom = \"dist\"\n[texts.en]\nnxt = \"Go\"\n"),
                "did you mean \"next\"?",
            ),
            (
                format!("{APP}[[files]]\nfrom = \"dist\"\n[install]\nfolder = \"{{app}}/x\"\n"),
                "start with {programs}",
            ),
        ] {
            let found = errors(&files, &toml, "linux");
            assert!(found.contains(expected), "expected {expected:?} in {found}");
        }
    }

    /// Such a file can only be created on other systems.
    #[cfg(unix)]
    #[test]
    fn names_that_windows_does_not_know_are_reported() {
        let toml = format!("{APP}[[files]]\nfrom = \"dist\"\n");
        let names = errors(&["dist/a:b.txt", "dist/COM2.txt", "dist/lpt9.log"], &toml, "windows");
        for part in ["a:b.txt", "COM2.txt", "lpt9.log"] {
            assert!(names.contains(&format!("Windows does not allow the name \"{part}\"")), "{names}");
        }
        assert!(run(&["dist/com10.txt"], &toml, "windows").0.is_some(), "only COM1 to COM9 are reserved");
    }

    #[test]
    fn components_may_gate_entries_without_files() {
        let toml = format!(
            "{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n[[components]]\nid = \"service\"\nname = \"Service\"\n\
             [[services]]\nname = \"sync\"\nprogram = \"notes\"\ncomponent = \"service\"\n"
        );
        let (compiled, messages) = run(&["dist/notes"], &toml, "linux");
        let compiled = compiled.unwrap_or_else(|| panic!("{messages:?}"));
        assert!(messages.iter().all(|m| m.severity != Severity::Warning), "{messages:?}");
        assert!(compiled.manifest.components.iter().any(|c| c.id == "service"));
        // Some entries are only meant for other systems.
        for entry in [
            "[[registry]]\nkey = \"Software\\\\Acme\"\nvalue = 1\n",
            "[[links]]\nscheme = \"acme\"\nonly = \"windows\"\n",
        ] {
            let toml = format!(
                "{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n[[components]]\nid = \"extra\"\nname = \"Extra\"\n\
                 {entry}component = \"extra\"\n"
            );
            assert_eq!(run(&["dist/notes"], &toml, "linux").1, [], "{toml}");
        }
        let unused = format!(
            "{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n[[components]]\nid = \"unused\"\nname = \"Unused\"\n"
        );
        let messages = run(&["dist/notes"], &unused, "linux").1;
        assert!(
            messages.iter().any(|m| m.message.to_string().contains("is not used anywhere")),
            "{messages:?}"
        );
    }

    #[test]
    fn a_forgotten_main_program_is_mentioned() {
        let project = format!("{APP}[[files]]\nfrom = \"dist\"\n");
        let hint = |files: &[&str], target: &str| {
            let messages = run(files, &project, target).1;
            messages.into_iter().find(|m| m.field == "app.main").map(|m| m.fix.map(|f| f.value))
        };
        assert_eq!(hint(&["dist/notes.exe", "dist/a.dll"], "windows"), Some(Some("\"notes\"".into())));
        assert_eq!(
            hint(&["dist/notes.exe", "dist/b.exe"], "windows"),
            Some(None),
            "nobody can know which one"
        );
        assert_eq!(hint(&["dist/font.ttf"], "windows"), None, "there is nothing to start");
    }

    #[test]
    fn integration_is_complete_and_checked() {
        let files = ["dist/notes.exe", "dist/notes"];
        let base = format!("{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n");
        let good = format!(
            "{base}[[file_types]]\nextension = \".Note\"\nname = \"Acme note\"\n[[links]]\nscheme = \"acme://\"\n\
             [environment]\ncommands = [\"notes\"]\nvariables = {{ ACME = \"{{app}}/{{version}}\" }}\n\
             [[registry]]\nkey = \"Software/Acme\"\nname = \"Number\"\nvalue = 7\n\
             [[commands]]\nrun = \"notes\"\nargs = [\"--init\"]\nundo = {{ run = \"cleanup-tool\" }}\n"
        );
        for (target, program) in [("windows", "{app}/notes.exe"), ("linux", "{app}/notes")] {
            let (compiled, messages) = run(&files, &good, target);
            let m = compiled.unwrap_or_else(|| panic!("{messages:?}")).manifest;
            assert_eq!(
                (m.file_types[0].extension.as_str(), m.file_types[0].target.as_str()),
                ("note", program)
            );
            assert_eq!(m.file_types[0].mime, "application/x-acme-notes-note");
            assert_eq!(m.url_schemes[0].scheme, "acme");
            assert_eq!(m.terminal[0].name, "notes");
            assert_eq!(m.variables[0].value, "{app}/1.0");
            assert_eq!(m.registry.len(), usize::from(target == "windows"));
            assert_eq!(m.commands[0].run.program, program);
            assert_eq!(m.commands[0].undo.as_ref().unwrap().program, "cleanup-tool");
        }
        for (extra, expected) in [
            ("[[file_types]]\nextension = \"my file\"\nname = \"x\"\n", "not a file ending"),
            (
                "[[file_types]]\nextension = \"x\"\nname = \"x\"\nopen_with = \"note\"\n",
                "did you mean \"notes\"?",
            ),
            ("[[links]]\nscheme = \"https\"\n", "belongs to other programs"),
            ("[environment]\nvariables = { Path = \"x\" }\n", "list them in environment.commands"),
            ("[environment]\nvariables = { A = \"{ap}\" }\n", "unknown placeholder {ap}"),
            ("[[registry]]\nkey = \"HKLM\\\\Software\"\nvalue = 1\n", "needs administrator rights"),
            ("[[registry]]\nkey = \"HKCR\\\\x\"\nvalue = 1\n", "\"HKCR\" is not possible here"),
            ("[[services]]\nname = \"sync\"\nprogram = \"notes\"\n", "scope = \"machine\""),
            (
                "[[commands]]\nrun = \"notes\"\nmoment = \"before\"\n",
                "do not exist before the files are copied",
            ),
        ] {
            let found = errors(&files, &format!("{base}{extra}"), "windows");
            assert!(found.contains(expected), "expected {expected:?} in {found}");
        }
        let service = format!("{base}[[services]]\nname = \"sync\"\nprogram = \"notes\"\n");
        assert!(errors(&files, &service, "freebsd").contains("FreeBSD allows background services only"));
        let package = format!("{service}[build]\nformats = [\"pkg\"]\n");
        assert!(run(&files, &package, "freebsd").0.is_some(), "packages are for everyone");
        assert!(run(&files, &service, "linux").0.is_some());
    }

    #[test]
    fn warns_when_files_would_overwrite_each_other() {
        for (name, targets, format, expected) in [
            // The endings already tell these apart: .exe, .zip and .run, or .zip and .tar.gz.
            ("Acme-{version}", "\"windows-x64\", \"macos\", \"linux-x64\"", "installer", false),
            ("Acme-{version}-{arch}", "\"windows-x64\", \"linux-x64\"", "installer", false),
            ("Acme-{version}", "\"windows-x64\", \"linux-x64\"", "portable", false),
            ("Acme-{version}", "\"linux-x64\", \"freebsd-x64\"", "installer", true),
            ("Acme-{version}", "\"windows-x64\", \"macos\"", "portable", true),
            ("Acme-{version}-{os}", "\"windows-x64\", \"windows-arm64\"", "installer", true),
            ("Acme-{version}-{os}-{arch}", "\"windows-x64\", \"windows-arm64\"", "installer", false),
            ("Acme-{version}-{target}", "\"linux-x64\", \"freebsd-x64\"", "installer", false),
            // Package managers expect certain names.
            ("Acme", "\"linux-x64\", \"linux-arm64\"", "deb", false),
        ] {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir(dir.path().join("dist")).unwrap();
            fs::write(dir.path().join("dist/tool"), "x").unwrap();
            let build =
                format!("[build]\ntargets = [{targets}]\nformats = [\"{format}\"]\nname = \"{name}\"\n");
            let toml = format!("{APP}main = \"tool\"\n[[files]]\nfrom = \"dist\"\n{build}");
            let messages =
                check(&Loaded::from_text(&dir.path().join("installwerk.toml"), toml.clone()).unwrap());
            assert!(messages.iter().all(|m| m.severity != Severity::Error), "{messages:?}");
            let found = messages.iter().any(|m| m.message.to_string().contains("same file name"));
            assert_eq!(found, expected, "{toml}\n{messages:?}");
        }
    }

    #[test]
    fn file_types_and_links_never_stop_a_build_for_macos() {
        let bundle = "main = \"Notes.app\"\n";
        for (file, main, open_with, expected) in [
            // The program is only there on other systems, or nobody has named one.
            ("dist/notes", "main = \"notes\"\n", "open_with = \"viewer\"\n", "needs an application bundle"),
            ("dist/notes", "", "", "needs an application bundle"),
            ("dist/Notes.app/Contents/MacOS/Notes", bundle, "", "has no Contents/Info.plist"),
            (
                "dist/Notes.app/Contents/Info.plist",
                bundle,
                "",
                "Info.plist of the application cannot be changed",
            ),
        ] {
            for entry in
                ["[[file_types]]\nextension = \"note\"\nname = \"Note\"\n", "[[links]]\nscheme = \"acme\"\n"]
            {
                let toml = format!("{APP}{main}[[files]]\nfrom = \"dist\"\n{entry}{open_with}");
                let (compiled, messages) = run(&[file], &toml, "macos");
                assert!(compiled.is_some(), "{toml}\n{messages:?}");
                assert!(messages.iter().any(|m| m.message.to_string().contains(expected)), "{messages:?}");
            }
        }
    }

    #[test]
    fn choices_of_people_cannot_change_an_application_for_macos() {
        let option = "[[options]]\nid = \"open\"\nlabel = \"Open notes\"\n";
        let part = |more: &str| format!("[[components]]\nid = \"notes\"\nname = \"Notes\"\n{more}");
        for (more, on_files, on_type, expected) in [
            (option.to_owned(), "", "option = \"open\"\n", false),
            (part(""), "", "component = \"notes\"\n", false),
            // The whole application depends on the same choice, or nobody can choose anything.
            (part(""), "component = \"notes\"\n", "component = \"notes\"\n", true),
            (part("required = true\n"), "", "component = \"notes\"\n", true),
            (part(""), "component = \"notes\"\n", "", true),
        ] {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir_all(dir.path().join("dist/Notes.app/Contents")).unwrap();
            fs::write(dir.path().join("dist/Notes.app/Contents/Info.plist"), "<plist><dict/></plist>")
                .unwrap();
            let toml = format!(
                "{APP}main = \"Notes.app\"\n[[files]]\nfrom = \"dist\"\n{on_files}{more}\
                 [[file_types]]\nextension = \"note\"\nname = \"Note\"\n{on_type}[[links]]\nscheme = \"acme\"\n{on_type}"
            );
            let loaded = Loaded::from_text(&dir.path().join("installwerk.toml"), toml.clone()).unwrap();
            let (compiled, messages) = compile(&loaded, "macos".parse().unwrap());
            let compiled = compiled.unwrap_or_else(|| panic!("{toml}\n{messages:?}"));
            let hints =
                messages.iter().filter(|m| m.message.to_string().contains("cannot depend on a choice"));
            assert_eq!(hints.count(), if expected { 0 } else { 2 }, "{toml}\n{messages:?}");
            let changed =
                compiled.groups.iter().flatten().any(|(_, s)| matches!(s.content, Content::Bytes(_)));
            assert_eq!(changed, expected, "{toml}");
            // Nobody is asked about something that makes no difference.
            assert!(compiled.manifest.options.iter().all(|o| o.id != "open"), "{toml}");
        }
    }

    #[test]
    fn macos_bundles_get_file_types_and_links() {
        let project = format!(
            "{APP}main = \"Notes.app\"\n[[files]]\nfrom = \"dist\"\n\
             [[file_types]]\nextension = \"note\"\nname = {{ en = \"Acme note\", de = \"Acme-Notiz\" }}\n\
             [[links]]\nscheme = \"acme-notes\"\n"
        );
        let plist = |extra: &str| {
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\">\n<dict>\n\t<key>CFBundleName</key>\n\t<string>Notes</string>\n{extra}</dict>\n</plist>\n"
            )
        };
        let dir = tempfile::tempdir().unwrap();
        for (name, data) in [
            ("dist/Notes.app/Contents/Info.plist", plist("")),
            ("dist/Notes.app/Contents/MacOS/Notes", "MZ".into()),
        ] {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
        let loaded = Loaded::from_text(&dir.path().join("installwerk.toml"), project.clone()).unwrap();
        let (compiled, messages) = compile(&loaded, "macos".parse().unwrap());
        let compiled = compiled.unwrap_or_else(|| panic!("{messages:?}"));
        assert_eq!(messages, []);
        let m = &compiled.manifest;
        assert_eq!(
            (m.file_types[0].extension.as_str(), m.file_types[0].target.as_str()),
            ("note", "{app}/Notes.app")
        );
        assert_eq!(
            (m.url_schemes[0].scheme.as_str(), m.url_schemes[0].target.as_str()),
            ("acme-notes", "{app}/Notes.app")
        );
        let source =
            compiled.groups.iter().flatten().find(|(_, s)| s.name.ends_with("Contents/Info.plist")).unwrap();
        let Content::Bytes(bytes) = &source.1.content else { panic!("Info.plist was not changed") };
        let value = plist::Value::from_reader(std::io::Cursor::new(bytes)).unwrap();
        let dict = value.as_dictionary().unwrap();
        assert_eq!(dict.get("CFBundleName").and_then(plist::Value::as_string), Some("Notes"));
        let types = dict.get("CFBundleDocumentTypes").and_then(plist::Value::as_array).unwrap();
        assert_eq!(types.len(), 1);
        let doc = types[0].as_dictionary().unwrap();
        assert_eq!(doc.get("CFBundleTypeName").and_then(plist::Value::as_string), Some("Acme note"));
        assert!(
            doc.get("CFBundleTypeExtensions")
                .and_then(plist::Value::as_array)
                .unwrap()
                .iter()
                .any(|v| v.as_string() == Some("note"))
        );
        let urls = dict.get("CFBundleURLTypes").and_then(plist::Value::as_array).unwrap();
        assert!(urls.iter().any(|v| {
            v.as_dictionary()
                .and_then(|d| d.get("CFBundleURLSchemes"))
                .and_then(plist::Value::as_array)
                .is_some_and(|a| a.iter().any(|s| s.as_string() == Some("acme-notes")))
        }));

        // A signed application bundle is left untouched. There is only a warning if it lacks something.
        let signed = dir.path().join("dist/Notes.app/Contents/_CodeSignature/CodeResources");
        fs::create_dir_all(signed.parent().unwrap()).unwrap();
        fs::write(signed, "signature").unwrap();
        let info = dir.path().join("dist/Notes.app/Contents/Info.plist");
        fs::write(&info, bytes).unwrap();
        assert_eq!(compile(&loaded, "macos".parse().unwrap()).1, []);
        fs::write(&info, plist("")).unwrap();
        let (compiled, messages) = compile(&loaded, "macos".parse().unwrap());
        assert!(compiled.is_some());
        assert!(messages.iter().any(|m| m.message.to_string().contains("signed")), "{messages:?}");
        let source = compiled
            .unwrap()
            .groups
            .iter()
            .flatten()
            .map(|(_, s)| s)
            .find(|s| s.name.ends_with("Contents/Info.plist"))
            .unwrap()
            .clone();
        assert!(matches!(source.content, Content::File(_)), "signed Info.plist must not be changed");
    }

    #[test]
    fn needs_and_questions_are_complete_and_checked() {
        let files = ["dist/notes.exe", "dist/notes", "dist/server.ini", "redist/driver.exe"];
        let base = format!("{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n");
        let good = format!(
            "{base}[[files]]\nfrom = \"dist/server.ini\"\nfill = true\n\
             [requirements]\nwindows = \"11\"\nmemory = 4\nsoftware = [\"dotnet-desktop-10\"]\n\
             [[software]]\nname = \"Driver\"\nfrom = \"redist/driver.exe\"\nargs = [\"/S\"]\nonly = \"windows\"\n\
             found = {{ registry = \"HKLM\\\\Software\\\\Acme\\\\Version\", version = \"2\" }}\n\
             [[pages]]\ntitle = \"Server\"\n\
             [[pages.fields]]\nid = \"port\"\nlabel = \"Port\"\ntype = \"number\"\ndefault = 8080\nmin = 1\n\
             [[pages.fields]]\nid = \"size\"\nlabel = \"Size\"\ntype = \"choice\"\nchoices = [\"small\", {{ value = \"l\", label = \"Large\" }}]\n\
             [[commands]]\nrun = \"notes\"\nargs = [\"--port={{answer:port}}\"]\n"
        );
        let (compiled, messages) = run(&files, &good, "windows");
        let compiled = compiled.unwrap_or_else(|| panic!("{messages:?}"));
        let m = &compiled.manifest;
        assert_eq!((m.requirements.windows, m.requirements.memory), (Some(22000), Some(4 << 30)));
        let names: Vec<_> = m.requirements.software.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Microsoft .NET 10 Desktop Runtime", "Driver"]);
        assert_eq!(compiled.software[0].0, 1, "the installer of the driver is a part of the package");
        let questions = &m.forms[0].questions;
        assert_eq!((questions[0].default.as_str(), questions[1].default.as_str()), ("8080", "small"));
        assert_eq!(m.commands[0].run.args, ["--port={answer:port}"]);
        assert!(m.entries.iter().find(|e| e.path == "{app}/server.ini").unwrap().fill);
        let linux = run(&files, &good, "linux").0.unwrap().manifest;
        assert!(linux.requirements.software.is_empty() && linux.requirements.windows.is_none());

        let page = "[[pages]]\ntitle = \"P\"\n[[pages.fields]]\nid = \"port\"\nlabel = \"Port\"\n";
        for (extra, expected) in [
            ("[requirements]\nwindows = \"XP\"\n".to_owned(), "not a known version of Windows"),
            ("[requirements]\nsoftware = [\"vcredits\"]\n".into(), "did you mean \"vcredist\"?"),
            (
                "[[software]]\nname = \"X\"\nfound = { command = \"x\" }\n".into(),
                "where the installer comes from",
            ),
            (
                "[[software]]\nname = \"X\"\nfound = {}\nurl = \"http://x.example/x.exe\"\n".into(),
                "start with https://",
            ),
            (format!("{page}type = \"number\"\ndefault = \"many\"\n"), "would not be accepted"),
            (format!("{page}type = \"choice\"\n"), "nothing to choose from"),
            (format!("{page}[[pages.fields]]\nid = \"port\"\nlabel = \"Again\"\n"), "is used twice"),
            (
                format!("{page}[[commands]]\nrun = \"notes\"\nargs = [\"{{answer:prot}}\"]\n"),
                "did you mean \"port\"?",
            ),
            (
                format!(
                    "{page}type = \"password\"\n[[commands]]\nrun = \"notes\"\nundo = {{ run = \"notes\", args = [\"{{answer:port}}\"] }}\n"
                ),
                "a password is not known when uninstalling",
            ),
            (
                format!(
                    "{page}type = \"password\"\n[environment]\nvariables = {{ SECRET = \"{{answer:port}}\" }}\n"
                ),
                "others on the computer could read this password",
            ),
            (
                format!(
                    "{page}type = \"password\"\n[install]\nscope = \"machine\"\n[[services]]\nname = \"s\"\nprogram = \"notes\"\nargs = [\"{{answer:port}}\"]\n"
                ),
                "others on the computer could read this password",
            ),
        ] {
            let found = errors(&files, &format!("{base}{extra}"), "windows");
            assert!(found.contains(expected), "expected {expected:?} in {found}");
        }
    }

    #[test]
    fn hard_line_breaks_in_licences_disappear() {
        let text = "MIT License\n\nCopyright (c) 2026\n\n\
                    Permission is hereby granted, free of charge, to any person obtaining a copy\n\
                    of this software and associated documentation files, to deal in it.\n\n\
                    1. The first condition is long enough to look like a line that was broken\n\
                    2. The second one starts on its own line\n   indented text stays where it is\n";
        let expected = "MIT License\n\nCopyright (c) 2026\n\n\
                    Permission is hereby granted, free of charge, to any person obtaining a copy \
                    of this software and associated documentation files, to deal in it.\n\n\
                    1. The first condition is long enough to look like a line that was broken\n\
                    2. The second one starts on its own line\n   indented text stays where it is";
        assert_eq!(reflow(text), expected);
    }

    #[test]
    fn the_id_is_suggested_once_and_can_be_fixed() {
        let toml = "[app]\nname = \"Notizen für Ärzte\"\nversion = \"1\"\npublisher = \"Acme GmbH\"\n[[files]]\nfrom = \"dist\"\n";
        let (compiled, messages) = run(&["dist/a"], toml, "linux");
        assert_eq!(compiled.unwrap().manifest.app.id, "acme-gmbh.notizen-fuer-aerzte");
        assert_eq!(messages[0].fix.as_ref().unwrap().value, "\"acme-gmbh.notizen-fuer-aerzte\"");
    }

    #[test]
    fn the_same_mistake_on_several_systems_is_one_message() {
        let dir = tempfile::tempdir().unwrap();
        for (file, contents) in
            [("dist/windows/notes.exe", "MZ"), ("dist/linux/notes", "#!"), ("dist/linux/note", "#!")]
        {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
        let messages = |main: &str| {
            let text = format!(
                "{APP}main = \"{main}\"\n[[files]]\nfrom = \"dist/{{os}}\"\n[build]\ntargets = [\"windows\", \"linux\"]\n"
            );
            check(&Loaded::from_text(&dir.path().join("installwerk.toml"), text).unwrap())
        };
        let found = messages("notess");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].message.to_string(), "\"notess\" is not among the files for Windows, Linux");
        assert_eq!(found[0].fix.as_ref().unwrap().value, "\"notes\"");
        let found = messages("note");
        assert_eq!(found[0].message.to_string(), "\"note\" is not among the files for Windows");
        assert_eq!(found[0].fix, None, "the name is right for Linux");
    }

    #[test]
    fn check_reports_each_problem_once_with_its_line() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("dist")).unwrap();
        for (from, count) in [("dst", 1), ("dist/{os}", 3)] {
            let text = format!(
                "{APP}[build]\ntargets = [\"linux\", \"windows\", \"macos\"]\n[[files]]\nfrom = \"{from}\"\n"
            );
            let loaded = Loaded::from_text(&dir.path().join("installwerk.toml"), text).unwrap();
            let messages = check(&loaded);
            assert_eq!(messages.len(), count, "{messages:?}");
            assert!(messages.iter().all(|d| d.place.unwrap().line == 9));
        }
    }
}
