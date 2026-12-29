//! Finding programs and what they say about themselves.

use super::slashes;
use crate::macos;
use installwerk_core::{Arch, Os, Platform};
use std::{
    fs,
    path::{Path, PathBuf},
};
use walkdir::WalkDir;

pub struct Program {
    pub platform: Platform,
    pub file: PathBuf,
    /// Relative to the folder.
    pub path: String,
    pub depth: usize,
    pub size: u64,
}

#[derive(Default)]
pub struct Details {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub copyright: String,
}

/// All programs in a folder, but no libraries.
pub fn find_programs(folder: &Path, max_depth: usize) -> Vec<Program> {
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
pub fn details(program: &Path, os: Os) -> Details {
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
