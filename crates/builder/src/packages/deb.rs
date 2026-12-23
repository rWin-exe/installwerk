//! Packages for Debian, Ubuntu and their relatives.

use super::{LinuxPackage, libraries, tar::Tar, xz};
use crate::compile::Compiled;
use anyhow::Result;
use installwerk_core::{Arch, Platform};
use std::{
    fs::File,
    io::{Seek, SeekFrom, Write},
    path::Path,
};

/// `acme-notes_1.4.0_amd64.deb`, as package managers expect it.
pub fn file_name(compiled: &Compiled, target: Platform) -> Result<String> {
    let package = LinuxPackage::new(compiled)?;
    Ok(format!("{}_{}_{}.deb", package.name, package.version, arch(target)))
}

fn arch(target: Platform) -> &'static str {
    if target.arch == Some(Arch::Arm64) { "arm64" } else { "amd64" }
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
    let total = package.tree.size();

    let mut control = Tar::new(xz(Vec::new(), true)?);
    control.text("./control", &description(&package, compiled, target, wanted, total), false)?;
    let settings: String = package.tree.settings.iter().map(|p| format!("/{p}\n")).collect();
    if !settings.is_empty() {
        control.text("./conffiles", &settings, false)?;
    }
    let scripts = &package.scripts;
    for (name, moment, body) in [
        ("preinst", "install|upgrade", &scripts.before_install),
        ("postinst", "configure", &scripts.after_install),
        ("prerm", "remove", &scripts.before_remove),
    ] {
        if !body.is_empty() {
            let text = format!("#!/bin/sh\nset -e\ncase \"$1\" in {moment})\n{body};;\nesac\n");
            control.text(&format!("./{name}"), &text, true)?;
        }
    }
    let control = control.finish()?.finish()?;

    let mut file = File::create(path)?;
    file.write_all(b"!<arch>\n")?;
    member(&mut file, "debian-binary", 4)?;
    file.write_all(b"2.0\n")?;
    member(&mut file, "control.tar.xz", control.len() as u64)?;
    file.write_all(&control)?;
    if control.len() % 2 == 1 {
        file.write_all(b"\n")?;
    }
    // The size is only known afterwards.
    let head = file.stream_position()?;
    member(&mut file, "data.tar.xz", 0)?;
    let start = file.stream_position()?;
    let mut data = Tar::new(xz(file, small)?);
    let mut done = 0;
    for (path, node) in &package.tree.nodes {
        data.add(&format!("./{path}"), node, &mut |n| {
            done += n;
            progress(done, total);
        })?;
    }
    let mut file = data.finish()?.finish()?;
    let size = file.stream_position()? - start;
    if size % 2 == 1 {
        file.write_all(b"\n")?;
    }
    file.seek(SeekFrom::Start(head))?;
    member(&mut file, "data.tar.xz", size)?;
    file.sync_all()?;
    Ok(())
}

/// The head of a file inside of an `ar` archive.
fn member(out: &mut File, name: &str, size: u64) -> Result<()> {
    Ok(writeln!(out, "{name:<16}{:<12}{:<6}{:<6}{:<8}{size:<10}`", super::DATE, 0, 0, 100_644)?)
}

fn description(
    package: &LinuxPackage,
    compiled: &Compiled,
    target: Platform,
    wanted: &[String],
    size: u64,
) -> String {
    let m = &compiled.manifest;
    let maintainer = if m.app.publisher.is_empty() { &m.app.name } else { &m.app.publisher };
    let mut lines = vec![
        ("Package", package.name.clone()),
        ("Version", package.version.clone()),
        ("Architecture", arch(target).to_owned()),
        ("Maintainer", maintainer.replace('\n', " ")),
        ("Installed-Size", size.div_ceil(1024).to_string()),
        ("Section", "misc".to_owned()),
        ("Priority", "optional".to_owned()),
    ];
    let mut depends: Vec<String> =
        m.requirements.glibc.iter().map(|version| format!("libc6 (>= {version})")).collect();
    let libraries = package.libraries.iter().filter_map(|l| libraries::debian(l)).map(str::to_owned);
    for name in libraries.chain(wanted.iter().cloned()) {
        if !depends.contains(&name) {
            depends.push(name);
        }
    }
    if !depends.is_empty() {
        lines.push(("Depends", depends.join(", ")));
    }
    if !m.app.website.is_empty() {
        lines.push(("Homepage", m.app.website.clone()));
    }
    let mut text: String = lines.into_iter().map(|(key, value)| format!("{key}: {value}\n")).collect();
    text += &format!("Description: {}\n", package.summary);
    // A single line would only repeat the summary.
    let more = package.description.lines().count() > 1;
    for line in package.description.lines().filter(|_| more) {
        text += &format!(" {}\n", if line.trim().is_empty() { "." } else { line.trim_end() });
    }
    text
}
