//! Looking at a folder and writing a first project file for it.

use crate::compile::slug;
use installwerk_core::{Arch, Os, Platform};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::Path,
};
use walkdir::WalkDir;

/// What a project file needs, filled in as far as possible.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    /// Folder with the finished program, relative to the project folder.
    pub from: String,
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

/// Folder names that usually contain the finished program.
const USUAL: [&str; 7] = ["dist", "publish", "bin", "release", "build", "app", "target/release"];

/// The most likely folder with the finished program.
pub fn guess_folder(project: &Path) -> Option<&'static str> {
    USUAL.into_iter().find(|name| {
        let folder = project.join(name);
        folder.is_dir()
            && WalkDir::new(folder).max_depth(3).into_iter().flatten().any(|f| f.file_type().is_file())
    })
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
            let mut found = find_programs(&folder.join(name), Some(platform.os));
            for p in &mut found {
                p.platform.arch = platform.arch.or(p.platform.arch);
            }
            programs.extend(found);
            if platform.arch.is_some() {
                draft.targets.push(*platform);
            }
        }
    } else {
        programs = find_programs(&folder, None);
    }

    // The largest program of each system is most likely the one people want to start.
    for os in Os::ALL {
        let of_system = programs.iter().filter(|p| p.platform.os == os);
        if let Some(main) = of_system.max_by_key(|p| (p.depth == 0, p.size)) {
            draft.main.insert(os, main.path.clone());
            draft.targets.push(if os == Os::Macos { Platform::new(os, None) } else { main.platform });
            for (value, known) in [
                (&mut draft.name, &main.details.name),
                (&mut draft.version, &main.details.version),
                (&mut draft.publisher, &main.details.publisher),
                (&mut draft.copyright, &main.details.copyright),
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
        let fallback = project.canonicalize().ok();
        let fallback =
            fallback.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
        let base = draft.main.values().next().cloned().or(fallback).unwrap_or_default();
        draft.name = pretty(&base);
    }
    if draft.version.is_empty() {
        draft.version = "1.0.0".into();
    }
    draft.icon = find_icon(project);
    draft.license = ["LICENSE.txt", "LICENSE", "LICENCE.txt", "EULA.txt", "COPYING"]
        .into_iter()
        .find(|n| project.join(n).is_file())
        .map(str::to_owned);
    draft
}

struct Program {
    platform: Platform,
    /// Relative to the folder.
    path: String,
    depth: usize,
    size: u64,
    details: Details,
}

#[derive(Default)]
struct Details {
    name: String,
    version: String,
    publisher: String,
    copyright: String,
}

fn find_programs(folder: &Path, only: Option<Os>) -> Vec<Program> {
    let mut found = Vec::new();
    let mut walker = WalkDir::new(folder).min_depth(1).max_depth(4).sort_by_file_name().into_iter();
    while let Some(item) = walker.next() {
        let Ok(item) = item else { continue };
        let relative = item.path().strip_prefix(folder).unwrap_or(item.path());
        let path = relative.to_string_lossy().replace('\\', "/");
        let depth = item.depth() - 1;
        if item.file_type().is_dir() {
            if path.ends_with(".app") {
                walker.skip_current_dir();
                let plist = fs::read_to_string(item.path().join("Contents/Info.plist")).unwrap_or_default();
                let value = |key: &str| {
                    let rest = plist.split_once(&format!("<key>{key}</key>"))?.1;
                    let text = rest.split_once("<string>")?.1.split_once("</string>")?.0;
                    Some(text.trim().to_owned())
                };
                let details = Details {
                    name: value("CFBundleDisplayName").or_else(|| value("CFBundleName")).unwrap_or_default(),
                    version: value("CFBundleShortVersionString").unwrap_or_default(),
                    copyright: value("NSHumanReadableCopyright").unwrap_or_default(),
                    ..Default::default()
                };
                let platform = Platform::new(Os::Macos, None);
                found.push(Program { platform, path, depth, size: u64::MAX, details });
            }
            continue;
        }
        let Some(platform) = platform_of(item.path()) else { continue };
        let is_library =
            [".dll", ".so", ".dylib", ".node", ".sys"].iter().any(|e| path.to_lowercase().contains(e));
        if is_library || only.is_some_and(|os| os != platform.os) {
            continue;
        }
        let details =
            if platform.os == Os::Windows { windows_details(item.path()) } else { Details::default() };
        let size = item.metadata().map_or(0, |m| m.len());
        found.push(Program { platform, path, depth, size, details });
    }
    found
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
        (Os::Linux, short(18))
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

/// Reads the version details that Windows shows in the file properties.
fn windows_details(path: &Path) -> Details {
    let Ok(bytes) = fs::read(path) else { return Details::default() };
    // The entries are stored as UTF-16 text: name, zero, padding, value, zero.
    let value = |name: &str| -> String {
        let key: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let Some(at) = bytes.windows(key.len()).rposition(|w| w == key) else { return String::new() };
        let units = bytes[at + key.len()..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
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

/// A square PNG with a telling name.
fn find_icon(project: &Path) -> Option<String> {
    let square = |path: &Path| {
        use std::io::Read;
        let mut head = [0; 24];
        fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok()
            && head[..8] == *b"\x89PNG\r\n\x1a\n"
            && head[16..20] == head[20..24]
    };
    let mut found: Vec<(u64, String)> = ["", "assets", "icons", "images", "resources", "res", "img"]
        .iter()
        .flat_map(|sub| fs::read_dir(project.join(sub)).into_iter().flatten().flatten())
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            name.ends_with(".png") && (name.contains("icon") || name.contains("logo")) && square(&e.path())
        })
        .filter_map(|e| {
            let relative = e.path().strip_prefix(project).ok()?.to_string_lossy().replace('\\', "/");
            Some((e.metadata().ok()?.len(), relative))
        })
        .collect();
    found.sort();
    found.pop().map(|(_, path)| path)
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
        let id = match (slug(&self.publisher), slug(&self.name)) {
            (p, n) if p.is_empty() || p == n => n,
            (p, n) => format!("{p}.{n}"),
        };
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
        let _ = writeln!(out, "\n[[files]]\nfrom = {}", text(&self.from));
        if !self.main.is_empty() {
            out.push_str(
                "\n[shortcuts]\ndesktop = \"optional\"   # true, false, \"optional\" or \"suggested\"\n",
            );
        }
        if !self.targets.is_empty() {
            let list: Vec<String> = self.targets.iter().map(|t| text(&t.to_string())).collect();
            let _ = writeln!(out, "\n[build]\ntargets = [{}]", list.join(", "));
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
    use crate::{Loaded, compile, diagnostic::Severity};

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
            exe.extend(format!("{name}\0\0{value}\0").encode_utf16().flat_map(u16::to_le_bytes));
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

        assert_eq!(guess_folder(root), Some("dist"));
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
