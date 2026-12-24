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

/// Common libraries and the packages that contain them: on Debian and Ubuntu, Arch, Void, and Solus. Without a name,
/// the library does not exist there.
const KNOWN: [(&str, [&str; 4]); 58] = [
    ("libasound.so.2", ["libasound2", "alsa-lib", "alsa-lib", "alsa-lib"]),
    ("libatk-1.0.so.0", ["libatk1.0-0", "at-spi2-core", "atk", "at-spi2"]),
    ("libatk-bridge-2.0.so.0", ["libatk-bridge2.0-0", "at-spi2-core", "at-spi2-atk", "at-spi2"]),
    ("libatspi.so.0", ["libatspi2.0-0", "at-spi2-core", "at-spi2-core", "at-spi2"]),
    (
        "libayatana-appindicator3.so.1",
        [
            "libayatana-appindicator3-1",
            "libayatana-appindicator",
            "libayatana-appindicator",
            "libayatana-appindicator",
        ],
    ),
    ("libbz2.so.1.0", ["libbz2-1.0", "bzip2", "", "bzip2"]),
    ("libcairo.so.2", ["libcairo2", "cairo", "cairo", "libcairo"]),
    ("libcrypto.so.3", ["libssl3", "openssl-3", "libcrypto3", "openssl"]),
    ("libcups.so.2", ["libcups2", "libcups", "libcups", "cups"]),
    ("libcurl.so.4", ["libcurl4", "curl", "libcurl", "curl"]),
    ("libdbus-1.so.3", ["libdbus-1-3", "dbus", "dbus-libs", "dbus"]),
    ("libdrm.so.2", ["libdrm2", "libdrm", "libdrm", "libdrm"]),
    ("libEGL.so.1", ["libegl1", "libglvnd", "libglvnd", "libglvnd"]),
    ("libexpat.so.1", ["libexpat1", "expat", "expat", "expat"]),
    ("libfontconfig.so.1", ["libfontconfig1", "fontconfig", "fontconfig", "fontconfig"]),
    ("libfreetype.so.6", ["libfreetype6", "freetype2", "freetype", "freetype2"]),
    ("libfuse.so.2", ["libfuse2", "fuse2", "fuse", "fuse2"]),
    ("libgbm.so.1", ["libgbm1", "mesa", "libgbm", "mesalib"]),
    ("libgcc_s.so.1", ["libgcc-s1", "libgcc", "libgcc", "libgcc"]),
    ("libgdk-3.so.0", ["libgtk-3-0", "gtk3", "gtk+3", "libgtk-3"]),
    ("libgdk_pixbuf-2.0.so.0", ["libgdk-pixbuf-2.0-0", "gdk-pixbuf2", "gdk-pixbuf", "gdk-pixbuf"]),
    ("libgio-2.0.so.0", ["libglib2.0-0", "glib2", "glib", "glib2"]),
    ("libGL.so.1", ["libgl1", "libglvnd", "libglvnd", "libglvnd"]),
    ("libglib-2.0.so.0", ["libglib2.0-0", "glib2", "glib", "glib2"]),
    ("libgobject-2.0.so.0", ["libglib2.0-0", "glib2", "glib", "glib2"]),
    ("libgtk-3.so.0", ["libgtk-3-0", "gtk3", "gtk+3", "libgtk-3"]),
    ("libgtk-4.so.1", ["libgtk-4-1", "gtk4", "gtk4", "libgtk-4"]),
    (
        "libjavascriptcoregtk-4.1.so.0",
        ["libjavascriptcoregtk-4.1-0", "webkit2gtk-4.1", "libwebkit2gtk41", "javascriptcore-gtk41"],
    ),
    ("liblzma.so.5", ["liblzma5", "xz", "liblzma", "xz"]),
    ("libnotify.so.4", ["libnotify4", "libnotify", "libnotify", "libnotify"]),
    ("libnspr4.so", ["libnspr4", "nspr", "nspr", "libnspr"]),
    ("libnss3.so", ["libnss3", "nss", "nss", "libnss"]),
    ("libopenal.so.1", ["libopenal1", "openal", "libopenal", "openal-soft"]),
    ("libpango-1.0.so.0", ["libpango-1.0-0", "pango", "pango", "pango"]),
    ("libpangocairo-1.0.so.0", ["libpangocairo-1.0-0", "pango", "pango", "pango"]),
    ("libpng16.so.16", ["libpng16-16", "libpng", "libpng", "libpng"]),
    ("libpulse.so.0", ["libpulse0", "libpulse", "libpulseaudio", "pulseaudio"]),
    ("libSDL2-2.0.so.0", ["libsdl2-2.0-0", "sdl2-compat", "SDL2", "sdl2"]),
    ("libsecret-1.so.0", ["libsecret-1-0", "libsecret", "libsecret", "libsecret"]),
    ("libsoup-3.0.so.0", ["libsoup-3.0-0", "libsoup3", "libsoup3", "libsoup3"]),
    ("libsqlite3.so.0", ["libsqlite3-0", "sqlite", "sqlite", "sqlite3"]),
    ("libssl.so.3", ["libssl3", "openssl-3", "libssl3", "openssl"]),
    ("libstdc++.so.6", ["libstdc++6", "libstdc++", "libstdc++", "libstdc++"]),
    ("libsystemd.so.0", ["libsystemd0", "systemd-libs", "", "systemd"]),
    ("libudev.so.1", ["libudev1", "systemd-libs", "eudev-libudev", "systemd"]),
    ("libusb-1.0.so.0", ["libusb-1.0-0", "libusb", "libusb", "libusb"]),
    ("libvulkan.so.1", ["libvulkan1", "vulkan-icd-loader", "vulkan-loader", "vulkan"]),
    ("libwayland-client.so.0", ["libwayland-client0", "wayland", "wayland", "wayland"]),
    (
        "libwebkit2gtk-4.1.so.0",
        ["libwebkit2gtk-4.1-0", "webkit2gtk-4.1", "libwebkit2gtk41", "libwebkit-gtk41"],
    ),
    ("libX11.so.6", ["libx11-6", "libx11", "libX11", "libx11"]),
    ("libxcb.so.1", ["libxcb1", "libxcb", "libxcb", "libxcb"]),
    ("libXcomposite.so.1", ["libxcomposite1", "libxcomposite", "libXcomposite", "libxcomposite"]),
    ("libXext.so.6", ["libxext6", "libxext", "libXext", "libxext"]),
    ("libXi.so.6", ["libxi6", "libxi", "libXi", "libxi"]),
    ("libxkbcommon.so.0", ["libxkbcommon0", "libxkbcommon", "libxkbcommon", "libxkbcommon"]),
    ("libXrandr.so.2", ["libxrandr2", "libxrandr", "libXrandr", "libxrandr"]),
    ("libXtst.so.6", ["libxtst6", "libxtst", "libXtst", "libxtst"]),
    ("libz.so.1", ["zlib1g", "zlib", "zlib", "zlib"]),
];

/// The package that contains a library. Some package managers find it themselves.
pub fn package_of(library: &str, format: Format) -> Option<&'static str> {
    let column = match format {
        Format::Deb => 0,
        Format::Pacman => 1,
        Format::Xbps => 2,
        Format::Eopkg => 3,
        _ => return None,
    };
    KNOWN.iter().find(|(name, _)| *name == library).map(|(_, names)| names[column]).filter(|n| !n.is_empty())
}

/// What the programs of a package need from the system.
#[derive(Debug, Default)]
pub struct Needs {
    /// All libraries that are not a part of the package.
    pub libraries: BTreeSet<String>,
    /// Whether they were built for the C library that nearly every Linux has, but not Alpine.
    pub glibc: bool,
}

impl Needs {
    /// `all` includes the libraries that belong to every system.
    pub fn of(tree: &Tree, target: Platform, all: bool) -> Needs {
        let mut libraries = BTreeSet::new();
        let (mut glibc, mut musl) = (false, false);
        for (path, node) in &tree.nodes {
            let Node::File { content: Content::File(source), executable } = node else { continue };
            if !*executable && !path.contains(".so") {
                continue;
            }
            // Whatever cannot be read is no program.
            let Ok((arch, names)) = needs(source) else { continue };
            // Some projects bring programs for other systems along. The head of a program does not name the system,
            // but each of them has a C library of its own.
            let has = |wanted: &str| names.iter().any(|name| name == wanted);
            let other = if target.os == Os::Freebsd { has("libc.so.6") } else { has("libc.so.7") };
            if other || (target.arch.is_some() && arch != target.arch) {
                continue;
            }
            glibc |= has("libc.so.6");
            musl |= has("libc.so") || names.iter().any(|name| name.starts_with("libc.musl"));
            libraries.extend(names);
        }
        // Whoever has built something for Alpine Linux knows about the difference.
        let glibc = glibc && !musl;
        let own: BTreeSet<&str> = tree.nodes.keys().filter_map(|p| p.rsplit('/').next()).collect();
        let basic = |name: &str| !all && BASIC.iter().any(|b| name.starts_with(b));
        libraries.retain(|n| !own.contains(n.as_str()) && !basic(n));
        Needs { libraries, glibc }
    }
}

/// The processor and the libraries that a program for Linux or FreeBSD names in its head.
fn needs(path: &Path) -> Result<(Option<Arch>, Vec<String>)> {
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
    let alone = Ok((arch, Vec::new()));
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
    let names = entries.iter().filter(|(tag, _)| *tag == 1).filter_map(|(_, at)| text(*at));
    Ok((arch, names.collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_sorted_and_has_no_doubles() {
        let key = |i: usize| KNOWN[i].0.to_lowercase();
        assert!((1..KNOWN.len()).all(|i| key(i - 1) < key(i)));
        assert_eq!(package_of("libz.so.1", Format::Deb), Some("zlib1g"));
        assert_eq!(package_of("libX11.so.6", Format::Eopkg), Some("libx11"));
        assert_eq!(package_of("libsystemd.so.0", Format::Xbps), None, "Void does without it");
        assert_eq!(package_of("libz.so.1", Format::Rpm), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn reads_what_a_real_program_needs() {
        let (arch, names) = needs(&std::env::current_exe().unwrap()).unwrap();
        assert_eq!(arch, Some(Arch::compiled()));
        assert!(names.iter().any(|n| n == "libc.so.6"), "{names:?}");
    }

    /// The smallest file that names a processor and some libraries.
    fn program(machine: u16, libraries: &[&str]) -> Vec<u8> {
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
            std::fs::write(&path, program(machine, libraries)).unwrap();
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
        std::fs::write(&path, program(62, &["libc.musl-x86_64.so.1", "libz.so.1"])).unwrap();
        tree.add("alpine", Node::File { content: Content::File(path), executable: true });
        assert!(!Needs::of(&tree, "linux-x64".parse().unwrap(), false).glibc);
    }

    #[test]
    fn other_files_are_no_programs() {
        assert!(needs(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).is_err());
    }
}
