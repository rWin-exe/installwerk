//! Finds out which libraries of the system the programs of a package need.

use super::{Node, Tree};
use crate::project::Format;
use anyhow::{Result, ensure};
use installwerk_core::{Arch, Os, Platform, container::Content};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// Libraries that belong to the C library, which is a requirement of its own.
const BASIC: [&str; 9] = [
    "ld-linux",
    "libc.so",
    "libm.so",
    "libdl.so",
    "libpthread.so",
    "librt.so",
    "libutil.so",
    "libresolv.so",
    "libmvec.so",
];

/// Common libraries and the packages that contain them, one line for each library.
const KNOWN: &str = include_str!("libraries.txt");

/// The package that contains a library. Some package managers find it themselves.
pub fn package_of(library: &str, format: Format) -> Option<&'static str> {
    let column = match format {
        Format::Deb => 1,
        Format::Pacman => 2,
        Format::Xbps => 3,
        Format::Eopkg => 4,
        Format::Pisi => 5,
        Format::Gpkg => 6,
        _ => return None,
    };
    let mut lines = KNOWN.lines().map(str::split_whitespace);
    lines.find(|words| words.clone().next() == Some(library))?.nth(column).filter(|name| *name != "-")
}

/// A program or a library, as its head describes it.
#[derive(Debug, Default)]
pub struct Program {
    pub arch: Option<Arch>,
    /// The name by which other programs know a library.
    pub name: String,
    /// Where it looks for its libraries first, for example `$ORIGIN/lib`.
    pub folders: String,
    pub libraries: Vec<String>,
}

/// What the programs of a package need from the system.
#[derive(Debug, Default)]
pub struct Needs {
    /// All libraries that are not a part of the package.
    pub libraries: BTreeSet<String>,
    /// Whether they were built for the C library that nearly every Linux has, but not Alpine.
    pub glibc: bool,
    /// All programs for this system with their paths.
    pub programs: Vec<(String, Program)>,
}

impl Needs {
    /// `all` includes the libraries that belong to every system.
    pub fn of(tree: &Tree, target: Platform, all: bool) -> Needs {
        let (mut libraries, mut programs) = (BTreeSet::new(), Vec::new());
        let (mut glibc, mut musl) = (false, false);
        for (path, node) in &tree.nodes {
            let Node::File { content: Content::File(source), executable } = node else { continue };
            if !*executable && !path.contains(".so") {
                continue;
            }
            // Whatever cannot be read is no program.
            let Ok(program) = program(source) else { continue };
            let names = &program.libraries;
            // Some projects bring programs for other systems along. The head of a program does not name the system,
            // but each of them has a C library of its own.
            let has = |wanted: &str| names.iter().any(|name| name == wanted);
            let other = if target.os == Os::Freebsd { has("libc.so.6") } else { has("libc.so.7") };
            if other || (target.arch.is_some() && program.arch != target.arch) {
                continue;
            }
            glibc |= has("libc.so.6");
            musl |= has("libc.so") || names.iter().any(|name| name.starts_with("libc.musl"));
            libraries.extend(names.iter().cloned());
            programs.push((path.clone(), program));
        }
        // Whoever has built something for Alpine Linux knows about the difference.
        let glibc = glibc && !musl;
        let own: BTreeSet<&str> = tree.nodes.keys().filter_map(|p| p.rsplit('/').next()).collect();
        let basic = |name: &str| !all && BASIC.iter().any(|b| name.starts_with(b));
        libraries.retain(|n| !own.contains(n.as_str()) && !basic(n));
        Needs { libraries, glibc, programs }
    }
}

/// Reads the head of a program for Linux or FreeBSD.
fn program(path: &Path) -> Result<Program> {
    let mut file = File::open(path)?;
    let mut read = |from: u64, len: u64| -> Result<Vec<u8>> {
        ensure!(len < 1 << 24, "damaged");
        file.seek(SeekFrom::Start(from))?;
        let mut data = vec![0; len as usize];
        file.read_exact(&mut data)?;
        Ok(data)
    };
    let int = |data: &[u8], at: usize| u64::from_le_bytes(data[at..at + 8].try_into().expect("eight bytes"));
    let head = read(0, 64)?;
    ensure!(head.starts_with(b"\x7fELF\x02\x01"), "not a program with 64 bits");
    let arch = match u16::from_le_bytes([head[18], head[19]]) {
        62 => Some(Arch::X64),
        183 => Some(Arch::Arm64),
        _ => None,
    };
    let alone = Ok(Program { arch, ..Program::default() });
    let count = u64::from(u16::from_le_bytes([head[56], head[57]]));
    let segments = read(int(&head, 32), count * 56)?;
    // Kind, position in the file, address, size.
    let segments: Vec<[u64; 4]> = segments
        .as_chunks::<56>()
        .0
        .iter()
        .map(|s| [int(s, 0) & 0xffff_ffff, int(s, 8), int(s, 16), int(s, 32)])
        .collect();
    let Some(dynamic) = segments.iter().find(|s| s[0] == 2) else { return alone };
    let entries = read(dynamic[1], dynamic[3])?;
    let entries: Vec<(u64, u64)> = entries
        .as_chunks::<16>()
        .0
        .iter()
        .map(|e| (int(e, 0), int(e, 8)))
        .take_while(|(tag, _)| *tag != 0)
        .collect();
    let value = |wanted: u64| entries.iter().find(|(tag, _)| *tag == wanted).map(|(_, value)| *value);
    let (Some(address), Some(size)) = (value(5), value(10)) else { return alone };
    let holds = |s: &&[u64; 4]| s[0] == 1 && (s[2]..s[2].saturating_add(s[3])).contains(&address);
    let Some(segment) = segments.iter().find(holds) else { return alone };
    let texts = read(segment[1] + address - segment[2], size)?;
    let text = |at: u64| {
        let rest = texts.get(at as usize..)?;
        Some(String::from_utf8_lossy(rest.split(|b| *b == 0).next()?).into_owned())
    };
    let named = |wanted: u64| value(wanted).and_then(text).unwrap_or_default();
    // The newer way of naming folders comes before the older one.
    let folders = Some(named(29)).filter(|folders| !folders.is_empty()).unwrap_or_else(|| named(15));
    let libraries = entries.iter().filter(|(tag, _)| *tag == 1).filter_map(|(_, at)| text(*at)).collect();
    Ok(Program { arch, name: named(14), folders, libraries })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_sorted_and_has_no_doubles() {
        let lines = KNOWN.lines().skip_while(|line| line.starts_with('#'));
        let words: Vec<Vec<&str>> = lines.map(|line| line.split_whitespace().collect()).collect();
        assert!(words.iter().all(|words| words.len() == 7));
        assert!(words.windows(2).all(|pair| pair[0][0].to_lowercase() < pair[1][0].to_lowercase()));
        assert_eq!(package_of("libz.so.1", Format::Deb), Some("zlib1g"));
        assert_eq!(package_of("libX11.so.6", Format::Eopkg), Some("libx11"));
        assert_eq!(package_of("libgtk-4.so.1", Format::Gpkg), Some("gui-libs/gtk:4"));
        assert_eq!(package_of("libpulse.so.0", Format::Pisi), Some("pulseaudio-libs"));
        assert_eq!(package_of("libsystemd.so.0", Format::Xbps), None, "Void does without it");
        assert_eq!(package_of("libz.so.1", Format::Rpm), None);
        assert_eq!(package_of("library", Format::Deb), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn reads_what_a_real_program_needs() {
        let found = program(&std::env::current_exe().unwrap()).unwrap();
        assert_eq!(found.arch, Some(Arch::compiled()));
        assert!(found.libraries.iter().any(|n| n == "libc.so.6"), "{found:?}");
    }

    /// The smallest file that names a processor and some libraries.
    fn build(machine: u16, libraries: &[&str]) -> Vec<u8> {
        let mut texts = vec![0];
        let mut entries: Vec<(u64, u64)> = Vec::new();
        for name in libraries {
            entries.push((1, texts.len() as u64));
            texts.extend_from_slice(name.as_bytes());
            texts.push(0);
        }
        let start = 64 + 2 * 56;
        let end = start + (entries.len() as u64 + 3) * 16;
        entries.extend([(5, end), (10, texts.len() as u64), (0, 0)]);
        let mut out = b"\x7fELF\x02\x01".to_vec();
        out.resize(64, 0);
        out[18..20].copy_from_slice(&machine.to_le_bytes());
        out[32] = 64;
        out[56] = 2;
        for (kind, from, size) in [(1u64, 0, end + texts.len() as u64), (2, start, end - start)] {
            for value in [kind, from, from, from, size, size, 0] {
                out.extend(value.to_le_bytes());
            }
        }
        out.extend(
            entries.iter().flat_map(|(tag, value)| [tag.to_le_bytes(), value.to_le_bytes()]).flatten(),
        );
        out.extend(texts);
        out
    }

    #[test]
    fn programs_for_other_systems_do_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let mut tree = Tree::default();
        for (name, machine, libraries) in [
            ("linux", 62, &["libc.so.6", "libX11.so.6"][..]),
            ("linux-arm", 183, &["libc.so.6", "libm.so.6", "libarm.so.1"]),
            ("freebsd", 62, &["libc.so.7", "libthr.so.3"]),
        ] {
            let path = dir.path().join(name);
            std::fs::write(&path, build(machine, libraries)).unwrap();
            tree.add(name, Node::File { content: Content::File(path), executable: true });
        }
        let of = |target: &str, all| Needs::of(&tree, target.parse().unwrap(), all);
        let list = |needs: &Needs| needs.libraries.iter().cloned().collect::<Vec<_>>().join(" ");
        assert_eq!(list(&of("linux-x64", false)), "libX11.so.6");
        assert_eq!(list(&of("linux-arm64", false)), "libarm.so.1");
        assert_eq!(list(&of("freebsd-x64", true)), "libc.so.7 libthr.so.3");
        assert!(of("linux-x64", false).glibc && !of("freebsd-x64", true).glibc);

        // The program itself was built for Alpine Linux and brings one for others along.
        let path = dir.path().join("alpine");
        std::fs::write(&path, build(62, &["libc.musl-x86_64.so.1", "libz.so.1"])).unwrap();
        tree.add("alpine", Node::File { content: Content::File(path), executable: true });
        assert!(!Needs::of(&tree, "linux-x64".parse().unwrap(), false).glibc);
    }

    #[test]
    fn other_files_are_no_programs() {
        assert!(program(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).is_err());
    }
}
