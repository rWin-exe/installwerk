//! Looking at a folder and writing a first project file for it.

use crate::{compile::suggested_id, macos, picture};
use installwerk_core::{Arch, Os, Platform};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};
use walkdir::WalkDir;

/// What a project file needs, filled in as far as possible.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    /// Folder with the finished program, relative to the project folder.
    pub from: String,
    pub exclude: Vec<String>,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub copyright: String,
    /// Main program for each system.
    pub main: BTreeMap<Os, String>,
    pub icon: Option<String>,
    pub license: Option<String>,
    pub targets: Vec<Platform>,
}

/// Where installers go if the usual folder already contains the program.
pub const OTHER_OUTPUT: &str = "installers";

/// Folders that only exist to hold the result of a build.
const RESULTS: [&str; 8] = [
    "dist",
    "publish",
    "release",
    "build/windows/x64/runner/Release",
    "build/linux/x64/release/bundle",
    "target/release",
    "bin/Release",
    "x64/Release",
];
/// Finished programs often contain these as well, so they only count next to source code.
const MAYBE: [&str; 3] = ["bin", "build", "app"];
/// More names that say nothing about the program inside.
const NAMELESS: [&str; 3] = ["target", "out", "bundle"];
/// What Cargo leaves next to the finished program.
const CARGO: [&str; 7] = [".*", "*.d", "*.pdb", "build", "deps", "examples", "incremental"];

/// The most likely folder with the finished program: `.` if it is this one.
pub fn guess_folder(project: &Path) -> Option<String> {
    let is_source = is_source(project);
    if !is_source && !find_programs(project, 1).is_empty() {
        return Some(".".into());
    }
    let filled = |name: &&str| {
        WalkDir::new(project.join(name)).max_depth(3).into_iter().flatten().any(|f| f.file_type().is_file())
    };
    let usual = || RESULTS.into_iter().find(filled).map(|name| below(project, name));
    if let Some(result) = published(project).or_else(usual) {
        Some(result)
    } else if is_source {
        MAYBE.into_iter().find(filled).map(str::to_owned)
    } else {
        (!find_programs(project, 4).is_empty()).then(|| ".".into())
    }
}

/// `dotnet publish` puts the finished program deep below `bin`.
fn published(project: &Path) -> Option<String> {
    let folders = WalkDir::new(project.join("bin")).max_depth(4).sort_by_file_name().into_iter().flatten();
    let found = folders.filter(|f| f.file_type().is_dir()).find(|f| f.file_name() == "publish")?;
    Some(slashes(found.path().strip_prefix(project).ok()?))
}

/// Some tools give the program a folder of its own below the usual one: `dist/notes`, `dist/win-unpacked`.
fn below(project: &Path, folder: &str) -> String {
    let mut children: Vec<String> = fs::read_dir(project.join(folder))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    children.sort();
    let unpacked = children.iter().rfind(|name| name.ends_with("-unpacked"));
    let only = if let [only] = &children[..] { Some(only) } else { None };
    // `dist/windows` is one of several folders, even if the others do not exist yet.
    let is_own = |name: &&String| name.parse::<Platform>().is_err() && !name.ends_with(".app");
    match unpacked.or(only).filter(is_own).map(|name| format!("{folder}/{name}")) {
        Some(deeper) if project.join(&deeper).is_dir() => deeper,
        _ => folder.to_owned(),
    }
}

/// The best folder for the project file of a finished program: that of the source code if the program is the
/// result of its build, otherwise the one around the program.
pub fn home_of(program: &Path) -> Option<&Path> {
    let of_source = program.ancestors().take(8).filter(|f| is_nameless(f)).filter_map(Path::parent);
    of_source.into_iter().find(|f| is_source(f)).or(program.parent())
}

/// The target folder for something that gets added to a project, unless it is the program folder itself. `known`
/// has source and target of everything so far. What is packed already keeps its place, so that a section of its
/// own can give it other settings, for example a component.
pub fn target_for(known: &[(String, String)], new: &str, is_folder: bool) -> Option<String> {
    let kept = known.iter().filter_map(|(from, to)| {
        let from = from.trim_end_matches('/');
        let rest = if from == "." { new } else { new.strip_prefix(from)?.strip_prefix('/')? };
        let below = if is_folder { rest } else { rest.rsplit_once('/').map_or("", |(folder, _)| folder) };
        let to = if below.is_empty() { to.clone() } else { format!("{}/{below}", to.trim_end_matches('/')) };
        Some((from.len(), to))
    });
    if let Some((_, to)) = kept.max_by_key(|(length, _)| *length) {
        return (to != "{app}").then_some(to);
    }
    let name = new.rsplit('/').next().unwrap_or(new);
    let says_something =
        !is_nameless(Path::new(name)) && name.parse::<Platform>().is_err() && !name.ends_with(".app");
    (is_folder && !known.is_empty() && says_something).then(|| format!("{{app}}/{name}"))
}

/// Something that only exists next to source code.
fn is_source(folder: &Path) -> bool {
    const NAMES: [&str; 15] = [
        ".git",
        "src",
        "Cargo.toml",
        "CMakeLists.txt",
        "Makefile",
        "build.gradle",
        "build.gradle.kts",
        "go.mod",
        "meson.build",
        "package.json",
        "pom.xml",
        "pubspec.yaml",
        "pyproject.toml",
        "requirements.txt",
        "setup.py",
    ];
    // Projects of Visual Studio, Xcode, Qt, Pascal and PyInstaller.
    const ENDINGS: [&str; 6] = [".sln", ".slnx", "proj", ".pro", ".lpi", ".spec"];
    fs::read_dir(folder).into_iter().flatten().flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        NAMES.contains(&name.as_str()) || ENDINGS.iter().any(|e| name.ends_with(e))
    })
}

/// Whether the name of a folder only says that a program is in there, but not which one.
fn is_nameless(folder: &Path) -> bool {
    let name = folder.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    name.ends_with("-unpacked")
        || [&RESULTS[..], &MAYBE, &NAMELESS].iter().any(|list| list.contains(&name.as_str()))
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Examines a folder with a finished program.
pub fn inspect(project: &Path, from: &str) -> Draft {
    let from = from.replace('\\', "/");
    let from = from.trim_end_matches('/').trim_start_matches("./");
    let folder = project.join(from);
    let mut draft =
        Draft { from: if from.is_empty() { ".".into() } else { from.into() }, ..Default::default() };

    // One folder per system?
    let children: Vec<String> = fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let named: Vec<(Platform, &String)> =
        children.iter().filter_map(|c| Some((c.parse().ok()?, c))).collect();
    let separate = !named.is_empty() && named.len() * 2 >= children.len();
    let mut programs = Vec::new();
    if separate {
        let detailed = named.iter().any(|(p, _)| p.arch.is_some());
        draft.from = format!("{}/{}", draft.from, if detailed { "{target}" } else { "{os}" });
        for (platform, name) in &named {
            for mut p in find_programs(&folder.join(name), 4) {
                if p.platform.os == platform.os {
                    p.platform.arch = platform.arch.or(p.platform.arch);
                    programs.push(p);
                }
            }
            if platform.arch.is_some() {
                draft.targets.push(*platform);
            }
        }
    } else {
        programs = find_programs(&folder, 4);
    }
    if from.ends_with("target/release") && project.join("Cargo.toml").is_file() {
        draft.exclude = CARGO.map(str::to_owned).to_vec();
        programs.retain(|p| p.depth == 0);
    }

    // The largest program of each system is most likely the one people want to start.
    for os in Os::ALL {
        let of_system = programs.iter().filter(|p| p.platform.os == os);
        if let Some(main) = of_system.max_by_key(|p| (p.depth == 0, p.size)) {
            draft.main.insert(os, main.path.clone());
            draft.targets.push(if os == Os::Macos { Platform::new(os, None) } else { main.platform });
            let details = details(&main.file, os);
            for (value, known) in [
                (&mut draft.name, &details.name),
                (&mut draft.version, &details.version),
                (&mut draft.publisher, &details.publisher),
                (&mut draft.copyright, &details.copyright),
            ] {
                if value.is_empty() {
                    known.clone_into(value);
                }
            }
        }
    }
    let mut seen = BTreeSet::new();
    draft.targets.retain(|t| seen.insert(*t));
    if draft.name.is_empty() {
        // `Pixel Mal/pixelmal.exe`: the folder knows best how the name is written.
        let place = if from.is_empty() || from == "." || is_nameless(&folder) { project } else { &folder };
        let place = place.canonicalize().unwrap_or_default();
        let place = place.file_name().map(|n| pretty(&n.to_string_lossy())).unwrap_or_default();
        let main = draft.main.values().next().map(|p| pretty(p)).unwrap_or_default();
        draft.name = if main.is_empty() || same(&main, &place) { place } else { main };
    }
    if draft.version.is_empty() {
        draft.version = "1.0.0".into();
    }
    let places = if from.is_empty() || from == "." { vec![project] } else { vec![project, &folder] };
    draft.icon = find_icon(project, &places, &draft.name);
    draft.license = find_license(project, &places);
    draft
}

struct Program {
    platform: Platform,
    file: PathBuf,
    /// Relative to the folder.
    path: String,
    depth: usize,
    size: u64,
}

#[derive(Default)]
struct Details {
    name: String,
    version: String,
    publisher: String,
    copyright: String,
}

fn find_programs(folder: &Path, max_depth: usize) -> Vec<Program> {
    let mut found = Vec::new();
    let mut walker = WalkDir::new(folder).min_depth(1).max_depth(max_depth).sort_by_file_name().into_iter();
    while let Some(item) = walker.next() {
        let Ok(item) = item else { continue };
        let file = item.path().to_owned();
        let path = slashes(file.strip_prefix(folder).unwrap_or(&file));
        let depth = item.depth() - 1;
        if item.file_type().is_dir() {
            if path.ends_with(".app") {
                walker.skip_current_dir();
                let platform = Platform::new(Os::Macos, None);
                found.push(Program { platform, file, path, depth, size: u64::MAX });
            }
            continue;
        }
        let Some(platform) = platform_of(&file) else { continue };
        let is_library =
            [".dll", ".so", ".dylib", ".node", ".sys"].iter().any(|e| path.to_lowercase().contains(e));
        if !is_library {
            let size = item.metadata().map_or(0, |m| m.len());
            found.push(Program { platform, file, path, depth, size });
        }
    }
    found
}

/// What a program says about itself.
fn details(program: &Path, os: Os) -> Details {
    match os {
        Os::Windows => windows_details(program),
        Os::Macos => macos_details(program),
        Os::Linux | Os::Freebsd => Details::default(),
    }
}

fn macos_details(bundle: &Path) -> Details {
    let info = macos::read_info(bundle).unwrap_or_default();
    let value = |key: &str| Some(info.get(key)?.as_string()?.trim().to_owned());
    Details {
        name: value("CFBundleDisplayName").or_else(|| value("CFBundleName")).unwrap_or_default(),
        version: value("CFBundleShortVersionString").unwrap_or_default(),
        copyright: value("NSHumanReadableCopyright").unwrap_or_default(),
        ..Default::default()
    }
}

/// Which system a program was compiled for.
fn platform_of(path: &Path) -> Option<Platform> {
    use std::io::Read;
    let mut head = Vec::new();
    fs::File::open(path).ok()?.take(4096).read_to_end(&mut head).ok()?;
    let short = |at: usize| Some(u16::from_le_bytes(head.get(at..at + 2)?.try_into().ok()?));
    let (os, machine) = if head.starts_with(b"MZ") {
        let pe = u32::from_le_bytes(head.get(60..64)?.try_into().ok()?) as usize;
        (Os::Windows, short(pe.checked_add(4)?))
    } else if head.starts_with(b"\x7fELF") {
        (if is_for_freebsd(&head) { Os::Freebsd } else { Os::Linux }, short(18))
    } else if matches!(head.get(..4)?, [0xcf, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe]) {
        (Os::Macos, None)
    } else {
        return None;
    };
    let arch = match machine {
        Some(0xaa64 | 183) => Some(Arch::Arm64),
        Some(0x8664 | 62) => Some(Arch::X64),
        _ => None,
    };
    Some(Platform::new(os, arch.or((os != Os::Macos).then_some(Arch::X64))))
}

/// Programs for Linux and FreeBSD look the same from the outside. Those for FreeBSD say it at the beginning: in their
/// head, by the name of the program that loads them, or in a note.
fn is_for_freebsd(head: &[u8]) -> bool {
    let has = |text: &[u8]| head.windows(text.len()).any(|w| w == text);
    head.get(7) == Some(&9) || has(b"/libexec/ld-elf.so.1\0") || has(b"FreeBSD\0")
}

/// Reads the version details that Windows shows in the file properties.
fn windows_details(path: &Path) -> Details {
    let Ok(bytes) = fs::read(path) else { return Details::default() };
    // Each entry begins with its length, the length of its value and its kind. Then name and value follow as UTF-16, both
    // with zeros at the end. An empty value is missing completely, so the length tells where the next entry begins.
    let value = |name: &str| -> String {
        let key: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let Some(at) = bytes.windows(key.len()).rposition(|w| w == key) else { return String::new() };
        let Some(start) = at.checked_sub(6) else { return String::new() };
        let length = usize::from(u16::from_le_bytes([bytes[start], bytes[start + 1]]));
        let entry = bytes.get(at + key.len()..start + length).unwrap_or_default();
        let units = entry.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c));
        let text: Vec<u16> = units.skip_while(|u| *u == 0).take_while(|u| *u != 0).take(200).collect();
        String::from_utf16_lossy(&text).trim().to_owned()
    };
    let mut version = value("ProductVersion");
    if !version.starts_with(|c: char| c.is_ascii_digit()) {
        version = value("FileVersion");
    }
    // `1.4.0.0` is the usual padding for `1.4.0`.
    if version.split('.').count() == 4 && version.ends_with(".0") {
        version.truncate(version.len() - 2);
    }
    let version = version.split(['+', ' ']).next().unwrap_or_default().to_owned();
    Details {
        name: value("ProductName"),
        version: if version.starts_with(|c: char| c.is_ascii_digit()) { version } else { String::new() },
        publisher: value("CompanyName"),
        copyright: value("LegalCopyright"),
    }
}

/// A square picture with a telling name: that of the program, `icon` or `logo`. The largest one wins.
fn find_icon(project: &Path, places: &[&Path], program: &str) -> Option<String> {
    let mut found = Vec::new();
    for place in places {
        for sub in ["", "assets", "icons", "images", "resources", "res", "img"] {
            for entry in fs::read_dir(place.join(sub)).into_iter().flatten().flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_lowercase();
                let Some((stem, "png" | "ico")) = name.rsplit_once('.') else { continue };
                if !(same(stem, program) || stem.contains("icon") || stem.contains("logo")) {
                    continue;
                }
                if let Some((width, height)) = picture::size(&path)
                    && width == height
                    && let Ok(relative) = path.strip_prefix(project)
                {
                    found.push((width, slashes(relative)));
                }
            }
        }
    }
    // With the same size, the first name in the alphabet is as good as any other.
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().next().map(|(_, path)| path)
}

fn find_license(project: &Path, places: &[&Path]) -> Option<String> {
    const NAMES: [&str; 9] = [
        "license.txt",
        "license",
        "licence.txt",
        "licence",
        "eula.txt",
        "eula",
        "copying",
        "copying.txt",
        "lizenz.txt",
    ];
    let files = |place: &&Path| -> Vec<PathBuf> {
        fs::read_dir(place)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect()
    };
    let files: Vec<PathBuf> = places.iter().flat_map(files).collect();
    let is = |file: &Path, name| file.file_name().is_some_and(|f| f.to_string_lossy().to_lowercase() == name);
    let found = NAMES.iter().find_map(|name| files.iter().find(|f| is(f, *name)))?;
    Some(slashes(found.strip_prefix(project).ok()?))
}

/// Whether two names only differ in the way they are written: `Pixel Mal` and `pixel-mal`.
fn same(a: &str, b: &str) -> bool {
    let plain = |s: &str| -> String { s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() };
    plain(a) == plain(b)
}

/// `acme-notes.exe` becomes `Acme Notes`.
fn pretty(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    let name = [".exe", ".app", ".AppImage"].iter().fold(name, |n, e| n.strip_suffix(e).unwrap_or(n));
    name.split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Draft {
    /// The project file, with short comments for the next steps.
    pub fn to_toml(&self) -> String {
        let text = |s: &str| toml_edit::Value::from(s).to_string();
        let id = suggested_id(&self.publisher, &self.name);
        let mut out = String::from("# Installwerk project. Build it with: installwerk build\n\n[app]\n");
        let _ =
            writeln!(out, "id = {}   # connects updates with installed versions; never change it", text(&id));
        let _ = writeln!(out, "name = {}", text(&self.name));
        let _ = writeln!(out, "version = {}", text(&self.version));
        let _ = writeln!(out, "publisher = {}", text(&self.publisher));
        if !self.copyright.is_empty() {
            let _ = writeln!(out, "copyright = {}", text(&self.copyright));
        }
        if let Some(main) = self.main_value() {
            let _ = writeln!(out, "main = {main}");
        }
        if let Some(icon) = &self.icon {
            let _ = writeln!(out, "icon = {}", text(icon));
        }
        if let Some(license) = &self.license {
            let _ = writeln!(out, "license = {}", text(license));
        }
        let list = |items: &[String]| items.iter().map(|i| text(i)).collect::<Vec<_>>().join(", ");
        let _ = writeln!(out, "\n[[files]]\nfrom = {}", text(&self.from));
        if !self.exclude.is_empty() {
            let _ = writeln!(out, "exclude = [{}]", list(&self.exclude));
        }
        if !self.main.is_empty() {
            out.push_str(
                "\n[shortcuts]\ndesktop = \"optional\"   # true, false, \"optional\" or \"suggested\"\n",
            );
        }
        let targets: Vec<String> = self.targets.iter().map(|t| t.to_string()).collect();
        let is_taken = self.from.split('/').next() == Some("out");
        if !targets.is_empty() || is_taken {
            out.push_str("\n[build]\n");
        }
        if !targets.is_empty() {
            let _ = writeln!(out, "targets = [{}]", list(&targets));
        }
        if is_taken {
            let _ = writeln!(out, "output = {}   # \"out\" is the program itself", text(OTHER_OUTPUT));
        }
        out
    }

    /// One short name if it fits all systems, otherwise one for each.
    fn main_value(&self) -> Option<String> {
        let short = |p: &String| {
            let p = p.strip_suffix(".exe").or_else(|| p.strip_suffix(".app")).unwrap_or(p);
            p.to_owned()
        };
        let names: BTreeSet<String> = self.main.values().map(short).collect();
        let text = |s: &str| toml_edit::Value::from(s).to_string();
        match names.len() {
            0 => None,
            1 => names.first().map(|n| text(n)),
            _ => {
                let list: Vec<String> =
                    self.main.iter().map(|(os, p)| format!("{} = {}", os.key(), text(p))).collect();
                Some(format!("{{ {} }}", list.join(", ")))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Loaded, compile, diagnostic::Severity, files};

    fn write(root: &Path, name: &str, bytes: &[u8]) {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn windows_program(details: &[(&str, &str)]) -> Vec<u8> {
        let mut exe = vec![0; 256];
        exe[..2].copy_from_slice(b"MZ");
        exe[60] = 128;
        exe[128..134].copy_from_slice(b"PE\0\0\x64\x86");
        for (name, value) in details {
            let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
            // The value starts at a multiple of four bytes, and nothing is written for an empty one.
            let padding = usize::from(name.len().is_multiple_of(2));
            let mut value: Vec<u16> = value.encode_utf16().collect();
            if !value.is_empty() {
                value.push(0);
            }
            let length = 2 * (3 + name.len() + padding + value.len());
            let head = [length as u16, value.len() as u16, 1];
            let entry = head.into_iter().chain(name).chain(vec![0; padding]).chain(value);
            exe.extend(entry.flat_map(u16::to_le_bytes));
            exe.resize(exe.len().next_multiple_of(4), 0);
        }
        exe
    }

    fn elf() -> Vec<u8> {
        let mut elf = vec![0; 64];
        elf[..4].copy_from_slice(b"\x7fELF");
        elf[18] = 62;
        elf
    }

    #[test]
    fn a_folder_per_system_is_recognised() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let details =
            [("ProductName", "Acme Notes"), ("ProductVersion", "1.4.0.0"), ("CompanyName", "Acme GmbH")];
        write(root, "dist/windows/acme-notes.exe", &windows_program(&details));
        write(root, "dist/windows/helper.dll", &windows_program(&[]));
        write(root, "dist/linux/acme-notes", &elf());
        write(root, "dist/macos/Acme Notes.app/Contents/Info.plist", b"<plist></plist>");
        write(root, "LICENSE.txt", b"Terms");

        assert_eq!(guess_folder(root).as_deref(), Some("dist"));
        let draft = inspect(root, "dist");
        assert_eq!(draft.from, "dist/{os}");
        assert_eq!((draft.name.as_str(), draft.version.as_str()), ("Acme Notes", "1.4.0"));
        let targets: Vec<String> = draft.targets.iter().map(|t| t.to_string()).collect();
        assert_eq!(targets, ["windows-x64", "macos", "linux-x64"]);

        // The generated file has to pass all checks without a single complaint.
        let text = draft.to_toml();
        let loaded = Loaded::from_text(&root.join("installwerk.toml"), text.clone())
            .unwrap_or_else(|p| panic!("{}\n{text}", p.diagnostic));
        assert_eq!(compile::check(&loaded), [], "{text}");
    }

    /// Many programs are built without them.
    #[test]
    fn missing_details_are_not_taken_from_the_next_entry() {
        let dir = tempfile::tempdir().unwrap();
        let details = [
            ("CompanyName", ""),
            ("FileDescription", "Notes"),
            ("LegalCopyright", ""),
            ("ProductName", "Notes"),
        ];
        write(dir.path(), "notes.exe", &windows_program(&details));
        let found = windows_details(&dir.path().join("notes.exe"));
        assert_eq!(
            (found.name.as_str(), found.publisher, found.copyright),
            ("Notes", String::new(), String::new())
        );
    }

    #[test]
    fn details_of_macos_are_understood_in_every_notation() {
        let dir = tempfile::tempdir().unwrap();
        let text = "<plist version=\"1.0\"><dict><key>CFBundleName</key><!-- a <string>comment</string> -->\
                    <string>Cut &amp; Paste</string><key>CFBundleShortVersionString</key><string>2.1</string>\
                    </dict></plist>";
        let binary = {
            let value = plist::Value::from_reader(std::io::Cursor::new(text)).unwrap();
            let mut out = Vec::new();
            value.to_writer_binary(&mut out).unwrap();
            out
        };
        for (name, bytes) in [("A.app", text.as_bytes()), ("B.app", &binary)] {
            write(dir.path(), &format!("{name}/Contents/Info.plist"), bytes);
            let found = macos_details(&dir.path().join(name));
            assert_eq!((found.name.as_str(), found.version.as_str()), ("Cut & Paste", "2.1"), "{name}");
        }
    }

    #[test]
    fn names_in_every_alphabet_lead_to_a_valid_project() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "记事本/notes", &elf());
        let draft =
            Draft {
                name: "记事本".into(), publisher: "Заметки".into(), ..inspect(dir.path(), "记事本")
            };
        let text = draft.to_toml();
        let loaded = Loaded::from_text(&dir.path().join("installwerk.toml"), text.clone()).unwrap();
        assert_eq!(compile::check(&loaded), [], "{text}");
        let other = Draft { name: "日记".into(), ..draft.clone() }.to_toml();
        let id = |text: &str| text.lines().find(|l| l.starts_with("id")).unwrap().to_owned();
        assert_eq!((id(&text), id(&text) == id(&other)), (id(&draft.to_toml()), false));
    }

    /// Finished programs often have a folder `bin`. Only next to source code it is all there is to install.
    #[test]
    fn a_finished_program_is_not_cut_into_pieces() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Pixel Mal");
        write(&root, "bin/pixelmal", &elf());
        write(&root, "help/index.html", b"<p>");
        write(&root, "License.txt", b"Terms");
        write(&root, "small-icon.png", &png(64));
        write(&root, "pixelmal.png", &png(256));
        write(&root, "wide-logo.png", &[&png(512)[..20], &[0, 0, 0, 9]].concat());
        assert_eq!(guess_folder(&root).as_deref(), Some("."));

        let draft = inspect(dir.path(), "Pixel Mal");
        assert_eq!((draft.name.as_str(), draft.from.as_str()), ("Pixel Mal", "Pixel Mal"));
        assert_eq!(draft.main[&Os::Linux], "bin/pixelmal");
        assert_eq!(draft.icon.as_deref(), Some("Pixel Mal/pixelmal.png"));
        assert_eq!(draft.license.as_deref(), Some("Pixel Mal/License.txt"));
        let inside = inspect(&root, ".");
        assert_eq!((inside.name.as_str(), inside.icon.as_deref()), ("Pixel Mal", Some("pixelmal.png")));

        write(&root, "Makefile", b"all:");
        assert_eq!(guess_folder(&root).as_deref(), Some("bin"));
    }

    /// The tools that the guide names. The project folder is enough to find the finished program.
    #[test]
    fn results_of_usual_tools_are_found() {
        let windows = windows_program(&[]);
        let elf = elf();
        /// Tool, its files, the folder that should be found, and the main program in there.
        type Case<'a> = (&'a str, &'a [(&'a str, &'a [u8])], &'a str, &'a str);
        let tools: [Case; 8] = [
            (
                ".NET",
                &[
                    ("Notes.csproj", b""),
                    ("bin/Debug/net10.0/Notes.exe", &windows),
                    ("bin/Release/net10.0/win-x64/Notes.exe", &windows),
                    ("bin/Release/net10.0/win-x64/publish/Notes.exe", &windows),
                ],
                "bin/Release/net10.0/win-x64/publish",
                "Notes.exe",
            ),
            (
                ".NET without publishing",
                &[
                    ("Notes.sln", b""),
                    ("bin/Debug/a.exe", &windows),
                    ("bin/Release/net10.0/Notes.exe", &windows),
                ],
                "bin/Release/net10.0",
                "Notes.exe",
            ),
            (
                "Electron",
                &[
                    ("package.json", b"{}"),
                    ("dist/Notes Setup 1.0.0.exe", &windows),
                    ("dist/win-unpacked/Notes.exe", &windows),
                    ("dist/win-unpacked/resources/app.asar", b""),
                ],
                "dist/win-unpacked",
                "Notes.exe",
            ),
            (
                "Flutter",
                &[
                    ("pubspec.yaml", b""),
                    ("build/windows/x64/runner/Release/notes.exe", &windows),
                    ("build/windows/x64/runner/Debug/notes.exe", &windows),
                ],
                "build/windows/x64/runner/Release",
                "notes.exe",
            ),
            (
                "Rust",
                &[
                    ("Cargo.toml", b""),
                    ("target/release/notes", &elf),
                    ("target/release/notes.d", b""),
                    ("target/release/.cargo-lock", b""),
                    ("target/release/build/helper", &elf),
                ],
                "target/release",
                "notes",
            ),
            (
                "PyInstaller",
                &[
                    ("notes.py", b""),
                    ("notes.spec", b""),
                    ("build/notes/notes.pkg", b""),
                    ("dist/notes/notes.exe", &windows),
                    ("dist/notes/_internal/python.dll", &windows),
                ],
                "dist/notes",
                "notes.exe",
            ),
            (
                "Java",
                &[("lib/app/notes.jar", b""), ("lib/runtime/release", b""), ("bin/notes", &elf)],
                ".",
                "bin/notes",
            ),
            ("one folder per system", &[("dist/windows/notes.exe", &windows)], "dist", "notes.exe"),
        ];
        for (tool, files, folder, main) in tools {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("Notes");
            for (name, bytes) in files {
                write(&root, name, bytes);
            }
            let guess = guess_folder(&root).unwrap_or_else(|| panic!("{tool}: nothing found"));
            assert_eq!(guess, folder, "{tool}");
            let draft = inspect(&root, &guess);
            assert_eq!(draft.main.values().collect::<Vec<_>>(), [main], "{tool}");
            assert!(same(&draft.name, "notes"), "{tool}: {}", draft.name);
            // Whoever chooses the inner folder gets the same project.
            let home = if folder == "." { dir.path() } else { &root };
            assert_eq!(home_of(&root.join(folder).components().collect::<PathBuf>()), Some(home), "{tool}");
            let loaded = Loaded::from_text(&root.join("installwerk.toml"), draft.to_toml()).unwrap();
            let messages = compile::check(&loaded);
            assert!(messages.iter().all(|m| m.severity == Severity::Hint), "{tool}: {messages:?}");
            if tool == "Rust" {
                let found = files::collect(&loaded, &loaded.project.files[0], "", draft.targets[0], "1");
                let paths: Vec<String> = found.unwrap().into_iter().map(|f| f.path).collect();
                assert_eq!(paths, ["{app}/notes"], "only the program");
            }
        }
    }

    #[test]
    fn added_files_go_where_people_expect_them() {
        let known = [("Pixel Mal", "{app}"), ("Pixel Mal/lib", "{app}/libraries"), ("dist/{os}", "{app}")];
        let known = known.map(|(from, to)| (from.to_owned(), to.to_owned()));
        for (new, is_folder, target) in [
            ("Pixel Mal/help", true, Some("{app}/help")),
            ("Pixel Mal/help/index.html", false, Some("{app}/help")),
            ("Pixel Mal/README.txt", false, None),
            ("Pixel Mal/lib/extra", true, Some("{app}/libraries/extra")),
            ("Pixel Malen", true, Some("{app}/Pixel Malen")),
            ("manual", true, Some("{app}/manual")),
            ("../shared/fonts", true, Some("{app}/fonts")),
            ("assets/settings.ini", false, None),
            ("dist/windows", true, None),
            ("bin", true, None),
        ] {
            assert_eq!(target_for(&known, new, is_folder).as_deref(), target, "{new}");
        }
        assert_eq!(target_for(&[], "Pixel Mal", true), None, "the first folder is the program");
        let all = [(".".to_owned(), "{app}".to_owned())];
        assert_eq!(target_for(&all, "help", true).as_deref(), Some("{app}/help"));
    }

    /// The usual folder for the installers may be the one with the program.
    #[test]
    fn installers_do_not_end_up_in_the_program() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "out/notes", &elf());
        let text = inspect(dir.path(), "out").to_toml();
        let check = |text: String| {
            compile::check(&Loaded::from_text(&dir.path().join("installwerk.toml"), text).unwrap())
        };
        assert!(check(text.clone()).iter().all(|d| d.severity == Severity::Hint), "{text}");
        let worse = text.lines().filter(|l| !l.starts_with("output")).collect::<Vec<_>>().join("\n");
        let messages = check(worse);
        let warning = messages.iter().find(|d| d.severity == Severity::Warning).expect("a warning");
        assert_eq!(warning.field, "build.output");
        assert_eq!(warning.fix.as_ref().unwrap().value, "\"installers\"");
    }

    /// The first bytes of a square picture.
    fn png(edge: u32) -> Vec<u8> {
        let mut head = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        head.extend([edge.to_be_bytes(), edge.to_be_bytes()].concat());
        head
    }

    #[test]
    fn a_single_folder_reveals_its_system() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "publish/my_tool", &elf());
        write(dir.path(), "publish/data/readme.md", b"hello");
        let draft = inspect(dir.path(), "publish/");
        assert_eq!((draft.name.as_str(), draft.from.as_str()), ("My Tool", "publish"));
        assert_eq!(draft.targets, ["linux-x64".parse().unwrap()]);
        let loaded = Loaded::from_text(&dir.path().join("installwerk.toml"), draft.to_toml()).unwrap();
        assert!(compile::check(&loaded).iter().all(|d| d.severity == Severity::Hint));
    }
}
