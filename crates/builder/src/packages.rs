//! Other forms than the installer: portable archives and packages for the package managers of Linux.
//!
//! Nobody can be asked there, so the suggestions of the project apply: the selected components, the ticked
//! options and the default answers.

pub mod deb;
pub mod dmg;
mod libraries;
pub mod portable;
pub mod rpm;
mod tar;

use crate::{
    compile::{Compiled, slug},
    diagnostic::{Diagnostic, say},
    project::{Format, Project},
    zip::Zip,
};
use anyhow::{Context, Result};
use image::imageops::{FilterType, resize};
use installwerk_core::{
    Manifest, Os, Platform,
    container::Content,
    freedesktop::{Layout, shell_quote},
    manifest::When,
    placeholder,
    record::Choices,
};
use lzma_rust2::{XzOptions, XzWriterMt};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    num::{NonZeroU64, NonZeroUsize},
};

/// 1 January 2026: a fixed date, because equal input has to give equal output.
const DATE: u32 = 1_767_225_600;

#[derive(Clone, Debug)]
pub enum Node {
    Folder,
    File { content: Content, executable: bool },
    Link(String),
}

/// Files with their final places: sorted by path, folders before their contents, no slash at the beginning.
#[derive(Debug, Default)]
pub struct Tree {
    pub nodes: BTreeMap<String, Node>,
    /// Files that belong to the user as soon as they are installed.
    pub settings: Vec<String>,
}

impl Tree {
    pub fn add(&mut self, path: &str, node: Node) {
        let path = path.trim_matches('/');
        for (i, _) in path.match_indices('/') {
            self.nodes.entry(path[..i].to_owned()).or_insert(Node::Folder);
        }
        if !path.is_empty() {
            self.nodes.insert(path.to_owned(), node);
        }
    }

    /// Bytes of all files.
    pub fn size(&self) -> u64 {
        self.nodes.values().map(size_of_node).sum()
    }
}

fn size_of_node(node: &Node) -> u64 {
    match node {
        Node::File { content: Content::File(path), .. } => path.metadata().map_or(0, |m| m.len()),
        Node::File { content: Content::Bytes(bytes), .. } => bytes.len() as u64,
        _ => 0,
    }
}

/// Passes the contents of a file on in small parts.
fn copy(content: &Content, out: &mut dyn FnMut(&[u8]) -> Result<()>) -> Result<()> {
    match content {
        Content::Bytes(bytes) => out(bytes),
        Content::File(path) => {
            let explain = || format!("cannot read {}", path.display());
            let mut file = std::fs::File::open(path).with_context(explain)?;
            let mut buffer = vec![0; 1 << 18];
            loop {
                let read = std::io::Read::read(&mut file, &mut buffer).with_context(explain)?;
                if read == 0 {
                    return Ok(());
                }
                out(&buffer[..read])?;
            }
        }
    }
}

/// Packs everything into a ZIP archive.
pub fn zip<W: Write>(out: W, tree: &Tree, step: &mut dyn FnMut(u64)) -> Result<W> {
    let mut zip = Zip::new(out);
    for (path, node) in &tree.nodes {
        match node {
            Node::Folder => zip.folder(path)?,
            Node::Link(target) => zip.link(path, target)?,
            Node::File { content: Content::Bytes(bytes), executable } => {
                zip.file(path, bytes, *executable)?;
                step(bytes.len() as u64);
            }
            Node::File { content, executable } => {
                let mut bytes = Vec::new();
                copy(content, &mut |part| {
                    bytes.extend_from_slice(part);
                    Ok(())
                })?;
                zip.file(path, &bytes, *executable)?;
                step(bytes.len() as u64);
            }
        }
    }
    zip.finish()
}

/// What a package manager runs besides copying files.
#[derive(Debug, Default)]
struct Scripts {
    before_install: String,
    after_install: String,
    /// Only when the package is removed, not when a new version replaces it.
    before_remove: String,
}

/// The suggestions of the project, for everything that would otherwise be asked.
struct Suggested<'a> {
    manifest: &'a Manifest,
    choices: Choices,
    platform: Platform,
}

impl<'a> Suggested<'a> {
    fn new(manifest: &'a Manifest) -> Self {
        let platform = manifest.platform.unwrap_or(Platform::current());
        Suggested { manifest, choices: Choices::suggested(manifest, None), platform }
    }

    fn allows(&self, when: &When) -> bool {
        when.allows(self.platform, &self.choices.components, &self.choices.options)
    }

    /// Everything that comes from the project. `place` knows the folders that exist in this kind of package;
    /// files for other places are left out.
    fn files(&self, compiled: &Compiled, place: &dyn Fn(&str) -> Option<String>) -> Result<Tree> {
        let value = |name: &str| match name.strip_prefix("answer:") {
            Some(id) => self.choices.answers.get(id).cloned(),
            None => place(name),
        };
        let mut contents: BTreeMap<usize, &Content> = BTreeMap::new();
        contents.extend(compiled.groups.iter().flatten().map(|(i, source)| (*i, &source.content)));
        let mut tree = Tree::default();
        for (i, entry) in self.manifest.entries.iter().enumerate().filter(|(_, e)| self.allows(&e.when)) {
            let Ok(path) = placeholder::expand(&entry.path, value) else { continue };
            let node = match (&entry.link, contents.get(&i)) {
                (Some(target), _) => Node::Link(target.clone()),
                (None, None) => Node::Folder,
                (None, Some(content)) => {
                    let content = if entry.fill { fill(content, &path, &value)? } else { (*content).clone() };
                    Node::File { content, executable: entry.executable }
                }
            };
            if entry.keep {
                tree.settings.push(path.trim_matches('/').to_owned());
            }
            tree.add(&path, node);
        }
        Ok(tree)
    }
}

fn fill(content: &Content, path: &str, value: &dyn Fn(&str) -> Option<String>) -> Result<Content> {
    let mut bytes = Vec::new();
    copy(content, &mut |part| {
        bytes.extend_from_slice(part);
        Ok(())
    })?;
    let text = String::from_utf8(bytes).with_context(|| format!("{path} is not a text"))?;
    let ending = path.rsplit('.').next().unwrap_or_default().to_lowercase();
    let text = placeholder::expand_known(&text, |name| Some(placeholder::escape_for(&ending, &value(name)?)));
    Ok(Content::Bytes(text.into_bytes()))
}

/// Everything that a package for Linux contains, in the usual places of the system.
struct LinuxPackage {
    name: String,
    /// In a form that package managers compare correctly: `1.0~beta` is older than `1.0`.
    version: String,
    summary: String,
    description: String,
    /// Installation folder without the slash at the beginning.
    app: String,
    tree: Tree,
    scripts: Scripts,
    /// Libraries of the system that the programs need.
    libraries: BTreeSet<String>,
}

/// Points out what the chosen forms cannot do.
pub fn check(compiled: &Compiled, project: &Project) -> Vec<Diagnostic> {
    let m = &compiled.manifest;
    let formats = &project.build.formats;
    let mut messages = Vec::new();
    if formats.contains(&Format::Portable) {
        let outside = m.entries.iter().filter(|e| !e.path.starts_with("{app}")).count();
        if outside > 0 {
            messages.push(
                Diagnostic::hint("build.formats", say!("the portable archive lacks {} files", outside)).help(
                    say!("they belong outside of the program's folder, but nothing gets installed there"),
                ),
            );
        }
    }
    let linux = m.platform.is_some_and(|p| p.os == Os::Linux);
    if linux && formats.contains(&Format::Deb) && project.requirements.deb.is_empty() {
        let unknown: Vec<String> = LinuxPackage::new(compiled)
            .map(|p| p.libraries.into_iter().filter(|l| libraries::debian(l).is_none()).collect())
            .unwrap_or_default();
        if !unknown.is_empty() {
            messages.push(
                Diagnostic::warning(
                    "requirements.deb",
                    say!("your program needs libraries that not everybody has: {}", unknown.join(", ")),
                )
                .help(say!("name the Debian packages that contain them")),
            );
        }
    }
    messages
}

impl LinuxPackage {
    fn new(compiled: &Compiled) -> Result<LinuxPackage> {
        let mut manifest = compiled.manifest.clone();
        // The package manager takes care of updates.
        manifest.shortcuts.retain(|s| !s.target.contains(placeholder::UPDATER));
        let m = &manifest;
        let suggested = Suggested::new(m);
        let system = |name: &str| {
            Some(match name {
                "programs" => "/opt",
                "config" => "/etc",
                "data" => "/var/lib",
                "bin" => "/usr/bin",
                _ => return None,
            })
        };
        let app = placeholder::expand(&m.install.machine_folder, |n| system(n).map(str::to_owned))
            .context("the installation folder is not possible in packages for Linux")?;
        let place = |name: &str| match name {
            "app" => Some(app.clone()),
            other => system(other).map(str::to_owned),
        };
        let mut tree = suggested.files(compiled, &place)?;
        let value = |text: &str| {
            Ok(placeholder::expand(text, |name| match name.strip_prefix("answer:") {
                Some(id) => suggested.choices.answers.get(id).cloned(),
                None => place(name),
            })?)
        };
        let layout = Layout {
            manifest: m,
            share: "/usr/share".into(),
            autostart: "/etc/xdg/autostart".into(),
            desktop: None,
            icon: compiled.icon.is_some(),
            uninstaller: None,
            language: "en",
            fill: &value,
            allows: &|when| suggested.allows(when),
        };
        let text =
            |text: String, executable| Node::File { content: Content::Bytes(text.into_bytes()), executable };
        for file in layout.files()? {
            tree.add(&file.path, text(file.text, file.executable));
        }
        if let Some(icon) = &compiled.icon {
            let icon = crate::windows::png(&resize(icon, 256, 256, FilterType::Lanczos3))?;
            let path = format!("/usr/share/icons/hicolor/256x256/apps/{}.png", m.app.id);
            tree.add(&path, Node::File { content: Content::Bytes(icon), executable: false });
        }
        for command in m.terminal.iter().filter(|t| suggested.allows(&t.when)) {
            tree.add(&format!("/usr/bin/{}", command.name), Node::Link(value(&command.target)?));
        }
        let mut variables = String::new();
        for v in m.variables.iter().filter(|v| suggested.allows(&v.when)) {
            variables += &format!("export {}={}\n", v.name, shell_quote(&value(&v.value)?));
        }
        // Names consist of at least two simple letters.
        let name = Some(slug(&m.app.name)).filter(|n| n.len() > 1).unwrap_or_else(|| slug(&m.app.id));
        if !variables.is_empty() {
            tree.add(&format!("/etc/profile.d/{name}.sh"), text(variables, false));
        }

        let mut scripts = Scripts::default();
        let mut services = Vec::new();
        for service in m.services.iter().filter(|s| suggested.allows(&s.when)) {
            let path = format!("/usr/lib/systemd/system/{}.service", service.name);
            tree.add(&path, text(layout.unit(service, false)?, false));
            services.push((shell_quote(&format!("{}.service", service.name)), service.automatic));
        }
        if !services.is_empty() {
            let mut start = "  systemctl daemon-reload\n".to_owned();
            let mut stop = String::new();
            for (unit, automatic) in &services {
                if *automatic {
                    start += &format!("  systemctl enable {unit}\n  systemctl restart {unit}\n");
                }
                stop += &format!("  systemctl disable --now {unit}\n");
            }
            // In containers systemd is often installed but not running.
            let guard = |body: &str| format!("if [ -d /run/systemd/system ]; then\n{body}fi\n");
            scripts.after_install += &guard(&start);
            scripts.before_remove += &guard(&stop);
        }
        let line = |run: &installwerk_core::manifest::Run, optional: bool| -> Result<String> {
            let parts = std::iter::once(&run.program).chain(&run.args);
            let parts: Vec<String> = parts.map(|p| Ok(shell_quote(&value(p)?))).collect::<Result<_>>()?;
            Ok(format!("{}{}\n", parts.join(" "), if optional { " || true" } else { "" }))
        };
        for command in m.commands.iter().filter(|c| suggested.allows(&c.when)) {
            let script =
                if command.before { &mut scripts.before_install } else { &mut scripts.after_install };
            *script += &line(&command.run, command.optional)?;
            if let Some(undo) = &command.undo {
                scripts.before_remove.insert_str(0, &line(undo, true)?);
            }
        }

        let version = m.app.version.trim_start_matches(['v', 'V']);
        let valid = |c: char| if c.is_ascii_alphanumeric() || "+~".contains(c) { c } else { '.' };
        let description = m.app.description.get("en").trim().to_owned();
        let summary = description.lines().next().filter(|l| !l.is_empty()).unwrap_or(&m.app.name);
        Ok(LinuxPackage {
            name,
            version: version.replace('-', "~").chars().map(valid).collect(),
            summary: summary.chars().take(80).collect::<String>().trim_end_matches('.').to_owned(),
            description,
            app: app.trim_matches('/').to_owned(),
            libraries: libraries::missing(&tree),
            tree,
            scripts,
        })
    }
}

/// Compresses with all processor cores into a single stream, as other programs expect it.
fn xz<W: Write>(out: W, small: bool) -> Result<XzWriterMt<W>> {
    let mut options = XzOptions::with_preset(if small { 6 } else { 1 });
    // A fixed size, so that the result does not depend on the number of cores.
    options.set_block_size(NonZeroU64::new(16 << 20));
    let cores = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    Ok(XzWriterMt::new(out, options, cores as u32)?)
}
