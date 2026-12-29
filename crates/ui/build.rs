//! Compresses the fonts, because they are a part of every installer.

use lzma_rust2::{XzOptions, XzWriter};
use std::{env, fs, io::Write, path::Path};

const FONTS: [&str; 2] = ["assets/Inter-Regular.ttf", "assets/Inter-SemiBold.ttf"];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let [regular, semibold] = FONTS.map(|name| {
        println!("cargo::rerun-if-changed={name}");
        fs::read(name).unwrap_or_else(|e| panic!("{name}: {e}"))
    });
    // Together they get smaller, because they have a lot in common. The length of the first one tells them apart.
    let all = [&(regular.len() as u32).to_le_bytes()[..], &regular, &semibold].concat();
    let mut out = XzWriter::new(Vec::new(), XzOptions::with_preset(9)).unwrap();
    out.write_all(&all).unwrap();
    let folder = env::var("OUT_DIR").unwrap();
    fs::write(Path::new(&folder).join("fonts.xz"), out.finish().unwrap()).unwrap();
}
