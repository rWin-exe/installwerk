//! Everything around the finished files that helps to bring them to people.

mod managers;

use crate::{
    build::Built,
    compile::{self, Compiled},
    diagnostic::{Diagnostic, mistake, say},
    files,
    load::Loaded,
    project::{Format, Manager},
};
use anyhow::{Context, Result};
use installwerk_core::{Os, Platform, container::file_hash, placeholder};
use std::{fs, path::PathBuf};

/// Points out what is missing for publishing. It does not depend on the system.
pub fn check(loaded: &Loaded) -> Vec<Diagnostic> {
    let publish = &loaded.project.publish;
    let mut messages = Vec::new();
    match &publish.url {
        Some(url) => {
            if !url.starts_with("https://") || url.contains(char::is_whitespace) {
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
        None => {}
    }
    let targets = compile::targets(loaded);
    let builds = |os: Os, format: Format| {
        let formats = &loaded.project.build.formats;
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
    Ok(format!("{}/{}", folder.trim_end_matches('/'), file.replace(' ', "%20")))
}

/// One finished file with everything that others want to know about it.
struct Published {
    built: Built,
    compiled: Compiled,
    url: String,
    sha256: String,
}

/// Writes the descriptions for package managers. Returns the files.
pub fn finish(loaded: &Loaded, built: &[Built]) -> Result<Vec<PathBuf>> {
    let managers = &loaded.project.publish.managers;
    if managers.is_empty() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for built in built {
        let (compiled, _) = compile::compile(loaded, built.target);
        let name = built.path.file_name().unwrap_or_default().to_string_lossy();
        files.push(Published {
            url: address(loaded, built.target, &name).map_err(|e| anyhow::anyhow!("publish.url: {e}"))?,
            sha256: file_hash(&built.path)?,
            built: built.clone(),
            compiled: compiled.context("the project contains errors")?,
        });
    }
    let mut written = Vec::new();
    for manager in managers {
        for (name, text) in managers::describe(*manager, &files) {
            let path = loaded.folder.join(&loaded.project.build.output).join(manager.key()).join(name);
            let folder = path.parent().context("a file is always in a folder")?;
            fs::create_dir_all(folder).with_context(|| format!("cannot create {}", folder.display()))?;
            fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))?;
            written.push(path);
        }
    }
    Ok(written)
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
    fn common_licences_are_recognised() {
        assert_eq!(license_name(include_str!("../../../LICENSE")), "MIT");
        assert_eq!(license_name("All rights reserved."), "Proprietary");
        assert_eq!(license_name("  GNU GENERAL PUBLIC LICENSE\n     Version 3, 29 June 2007"), "GPL-3.0");
    }
}
