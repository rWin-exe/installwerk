//! Packages for PisiLinux, and for Solus, whose package manager was once made from the other one.

use super::{
    Node, Package, Scripts, arch, checksum, libraries, license, predecessor, publisher, size_of_node,
    tar::Tar, text_file, version, wanted, xz,
};
use crate::{compile::Compiled, project::Format, zip::Zip};
use anyhow::Result;
use installwerk_core::{Platform, container::hex, freedesktop::shell_quote, text::escape_xml};
use sha1::{Digest, Sha1};
use std::{fmt::Write as _, fs::File, path::Path};

pub fn write(
    path: &Path,
    compiled: &Compiled,
    target: Platform,
    format: Format,
    wanted: &[String],
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let mut package = Package::new(compiled, format)?;
    // Folders only exist together with files, so one without contents gets a file that says so.
    for folder in package.tree.empty_folders() {
        package.tree.add(&format!("{folder}/.empty"), text_file(String::new(), false));
    }
    let total = package.tree.size();
    let mut tar = Tar::new(xz(Vec::new(), small)?);
    let mut done = 0;
    for (path, node) in package.tree.nodes.iter().filter(|(_, node)| !matches!(node, Node::Folder)) {
        tar.add(path, node, &mut |n| {
            done += n;
            progress(done, total);
        })?;
    }
    let contents = tar.finish()?.finish()?;
    let mut zip = Zip::new(File::create(path)?);
    let own = if format == Format::Pisi {
        let mut list = String::new();
        for (i, (kind, text)) in scripts(&package).into_iter().enumerate() {
            zip.file(&format!("comar/{i}.py"), text.as_bytes(), false)?;
            let _ = write!(list, "<COMAR script=\"{i}.py\"{kind}</COMAR>");
        }
        Own {
            system: "<Distribution>PisiLinux</Distribution><DistributionRelease>2.0</DistributionRelease>",
            scripts: if list.is_empty() { list } else { format!("<Provides>{list}</Provides>") },
            hash: format!("<InstallTarHash>{}</InstallTarHash>", hex(&Sha1::digest(&contents))),
        }
    } else {
        let system = "<Distribution>Solus</Distribution><DistributionRelease>1</DistributionRelease>";
        Own { system, ..Own::default() }
    };
    let about = description(&package, compiled, (target, format), wanted, total, &own);
    zip.file("metadata.xml", about.as_bytes(), false)?;
    zip.file("files.xml", files(&package)?.as_bytes(), false)?;
    zip.file("install.tar.xz", &contents, false)?;
    Ok(zip.finish()?.sync_all()?)
}

/// What only one of the two systems wants to know.
#[derive(Default)]
struct Own {
    system: &'static str,
    /// Solus did away with scripts.
    scripts: String,
    hash: String,
}

fn description(
    package: &Package,
    compiled: &Compiled,
    (target, format): (Platform, Format),
    needs: &[String],
    size: u64,
    own: &Own,
) -> String {
    let m = &compiled.manifest;
    let (name, version) = (&package.name, &package.version);
    let packager = escape_xml(&publisher(m));
    // Nobody can be reached there, but there has to be an address.
    let packager = format!("<Name>{packager}</Name><Email>nobody@localhost</Email>");
    let website = match m.app.website.as_str() {
        "" => String::new(),
        address => format!("<Homepage>{}</Homepage>", escape_xml(address)),
    };
    let source = format!("<Source><Name>{name}</Name>{website}<Packager>{packager}</Packager></Source>");
    let mut depends: Vec<(String, String)> = Vec::new();
    depends.extend(m.requirements.glibc.iter().map(|v| ("glibc".into(), format!(" versionFrom=\"{v}\""))));
    for library in &package.needs.libraries {
        let found = libraries::package_of(library, format).map(|name| (name.to_owned(), String::new()));
        depends.extend(found.filter(|new| !depends.contains(new)));
    }
    for wanted in needs.iter().map(|text| wanted(text)) {
        let limit = match wanted.relation {
            Some((">=" | ">", version)) => format!(" versionFrom=\"{}\"", escape_xml(version)),
            Some(("<=" | "<", version)) => format!(" versionTo=\"{}\"", escape_xml(version)),
            Some((_, version)) => format!(" version=\"{}\"", escape_xml(version)),
            None => String::new(),
        };
        depends.push((escape_xml(wanted.name), limit));
    }
    let depends: String =
        depends.iter().map(|(name, limit)| format!("<Dependency{limit}>{name}</Dependency>")).collect();
    let depends = match depends.as_str() {
        "" => String::new(),
        all => format!("<RuntimeDependencies>{all}</RuntimeDependencies>"),
    };
    format!(
        "<PISI>{source}<Package><Name>{name}</Name>\
         <Summary xml:lang=\"en\">{}</Summary><Description xml:lang=\"en\">{}</Description>\
         <PartOf>desktop</PartOf><License>{}</License>{depends}{}\
         <History><Update release=\"{}\"><Date>2026-01-01</Date><Version>{version}</Version>\
         <Comment>{}</Comment>{packager}</Update></History>\
         {}<Architecture>{}</Architecture><InstalledSize>{size}</InstalledSize>{}\
         <PackageFormat>1.2</PackageFormat>{source}</Package></PISI>\n",
        escape_xml(&package.summary),
        escape_xml(package.about()),
        license(m).unwrap_or("Unspecified"),
        own.scripts,
        version::release(&m.app.version),
        escape_xml(&m.app.version),
        own.system,
        arch(target, format),
        own.hash,
    )
}

fn files(package: &Package) -> Result<String> {
    let mut out = String::from("<Files>\n");
    for (path, node) in &package.tree.nodes {
        let (size, mode, sum) = match node {
            Node::Folder => continue,
            Node::Link(target) => (target.len() as u64, "0777", hex(&Sha1::digest(target))),
            Node::File { content, executable } => {
                let mode = if *executable { "0755" } else { "0644" };
                (size_of_node(node), mode, checksum::<Sha1>(content)?)
            }
        };
        // Settings of the user are never replaced.
        let kind = match node {
            _ if package.tree.settings.contains(path) => "config",
            Node::File { executable: true, .. } => "executable",
            _ => "data",
        };
        let _ = writeln!(
            out,
            "<File><Path>{}</Path><Type>{kind}</Type><Size>{size}</Size><Uid>0</Uid><Gid>0</Gid>\
             <Mode>{mode}</Mode><Hash>{sum}</Hash></File>",
            escape_xml(path)
        );
    }
    Ok(out + "</Files>\n")
}

/// A text in the notation of Python.
pub fn python(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

/// What PisiLinux runs itself. In front of each program is what it is good for, as the rest of an XML tag.
fn scripts(package: &Package) -> Vec<(String, String)> {
    let Scripts { after_install, before_remove, services, .. } = &package.scripts;
    let service =
        |(name, text): &(String, String)| (format!(" name=\"{name}\">System.Service"), text.clone());
    let mut all: Vec<_> = services.iter().map(service).collect();
    let mut before_remove = before_remove.clone();
    if package.tree.nodes.keys().any(|path| path.ends_with(".py") && package.owns(path)) {
        // The system compiles these files, and only deletes the results when it is already done with the folders.
        let app = shell_quote(&format!("/{}", package.app));
        before_remove += &format!(
            "find {app} -name '*.py[co]' -delete 2>/dev/null || true\n\
             find {app} -depth -type d -empty -delete 2>/dev/null || true\n"
        );
    }
    if after_install.is_empty() && before_remove.is_empty() {
        return all;
    }
    let old = predecessor(&package.name);
    // Any file that belongs to the program and not to its user.
    let files = package.tree.nodes.iter().filter(|(_, node)| matches!(node, Node::File { .. }));
    let mut files = files.map(|(path, _)| path).filter(|path| !package.tree.settings.contains(path));
    let file = files.find(|path| package.owns(path)).map_or("", String::as_str);
    let names: String = services.iter().map(|(name, _)| format!("{}, ", python(name))).collect();
    let text = format!(
        r#"# -*- coding: utf-8 -*-
import os
import subprocess

OLD = "{old}"


def run(commands):
    with open(os.devnull) as nothing:
        if subprocess.call(["/bin/sh", "-ec", commands], stdin=nothing):
            raise Exception({failed})


def remember(version):
    with open(OLD, "w") as note:
        note.write(version)


def postInstall(fromVersion, fromRelease, toVersion, toRelease):
    # There is no version if the same one is installed once more.
    if fromVersion:
        remember(fromVersion)
    try:
        run({after})
    finally:
        if os.path.exists(OLD):
            os.unlink(OLD)


def preRemove():
    for service in ({names}):
        try:
            call(service, "System.Service", "stop")
        except Exception:
            pass


def postRemove():
    # An upgrade does this as well, but before it touches the files.
    if os.path.exists({file}):
        remember({version})
    else:
        run({remove})
"#,
        failed = python(&format!("a command of {} has failed", package.name)),
        after = python(after_install),
        file = python(&format!("/{file}")),
        version = python(&package.version),
        remove = python(&before_remove),
    );
    // The services have to be known before a command can start them.
    all.push((">System.Package".to_owned(), text));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_survive_python() {
        assert_eq!(python("a \"b\" \\n\nc"), r#""a \"b\" \\n\nc""#);
    }
}
