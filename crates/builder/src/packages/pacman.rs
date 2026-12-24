//! Packages for Arch Linux, Manjaro and their relatives.

use super::{
    DATE, Node, Package, arch, checksum, libraries, license, publisher, size_of_node, tar::Tar, wanted, zstd,
};
use crate::{compile::Compiled, project::Format};
use anyhow::Result;
use flate2::{Compression, GzBuilder};
use installwerk_core::Platform;
use sha2::Sha256;
use std::{collections::BTreeSet, fmt::Write as _, fs::File, io::Write, path::Path};

pub fn write(
    path: &Path,
    compiled: &Compiled,
    target: Platform,
    wanted: &[String],
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let package = Package::new(compiled, Format::Pacman)?;
    let total = package.tree.size();
    let description = description(&package, compiled, target, wanted, total);
    let scripts = scripts(&package);
    let list = list(&package)?;
    let file = zstd(File::create(path)?, small, |out| {
        let mut tar = Tar::new(out);
        tar.text(".PKGINFO", &description, false)?;
        if !scripts.is_empty() {
            tar.text(".INSTALL", &scripts, false)?;
        }
        tar.add(".MTREE", &list, &mut |_| {})?;
        let mut done = 0;
        for (path, node) in &package.tree.nodes {
            tar.add(path, node, &mut |n| {
                done += n;
                progress(done, total);
            })?;
        }
        tar.finish().map(drop)
    })?;
    Ok(file.sync_all()?)
}

fn description(
    package: &Package,
    compiled: &Compiled,
    target: Platform,
    needs: &[String],
    size: u64,
) -> String {
    let m = &compiled.manifest;
    let mut lines = vec![
        ("pkgname", package.name.clone()),
        ("pkgbase", package.name.clone()),
        ("xdata", "pkgtype=pkg".into()),
        ("pkgver", format!("{}-1", package.version)),
        ("pkgdesc", package.summary.clone()),
        ("url", m.app.website.clone()),
        ("builddate", DATE.to_string()),
        ("packager", publisher(m)),
        ("size", size.to_string()),
        ("arch", arch(target, Format::Pacman).to_owned()),
        ("license", license(m).unwrap_or_default().to_owned()),
    ];
    lines.extend(package.tree.settings.iter().map(|path| ("backup", path.clone())));
    let libraries = package.needs.libraries.iter();
    let names = libraries.filter_map(|l| libraries::package_of(l, Format::Pacman)).map(str::to_owned);
    let mut depends: BTreeSet<String> = names.collect();
    depends.extend(m.requirements.glibc.iter().map(|version| format!("glibc>={version}")));
    depends.extend(needs.iter().map(|text| {
        let wanted = wanted(text);
        wanted
            .relation
            .map_or(wanted.name.to_owned(), |(is, version)| format!("{}{is}{version}", wanted.name))
    }));
    lines.extend(depends.into_iter().map(|name| ("depend", name)));
    let lines = lines.into_iter().filter(|(_, value)| !value.is_empty());
    lines.map(|(key, value)| format!("{key} = {value}\n")).collect()
}

/// The package manager calls one function for each occasion.
fn scripts(package: &Package) -> String {
    let scripts = &package.scripts;
    let mut out = String::new();
    for (names, body) in [
        (&["pre_install", "pre_upgrade"][..], &scripts.before_install),
        (&["post_install", "post_upgrade"], &scripts.after_install),
        (&["pre_remove"], &scripts.before_remove),
    ] {
        for name in names.iter().filter(|_| !body.is_empty()) {
            let _ = write!(out, "{name}() {{\n(\nset -e\n{body})\n}}\n\n");
        }
    }
    out
}

/// Checksums of all files, with which people can find out later whether something has been changed.
fn list(package: &Package) -> Result<Node> {
    let mut out = String::from("#mtree\n/set type=file uid=0 gid=0 mode=644\n");
    for (path, node) in &package.tree.nodes {
        let _ = write!(out, "./{} time={DATE}.0 ", escape(path));
        let _ = match node {
            Node::Folder => writeln!(out, "mode=755 type=dir"),
            Node::Link(target) => writeln!(out, "mode=777 type=link link={}", escape(target)),
            Node::File { content, executable } => {
                let mode = if *executable { "mode=755 " } else { "" };
                writeln!(
                    out,
                    "{mode}size={} sha256digest={}",
                    size_of_node(node),
                    checksum::<Sha256>(content)?
                )
            }
        };
    }
    let mut packed = GzBuilder::new().write(Vec::new(), Compression::best());
    packed.write_all(out.as_bytes())?;
    let content = installwerk_core::container::Content::Bytes(packed.finish()?);
    Ok(Node::File { content, executable: false })
}

/// Everything special is written as number.
fn escape(path: &str) -> String {
    path.bytes().fold(String::new(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || b"/._-+@%:,~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "\\{byte:03o}");
        }
        out
    })
}
