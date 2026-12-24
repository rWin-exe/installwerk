//! Packages for Void Linux.

use super::{
    Node, Package, arch, checksum, libraries, license, publisher, size_of_node, tar::Tar, wanted, xz,
};
use crate::{compile::Compiled, project::Format};
use anyhow::Result;
use installwerk_core::{Platform, freedesktop::shell_quote, text::escape_xml};
use serde_json::{Map, Value, json};
use sha2::Sha256;
use std::{collections::BTreeSet, fs::File, path::Path};

pub fn write(
    path: &Path,
    compiled: &Compiled,
    target: Platform,
    wanted: &[String],
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let package = Package::new(compiled, Format::Xbps)?;
    let total = package.tree.size();
    // These come first, exactly in this order.
    let mut tar = Tar::new(xz(File::create(path)?, small)?);
    let (install, remove) = scripts(&package);
    for (name, script) in [("./INSTALL", &install), ("./REMOVE", &remove)] {
        if !script.is_empty() {
            tar.text(name, script, true)?;
        }
    }
    tar.text("./props.plist", &properties(&package, compiled, target, wanted, total), false)?;
    tar.text("./files.plist", &files(&package)?, false)?;
    let mut done = 0;
    for (path, node) in package.tree.nodes.iter().filter(|(_, node)| !matches!(node, Node::Folder)) {
        tar.add(&format!("./{path}"), node, &mut |n| {
            done += n;
            progress(done, total);
        })?;
    }
    Ok(tar.finish()?.finish()?.sync_all()?)
}

fn properties(
    package: &Package,
    compiled: &Compiled,
    target: Platform,
    needs: &[String],
    size: u64,
) -> String {
    let m = &compiled.manifest;
    let revision = format!("{}_1", package.version);
    let libraries = package.needs.libraries.iter();
    let names = libraries.filter_map(|l| libraries::package_of(l, Format::Xbps));
    let mut depends: BTreeSet<String> = names.map(|name| format!("{name}>=0")).collect();
    depends.extend(m.requirements.glibc.iter().map(|version| format!("glibc>={version}_1")));
    depends.extend(needs.iter().map(|text| {
        let wanted = wanted(text);
        let (is, version) = wanted.relation.unwrap_or((">=", "0"));
        format!("{}{is}{version}", wanted.name)
    }));
    let mut all = json!({
        "architecture": arch(target, Format::Xbps),
        "installed_size": size,
        "maintainer": publisher(m),
        "pkgname": package.name,
        "pkgver": format!("{}-{revision}", package.name),
        "short_desc": package.summary,
        "version": revision,
    });
    let settings: Vec<String> = package.tree.settings.iter().map(|path| format!("/{path}")).collect();
    for (key, value) in [
        ("conf_files", json!(settings)),
        ("homepage", json!(m.app.website)),
        ("license", json!(license(m).unwrap_or_default())),
        ("long_desc", json!(package.description)),
        ("run_depends", json!(depends)),
        ("shlib-requires", json!(package.needs.libraries)),
    ] {
        if value != json!("") && value != json!([]) {
            all[key] = value;
        }
    }
    list(&all)
}

/// What belongs to the package, with checksums.
fn files(package: &Package) -> Result<String> {
    let mut all = Map::new();
    for (path, node) in &package.tree.nodes {
        let mut entry = json!({ "file": format!("/{path}") });
        let kind = match node {
            Node::Folder => "dirs",
            Node::Link(target) => {
                entry["target"] = absolute(path, target).into();
                "links"
            }
            Node::File { content, .. } => {
                entry["sha256"] = checksum::<Sha256>(content)?.into();
                entry["size"] = size_of_node(node).into();
                if package.tree.settings.contains(path) { "conf_files" } else { "files" }
            }
        };
        let group = all.entry(kind).or_insert_with(|| json!([]));
        group.as_array_mut().expect("created as a list").push(entry);
    }
    Ok(list(&Value::Object(all)))
}

/// The place that a link leads to.
fn absolute(link: &str, target: &str) -> String {
    if target.starts_with('/') {
        return target.to_owned();
    }
    let mut parts: Vec<&str> = link.split('/').collect();
    parts.pop();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    format!("/{}", parts.join("/"))
}

/// There is one script for everything around installing and another one for removing.
fn scripts(package: &Package) -> (String, String) {
    let (tree, scripts) = (&package.tree, &package.scripts);
    // The desktop only learns about new entries if somebody tells it.
    let kinds = [
        ("usr/share/applications/", "update-desktopdb"),
        ("usr/share/mime/", "mimedb"),
        ("usr/share/icons/", "gtk-icon-cache"),
    ];
    let used = kinds.into_iter().filter(|(folder, _)| tree.nodes.keys().any(|path| path.starts_with(folder)));
    let used: Vec<&str> = used.map(|(_, name)| name).collect();
    let tell = |moment: &str| {
        if used.is_empty() {
            return String::new();
        }
        format!(
            "export gtk_iconcache_dirs=/usr/share/icons/hicolor\nfor name in {}; do\n  \
             trigger=/usr/libexec/xbps-triggers/$name\n  \
             if [ -x $trigger ]; then $trigger run {moment} \"$2\" \"$3\" \"$4\" || true; fi\ndone\n",
            used.join(" ")
        )
    };
    // Only files are unpacked, so folders without contents have to be created here.
    let empty = tree.empty_folders().into_iter();
    let empty: String =
        empty.map(|path| format!("mkdir -p {}\n", shell_quote(&format!("/{path}")))).collect();

    let after = format!("{empty}{}{}", scripts.after_install, tell("post-install"));
    let remove = match scripts.before_remove.as_str() {
        "" => String::new(),
        // A new version does not need any of this.
        body => format!("if [ \"$4\" != yes ]; then\n{body}fi\n"),
    };
    let script = |parts: [(&str, &str); 2]| {
        let used = parts.iter().filter(|(_, body)| !body.is_empty());
        let cases: String = used.map(|(moment, body)| format!("{moment})\n{body};;\n")).collect();
        if cases.is_empty() { cases } else { format!("#!/bin/sh\nset -e\ncase \"$1\" in\n{cases}esac\n") }
    };
    (
        script([("pre", &scripts.before_install), ("post", &after)]),
        script([("pre", &remove), ("post", &tell("post-remove"))]),
    )
}

/// A property list, the notation of this package manager.
fn list(value: &Value) -> String {
    fn write(value: &Value, depth: usize, out: &mut String) {
        let indent = "\t".repeat(depth);
        let mut group = |name: &str, write: &mut dyn FnMut(&mut String)| {
            out.push_str(&format!("{indent}<{name}>\n"));
            write(out);
            out.push_str(&format!("{indent}</{name}>\n"));
        };
        match value {
            Value::Object(map) => group("dict", &mut |out| {
                for (key, value) in map {
                    out.push_str(&format!("{indent}\t<key>{key}</key>\n"));
                    write(value, depth + 1, out);
                }
            }),
            Value::Array(all) => {
                group("array", &mut |out| all.iter().for_each(|value| write(value, depth + 1, out)));
            }
            Value::Number(number) => out.push_str(&format!("{indent}<integer>{number}</integer>\n")),
            other => {
                let text = escape_xml(other.as_str().unwrap_or_default());
                out.push_str(&format!("{indent}<string>{text}</string>\n"));
            }
        }
    }
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple Computer//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n",
    );
    write(value, 0, &mut out);
    out + "</plist>\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_followed_to_their_target() {
        for (link, target, place) in [
            ("usr/bin/notes", "/opt/notes/notes", "/opt/notes/notes"),
            ("opt/notes/lib.so", "lib.so.1", "/opt/notes/lib.so.1"),
            ("opt/notes/lib/a", "../data/./b", "/opt/notes/data/b"),
        ] {
            assert_eq!(absolute(link, target), place);
        }
    }
}
