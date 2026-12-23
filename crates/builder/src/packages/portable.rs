//! The program without an installer: unpack it anywhere and start it.

use super::{Node, Suggested, Tree, copy, tar::Tar};
use crate::{compile::Compiled, zip::Zip};
use anyhow::{Result, ensure};
use flate2::{Compression, write::GzEncoder};
use installwerk_core::Os;
use std::io::Write;

/// `.zip` for Windows and macOS, `.tar.gz` for Linux.
pub fn write<W: Write>(
    out: W,
    compiled: &Compiled,
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<W> {
    let m = &compiled.manifest;
    // Without an installation, the program finds its own files where it is.
    let place = |name: &str| (name == "app").then(|| ".".to_owned());
    let files = Suggested::new(m).files(compiled, &place)?;
    let mut tree = Tree::default();
    // Applications for macOS are folders already; everything else gets one, so that unpacking makes no mess.
    let single = |path: &str| path.split('/').nth(1).is_some_and(|first| first.ends_with(".app"));
    let loose = files.nodes.keys().filter(|p| *p != ".").all(|p| single(p));
    let version = m.app.version.trim_start_matches(['v', 'V']);
    let root = format!("{} {version}", m.app.name).replace(['/', '\\', ':'], "-");
    for (path, node) in files.nodes {
        let inside = path.trim_start_matches('.').trim_start_matches('/').to_owned();
        if !inside.is_empty() {
            tree.add(&if loose { inside } else { format!("{root}/{inside}") }, node);
        }
    }
    ensure!(!tree.nodes.is_empty(), "there are no files for a portable version");
    let total = tree.size();
    let mut done = 0;
    let mut step = |n: u64| {
        done += n;
        progress(done, total);
    };
    if m.platform.is_some_and(|p| p.os == Os::Linux) {
        let level = if small { Compression::best() } else { Compression::fast() };
        let mut tar = Tar::new(GzEncoder::new(out, level));
        for (path, node) in &tree.nodes {
            tar.add(path, node, &mut step)?;
        }
        return Ok(tar.finish()?.finish()?);
    }
    let mut zip = Zip::new(out);
    for (path, node) in &tree.nodes {
        match node {
            Node::Folder => zip.folder(path)?,
            Node::Link(target) => zip.link(path, target)?,
            Node::File { content, executable } => {
                let mut bytes = Vec::new();
                copy(content, &mut |part| {
                    bytes.extend_from_slice(part);
                    Ok(())
                })?;
                zip.file(path, &bytes, *executable)?;
                step(bytes.len() as u64);
            }
        }
    }
    zip.finish()
}
