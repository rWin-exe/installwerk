//! Packages for FreeBSD.

use super::{Node, Package, arch, checksum, license, publisher, tar::Tar, wanted, xz};
use crate::{compile::Compiled, project::Format};
use anyhow::Result;
use installwerk_core::{Platform, container::hex, freedesktop::shell_quote};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{fs::File, path::Path};

pub fn write(
    path: &Path,
    compiled: &Compiled,
    target: Platform,
    wanted: &[String],
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let mut package = Package::new(compiled, Format::Pkg)?;
    let unchanged = protect_settings(&mut package);
    let total = package.tree.size();
    let mut about = description(&package, compiled, target, wanted, total);
    // The package manager expects that links lead from one place to the other, not from the root folder.
    for (path, node) in &mut package.tree.nodes {
        if let Node::Link(target) = node {
            *target = relative(path, target);
        }
    }
    let mut tar = Tar::new(xz(File::create(path)?, small)?).group("wheel");
    // The short description is enough for lists of packages.
    tar.text("+COMPACT_MANIFEST", &about.to_string(), false)?;
    // Folders are created together with their files; only those without contents need an entry.
    let empty = package.tree.empty_folders();
    let needed = |(path, node): &(&String, &Node)| !matches!(node, Node::Folder) || empty.contains(path);
    let nodes: Vec<(&String, &Node)> = package.tree.nodes.iter().filter(needed).collect();
    let (mut files, mut folders) = (Map::new(), Map::new());
    for (path, node) in &nodes {
        // Percent signs stand for other characters.
        let name = format!("/{}", path.replace('%', "%25"));
        let sum = match node {
            Node::Folder => {
                folders.insert(name, "y".into());
                continue;
            }
            Node::Link(target) => hex(&Sha256::digest(target)),
            Node::File { content, .. } => checksum::<Sha256>(content)?,
        };
        files.insert(name, format!("1${sum}").into());
    }
    about["files"] = files.into();
    about["directories"] = folders.into();
    about["scripts"] = scripts(&package, &unchanged);
    if !package.scripts.hint.is_empty() {
        let text = format!(
            "Services start together with the computer. To start them now:\n\n{}",
            package.scripts.hint
        );
        about["messages"] = json!([{ "message": text }]);
    }
    tar.text("+MANIFEST", &about.to_string(), false)?;
    let mut done = 0;
    for (path, node) in nodes {
        tar.add(&format!("/{path}"), node, &mut |n| {
            done += n;
            progress(done, total);
        })?;
    }
    Ok(tar.finish()?.finish()?.sync_all()?)
}

fn description(
    package: &Package,
    compiled: &Compiled,
    target: Platform,
    needs: &[String],
    size: u64,
) -> Value {
    let m = &compiled.manifest;
    // A star stands for every release. What is too old is refused because of the libraries.
    let system = arch(target, Format::Pkg);
    let processor = if system == "amd64" { "x86:64" } else { "aarch64:64" };
    let name = &package.name;
    let mut all = json!({
        "name": name,
        "origin": format!("misc/{name}"),
        "version": package.version,
        "comment": package.summary,
        "maintainer": publisher(m),
        "www": m.app.website,
        "abi": format!("FreeBSD:*:{system}"),
        "arch": format!("freebsd:*:{processor}"),
        "prefix": "/usr/local",
        "flatsize": size,
        "desc": package.about(),
        "categories": ["misc"],
        "shlibs_required": package.needs.libraries,
    });
    if let Some(license) = license(m) {
        all["licenselogic"] = "single".into();
        all["licenses"] = json!([license]);
    }
    let depends: Map<String, Value> = needs
        .iter()
        .map(|text| wanted(text).name)
        .map(|name| (name.to_owned(), json!({ "origin": name, "version": "0" })))
        .collect();
    if !depends.is_empty() {
        all["deps"] = depends.into();
    }
    if let Some(number) = m.requirements.freebsd.as_deref().and_then(system_number) {
        all["annotations"] = json!({ "FreeBSD_version": number });
    }
    all
}

/// The package manager would delete settings together with the program. So it only gets samples, as usual on FreeBSD,
/// and the files of the user are copies of them. Returns the commands that remove copies nobody has changed.
fn protect_settings(package: &mut Package) -> String {
    let (mut create, mut remove) = (String::new(), String::new());
    for path in std::mem::take(&mut package.tree.settings) {
        let Some(node) = package.tree.nodes.remove(&path) else { continue };
        let sample = format!("/{path}.sample");
        package.tree.add(&sample, node);
        let (file, sample) = (shell_quote(&format!("/{path}")), shell_quote(&sample));
        create += &format!("[ -e {file} ] || cp -p {sample} {file}\n");
        remove += &format!("if cmp -s {sample} {file}; then rm -f {file}; fi\n");
    }
    package.scripts.after_install.insert_str(0, &create);
    remove
}

/// The way from a link to its target.
fn relative(link: &str, target: &str) -> String {
    let Some(target) = target.strip_prefix('/') else { return target.to_owned() };
    let (from, to): (Vec<&str>, Vec<&str>) = (link.split('/').collect(), target.split('/').collect());
    let same = from.iter().zip(&to).take_while(|(a, b)| a == b).count().min(from.len() - 1);
    let up = std::iter::repeat_n("..", from.len() - 1 - same);
    up.chain(to[same..].iter().copied()).collect::<Vec<_>>().join("/")
}

/// FreeBSD counts its releases: 14.3 is 1403000.
fn system_number(version: &str) -> Option<String> {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().ok());
    let (major, minor) = (parts.next()??, parts.next().flatten().unwrap_or(0));
    Some((major * 100_000 + minor * 1_000).to_string())
}

fn scripts(package: &Package, unchanged: &str) -> Value {
    let scripts = &package.scripts;
    let mut all = Map::new();
    for (name, body) in [("pre-install", &scripts.before_install), ("post-install", &scripts.after_install)] {
        if !body.is_empty() {
            all.insert(name.into(), format!("set -e\n{body}").into());
        }
    }
    let remove = match scripts.before_remove.as_str() {
        "" => String::new(),
        // A new version does not need any of this.
        body => format!("if [ -z \"$PKG_UPGRADE\" ]; then\n{body}fi\n"),
    };
    if !remove.is_empty() || !unchanged.is_empty() {
        all.insert("pre-deinstall".into(), (remove + unchanged).into());
    }
    all.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_lead_from_their_folder_to_the_target() {
        for (link, target, way) in [
            ("usr/local/bin/notes", "/usr/local/lib/notes/notes", "../lib/notes/notes"),
            ("usr/local/lib/notes/a", "/usr/local/lib/notes/b", "b"),
            ("usr/local/bin/notes", "/opt/notes", "../../../opt/notes"),
            ("usr/local/lib/notes/a.so", "a.so.1", "a.so.1"),
        ] {
            assert_eq!(relative(link, target), way);
        }
    }

    #[test]
    fn releases_have_a_number() {
        assert_eq!(system_number("14.3").as_deref(), Some("1403000"));
        assert_eq!(system_number("15").as_deref(), Some("1500000"));
        assert_eq!(system_number("new"), None);
    }
}
