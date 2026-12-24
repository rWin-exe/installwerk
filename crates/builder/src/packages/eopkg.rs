//! Packages for Solus.

use super::{
    Node, Package, arch, checksum, libraries, license, publisher, size_of_node, tar::Tar, text_file, version,
    wanted, xz,
};
use crate::{compile::Compiled, project::Format, zip::Zip};
use anyhow::Result;
use installwerk_core::{Platform, container::hex, text::escape_xml};
use sha1::{Digest, Sha1};
use std::{fmt::Write as _, fs::File, path::Path};

pub fn write(
    path: &Path,
    compiled: &Compiled,
    target: Platform,
    wanted: &[String],
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let mut package = Package::new(compiled, Format::Eopkg)?;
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
    zip.file("metadata.xml", description(&package, compiled, target, wanted, total).as_bytes(), false)?;
    zip.file("files.xml", files(&package)?.as_bytes(), false)?;
    zip.file("install.tar.xz", &contents, false)?;
    Ok(zip.finish()?.sync_all()?)
}

fn description(
    package: &Package,
    compiled: &Compiled,
    target: Platform,
    needs: &[String],
    size: u64,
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
        let found =
            libraries::package_of(library, Format::Eopkg).map(|name| (name.to_owned(), String::new()));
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
         <PartOf>desktop</PartOf><License>{}</License>{depends}\
         <History><Update release=\"{}\"><Date>2026-01-01</Date><Version>{version}</Version>\
         <Comment>{}</Comment>{packager}</Update></History>\
         <Distribution>Solus</Distribution><DistributionRelease>1</DistributionRelease>\
         <Architecture>{}</Architecture><InstalledSize>{size}</InstalledSize>\
         <PackageFormat>1.2</PackageFormat>{source}</Package></PISI>\n",
        escape_xml(&package.summary),
        escape_xml(package.about()),
        license(m).unwrap_or("Unspecified"),
        version::release(&m.app.version),
        escape_xml(&m.app.version),
        arch(target, Format::Eopkg),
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
