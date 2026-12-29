//! Other forms than the installer: portable archives and packages for the package managers of Linux and FreeBSD.
//!
//! Nobody can be asked there, so the suggestions of the project apply: the selected components, the ticked
//! options and the default answers.

pub mod apk;
pub mod deb;
pub mod dmg;
pub mod gpkg;
mod libraries;
pub mod msi;
pub mod pacman;
pub mod pisi;
pub mod pkg;
pub mod portable;
pub mod rpm;
mod services;
pub mod slackware;
mod tar;
mod version;
pub mod xbps;

use crate::{
    compile::{Compiled, short_name, slug},
    diagnostic::{Diagnostic, Explain, say},
    project::{Format, Project},
    publish::license_name,
    zip::Zip,
};
use anyhow::Result;
use image::imageops::{FilterType, resize};
use installwerk_core::{
    Arch, Manifest, Platform,
    container::{Content, hex},
    freedesktop::{Layout, shell_quote},
    manifest::{Occasion, When},
    placeholder,
    record::Choices,
};
use libraries::Needs;
use lzma_rust2::{XzOptions, XzWriterMt};
use mzstd::{
    EncoderConfig, Level,
    compressor::parallel::{ParallelCompressor, ParallelConfig, TaskCount},
    io::FinishError,
};
use sha2::Digest;
use std::{
    collections::BTreeMap,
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

    /// Folders without any contents. All others exist because of their files.
    fn empty_folders(&self) -> Vec<String> {
        let folders =
            self.nodes.iter().filter(|(_, node)| matches!(node, Node::Folder)).map(|(path, _)| path);
        // Whatever is inside comes later in the list, but not necessarily next: `a b` is between `a` and `a/b`.
        let filled = |path: &String| {
            let inside = format!("{path}/");
            self.nodes.range(inside.clone()..).next().is_some_and(|(next, _)| next.starts_with(&inside))
        };
        folders.filter(|path| !filled(path)).cloned().collect()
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
            let message = || say!("cannot read {}", path.display());
            let mut file = std::fs::File::open(path).explain(message)?;
            let mut buffer = vec![0; 1 << 18];
            loop {
                let read = std::io::Read::read(&mut file, &mut buffer).explain(message)?;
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
    /// The names of services and what the service manager of PisiLinux needs for them.
    services: Vec<(String, String)>,
    /// Commands that people have to run themselves after installing.
    hint: String,
}

impl Scripts {
    /// Lets commands that do not always run find out what is being done.
    fn tell_occasion(&mut self, format: Format, name: &str, version: &str, before: bool, after: bool) {
        if before {
            self.before_install.insert_str(0, &occasion(format, name, version, true));
        }
        if after {
            self.after_install.insert_str(0, &occasion(format, name, version, false));
        }
        if after && format == Format::Deb {
            let note = note(name);
            let leave = format!("if [ \"$1\" = install ]; then touch {note} 2>/dev/null || true; fi\n");
            self.before_install.insert_str(0, &leave);
            self.after_install += &format!("rm -f {note}\n");
        }
    }
}

/// Every package manager has its own way of telling its scripts what is being done. This line puts it into one word:
/// `install`, `upgrade` or, if the version stays the same, `repair`.
fn occasion(format: Format, name: &str, version: &str, before: bool) -> String {
    let (new, same) = match format {
        // The second value is the version that is there already.
        Format::Deb => {
            // Settings stay when a package is removed, and the version with them. Then only the first script learns
            // that the program is new.
            let new = match before {
                true => "[ \"$1\" = install ]".to_owned(),
                false => format!("[ -z \"$2\" ] || [ -e {} ]", note(name)),
            };
            (new, Some(format!("[ \"$2\" = {} ]", shell_quote(version))))
        }
        Format::Pacman | Format::Apk => ("[ -z \"$2\" ]".to_owned(), Some("[ \"$1\" = \"$2\" ]".to_owned())),
        Format::Gpkg => {
            let there = |version: &str| format!("[ \"$REPLACING_VERSIONS\" = {} ]", shell_quote(version));
            (there(""), Some(there(version)))
        }
        Format::Slackware | Format::Pisi => {
            let old = predecessor(name);
            let same = format!("[ \"$(cat {old})\" = {} ]", shell_quote(version));
            (format!("[ ! -e {old} ]"), Some(same))
        }
        // The others do not tell which version is there, so the same one counts as an upgrade as well.
        Format::Rpm => ("[ \"$1\" = 1 ]".to_owned(), None),
        Format::Xbps => ("[ \"$4\" != yes ]".to_owned(), None),
        _ => ("[ -z \"$PKG_UPGRADE\" ]".to_owned(), None),
    };
    let same = same.map(|same| format!("elif {same}; then occasion=repair; ")).unwrap_or_default();
    format!("if {new}; then occasion=install; {same}else occasion=upgrade; fi\n")
}

/// With this file, the first script of a package for Debian tells the second one that the program is new.
fn note(name: &str) -> String {
    format!("/run/{name}.install")
}

/// Slackware and PisiLinux do not tell a package that it replaces another version. So the last script of the old one
/// leaves its version here.
fn predecessor(name: &str) -> String {
    format!("/run/{name}.upgrade")
}

/// Whether the files of a package are already gone when it can do something about its removal.
fn removes_first(format: Format) -> bool {
    matches!(format, Format::Slackware | Format::Pisi)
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
    let text = String::from_utf8(bytes).explain(|| say!("{} is not a text", path))?;
    let ending = path.rsplit('.').next().unwrap_or_default().to_lowercase();
    let text = placeholder::expand_known(&text, |name| Some(placeholder::escape_for(&ending, &value(name)?)));
    Ok(Content::Bytes(text.into_bytes()))
}

fn text_file(text: String, executable: bool) -> Node {
    Node::File { content: Content::Bytes(text.into_bytes()), executable }
}

/// Where packages put things.
struct Places {
    programs: &'static str,
    config: &'static str,
    data: &'static str,
    bin: &'static str,
    share: &'static str,
}

impl Places {
    fn of(format: Format) -> Places {
        if format == Format::Pkg {
            // On FreeBSD, everything that does not belong to the system itself is in this folder.
            return Places {
                programs: "/usr/local/lib",
                config: "/usr/local/etc",
                data: "/var/db",
                bin: "/usr/local/bin",
                share: "/usr/local/share",
            };
        }
        Places { programs: "/opt", config: "/etc", data: "/var/lib", bin: "/usr/bin", share: "/usr/share" }
    }

    fn get(&self, name: &str) -> Option<&'static str> {
        Some(match name {
            "programs" => self.programs,
            "config" => self.config,
            "data" => self.data,
            "bin" => self.bin,
            _ => return None,
        })
    }
}

/// Tells the desktop about new entries in its menu, files and icons, where no package manager does it.
fn refresh(tree: &Tree) -> String {
    let mut out = String::new();
    for (folder, test, command) in [
        ("usr/share/applications", "", "update-desktop-database -q"),
        ("usr/share/mime", "", "update-mime-database"),
        // Icons are found without this file as well, and nobody would keep a new one up to date.
        (
            "usr/share/icons/hicolor",
            "[ -e /usr/share/icons/hicolor/icon-theme.cache ] && ",
            "gtk-update-icon-cache -q -t -f",
        ),
    ] {
        if tree.nodes.contains_key(folder) {
            let program = command.split(' ').next().unwrap_or_default();
            let call = format!("{command} /{folder} >/dev/null 2>&1");
            out += &format!("if {test}command -v {program} >/dev/null; then {call}; fi\n");
        }
    }
    out
}

/// Everything that a package for a package manager contains, in the usual places of its system.
struct Package {
    name: String,
    version: String,
    summary: String,
    description: String,
    /// Installation folder without the slash at the beginning.
    app: String,
    tree: Tree,
    scripts: Scripts,
    needs: Needs,
}

/// Name and version in the notation of a package manager.
fn label(compiled: &Compiled, format: Format) -> (String, String) {
    let app = &compiled.manifest.app;
    // Names consist of at least two simple letters.
    let mut name = Some(slug(&app.name)).filter(|n| n.len() > 1).unwrap_or_else(|| short_name("", &app.id));
    // Gentoo would take a number at the end for the version.
    while format == Format::Gpkg
        && let Some((start, end)) =
            name.rsplit_once('-').filter(|(_, end)| end.starts_with(|c: char| c.is_ascii_digit()))
    {
        name = format!("{start}{end}");
    }
    (name, version::notation(&app.version, format))
}

/// What a package manager calls the architecture.
fn arch(target: Platform, format: Format) -> &'static str {
    match (format, target.arch == Some(Arch::Arm64)) {
        (Format::Deb | Format::Gpkg, true) => "arm64",
        (Format::Deb | Format::Gpkg | Format::Pkg, false) => "amd64",
        (_, true) => "aarch64",
        (_, false) => "x86_64",
    }
}

/// The name that a package manager expects, for example `acme-notes_1.4.0_amd64.deb`. Other files have the name that
/// the project gives them.
pub fn file_name(compiled: &Compiled, target: Platform, format: Format) -> Option<String> {
    let ((name, version), arch) = (label(compiled, format), arch(target, format));
    Some(match format {
        Format::Installer | Format::Portable | Format::Dmg | Format::Msi => return None,
        Format::Deb => format!("{name}_{version}_{arch}.deb"),
        Format::Rpm => format!("{name}-{version}-1.{arch}.rpm"),
        Format::Pacman => format!("{name}-{version}-1-{arch}.pkg.tar.zst"),
        Format::Xbps => format!("{name}-{version}_1.{arch}.xbps"),
        Format::Eopkg | Format::Pisi => {
            let release = version::release(&compiled.manifest.app.version);
            // The number after it stands for the release of the system.
            let system = if format == Format::Pisi { "p2" } else { "1" };
            format!("{name}-{version}-{release}-{system}-{arch}.{}", format.key())
        }
        Format::Gpkg => format!("{name}-{version}-{}.gpkg.tar", gpkg::build_number(target)),
        Format::Slackware => format!("{name}-{version}-{arch}-1.txz"),
        Format::Apk => format!("{name}-{version}-r0.{arch}.apk"),
        // Files for macOS have the same ending.
        Format::Pkg => format!("{name}-{version}-{target}.pkg"),
    })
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
    let fits = |f: &&Format| m.platform.is_some_and(|target| f.fits(target));
    if formats.iter().filter(fits).any(|f| *f == Format::Msi) {
        messages.extend(msi::check(compiled));
    }
    for format in formats.iter().filter(fits) {
        let needs = &project.requirements;
        let (system, wanted) = match format {
            Format::Deb => ("Debian", &needs.deb),
            Format::Pacman => ("Arch Linux", &needs.pacman),
            Format::Xbps => ("Void Linux", &needs.xbps),
            Format::Eopkg => ("Solus", &needs.eopkg),
            Format::Pisi => ("PisiLinux", &needs.pisi),
            Format::Gpkg => ("Gentoo", &needs.gpkg),
            Format::Slackware => ("Slackware", &needs.slackware),
            Format::Apk => ("Alpine Linux", &needs.apk),
            // The others find out themselves which packages contain a library.
            _ => continue,
        };
        let Ok(package) = Package::new(compiled, *format) else { continue };
        let unknown = |l: &String| libraries::package_of(l, *format).is_none();
        let unknown: Vec<String> = package.needs.libraries.into_iter().filter(unknown).collect();
        if *format == Format::Apk {
            if package.needs.glibc {
                messages.push(
                    Diagnostic::warning(
                        "build.formats",
                        say!("your program was not built for Alpine Linux and will probably not start there"),
                    )
                    .help(say!(
                        "build it with the C library musl, or as a single file without any libraries"
                    )),
                );
            }
        } else if !unknown.is_empty() && wanted.is_empty() && *format != Format::Slackware {
            messages.push(
                Diagnostic::warning(
                    format!("requirements.{}", format.key()),
                    say!("your program needs libraries that not everybody has: {}", unknown.join(", ")),
                )
                .help(say!("name the packages of {} that contain them", system)),
            );
        }
        if *format == Format::Eopkg && !m.commands.is_empty() {
            messages.push(
                Diagnostic::warning("commands", say!("packages for Solus cannot run commands"))
                    .help(say!("your program could do this itself when it is started for the first time")),
            );
        }
        if removes_first(*format) && !package.scripts.before_install.is_empty() {
            messages.push(
                Diagnostic::warning(
                    "commands.moment",
                    say!("packages for {} only run commands when all files are there", system),
                )
                .help(say!("commands with `moment = \"before\"` are left out of them")),
            );
        }
        let undone =
            m.commands.iter().filter_map(|c| c.undo.as_ref()).any(|u| u.program.starts_with("{app}"));
        if removes_first(*format) && undone {
            messages.push(
                Diagnostic::hint(
                    "commands.undo",
                    say!("packages for {} only undo commands when the files are gone", system),
                )
                .help(say!(
                    "your own program cannot do anything at this moment, but those of the system can"
                )),
            );
        }
    }
    messages
}

impl Package {
    fn new(compiled: &Compiled, format: Format) -> Result<Package> {
        let mut manifest = compiled.manifest.clone();
        // The package manager takes care of updates.
        manifest.shortcuts.retain(|s| !s.target.contains(placeholder::UPDATER));
        let m = &manifest;
        let suggested = Suggested::new(m);
        let places = Places::of(format);
        let app = placeholder::expand(&m.install.machine_folder, |n| places.get(n).map(str::to_owned))
            .map_err(|_| say!("the installation folder is not possible in packages"))?;
        let place = |name: &str| match name {
            "app" => Some(app.clone()),
            // Settings stay when somebody removes a package.
            placeholder::DELETE_SETTINGS => Some("false".into()),
            other => places.get(other).map(str::to_owned),
        };
        let mut tree = suggested.files(compiled, &place)?;
        let value = |text: &str| {
            Ok(placeholder::expand(text, |name| match name.strip_prefix("answer:") {
                Some(id) => suggested.choices.answers.get(id).cloned(),
                None => place(name),
            })?)
        };
        let (config, share) = (places.config, places.share);
        let layout = Layout {
            manifest: m,
            share: share.into(),
            autostart: format!("{config}/xdg/autostart"),
            desktop: None,
            icon: compiled.icon.is_some(),
            uninstaller: None,
            language: "en",
            fill: &value,
            allows: &|when| suggested.allows(when),
        };
        for file in layout.files()? {
            tree.add(&file.path, text_file(file.text, file.executable));
        }
        if let Some(icon) = &compiled.icon {
            let icon = crate::windows::png(&resize(icon, 256, 256, FilterType::Lanczos3))?;
            let path = format!("{share}/icons/hicolor/256x256/apps/{}.png", m.app.id);
            tree.add(&path, Node::File { content: Content::Bytes(icon), executable: false });
        }
        for command in m.terminal.iter().filter(|t| suggested.allows(&t.when)) {
            tree.add(&format!("{}/{}", places.bin, command.name), Node::Link(value(&command.target)?));
        }
        let (mut variables, mut quoted) = (String::new(), String::new());
        for v in m.variables.iter().filter(|v| suggested.allows(&v.when)) {
            let value = value(&v.value)?;
            variables += &format!("export {}={}\n", v.name, shell_quote(&value));
            // PisiLinux puts all values between these quotation marks.
            let value =
                value.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`");
            quoted += &format!("{}=\"{value}\"\n", v.name);
        }
        let (name, version) = label(compiled, format);
        if !variables.is_empty() && format == Format::Pisi {
            tree.add(&format!("{config}/env.d/50{name}"), text_file(quoted, false));
        } else if !variables.is_empty() {
            // Slackware only looks at files that are allowed to run.
            let file = text_file(variables, format == Format::Slackware);
            tree.add(&format!("{config}/profile.d/{name}.sh"), file);
        }

        let mut scripts = Scripts::default();
        let services: Vec<_> = m.services.iter().filter(|s| suggested.allows(&s.when)).collect();
        if !services.is_empty() {
            services::add(&services, format, &layout, &mut tree, &mut scripts)?;
        }
        let line = |run: &installwerk_core::manifest::Run, optional: bool| -> Result<String> {
            let parts = std::iter::once(&run.program).chain(&run.args);
            let parts: Vec<String> = parts.map(|p| Ok(shell_quote(&value(p)?))).collect::<Result<_>>()?;
            Ok(format!("{}{}\n", parts.join(" "), if optional { " || true" } else { "" }))
        };
        let commands: Vec<_> = m.commands.iter().filter(|c| suggested.allows(&c.when)).collect();
        for command in &commands {
            let script =
                if command.before { &mut scripts.before_install } else { &mut scripts.after_install };
            let text = line(&command.run, command.optional)?;
            let only = |occasion: &str| format!("if [ \"$occasion\" = {occasion} ]; then\n{text}fi\n");
            *script += &match command.on {
                Occasion::Both => text,
                Occasion::Install => only("install"),
                Occasion::Upgrade => only("upgrade"),
            };
            let gone = |program: &str| removes_first(format) && program.starts_with("{app}");
            if let Some(undo) = command.undo.as_ref().filter(|undo| !gone(&undo.program)) {
                scripts.before_remove.insert_str(0, &line(undo, true)?);
            }
        }
        let asks = |before: bool| commands.iter().any(|c| c.before == before && !c.on.is_both());
        scripts.tell_occasion(format, &name, &version, asks(true), asks(false));

        let description = m.app.description.get("en").trim().to_owned();
        let summary = description.lines().next().filter(|l| !l.is_empty()).unwrap_or(&m.app.name);
        Ok(Package {
            name,
            version,
            summary: summary.chars().take(80).collect::<String>().trim_end_matches('.').to_owned(),
            description,
            app: app.trim_matches('/').to_owned(),
            // FreeBSD wants to know all of them.
            needs: Needs::of(&tree, suggested.platform, format == Format::Pkg),
            tree,
            scripts,
        })
    }

    /// Whether a folder belongs to the program alone. All others belong to the system.
    fn owns(&self, folder: &str) -> bool {
        folder.strip_prefix(self.app.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// The longer text, or at least the short one.
    fn about(&self) -> &str {
        if self.description.is_empty() { &self.summary } else { &self.description }
    }
}

/// Name of the licence, if the project says something about it.
fn license(m: &Manifest) -> Option<&'static str> {
    m.license.as_ref().map(|text| license_name(text.get("en")))
}

/// The person or company behind the program, in one line.
fn publisher(m: &Manifest) -> String {
    let name = if m.app.publisher.is_empty() { &m.app.name } else { &m.app.publisher };
    name.replace('\n', " ")
}

/// A package that has to be there as well: `ffmpeg` or `ffmpeg >= 6`.
struct Wanted<'a> {
    name: &'a str,
    relation: Option<(&'a str, &'a str)>,
}

fn wanted(text: &str) -> Wanted<'_> {
    let start = text.find(['<', '>', '=']).unwrap_or(text.len());
    let (name, rest) = text.split_at(start);
    let version = rest.trim_start_matches(['<', '>', '=']);
    let relation = rest[..rest.len() - version.len()].trim();
    let version = version.trim();
    Wanted { name: name.trim(), relation: (!version.is_empty()).then_some((relation, version)) }
}

/// Checksum of the contents of a file.
fn checksum<D: Digest>(content: &Content) -> Result<String> {
    let mut hash = D::new();
    copy(content, &mut |part| {
        hash.update(part);
        Ok(())
    })?;
    Ok(hex(&hash.finalize()))
}

/// Compresses with all processor cores into a single stream, as other programs expect it.
fn xz<W: Write>(out: W, small: bool) -> Result<XzWriterMt<W>> {
    let mut options = XzOptions::with_preset(if small { 6 } else { 1 });
    // A fixed size, so that the result does not depend on the number of cores.
    options.set_block_size(NonZeroU64::new(16 << 20));
    let cores = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    Ok(XzWriterMt::new(out, options, cores as u32)?)
}

/// The other method that package managers know. It is only used where they insist on it.
fn zstd<W: Write>(out: W, small: bool, fill: impl FnOnce(&mut dyn Write) -> Result<()>) -> Result<W> {
    let config = EncoderConfig::default().with_level(Level::try_from(if small { 19 } else { 3 })?);
    // The result does not depend on the number of cores.
    let mut compressor = ParallelCompressor::new(config, ParallelConfig::default())?;
    let cores = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    std::thread::scope(|scope| {
        let (mut out, tasks) = compressor.writer(out, Default::default(), TaskCount::try_from(cores)?);
        for _ in 0..cores {
            let tasks = tasks.clone();
            scope.spawn(move || tasks.into_iter().for_each(|task| task.run()));
        }
        drop(tasks);
        fill(&mut out)?;
        Ok(out.finish().map_err(FinishError::into_error)?)
    })
}
