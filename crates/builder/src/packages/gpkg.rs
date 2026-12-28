//! Packages for Gentoo, in the format that its package manager creates itself. The standard behind it is GLEP 78.

use super::{
    DATE, Node, Package, arch, copy, libraries, license, publisher, refresh, size_of_node, slug, tar::Tar,
    text_file, wanted, xz,
};
use crate::{compile::Compiled, project::Format};
use anyhow::Result;
use bzip2::{Compression, write::BzEncoder};
use installwerk_core::{
    Arch, Platform,
    container::{Content, hex},
    freedesktop::shell_quote,
};
use sha2::{Digest, Sha512};
use std::{fmt::Write as _, fs::File, io::Write, path::Path};

/// Packages from elsewhere have no group of their own there.
const CATEGORY: &str = "app-misc";

/// The package manager insists on the names of files, and there is no place for the processor in them. But several
/// builds of the same version are allowed.
pub fn build_number(target: Platform) -> u32 {
    if target.arch == Some(Arch::Arm64) { 2 } else { 1 }
}

pub fn write(
    path: &Path,
    compiled: &Compiled,
    target: Platform,
    wanted: &[String],
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let mut package = Package::new(compiled, Format::Gpkg)?;
    protect_settings(&mut package);
    let total = package.tree.size();
    // An archive with archives. The one with the files is too large for the memory.
    let image = path.with_extension("image");
    let result = write_image(&image, &package, small, total, progress).and_then(|()| {
        let mut about = Tar::new(xz(Vec::new(), true)?);
        for (name, content) in description(&package, compiled, target, wanted, total)? {
            let node = Node::File { content: Content::Bytes(content), executable: false };
            // There must not be an entry for the folder.
            about.add(&format!("metadata/{name}"), &node, &mut |_| {})?;
        }
        let about = Content::Bytes(about.finish()?.finish()?);
        let folder = format!("{}-{}-{}", package.name, package.version, build_number(target));
        let mut out = Tar::new(File::create(path)?);
        let mut list = String::new();
        for (name, content) in [
            ("gpkg-1", Content::Bytes(Vec::new())),
            ("metadata.tar.xz", about),
            ("image.tar.xz", Content::File(image.clone())),
        ] {
            let (mut blake, mut sha) = (blake2b_simd::State::new(), Sha512::new());
            copy(&content, &mut |part| {
                blake.update(part);
                sha.update(part);
                Ok(())
            })?;
            let node = Node::File { content, executable: false };
            let (size, blake, sha) = (size_of_node(&node), blake.finalize().to_hex(), hex(&sha.finalize()));
            let _ = writeln!(list, "DATA {name} {size} BLAKE2B {blake} SHA512 {sha}");
            out.add(&format!("{folder}/{name}"), &node, &mut |_| {})?;
        }
        out.text(&format!("{folder}/Manifest"), &list, false)?;
        Ok(out.finish()?.sync_all()?)
    });
    let _ = std::fs::remove_file(&image);
    result
}

fn write_image(
    path: &Path,
    package: &Package,
    small: bool,
    total: u64,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let mut tar = Tar::new(xz(File::create(path)?, small)?);
    tar.add("image", &Node::Folder, &mut |_| {})?;
    let mut done = 0;
    for (path, node) in &package.tree.nodes {
        tar.add(&format!("image/{path}"), node, &mut |n| {
            done += n;
            progress(done, total);
        })?;
    }
    Ok(tar.finish()?.finish()?.sync_all()?)
}

/// Only settings in `/etc` are safe from upgrades. All others have to be named.
fn protect_settings(package: &mut Package) {
    let others = package.tree.settings.iter().filter(|path| !path.starts_with("etc/"));
    let others: Vec<String> = others.map(|path| format!("/{}", path.replace(' ', "\\ "))).collect();
    if !others.is_empty() {
        let text = format!("CONFIG_PROTECT=\"{}\"\n", others.join(" "));
        package.tree.add(&format!("/etc/env.d/50{}", package.name), text_file(text, false));
    }
}

/// A file for each property.
fn description(
    package: &Package,
    compiled: &Compiled,
    target: Platform,
    needs: &[String],
    size: u64,
) -> Result<Vec<(String, Vec<u8>)>> {
    let m = &compiled.manifest;
    let full_name = format!("{}-{}", package.name, package.version);
    let (functions, phases) = functions(package);
    let mut depends: Vec<String> =
        m.requirements.glibc.iter().map(|version| format!(">=sys-libs/glibc-{version}")).collect();
    let libraries = package.needs.libraries.iter().filter_map(|l| libraries::package_of(l, Format::Gpkg));
    for name in libraries.map(str::to_owned).chain(needs.iter().map(|text| atom(text))) {
        if !depends.contains(&name) {
            depends.push(name);
        }
    }
    let license = match license(m) {
        // People would have to allow it first, although they have already chosen the package.
        None | Some("Proprietary") => String::new(),
        Some(name) if name.contains("GPL") => name.trim_end_matches(".0").to_owned(),
        Some(name) => name.to_owned(),
    };
    let ebuild = format!(
        "EAPI=8\nDESCRIPTION={}\nHOMEPAGE={}\nLICENSE={}\nSLOT=0\nKEYWORDS={}\nRDEPEND={}\n\n{functions}",
        shell_quote(&package.summary),
        shell_quote(&m.app.website),
        shell_quote(&license),
        arch(target, Format::Gpkg),
        shell_quote(&depends.join(" ")),
    );
    // Libraries that are still needed stay when the system gets newer ones.
    let (kind, group) = match target.arch {
        Some(Arch::Arm64) => ("AARCH64", "arm_64"),
        _ => ("X86_64", "x86_64"),
    };
    let programs = package.needs.programs.iter().map(|(path, program)| {
        format!("{kind};/{path};{};{};{};{group}", program.name, program.folders, program.libraries.join(","))
    });
    let mut environment = BzEncoder::new(Vec::new(), Compression::best());
    environment.write_all(format!("declare -x EAPI=\"8\"\n{functions}").as_bytes())?;
    let files = [
        ("BUILD_ID", build_number(target).to_string()),
        ("BUILD_TIME", DATE.to_string()),
        ("CATEGORY", CATEGORY.to_owned()),
        ("DEFINED_PHASES", phases),
        ("DESCRIPTION", package.summary.clone()),
        ("EAPI", "8".to_owned()),
        ("HOMEPAGE", m.app.website.clone()),
        ("KEYWORDS", arch(target, Format::Gpkg).to_owned()),
        ("LICENSE", license),
        ("NEEDED.ELF.2", programs.collect::<Vec<_>>().join("\n")),
        ("PF", full_name.clone()),
        ("RDEPEND", depends.join(" ")),
        ("SIZE", size.to_string()),
        ("SLOT", "0".to_owned()),
        // Where a package comes from is shown behind its name.
        ("repository", slug(&publisher(m))),
    ];
    let files = files.into_iter().filter(|(_, text)| !text.is_empty());
    let files = files.map(|(name, text)| (name.to_owned(), format!("{text}\n").into_bytes()));
    let more = [
        (format!("{full_name}.ebuild"), ebuild.into_bytes()),
        ("environment.bz2".to_owned(), environment.finish()?),
    ];
    Ok(files.chain(more).collect())
}

/// `media-video/ffmpeg >= 6` in the notation of Gentoo. Whoever knows that one can use it as well.
fn atom(text: &str) -> String {
    let own = text.starts_with(['<', '>', '=', '~', '!']) || text.contains(['(', '[']);
    let Some((is, version)) = wanted(text).relation.filter(|_| !own) else { return text.trim().to_owned() };
    format!("{}{}-{version}", if is == "==" { "=" } else { is }, wanted(text).name)
}

/// The package manager calls one function for each occasion. Returns them together with a list of the occasions.
fn functions(package: &Package) -> (String, String) {
    let scripts = &package.scripts;
    let refresh = refresh(&package.tree);
    let run = |body: &str| match body {
        "" => String::new(),
        body => format!("(\nset -e\n{body}) </dev/null || die \"a command of the package has failed\"\n"),
    };
    let remove = match run(&scripts.before_remove).as_str() {
        "" => String::new(),
        // A new version does not need any of this.
        body => format!("[ -z \"$REPLACED_BY_VERSION\" ] || return 0\n{body}"),
    };
    let (mut out, mut phases) = (String::new(), Vec::new());
    for (phase, body) in [
        ("postinst", refresh.clone() + &run(&scripts.after_install)),
        ("postrm", refresh.clone()),
        ("preinst", run(&scripts.before_install)),
        ("prerm", remove),
    ] {
        if !body.is_empty() {
            // The commands belong to the system that is running, not to one in another folder.
            let _ = write!(out, "pkg_{phase} () {{\n[ -z \"${{ROOT%/}}\" ] || return 0\n{body}}}\n");
            phases.push(phase);
        }
    }
    (out, phases.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requirements_become_atoms() {
        for (text, expected) in [
            ("media-video/ffmpeg", "media-video/ffmpeg"),
            ("media-video/ffmpeg >= 6", ">=media-video/ffmpeg-6"),
            ("media-video/ffmpeg == 6", "=media-video/ffmpeg-6"),
            (">=dev-lang/python-3.11", ">=dev-lang/python-3.11"),
            ("|| ( >=a/b-1 a/c )", "|| ( >=a/b-1 a/c )"),
            ("dev-db/sqlite:3", "dev-db/sqlite:3"),
        ] {
            assert_eq!(atom(text), expected);
        }
    }
}
