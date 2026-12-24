//! Packages for Alpine Linux, in version 2 of the format, which every release understands.

use super::{
    DATE, Node, Package, arch, checksum, license, publisher,
    tar::{Style, Tar},
    text_file, wanted,
};
use crate::{compile::Compiled, project::Format};
use anyhow::Result;
use flate2::{Compression, GzBuilder, write::GzEncoder};
use installwerk_core::{Platform, container::hex};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, Write},
    path::Path,
};

/// Passes everything on and remembers its checksum.
struct Hashing<W> {
    out: W,
    hash: Sha256,
}

impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.out.write(bytes)?;
        self.hash.update(&bytes[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

fn gzip<W: Write>(out: W, small: bool) -> GzEncoder<W> {
    GzBuilder::new().write(out, if small { Compression::best() } else { Compression::fast() })
}

pub fn write(
    path: &Path,
    compiled: &Compiled,
    target: Platform,
    wanted: &[String],
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let mut package = Package::new(compiled, Format::Apk)?;
    protect_settings(&mut package);
    let total = package.tree.size();
    // The contents come last, but their checksum is needed first.
    let contents = path.with_extension("contents");
    let result = write_contents(&contents, &package, small, total, progress).and_then(|hash| {
        let mut about = Tar::new(gzip(Vec::new(), true)).style(Style::Posix);
        let text = description(&package, compiled, target, wanted, total, &hash);
        about.text(".PKGINFO", &text, false)?;
        let scripts = &package.scripts;
        for (names, body) in [
            (&[".pre-install", ".pre-upgrade"][..], &scripts.before_install),
            (&[".post-install", ".post-upgrade"], &scripts.after_install),
            (&[".pre-deinstall"], &scripts.before_remove),
        ] {
            for name in names.iter().filter(|_| !body.is_empty()) {
                about.text(name, &format!("#!/bin/sh\nset -e\n{body}"), true)?;
            }
        }
        let mut out = File::create(path)?;
        out.write_all(&about.open_end().finish()?)?;
        io::copy(&mut File::open(&contents)?, &mut out)?;
        Ok(out.sync_all()?)
    });
    let _ = std::fs::remove_file(&contents);
    result
}

/// Alpine only keeps files that somebody has changed if they are in certain folders. Those with settings are added.
fn protect_settings(package: &mut Package) {
    let folders = package.tree.settings.iter().filter_map(|path| Some(path.rsplit_once('/')?.0));
    let folders: BTreeSet<&str> = folders.filter(|f| *f != "etc" && !f.starts_with("etc/")).collect();
    let list: String = folders.into_iter().map(|folder| format!("+{folder}\n")).collect();
    if !list.is_empty() {
        let path = format!("/etc/apk/protected_paths.d/{}.list", package.name);
        package.tree.add(&path, text_file(list, false));
    }
}

fn write_contents(
    path: &Path,
    package: &Package,
    small: bool,
    total: u64,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<String> {
    let out = Hashing { out: File::create(path)?, hash: Sha256::new() };
    let mut tar = Tar::new(gzip(out, small)).style(Style::Posix);
    let mut done = 0;
    for (path, node) in &package.tree.nodes {
        let sum = match node {
            Node::Folder => None,
            Node::Link(target) => Some(hex(&Sha1::digest(target))),
            Node::File { content, .. } => Some(checksum::<Sha1>(content)?),
        };
        if let Some(sum) = sum {
            tar.detail("APK-TOOLS.checksum.SHA1", sum);
        }
        tar.add(path, node, &mut |n| {
            done += n;
            progress(done, total);
        })?;
    }
    let out = tar.finish()?.finish()?;
    out.out.sync_all()?;
    Ok(hex(&out.hash.finalize()))
}

fn description(
    package: &Package,
    compiled: &Compiled,
    target: Platform,
    needs: &[String],
    size: u64,
    hash: &str,
) -> String {
    let m = &compiled.manifest;
    let mut lines = vec![
        ("pkgname", package.name.clone()),
        ("pkgver", format!("{}-r0", package.version)),
        ("pkgdesc", package.summary.clone()),
        ("url", m.app.website.clone()),
        ("builddate", DATE.to_string()),
        ("packager", publisher(m)),
        ("size", size.to_string()),
        ("arch", arch(target, Format::Apk).to_owned()),
        ("origin", package.name.clone()),
        ("maintainer", publisher(m)),
        ("license", license(m).unwrap_or_default().to_owned()),
    ];
    // Every package tells which libraries it contains. This one helps at least simple programs that were built for
    // the C library of other distributions.
    let mut depends: Vec<String> = package.needs.glibc.then(|| "gcompat".to_owned()).into_iter().collect();
    depends.extend(package.needs.libraries.iter().map(|library| format!("so:{library}")));
    depends.extend(needs.iter().map(|text| {
        let wanted = wanted(text);
        wanted
            .relation
            .map_or(wanted.name.to_owned(), |(is, version)| format!("{}{is}{version}", wanted.name))
    }));
    lines.extend(depends.into_iter().map(|name| ("depend", name)));
    lines.push(("datahash", hash.to_owned()));
    let lines = lines.into_iter().filter(|(_, value)| !value.is_empty());
    lines.map(|(key, value)| format!("{key} = {value}\n")).collect()
}
