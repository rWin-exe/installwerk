//! Finds out which libraries of the system the programs of a package need.

use super::{Node, Tree};
use anyhow::{Result, ensure};
use installwerk_core::container::Content;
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

/// Common libraries and the packages of Debian and Ubuntu that contain them.
const DEBIAN: [(&str, &str); 58] = [
    ("libasound.so.2", "libasound2"),
    ("libatk-1.0.so.0", "libatk1.0-0"),
    ("libatk-bridge-2.0.so.0", "libatk-bridge2.0-0"),
    ("libatspi.so.0", "libatspi2.0-0"),
    ("libayatana-appindicator3.so.1", "libayatana-appindicator3-1"),
    ("libbz2.so.1.0", "libbz2-1.0"),
    ("libcairo.so.2", "libcairo2"),
    ("libcrypto.so.3", "libssl3"),
    ("libcups.so.2", "libcups2"),
    ("libcurl.so.4", "libcurl4"),
    ("libdbus-1.so.3", "libdbus-1-3"),
    ("libdrm.so.2", "libdrm2"),
    ("libEGL.so.1", "libegl1"),
    ("libexpat.so.1", "libexpat1"),
    ("libfontconfig.so.1", "libfontconfig1"),
    ("libfreetype.so.6", "libfreetype6"),
    ("libfuse.so.2", "libfuse2"),
    ("libgbm.so.1", "libgbm1"),
    ("libgcc_s.so.1", "libgcc-s1"),
    ("libgdk-3.so.0", "libgtk-3-0"),
    ("libgdk_pixbuf-2.0.so.0", "libgdk-pixbuf-2.0-0"),
    ("libgio-2.0.so.0", "libglib2.0-0"),
    ("libGL.so.1", "libgl1"),
    ("libglib-2.0.so.0", "libglib2.0-0"),
    ("libgobject-2.0.so.0", "libglib2.0-0"),
    ("libgtk-3.so.0", "libgtk-3-0"),
    ("libgtk-4.so.1", "libgtk-4-1"),
    ("libjavascriptcoregtk-4.1.so.0", "libjavascriptcoregtk-4.1-0"),
    ("liblzma.so.5", "liblzma5"),
    ("libnotify.so.4", "libnotify4"),
    ("libnspr4.so", "libnspr4"),
    ("libnss3.so", "libnss3"),
    ("libopenal.so.1", "libopenal1"),
    ("libpango-1.0.so.0", "libpango-1.0-0"),
    ("libpangocairo-1.0.so.0", "libpangocairo-1.0-0"),
    ("libpng16.so.16", "libpng16-16"),
    ("libpulse.so.0", "libpulse0"),
    ("libSDL2-2.0.so.0", "libsdl2-2.0-0"),
    ("libsecret-1.so.0", "libsecret-1-0"),
    ("libsoup-3.0.so.0", "libsoup-3.0-0"),
    ("libsqlite3.so.0", "libsqlite3-0"),
    ("libssl.so.3", "libssl3"),
    ("libstdc++.so.6", "libstdc++6"),
    ("libsystemd.so.0", "libsystemd0"),
    ("libudev.so.1", "libudev1"),
    ("libusb-1.0.so.0", "libusb-1.0-0"),
    ("libvulkan.so.1", "libvulkan1"),
    ("libwayland-client.so.0", "libwayland-client0"),
    ("libwebkit2gtk-4.1.so.0", "libwebkit2gtk-4.1-0"),
    ("libX11.so.6", "libx11-6"),
    ("libxcb.so.1", "libxcb1"),
    ("libXcomposite.so.1", "libxcomposite1"),
    ("libXext.so.6", "libxext6"),
    ("libXi.so.6", "libxi6"),
    ("libxkbcommon.so.0", "libxkbcommon0"),
    ("libXrandr.so.2", "libxrandr2"),
    ("libXtst.so.6", "libxtst6"),
    ("libz.so.1", "zlib1g"),
];

/// The Debian package that contains a library.
pub fn debian(library: &str) -> Option<&'static str> {
    DEBIAN.iter().find(|(name, _)| *name == library).map(|(_, package)| *package)
}

/// All libraries that programs in this package need and that are not part of it.
pub fn missing(tree: &Tree) -> BTreeSet<String> {
    let mut needed = BTreeSet::new();
    for (path, node) in &tree.nodes {
        let Node::File { content: Content::File(source), executable } = node else { continue };
        if *executable || path.contains(".so") {
            // Whatever cannot be read is no program.
            needed.extend(needs(source).unwrap_or_default());
        }
    }
    let own: BTreeSet<&str> = tree.nodes.keys().filter_map(|p| p.rsplit('/').next()).collect();
    needed.retain(|n| !own.contains(n.as_str()) && !BASIC.iter().any(|b| n.starts_with(b)));
    needed
}

/// The libraries that a program for Linux names in its head.
fn needs(path: &Path) -> Result<Vec<String>> {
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
    let count = u64::from(u16::from_le_bytes([head[56], head[57]]));
    let segments = read(int(&head, 32), count * 56)?;
    // Kind, position in the file, address, size.
    let segments: Vec<[u64; 4]> = segments
        .as_chunks::<56>()
        .0
        .iter()
        .map(|s| [int(s, 0) & 0xffff_ffff, int(s, 8), int(s, 16), int(s, 32)])
        .collect();
    let Some(dynamic) = segments.iter().find(|s| s[0] == 2) else { return Ok(Vec::new()) };
    let entries = read(dynamic[1], dynamic[3])?;
    let entries: Vec<(u64, u64)> = entries
        .as_chunks::<16>()
        .0
        .iter()
        .map(|e| (int(e, 0), int(e, 8)))
        .take_while(|(tag, _)| *tag != 0)
        .collect();
    let value = |wanted: u64| entries.iter().find(|(tag, _)| *tag == wanted).map(|(_, value)| *value);
    let (Some(address), Some(size)) = (value(5), value(10)) else { return Ok(Vec::new()) };
    let holds = |s: &&[u64; 4]| s[0] == 1 && (s[2]..s[2].saturating_add(s[3])).contains(&address);
    let Some(segment) = segments.iter().find(holds) else { return Ok(Vec::new()) };
    let texts = read(segment[1] + address - segment[2], size)?;
    let text = |at: u64| {
        let rest = texts.get(at as usize..)?;
        Some(String::from_utf8_lossy(rest.split(|b| *b == 0).next()?).into_owned())
    };
    Ok(entries.iter().filter(|(tag, _)| *tag == 1).filter_map(|(_, at)| text(*at)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_sorted_and_has_no_doubles() {
        let key = |i: usize| DEBIAN[i].0.to_lowercase();
        assert!((1..DEBIAN.len()).all(|i| key(i - 1) < key(i)));
        assert_eq!(debian("libz.so.1"), Some("zlib1g"));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn reads_what_a_real_program_needs() {
        let own = needs(&std::env::current_exe().unwrap()).unwrap();
        assert!(own.iter().any(|n| n == "libc.so.6"), "{own:?}");
    }

    #[test]
    fn other_files_are_no_programs() {
        assert!(needs(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).is_err());
    }
}
