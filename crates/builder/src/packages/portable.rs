//! The program without an installer: unpack it anywhere and start it.

use super::{Suggested, Tree, tar::Tar};
use crate::{compile::Compiled, diagnostic::say};
use anyhow::{Result, ensure};
use flate2::{Compression, write::GzEncoder};
use installwerk_core::{Manifest, Os};
use std::io::Write;

/// The folder that everything is in.
pub fn folder(m: &Manifest) -> String {
    format!("{} {}", m.app.name, m.app.version.trim_start_matches(['v', 'V'])).replace(['/', '\\', ':'], "-")
}

/// `.zip` for Windows and macOS, `.tar.gz` for Linux and FreeBSD.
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
    let root = folder(m);
    for (path, node) in files.nodes {
        let inside = path.trim_start_matches('.').trim_start_matches('/').to_owned();
        if !inside.is_empty() {
            tree.add(&if loose { inside } else { format!("{root}/{inside}") }, node);
        }
    }
    ensure!(!tree.nodes.is_empty(), say!("there are no files for a portable version"));
    let total = tree.size();
    let mut done = 0;
    let mut step = |n: u64| {
        done += n;
        progress(done, total);
    };
    if m.platform.is_some_and(|p| matches!(p.os, Os::Linux | Os::Freebsd)) {
        let level = if small { Compression::best() } else { Compression::fast() };
        let mut tar = Tar::new(GzEncoder::new(out, level));
        for (path, node) in &tree.nodes {
            tar.add(path, node, &mut step)?;
        }
        return Ok(tar.finish()?.finish()?);
    }
    super::zip(out, &tree, &mut step)
}
