//! Keeps the licences of all libraries together. They ask for being mentioned wherever a program that
//! contains them is passed on, and that includes every installer.
//!
//! After a change of the dependencies: `UPDATE_NOTICES=1 cargo test -p installwerk --test notices`

use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const SYSTEMS: [&str; 10] = [
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "x86_64-unknown-freebsd",
    "aarch64-unknown-freebsd",
];

struct Library {
    name: String,
    version: String,
    license: String,
    authors: String,
    folder: PathBuf,
}

/// Everything that becomes a part of the finished `programs`, on any system.
fn libraries(programs: &[&str]) -> BTreeMap<String, Library> {
    let mut all = BTreeMap::new();
    for system in SYSTEMS {
        let args = ["metadata", "--format-version", "1", "--locked", "--filter-platform", system];
        let out = Command::new(env!("CARGO")).args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let data: Value = serde_json::from_slice(&out.stdout).unwrap();
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let packages: BTreeMap<String, &Value> =
            data["packages"].as_array().unwrap().iter().map(|p| (text(&p["id"]), p)).collect();
        let nodes: BTreeMap<String, &Value> =
            data["resolve"]["nodes"].as_array().unwrap().iter().map(|n| (text(&n["id"]), n)).collect();
        let mut open: Vec<String> = packages
            .iter()
            .filter(|(_, p)| programs.contains(&p["name"].as_str().unwrap()))
            .map(|(id, _)| id.clone())
            .collect();
        let mut seen = BTreeSet::new();
        while let Some(id) = open.pop() {
            if !seen.insert(id.clone()) {
                continue;
            }
            for dependency in nodes[&id]["deps"].as_array().unwrap() {
                // Tools for building and testing do not get into the programs.
                let kinds = dependency["dep_kinds"].as_array().unwrap();
                if kinds.iter().any(|k| k["kind"].is_null()) {
                    open.push(text(&dependency["pkg"]));
                }
            }
            let package = packages[&id];
            // Libraries of the project itself need no mention; copies of other people's code in `vendor` do.
            let own = package["source"].is_null();
            if own && !Path::new(package["manifest_path"].as_str().unwrap()).components().any(vendored) {
                continue;
            }
            // Names are enough; nobody asked for being written to.
            let name_only = |author: &Value| text(author).split('<').next().unwrap_or("").trim().to_owned();
            let authors = package["authors"].as_array().unwrap().iter().map(name_only).collect::<Vec<_>>();
            let (name, version) = (text(&package["name"]), text(&package["version"]));
            let folder = Path::new(package["manifest_path"].as_str().unwrap()).parent().unwrap().to_owned();
            all.insert(
                format!("{name} {version}"),
                Library {
                    license: text(&package["license"]),
                    authors: authors.join(", "),
                    name,
                    version,
                    folder,
                },
            );
        }
    }
    all
}

fn vendored(part: std::path::Component) -> bool {
    part.as_os_str() == "vendor"
}

/// The texts that belong to a library. If there is a choice, the shortest common licence is enough.
fn texts(library: &Library) -> Vec<String> {
    let mut files: Vec<PathBuf> = fs::read_dir(&library.folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let name = p.file_name().unwrap().to_string_lossy().to_uppercase();
            p.is_file()
                && ["LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "OFL"]
                    .iter()
                    .any(|start| name.starts_with(start))
        })
        .collect();
    files.sort();
    let read =
        |p: &PathBuf| fs::read_to_string(p).unwrap_or_default().replace("\r\n", "\n").trim().to_owned();
    let mit: Vec<_> = files
        .iter()
        .map(read)
        .filter(|t| t.contains("Permission is hereby granted, free of charge"))
        .collect();
    if library.license.contains("MIT") && !mit.is_empty() {
        // Whoever has taken over something from others says so in a file of its own.
        let own = |p: &&PathBuf| p.file_name().unwrap().to_string_lossy().starts_with("NOTICE");
        return mit.into_iter().take(1).chain(files.iter().filter(own).map(read)).collect();
    }
    if !files.is_empty() {
        return files.iter().map(read).collect();
    }
    if library.license.contains("MIT") {
        let own = include_str!("../../../LICENSE");
        let body = &own[own.find("Permission is hereby").unwrap()..];
        return vec![format!("MIT License\n\nCopyright (c) {}\n\n{}", library.authors, body.trim())];
    }
    vec![format!("Licence: {}\nAuthors: {}", library.license, library.authors)]
}

fn notices(programs: &[&str]) -> String {
    let mut by_text: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    let mut add = |name: String, text: String| {
        let key = text.split_whitespace().collect::<Vec<_>>().join(" ");
        by_text.entry(key).or_insert_with(|| (text, Vec::new())).1.push(name);
    };
    for library in libraries(programs).values() {
        for text in texts(library) {
            add(format!("{} {} ({})", library.name, library.version, library.license), text);
        }
    }
    let fonts = [
        ("Inter (font)", include_str!("../../ui/assets/Inter-LICENSE.txt")),
        ("JetBrains Mono (font)", include_str!("../../studio/assets/JetBrainsMono-LICENSE.txt")),
    ];
    for (name, text) in fonts.into_iter().take(if programs.contains(&"installwerk-studio") { 2 } else { 1 }) {
        add(name.to_owned(), text.replace("\r\n", "\n").trim().to_owned());
    }
    let mut parts: Vec<(Vec<String>, String)> = by_text.into_values().map(|(t, names)| (names, t)).collect();
    parts.sort();
    let line = "-".repeat(78);
    let parts: String = parts
        .into_iter()
        .map(|(names, text)| format!("\n{line}\n{}\n{line}\n\n{text}\n", names.join("\n")))
        .collect();
    format!("This program contains the following works of other people. Thank you.\n{parts}")
}

#[test]
fn all_licences_are_mentioned() {
    // Cargo knows the libraries. It is missing where only finished tests are run.
    if !Path::new(env!("CARGO")).exists() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (file, programs) in [
        ("crates/builder/src/notices.txt", &["installwerk-runtime"][..]),
        ("setup/THIRD-PARTY.txt", &["installwerk", "installwerk-studio", "installwerk-runtime"]),
    ] {
        let (path, expected) = (root.join(file), notices(programs));
        if env::var_os("UPDATE_NOTICES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &expected).unwrap();
        }
        let found = fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        let hint = "UPDATE_NOTICES=1 cargo test -p installwerk --test notices";
        assert!(found == expected, "{file} is outdated; run {hint}");
    }
}
