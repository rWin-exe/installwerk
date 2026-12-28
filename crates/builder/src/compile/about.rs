//! What the program is called, who made it and what the wizard looks like.

use super::{Compiler, names::suggested_id};
use crate::{
    diagnostic::{Diagnostic, Severity, mistake, say, similar},
    edit::quoted,
    files, picture,
};
use image::RgbaImage;
use installwerk_core::{
    Manifest, Text,
    lang::{self, Msg},
    manifest, placeholder,
};
use std::collections::BTreeMap;

impl Compiler<'_> {
    pub(super) fn app(&mut self, m: &mut Manifest) {
        let app = &self.loaded.project.app;
        if app.name.trim().is_empty() {
            self.messages.push(Diagnostic::error("app.name", say!("the name is empty")));
        }
        match placeholder::expand(&app.version, |n| files::build_value(n, self.target, "")) {
            Ok(v) => self.version = v.trim().to_owned(),
            Err(e) => self.messages.push(
                Diagnostic::error("app.version", mistake(&e))
                    .help(say!("with {env:NAME} the environment variable must be set while building")),
            ),
        }
        if !self.version.trim_start_matches(['v', 'V']).starts_with(|c: char| c.is_ascii_digit()) {
            let d = Diagnostic::error("app.version", say!("a version starts with a number"))
                .help(say!("for example \"1.0.0\"; only then can Installwerk tell which one is newer"));
            if !self.messages.iter().any(|m| m.field == "app.version") {
                self.messages.push(d);
            }
        }

        let suggestion = suggested_id(&app.publisher, &app.name);
        match &app.id {
            Some(id) => {
                let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
                if id.is_empty()
                    || !id.chars().all(valid)
                    || !id.starts_with(|c: char| c.is_ascii_alphanumeric())
                {
                    self.messages.push(
                        Diagnostic::error("app.id", say!("\"{}\" cannot be used as ID", id))
                            .help(say!("allowed are letters, digits, dots and hyphens"))
                            .fix(say!("Use a valid ID"), quoted(&suggestion)),
                    );
                }
                self.id = id.clone();
            }
            None if suggestion.is_empty() => self.messages.push(
                Diagnostic::error("app.id", say!("please give the program an ID"))
                    .help(say!("for example \"com.example.notes\"")),
            ),
            None => {
                self.messages.push(
                    Diagnostic::hint("app.id", say!("the project has no permanent ID yet"))
                        .help(say!("with an ID, updates find the program even after you rename it"))
                        .notation(say!("add id = \"{}\" to [app]", suggestion))
                        .fix(say!("Add an ID"), quoted(&suggestion)),
                );
                self.id = suggestion;
            }
        }
        if app.publisher.trim().is_empty() {
            self.messages.push(
                Diagnostic::hint("app.publisher", say!("the project does not say who publishes the program"))
                    .help(say!("the name is shown in the list of installed programs"))
                    .notation(say!("add publisher = \"…\" to [app]")),
            );
        }
        for (field, url) in [("app.website", &app.website), ("app.support", &app.support)] {
            if !url.is_empty() && !url.starts_with("https://") && !url.starts_with("http://") {
                self.messages.push(
                    Diagnostic::error(field, say!("a web address starts with https://"))
                        .fix(say!("Add https://"), quoted(&format!("https://{url}"))),
                );
            }
        }

        m.app = manifest::App {
            id: self.id.clone(),
            name: app.name.trim().to_owned(),
            version: self.version.clone(),
            publisher: app.publisher.trim().to_owned(),
            description: app.description.clone().unwrap_or_default(),
            website: app.website.clone(),
            support: app.support.clone(),
            copyright: app.copyright.clone(),
            main: None,
        };
        m.license = app.license.as_ref().and_then(|l| self.long_text(l, "app.license"));
        if let Some(icon) = &app.icon {
            self.image(icon, "app.icon", true);
        }
    }

    /// Reads a text that is a file of its own, maybe one for each language.
    pub(super) fn long_text(&mut self, files: &Text, field: &str) -> Option<Text> {
        let folder = &self.loaded.folder;
        let mut read = |name: &str| match std::fs::read(folder.join(name)) {
            Err(e) => {
                let reason = if e.kind() == std::io::ErrorKind::NotFound {
                    say!("\"{}\" does not exist", name)
                } else {
                    say!("\"{}\" cannot be read", name)
                };
                self.messages.push(Diagnostic::error(field, reason));
                None
            }
            Ok(bytes) if bytes.starts_with(b"{\\rtf") => {
                self.messages.push(
                    Diagnostic::error(field, say!("\"{}\" is a formatted document", name))
                        .help(say!("save it as plain text (.txt)")),
                );
                None
            }
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => Some(reflow(text.trim_start_matches('\u{feff}'))),
                Err(_) => {
                    self.messages.push(
                        Diagnostic::error(field, say!("\"{}\" contains unreadable characters", name))
                            .help(say!("save the file with the encoding UTF-8")),
                    );
                    None
                }
            },
        };
        match files {
            Text::Same(name) => read(name).map(Text::Same),
            Text::PerLanguage(map) => {
                let texts: BTreeMap<_, _> =
                    map.iter().filter_map(|(l, name)| Some((l.clone(), read(name)?))).collect();
                (!texts.is_empty()).then_some(Text::PerLanguage(texts))
            }
        }
    }

    /// Checks an image without decoding it.
    pub(super) fn image(&mut self, name: &str, field: &str, is_icon: bool) {
        let d = match picture::examine(&self.loaded.folder.join(name)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Diagnostic::error(field, say!("\"{}\" does not exist", name))
            }
            Err(_) => Diagnostic::error(field, say!("\"{}\" cannot be read", name)),
            Ok(Some((picture::Kind::Png, ..))) if !is_icon => return,
            Ok(Some((_, width, height))) if is_icon => {
                if width != height {
                    Diagnostic::error(field, say!("the icon is not square ({} × {})", width, height))
                } else if width < 256 {
                    Diagnostic::warning(field, say!("the icon is only {} × {} pixels", width, height))
                        .help(say!("use at least 256 × 256, better 1024 × 1024, so that it stays sharp"))
                } else {
                    return;
                }
            }
            Ok(_) => {
                let message = if is_icon {
                    say!("\"{}\" is neither a PNG nor an ICO image", name)
                } else {
                    say!("\"{}\" is not a PNG image", name)
                };
                Diagnostic::error(field, message).help(say!("save the image as PNG"))
            }
        };
        self.messages.push(d);
    }

    pub(super) fn picture(&mut self, name: &str, field: &str, width: u32, height: u32) -> Option<RgbaImage> {
        if self.messages.iter().any(|m| m.field == field && m.severity == Severity::Error) {
            return None;
        }
        match picture::load(&self.loaded.folder.join(name), width, height) {
            Ok(image) => Some(image),
            Err(e) => {
                self.messages.push(Diagnostic::error(field, say!("\"{}\" cannot be read: {}", name, e)));
                None
            }
        }
    }

    pub(super) fn design(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        let design = &project.design;
        m.design.theme = design.theme;
        m.design.style = design.style;
        if let Some(accent) = &design.accent {
            if accent.len() == 7
                && accent.starts_with('#')
                && accent[1..].chars().all(|c| c.is_ascii_hexdigit())
            {
                m.design.accent = accent.to_lowercase();
            } else {
                self.messages.push(
                    Diagnostic::error("design.accent", say!("\"{}\" is not a colour", accent))
                        .help(say!("write it like \"#2f6fed\": two digits each for red, green and blue")),
                );
            }
        }
        if let Some(banner) = &design.banner {
            self.image(banner, "design.banner", false);
        }
        m.languages = if design.languages.is_empty() {
            lang::LANGUAGES.iter().map(|(c, _)| (*c).to_owned()).collect()
        } else {
            design.languages.clone()
        };
        let known = || lang::LANGUAGES.iter().map(|(c, _)| *c);
        for (i, code) in design.languages.iter().enumerate() {
            if !lang::is_known(code) {
                self.messages.push(
                    Diagnostic::error(
                        format!("design.languages[{i}]"),
                        say!("the language \"{}\" is not available", code),
                    )
                    .help(say!("available: {}", known().collect::<Vec<_>>().join(", "))),
                );
            }
        }
        let keys = || Msg::ALL.iter().map(|m| m.key());
        for (code, texts) in &project.texts {
            if !lang::is_known(code) {
                let d = Diagnostic::error(
                    format!("texts.{code}"),
                    say!("the language \"{}\" is not available", code),
                );
                self.messages.push(d.help(say!("available: {}", known().collect::<Vec<_>>().join(", "))));
            }
            for key in texts.keys().filter(|k| !keys().any(|known| known == k.as_str())) {
                let d = Diagnostic::error(
                    format!("texts.{code}.{key}"),
                    say!("there is no text called \"{}\"", key),
                );
                self.messages.push(match similar(key, keys()) {
                    Some(best) => d.help(say!("did you mean \"{}\"?", best)),
                    None => d.help(say!("\"installwerk texts\" lists all of them")),
                });
            }
        }
        m.texts = project.texts.clone();
    }
}

/// Licence files usually break their lines after 70 or 80 letters. In a window that looks ragged, so lines
/// that obviously belong together are joined.
pub(super) fn reflow(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut joinable = false;
    for line in text.lines().map(str::trim_end) {
        let continues = joinable && line.starts_with(|c: char| c.is_alphanumeric() || "\"'(„“".contains(c));
        // "2. Conditions" and "a) …" start something new.
        let numbered = line.split([' ', '\t']).next().is_some_and(|w| w.len() < 5 && w.ends_with(['.', ')']));
        match out.last_mut() {
            Some(last) if continues && !numbered => {
                last.push(' ');
                last.push_str(line);
            }
            _ => out.push(line.to_owned()),
        }
        joinable = line.chars().count() >= 55;
    }
    out.join("\n").trim_end().to_owned()
}
