//! Packages for Fedora, openSUSE, Red Hat and their relatives, in version 4 of the format.

use super::{DATE, LinuxPackage, Node, copy, size_of_node, xz};
use crate::{
    compile::Compiled,
    diagnostic::{Explain, say},
};
use anyhow::{Context, Result, ensure};
use installwerk_core::{
    Arch, Platform,
    container::{Content, file_hash, hex},
};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Write},
    path::Path,
};

/// `acme-notes-1.4.0-1.x86_64.rpm`, as package managers expect it.
pub fn file_name(compiled: &Compiled, target: Platform) -> Result<String> {
    let package = LinuxPackage::new(compiled)?;
    Ok(format!("{}-{}-1.{}.rpm", package.name, package.version, arch(target)))
}

fn arch(target: Platform) -> &'static str {
    if target.arch == Some(Arch::Arm64) { "aarch64" } else { "x86_64" }
}

/// A list of tagged values, the building block of these packages.
struct Header {
    region: u32,
    entries: Vec<(u32, Kind, u32, Vec<u8>)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Short = 3,
    Int = 4,
    Text = 6,
    Bytes = 7,
    Texts = 8,
    Translated = 9,
}

impl Header {
    fn new(region: u32) -> Self {
        Header { region, entries: Vec::new() }
    }

    fn text(&mut self, tag: u32, text: &str) {
        self.entries.push((tag, Kind::Text, 1, [text.as_bytes(), &[0]].concat()));
    }

    fn translated(&mut self, tag: u32, text: &str) {
        self.entries.push((tag, Kind::Translated, 1, [text.as_bytes(), &[0]].concat()));
    }

    fn texts<T: AsRef<str>>(&mut self, tag: u32, list: &[T]) {
        let data = list.iter().flat_map(|t| [t.as_ref().as_bytes(), &[0]].concat()).collect();
        self.entries.push((tag, Kind::Texts, list.len() as u32, data));
    }

    fn ints(&mut self, tag: u32, list: &[u32]) {
        let data = list.iter().flat_map(|v| v.to_be_bytes()).collect();
        self.entries.push((tag, Kind::Int, list.len() as u32, data));
    }

    fn shorts(&mut self, tag: u32, list: &[u16]) {
        let data = list.iter().flat_map(|v| v.to_be_bytes()).collect();
        self.entries.push((tag, Kind::Short, list.len() as u32, data));
    }

    fn into_bytes(mut self) -> Vec<u8> {
        self.entries.sort_by_key(|(tag, ..)| *tag);
        let (mut index, mut store) = (Vec::new(), Vec::new());
        let mut entry = |tag: u32, kind: Kind, offset: u32, count: u32| {
            for value in [tag, kind as u32, offset, count] {
                index.extend(value.to_be_bytes());
            }
        };
        let count = self.entries.len() as u32 + 1;
        let size: usize = {
            // The first entry covers all others; its data comes last.
            let mut end = 0usize;
            for (_, kind, _, data) in &self.entries {
                end = end.next_multiple_of(alignment(*kind)) + data.len();
            }
            end
        };
        entry(self.region, Kind::Bytes, size as u32, 16);
        for (tag, kind, count, data) in self.entries {
            store.resize(store.len().next_multiple_of(alignment(kind)), 0);
            entry(tag, kind, store.len() as u32, count);
            store.extend(data);
        }
        for value in [self.region, Kind::Bytes as u32, (count * 16).wrapping_neg(), 16] {
            store.extend(value.to_be_bytes());
        }
        let mut out = b"\x8e\xad\xe8\x01\0\0\0\0".to_vec();
        out.extend(count.to_be_bytes());
        out.extend((store.len() as u32).to_be_bytes());
        out.extend(index);
        out.extend(store);
        out
    }
}

fn alignment(kind: Kind) -> usize {
    match kind {
        Kind::Short => 2,
        Kind::Int => 4,
        _ => 1,
    }
}

/// Counts and hashes everything on its way.
struct Hashing<W> {
    out: W,
    hash: Sha256,
    len: u64,
}

impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.out.write(bytes)?;
        self.hash.update(&bytes[..written]);
        self.len += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

pub fn write(
    path: &Path,
    compiled: &Compiled,
    target: Platform,
    wanted: &[String],
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let package = LinuxPackage::new(compiled)?;
    // Only the folders of the program belong to it; all others belong to the system.
    let own = |path: &str| {
        path.strip_prefix(package.app.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let nodes: Vec<(&String, &Node)> =
        package.tree.nodes.iter().filter(|(path, node)| !matches!(node, Node::Folder) || own(path)).collect();

    // The contents come last, but their checksum is needed first.
    let contents = path.with_extension("contents");
    let result =
        write_contents(&contents, &nodes, small, package.tree.size(), progress).and_then(|payload| {
            let header = header(&package, compiled, target, wanted, &nodes, &payload)?;
            let mut signature = Header::new(62);
            signature.text(273, &hex(&Sha256::digest(&header)));
            signature.ints(1000, &[u32::try_from(header.len() as u64 + payload.packed)?]);
            signature.ints(1007, &[u32::try_from(payload.unpacked)?]);
            let mut signature = signature.into_bytes();
            signature.resize(signature.len().next_multiple_of(8), 0);

            let mut out = File::create(path)?;
            out.write_all(&lead(&package, target))?;
            out.write_all(&signature)?;
            out.write_all(&header)?;
            io::copy(&mut File::open(&contents)?, &mut out)?;
            Ok(out.sync_all()?)
        });
    let _ = std::fs::remove_file(&contents);
    result.context("cannot write the package")
}

/// A remainder of older versions of the format that still has to be there.
fn lead(package: &LinuxPackage, target: Platform) -> Vec<u8> {
    let mut lead = vec![0xed, 0xab, 0xee, 0xdb, 3, 0, 0, 0];
    lead.extend([0, if target.arch == Some(Arch::Arm64) { 19 } else { 1 }]);
    let mut name = format!("{}-{}-1", package.name, package.version).into_bytes();
    name.resize(66, 0);
    name[65] = 0;
    lead.extend(name);
    lead.extend([0, 1, 0, 5]);
    lead.resize(96, 0);
    lead
}

struct Payload {
    sha256: String,
    packed: u64,
    unpacked: u64,
}

fn mode(node: &Node) -> u32 {
    match node {
        Node::Folder => 0o040_755,
        Node::Link(_) => 0o120_777,
        Node::File { executable: true, .. } => 0o100_755,
        Node::File { .. } => 0o100_644,
    }
}

/// All files as compressed CPIO archive.
fn write_contents(
    path: &Path,
    nodes: &[(&String, &Node)],
    small: bool,
    total: u64,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Payload> {
    let packed = Hashing { out: File::create(path)?, hash: Sha256::new(), len: 0 };
    let mut out = Hashing { out: xz(packed, small)?, hash: Sha256::new(), len: 0 };
    let mut done = 0;
    let end = ("TRAILER!!!".to_owned(), 0, 0);
    let entries = nodes.iter().map(|(path, node)| {
        let size = if let Node::Link(target) = node { target.len() as u64 } else { size_of_node(node) };
        (format!("./{path}"), mode(node), size)
    });
    for (i, (name, mode, size)) in entries.chain([end]).enumerate() {
        let node = nodes.get(i).map(|(_, node)| *node);
        let size = u32::try_from(size).explain(|| say!("{} is too large for a package", name))?;
        let (inode, links) = if node.is_some() { (i as u32 + 1, 1) } else { (0, 1) };
        out.write_all(b"070701")?;
        let time = if node.is_some() { DATE } else { 0 };
        for value in [inode, mode, 0, 0, links, time, size, 0, 0, 0, 0, name.len() as u32 + 1, 0] {
            write!(out, "{value:08x}")?;
        }
        out.write_all(name.as_bytes())?;
        out.write_all(&[0])?;
        pad(&mut out)?;
        match node {
            Some(Node::Link(target)) => out.write_all(target.as_bytes())?,
            Some(Node::File { content, .. }) => copy(content, &mut |part| {
                done += part.len() as u64;
                progress(done, total);
                Ok(out.write_all(part)?)
            })?,
            _ => {}
        }
        pad(&mut out)?;
    }
    let unpacked = out.len;
    let packed = out.out.finish()?;
    packed.out.sync_all()?;
    Ok(Payload { sha256: hex(&packed.hash.finalize()), packed: packed.len, unpacked })
}

fn pad<W: Write>(out: &mut Hashing<W>) -> Result<()> {
    let rest = (4 - out.len % 4) % 4;
    Ok(out.write_all(&vec![0; rest as usize])?)
}

fn header(
    package: &LinuxPackage,
    compiled: &Compiled,
    target: Platform,
    wanted: &[String],
    nodes: &[(&String, &Node)],
    payload: &Payload,
) -> Result<Vec<u8>> {
    let m = &compiled.manifest;
    let mut h = Header::new(63);
    h.texts(100, &["C"]);
    h.text(1000, &package.name);
    h.text(1001, &package.version);
    h.text(1002, "1");
    h.translated(1004, &package.summary);
    let description = if package.description.is_empty() { &package.summary } else { &package.description };
    h.translated(1005, description);
    h.ints(1006, &[DATE]);
    h.text(1007, "localhost");
    h.ints(1009, &[u32::try_from(package.tree.size()).unwrap_or(u32::MAX)]);
    if !m.app.publisher.is_empty() {
        h.text(1011, &m.app.publisher);
    }
    let license = m.license.as_ref().and_then(|l| l.get("en").lines().next()).map(str::trim);
    h.text(1014, license.filter(|l| !l.is_empty() && l.len() < 60).unwrap_or("Unspecified"));
    h.translated(1016, "Unspecified");
    if !m.app.website.is_empty() {
        h.text(1020, &m.app.website);
    }
    h.text(1021, "linux");
    h.text(1022, arch(target));
    let scripts = &package.scripts;
    let remove = format!("if [ \"$1\" = 0 ]; then\n{}fi\n", scripts.before_remove);
    for (tag, program_tag, body, used) in [
        (1023, 1085, &scripts.before_install, !scripts.before_install.is_empty()),
        (1024, 1086, &scripts.after_install, !scripts.after_install.is_empty()),
        (1025, 1087, &remove, !scripts.before_remove.is_empty()),
    ] {
        if used {
            h.text(tag, &format!("set -e\n{body}"));
            h.text(program_tag, "/bin/sh");
        }
    }
    h.text(1044, &format!("{}-{}-1.src.rpm", package.name, package.version));

    let count = nodes.len();
    ensure!(count > 0, say!("there are no files for a package"));
    let (mut sizes, mut modes, mut digests, mut targets, mut flags) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut folders, mut indexes, mut names) = (Vec::<String>::new(), Vec::new(), Vec::new());
    for (path, node) in nodes {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let folder = if folder.is_empty() { "/".to_owned() } else { format!("/{folder}/") };
        let index = folders.iter().position(|f| *f == folder).unwrap_or_else(|| {
            folders.push(folder);
            folders.len() - 1
        });
        indexes.push(index as u32);
        names.push(name);
        modes.push(mode(node) as u16);
        let link = if let Node::Link(target) = node { target.as_str() } else { "" };
        sizes.push(if link.is_empty() { u32::try_from(size_of_node(node))? } else { link.len() as u32 });
        targets.push(link);
        digests.push(match node {
            Node::File { content: Content::File(path), .. } => file_hash(path)?,
            Node::File { content: Content::Bytes(bytes), .. } => hex(&Sha256::digest(bytes)),
            _ => String::new(),
        });
        // Settings of the user are never replaced.
        flags.push(if package.tree.settings.contains(path) { 1 | 1 << 4 } else { 0 });
    }
    let all = |value: u32| vec![value; count];
    h.ints(1028, &sizes);
    h.shorts(1030, &modes);
    h.shorts(1033, &vec![0; count]);
    h.ints(1034, &all(DATE));
    h.texts(1035, &digests);
    h.texts(1036, &targets);
    h.ints(1037, &flags);
    h.texts(1039, &vec!["root"; count]);
    h.texts(1040, &vec!["root"; count]);
    h.ints(1045, &all(u32::MAX));
    h.ints(1095, &all(1));
    h.ints(1096, &(1..=count as u32).collect::<Vec<_>>());
    h.texts(1097, &vec![""; count]);
    h.ints(1116, &indexes);
    h.texts(1117, &names);
    h.texts(1118, &folders);
    h.ints(5011, &[8]);

    h.texts(1047, &[&package.name]);
    h.ints(1112, &[8]);
    h.texts(1113, &[format!("{}-1", package.version)]);
    // What the package manager itself has to understand, and what the program needs.
    const FEATURE: u32 = 1 << 24 | 2 | 8;
    let mut needs = vec![
        ("rpmlib(CompressedFileNames)".to_owned(), "3.0.4-1", FEATURE),
        ("rpmlib(FileDigests)".into(), "4.6.0-1", FEATURE),
        ("rpmlib(PayloadFilesHavePrefix)".into(), "4.0-1", FEATURE),
        ("rpmlib(PayloadIsXz)".into(), "5.2-1", FEATURE),
    ];
    if package.version.contains('~') {
        needs.push(("rpmlib(TildeInVersions)".into(), "4.10.0-1", FEATURE));
    }
    if let Some(glibc) = &m.requirements.glibc {
        needs.push((format!("libc.so.6(GLIBC_{glibc})(64bit)"), "", 0));
    }
    // Every package of this kind tells which libraries it contains.
    needs.extend(package.libraries.iter().map(|library| (format!("{library}()(64bit)"), "", 0)));
    for text in wanted {
        // `name` or `name >= 1.2`
        let mut parts = text.split_whitespace();
        let name = parts.next().unwrap_or_default().to_owned();
        let relation = match parts.next() {
            Some(">=") => 4 | 8,
            Some("<=") => 2 | 8,
            Some("=") => 8,
            Some(">") => 4,
            Some("<") => 2,
            _ => 0,
        };
        needs.push((name, parts.next().filter(|_| relation > 0).unwrap_or_default(), relation));
    }
    h.ints(1048, &needs.iter().map(|n| n.2).collect::<Vec<_>>());
    h.texts(1049, &needs.iter().map(|n| n.0.as_str()).collect::<Vec<_>>());
    h.texts(1050, &needs.iter().map(|n| n.1).collect::<Vec<_>>());

    h.text(1124, "cpio");
    h.text(1125, "xz");
    h.text(1126, "6");
    h.texts(5092, &[&payload.sha256]);
    h.ints(5093, &[8]);
    Ok(h.into_bytes())
}
