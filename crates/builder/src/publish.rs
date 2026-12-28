//! Everything around the finished files that helps to bring them to people.

mod managers;

use crate::{
    build::Built,
    compile::{self, Compiled},
    diagnostic::{Diagnostic, Explain, mistake, say},
    files, keys,
    load::Loaded,
    project::{Format, Manager, Updating},
};
use anyhow::{Context, Result};
use installwerk_core::{
    Os, Platform,
    container::file_hash,
    placeholder,
    update::{Download, Release, is_protected},
};
use std::{collections::BTreeMap, fs, path::PathBuf};

/// Points out what is missing for publishing. It does not depend on the system.
pub fn check(loaded: &Loaded) -> Vec<Diagnostic> {
    let publish = &loaded.project.publish;
    let mut messages = Vec::new();
    match &publish.url {
        Some(url) => {
            if !is_protected(url) || url.contains(char::is_whitespace) {
                messages.push(
                    Diagnostic::error("publish.url", say!("\"{}\" is not a protected web address", url))
                        .help(say!("it has to start with https://")),
                );
            } else if let Err(e) = address(loaded, Platform::current(), "") {
                messages.push(Diagnostic::error("publish.url", mistake(&e)));
            }
        }
        None if !publish.managers.is_empty() => messages.push(
            Diagnostic::error("publish.url", say!("the address for downloads is missing"))
                .help(say!("package managers load your program from there")),
        ),
        None if publish.updates != Updating::Off => messages.push(
            Diagnostic::error("publish.url", say!("the address for downloads is missing"))
                .help(say!("installed programs look for updates there")),
        ),
        None => {}
    }
    if publish.updates != Updating::Off {
        if let Some(url) = &publish.url
            && feed(loaded).is_none()
        {
            messages.push(
                Diagnostic::error("publish.feed", say!("the address for updates is missing")).help(say!(
                    "\"{}\" changes with every version, but installed programs need one that stays",
                    url
                )),
            );
        }
        if let Some(address) = publish.feed.as_ref().filter(|f| !is_protected(f)) {
            messages.push(
                Diagnostic::error("publish.feed", say!("\"{}\" is not a protected web address", address))
                    .help(say!("it has to start with https://")),
            );
        }
        match &publish.key {
            None => messages.push(
                Diagnostic::error("publish.key", say!("updates need a key"))
                    .help(say!("it makes sure that updates can only come from you"))
                    .notation(say!("the command \"installwerk key\" creates it")),
            ),
            Some(key) if keys::place(key).is_err() => {
                messages.push(Diagnostic::error("publish.key", say!("\"{}\" is not a key for updates", key)));
            }
            Some(_) => {}
        }
    }
    // Everything else is about forms, and those may be built at another time or on another computer.
    if loaded.partial {
        return messages;
    }
    let formats = &loaded.project.build.formats;
    if publish.updates != Updating::Off && !formats.is_empty() && !formats.contains(&Format::Installer) {
        messages.push(
            Diagnostic::error("build.formats", say!("updates need the installer"))
                .help(say!("archives and packages are updated in other ways")),
        );
    }
    let targets = compile::targets(loaded);
    let builds = |os: Os, format: Format| {
        let chosen = formats.contains(&format) || formats.is_empty() && format == Format::Installer;
        chosen && targets.iter().any(|t| t.os == os)
    };
    for (i, manager) in publish.managers.iter().enumerate() {
        let field = format!("publish.managers[{i}]");
        let message = match manager {
            Manager::Winget if !builds(Os::Windows, Format::Installer) => {
                say!("{} needs the installer for {}", manager.label(), "Windows")
            }
            Manager::Scoop if !builds(Os::Windows, Format::Portable) => {
                say!("{} needs the portable archive for {}", manager.label(), "Windows")
            }
            Manager::Homebrew
                if ![Format::Dmg, Format::Portable, Format::Installer]
                    .iter()
                    .any(|f| builds(Os::Macos, *f)) =>
            {
                say!("{} needs something to install on {}", manager.label(), "macOS")
            }
            _ => continue,
        };
        messages.push(Diagnostic::warning(field, message).help(say!("choose it in what to build")));
    }
    messages
}

/// Where a file can be loaded after publishing.
fn address(loaded: &Loaded, target: Platform, file: &str) -> Result<String, placeholder::Mistake> {
    let app = &loaded.project.app;
    let version =
        placeholder::expand(&app.version, |n| files::build_value(n, target, "")).unwrap_or_default();
    let url = loaded.project.publish.url.as_deref().unwrap_or_default();
    let folder = placeholder::expand(url, |n| files::build_value(n, target, version.trim()))?;
    Ok(format!("{}/{}", folder.trim_end_matches('/'), encode(file)))
}

/// A file name as a part of a web address. Only what has no place there is replaced.
fn encode(file: &str) -> String {
    let fits = |b: u8| b.is_ascii_graphic() && !b"\"#%<>?[\\]^`{|}".contains(&b);
    file.bytes().map(|b| if fits(b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Name of the file that tells installed programs about the latest version.
fn feed_name(loaded: &Loaded) -> String {
    let app = &loaded.project.app;
    let name = compile::short_name(&app.name, app.id.as_deref().unwrap_or_default());
    format!("{name}.update.json")
}

/// Where installed programs find it. The address must stay the same for all versions.
pub fn feed(loaded: &Loaded) -> Option<String> {
    let publish = &loaded.project.publish;
    if let Some(feed) = &publish.feed {
        return Some(feed.clone());
    }
    let (url, name) = (publish.url.as_ref()?, feed_name(loaded));
    if !url.contains("{version}") {
        return address(loaded, Platform::current(), &name).ok();
    }
    // The download pages of GitHub have a fixed address for the latest version.
    let (repository, _) = url.strip_prefix("https://github.com/")?.split_once("/releases/download/")?;
    Some(format!("https://github.com/{repository}/releases/latest/download/{name}"))
}

/// One finished file with everything that others want to know about it.
struct Published {
    built: Built,
    compiled: Compiled,
    url: String,
    sha256: String,
}

/// Writes the descriptions for installed programs and for package managers. Returns the files.
pub fn finish(loaded: &Loaded, built: &[Built]) -> Result<Vec<PathBuf>> {
    let publish = &loaded.project.publish;
    let managers = &publish.managers;
    if managers.is_empty() && publish.updates == Updating::Off {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for built in built {
        let (compiled, _) = compile::compile(loaded, built.target);
        let name = built.path.file_name().unwrap_or_default().to_string_lossy();
        files.push(Published {
            url: address(loaded, built.target, &name).map_err(|e| mistake(&e))?,
            sha256: file_hash(&built.path)?,
            built: built.clone(),
            compiled: compiled.ok_or_else(|| say!("the project contains errors"))?,
        });
    }
    let mut written = Vec::new();
    if publish.updates != Updating::Off {
        written.extend(describe_update(loaded, &files)?);
    }
    for manager in managers {
        for (name, text) in managers::describe(*manager, &files) {
            let path = loaded.output().join(manager.key()).join(name);
            let folder = path.parent().context("a file is always in a folder")?;
            fs::create_dir_all(folder).explain(|| say!("cannot create {}", folder.display()))?;
            fs::write(&path, text).explain(|| say!("cannot write {}", path.display()))?;
            written.push(path);
        }
    }
    Ok(written)
}

/// Tells installed programs about this version.
fn describe_update(loaded: &Loaded, files: &[Published]) -> Result<Option<PathBuf>> {
    let installers = files.iter().filter(|f| f.built.format == Format::Installer);
    let Some(first) = installers.clone().next() else { return Ok(None) };
    let app = &first.compiled.manifest.app;
    let public = loaded.project.publish.key.as_deref();
    let public = public.ok_or_else(|| say!("updates need a key"))?;
    let key = keys::find(public)?;
    let mut release = Release {
        id: app.id.clone(),
        version: app.version.clone(),
        notes: first.compiled.news.clone().unwrap_or_default(),
        files: BTreeMap::new(),
    };
    let path = loaded.output().join(feed_name(loaded));
    // Other systems may have been built before, for example on other computers.
    let old = fs::read(&path).ok().and_then(|old| Release::verified(&old, public).ok());
    if let Some(old) = old.filter(|old| old.version == release.version && old.id == release.id) {
        release.files = old.files;
    }
    for file in installers {
        let download = Download { url: file.url.clone(), size: file.built.size, sha256: file.sha256.clone() };
        release.files.insert(file.built.target.to_string(), download);
    }
    fs::write(&path, release.signed(key.seed())?).explain(|| say!("cannot write {}", path.display()))?;
    Ok(Some(path))
}

/// Name of common licences in the short form that package managers expect.
pub fn license_name(text: &str) -> &'static str {
    let start: String = text.chars().take(1200).collect::<String>().to_lowercase();
    let words = start.split_whitespace().collect::<Vec<_>>().join(" ");
    let has = |part: &str| words.contains(part);
    match () {
        () if has("permission is hereby granted, free of charge") => "MIT",
        () if has("apache license version 2.0") => "Apache-2.0",
        () if has("mozilla public license version 2.0") => "MPL-2.0",
        () if has("gnu affero general public license version 3") => "AGPL-3.0",
        () if has("gnu lesser general public license version 3") => "LGPL-3.0",
        () if has("gnu general public license version 3") => "GPL-3.0",
        () if has("gnu general public license version 2") => "GPL-2.0",
        () if has("redistribution and use in source and binary forms") => "BSD",
        () if has("permission to use, copy, modify, and/or distribute this software") => "ISC",
        () => "Proprietary",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_become_a_part_of_an_address() {
        assert_eq!(encode("Acme-Notes+x_1.0~a.exe"), "Acme-Notes+x_1.0~a.exe");
        assert_eq!(encode("Grüße 100%#1.exe"), "Gr%C3%BC%C3%9Fe%20100%25%231.exe");
    }

    #[test]
    fn common_licences_are_recognised() {
        assert_eq!(license_name(include_str!("../../../LICENSE")), "MIT");
        assert_eq!(license_name("All rights reserved."), "Proprietary");
        assert_eq!(license_name("  GNU GENERAL PUBLIC LICENSE\n     Version 3, 29 June 2007"), "GPL-3.0");
    }
}
