//! Packages for Slackware and its relatives.
//!
//! Its package manager only unpacks files and deletes them again. Everything else is up to two scripts: one of them
//! runs when the files are there, the other one when they are already gone. Both start in the folder of the system,
//! which is not always the one that is running, so the paths of the package are relative.

use super::{Node, Package, checksum, predecessor, refresh, tar::Tar, text_file, xz};
use crate::{compile::Compiled, diagnostic::say, project::Format};
use anyhow::{Result, bail};
use installwerk_core::freedesktop::shell_quote;
use sha2::Sha256;
use std::{collections::BTreeSet, fmt::Write as _, fs::File, path::Path};

pub fn write(
    path: &Path,
    compiled: &Compiled,
    wanted: &[String],
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let mut package = Package::new(compiled, Format::Slackware)?;
    if let Some(path) = package.tree.nodes.keys().find(|path| path.contains('"')) {
        bail!(say!("packages for Slackware cannot contain a quotation mark in a name: {}", path));
    }
    let names: Vec<&str> = wanted.iter().map(|text| super::wanted(text).name).collect();
    let (install, remove) = scripts(&mut package, compiled, &names)?;
    let description = description(&package, &compiled.manifest.app.website);
    for (name, text) in [
        ("slack-desc", description),
        // Some relatives of Slackware install what is listed here.
        ("slack-required", wanted.iter().map(|text| format!("{text}\n")).collect()),
        ("doinst.sh", install),
        ("douninst.sh", remove),
    ] {
        if !text.is_empty() {
            package.tree.add(&format!("install/{name}"), text_file(text, name.ends_with(".sh")));
        }
    }
    let total = package.tree.size();
    let mut tar = Tar::new(xz(File::create(path)?, small)?);
    // Without this entry, the package manager looks for the files in the wrong place when it removes them.
    tar.add(".", &Node::Folder, &mut |_| {})?;
    let mut done = 0;
    for (path, node) in &package.tree.nodes {
        tar.add(path, node, &mut |n| {
            done += n;
            progress(done, total);
        })?;
    }
    Ok(tar.finish()?.finish()?.sync_all()?)
}

/// Eleven lines, and the first one is the heading as well.
fn description(package: &Package, website: &str) -> String {
    let name = &package.name;
    let mut lines = vec![format!("{name} ({})", package.summary), String::new()];
    for paragraph in package.about().lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && line.chars().count() + word.chars().count() >= 70 {
                lines.push(std::mem::take(&mut line));
            }
            let _ = write!(line, "{}{word}", if line.is_empty() { "" } else { " " });
        }
        lines.push(line);
    }
    lines.truncate(9);
    lines.resize(10, String::new());
    lines.push(website.to_owned());
    lines.iter().map(|line| format!("{}\n", format!("{name}: {line}").trim_end())).collect()
}

/// For after installing and after removing. What they do themselves is taken out of the package.
fn scripts(package: &mut Package, compiled: &Compiled, needs: &[&str]) -> Result<(String, String)> {
    let (name, tree) = (package.name.clone(), &mut package.tree);
    let mut install = String::from("#!/bin/sh\n");
    let mut remove = format!(
        "#!/bin/sh\n\
         # For an upgrade, the package manager gives this script a name that says so.\n\
         case \"$0\" in *-upgraded-*) upgrade=yes ;; *) upgrade= ;; esac\n\
         if [ \"$upgrade\" ]; then echo {} >.{} 2>/dev/null; fi\n",
        shell_quote(&package.version),
        predecessor(&name),
    );
    // Folders that are still there, because something in them was not deleted.
    let mut folders = BTreeSet::new();
    let app = package.app.clone();
    let mut left = |path: &str| {
        let own =
            |folder: &&str| folder.strip_prefix(&app).is_some_and(|r| r.is_empty() || r.starts_with('/'));
        let all = path.match_indices('/').map(|(i, _)| &path[..i]).filter(own);
        folders.extend(all.map(str::to_owned));
    };

    // Settings belong to whoever has changed them. All others are replaced and removed like any other file.
    let mut settings = (String::new(), String::new());
    for path in std::mem::take(&mut tree.settings) {
        let Some(node @ Node::File { .. }) = tree.nodes.remove(&path) else { continue };
        let Node::File { content, .. } = &node else { continue };
        let _ = writeln!(settings.0, "settings {}", shell_quote(&path));
        let _ = writeln!(settings.1, "settings {} {}", shell_quote(&path), checksum::<Sha256>(content)?);
        left(&path);
        tree.nodes.insert(format!("{path}.new"), node);
    }
    if !settings.0.is_empty() {
        install += "settings() {\n\
             \tif [ ! -e \"$1\" ]; then\n\t\tmv \"$1.new\" \"$1\"\n\
             \telif [ \"$(md5sum <\"$1\")\" = \"$(md5sum <\"$1.new\")\" ]; then\n\t\trm \"$1.new\"\n\tfi\n}\n";
        install += &settings.0;
        remove += "settings() {\n\
             \t[ \"$(sha256sum 2>/dev/null <\"$1\")\" = \"$2  -\" ] || return 0\n\
             \tif [ -z \"$upgrade\" ]; then\n\t\trm \"$1\"\n\
             \telif [ -e \"$1.new\" ]; then\n\t\tmv \"$1.new\" \"$1\"\n\tfi\n}\n";
        remove += &settings.1;
    }

    // Names that the package manager writes down in another way, so that it does not find them again.
    let mut lost = String::new();
    let mut lose = |path: &str, written: &str| {
        let _ = writeln!(lost, "lost {} {}", shell_quote(path), shell_quote(written));
        left(path);
    };
    for path in tree.nodes.iter().filter(|(_, node)| matches!(node, Node::File { .. })).map(|(path, _)| path)
    {
        let written = octal(path);
        if written != *path {
            lose(path, &written);
        }
    }
    let links: Vec<(String, String)> = tree
        .nodes
        .iter()
        .filter_map(|(path, node)| match node {
            Node::Link(target) => Some((path.clone(), target.clone())),
            _ => None,
        })
        .collect();
    for (path, target) in &links {
        let (folder, link) = path.rsplit_once('/').unwrap_or((".", path));
        let (folder, link) = (escaped(folder), escaped(link));
        // The package manager looks for exactly this line to find out which links it has to delete.
        let line = format!("( cd {folder} ; rm -rf {link} )");
        let _ = writeln!(install, "{line}\n( cd {folder} ; ln -sf {} {link} )", escaped(target));
        if escaped(path) != *path {
            lose(path, &line);
        }
    }
    tree.nodes.retain(|_, node| !matches!(node, Node::Link(_)));
    if !lost.is_empty() {
        let _ = write!(
            remove,
            "lost() {{\n\
             \tif [ \"$upgrade\" ] && cat var/lib/pkgtools/*/{name}-* 2>/dev/null | grep -qxF -e \"$1\" -e \"$2\"; \
             then\n\t\treturn\n\tfi\n\
             \trm -f \"$1\"\n}}\n{lost}"
        );
    }
    if !folders.is_empty() {
        let folders: Vec<String> = folders.iter().rev().map(|folder| shell_quote(folder)).collect();
        let _ = writeln!(remove, "rmdir {} 2>/dev/null", folders.join(" "));
    }

    let refresh = refresh(&package.tree);
    let commands = |body: &str| match body {
        "" => String::new(),
        body => format!("(\nset -e\n{body}) </dev/null || echo \"Some commands of {name} have failed.\"\n"),
    };
    let here = "if [ \"$PWD\" = / ]; then\n";
    let missing = missing(package, compiled, needs);
    let after = format!("{missing}{refresh}{}", commands(&package.scripts.after_install));
    if !after.is_empty() {
        let _ = writeln!(install, "{here}{after}fi");
    }
    let _ = writeln!(install, "rm -f .{}", predecessor(&name));
    let after = format!("{refresh}{}", commands(&package.scripts.before_remove));
    if !after.is_empty() {
        let _ = writeln!(remove, "[ -z \"$upgrade\" ] || exit 0\n{here}{after}fi");
    }
    Ok((install, remove))
}

/// Names everything that the program needs and that is not there, because nobody else does.
fn missing(package: &Package, compiled: &Compiled, needs: &[&str]) -> String {
    let mut out = String::new();
    if let Some(version) = &compiled.manifest.requirements.glibc {
        let _ = writeln!(
            out,
            "libc=$(/sbin/ldconfig --version | sed -n '1s/.* //p')\n\
             [ \"$(printf '%s\\n' {version} \"$libc\" | sort -V | head -n 1)\" = {version} ] || \
             missing=\"$missing glibc-{version}\""
        );
    }
    let list = |names: &mut dyn Iterator<Item = &str>| names.map(shell_quote).collect::<Vec<_>>().join(" ");
    let libraries = list(&mut package.needs.libraries.iter().map(String::as_str));
    if !libraries.is_empty() {
        let _ = writeln!(
            out,
            "for library in {libraries}; do\n\
             \t/sbin/ldconfig -p | grep -qF \"\t$library (\" || missing=\"$missing $library\"\ndone"
        );
    }
    let packages = list(&mut needs.iter().copied());
    if !packages.is_empty() {
        let _ = writeln!(
            out,
            "for package in {packages}; do\n\
             \tls var/lib/pkgtools/packages | sed 's/-[^-]*-[^-]*-[^-]*$//' | grep -qxF \"$package\" || \
             missing=\"$missing $package\"\ndone"
        );
    }
    if !out.is_empty() {
        out.insert_str(0, "missing=\n");
        let _ = writeln!(
            out,
            "[ -z \"$missing\" ] || echo \"{} needs something that is not there:$missing\"",
            package.name
        );
    }
    out
}

/// How a list of files shows this path if the language of the system does not know all of its characters.
fn octal(path: &str) -> String {
    path.bytes().fold(String::new(), |mut out, byte| {
        match byte {
            b' '..=b'~' => out.push(char::from(byte)),
            _ => drop(write!(out, "\\{byte:03o}")),
        }
        out
    })
}

/// Protects a name from the shell the way the program for creating packages does it.
fn escaped(text: &str) -> String {
    text.chars().fold(String::new(), |mut out, c| {
        if " \"#$&'()*;<>?[\\`{|~".contains(c) {
            out.push('\\');
        }
        out.push(c);
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_written_like_the_system_does_it() {
        assert_eq!(octal("opt/übersicht für.txt"), "opt/\\303\\274bersicht f\\303\\274r.txt");
        assert_eq!(octal("opt/a $b (c).txt"), "opt/a $b (c).txt");
        assert_eq!(escaped("a $b (c)/d.txt"), "a\\ \\$b\\ \\(c\\)/d.txt");
    }
}
