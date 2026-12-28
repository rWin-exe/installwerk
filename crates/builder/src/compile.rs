//! From the project file to the description of one installer, checking everything on the way.

mod about;
mod bundles;
mod contents;
mod integration;
mod names;
mod needs;
mod parts;
mod shortcuts;
mod texts;

pub use contents::programs;
pub use names::{short_name, slug, suggested_id};

use crate::{
    diagnostic::{Diagnostic, Severity, say},
    load::Loaded,
    project,
};
use image::RgbaImage;
use installwerk_core::{Arch, Manifest, Os, Platform, Text, container::Source, manifest::Scope, placeholder};
use names::{folder_name, some};
use std::{collections::BTreeSet, panic::resume_unwind, path::PathBuf, thread};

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
    // Every system looks at all files and pictures, so large projects take a while. Doing it at the same time helps the
    // Studio, which checks after every change.
    let results: Vec<_> = thread::scope(|scope| {
        let work: Vec<_> = targets.iter().map(|target| scope.spawn(|| compile(loaded, *target))).collect();
        work.into_iter().map(|t| t.join().unwrap_or_else(|panic| resume_unwind(panic))).collect()
    });
    for (target, (compiled, messages)) in targets.iter().zip(results) {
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
}

#[cfg(test)]
mod tests;
