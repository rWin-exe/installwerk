//! Texts, paths and values: constants such as `{app}` or `{cm:Name}` and what takes their place here.

use super::{
    Reader,
    script::{Piece, Script, pieces, split_outside},
};
use crate::import::{decode, language, preprocessor::Line, sketch::join};
use installwerk_core::{Text, placeholder};
use std::{collections::BTreeMap, fs};

/// Texts that every script can use without defining them.
const USUAL_TEXTS: [(&str, &str); 9] = [
    ("nameandversion", "%1 version %2"),
    ("additionalicons", "Additional shortcuts"),
    ("createdesktopicon", "Create a desktop shortcut"),
    ("createquicklaunchicon", "Create a Quick Launch shortcut"),
    ("programontheweb", "%1 on the Web"),
    ("uninstallprogram", "Uninstall %1"),
    ("launchprogram", "Launch %1"),
    ("assocfileextension", "Associate %1 with the %2 file extension"),
    ("autostartprogram", "Automatically start %1"),
];

/// Folders that both know. The names are those of the constants.
fn place(constant: &str) -> Option<&'static str> {
    Some(match constant.to_lowercase().as_str() {
        "app" => "{app}",
        "autopf" | "autopf32" | "autopf64" | "commonpf" | "commonpf32" | "commonpf64" | "pf" | "pf32"
        | "pf64" | "userpf" => "{programs}",
        "userappdata" | "autoappdata" => "{config}",
        "localappdata" | "commonappdata" => "{data}",
        "userdesktop" | "commondesktop" | "autodesktop" => "{desktop}",
        "userdocs" | "autodocs" => "{documents}",
        "tmp" => "{temp}",
        _ => return None,
    })
}

/// The name of a text in `{cm:Name,Argument}`, in lower case.
fn text_name(constant: &str) -> Option<String> {
    let start = constant.get(..3).filter(|start| start.eq_ignore_ascii_case("cm:"))?;
    Some(split_outside(&constant[start.len()..], ',')[0].trim().to_lowercase())
}

/// Replaces every constant. The error is the first one that `constant` does not know. With `escape`, braces are written
/// the way that texts with placeholders need them.
pub fn fill(
    text: &str,
    escape: bool,
    constant: &mut dyn FnMut(&str) -> Option<String>,
) -> Result<String, String> {
    let mut out = String::new();
    for piece in pieces(text) {
        match piece {
            Piece::Text(text) if escape => out.push_str(&placeholder::escape(text)),
            Piece::Text(text) => out.push_str(text),
            Piece::Constant(name) => match constant(name) {
                Some(value) => out.push_str(&value),
                None => return Err(format!("{{{name}}}")),
            },
        }
    }
    Ok(out)
}

/// A constant for the middle of a sentence. What the preprocessor could not find out is a sentence itself.
pub fn shown(constant: &str) -> &str {
    match constant.strip_prefix("{!") {
        Some(reason) => reason.trim_end_matches('}'),
        None => constant,
    }
}

impl Reader<'_> {
    pub(super) fn languages(&mut self) {
        let mut licenses = BTreeMap::new();
        for entry in &self.entries("languages") {
            let name = entry.get("name").to_lowercase();
            let files: Vec<&str> = entry.get("messagesfile").split(',').map(str::trim).collect();
            // `compiler:Languages\German.isl` or `texts.de.isl`
            let mut words = files[0].rsplit(['.', '\\', '/', ':']).filter(|word| !word.is_empty());
            let Some(code) = words.find_map(language).or_else(|| language(&name)) else {
                self.sketch.note_about(&entry.line, "Installwerk does not know this language yet", &name);
                continue;
            };
            // Texts can be in files of their own.
            for file in files.into_iter().filter(|file| !file.is_empty()) {
                let Some(file) = self.source(file, &entry.line) else { continue };
                if let Ok(bytes) = fs::read(self.folder.join(file)) {
                    let text = decode(&bytes);
                    let lines = text.lines().map(|text| Line { place: String::new(), text: text.to_owned() });
                    let texts = Script::new(lines.collect()).texts;
                    self.script.texts.extend(texts.into_iter().map(|(_, n, text)| (name.clone(), n, text)));
                }
            }
            if entry.has("licensefile")
                && let Some(file) = self.fixed_source(entry.get("licensefile"), &entry.line)
            {
                licenses.insert(code.to_owned(), file);
            }
            if !self.languages.iter().any(|(_, known)| *known == code) {
                self.languages.push((name, code));
            }
        }
        self.sketch.languages = self.languages.iter().map(|(_, code)| (*code).to_owned()).collect();
        if let Some(first) = licenses.values().next().cloned() {
            let same = licenses.values().all(|license| *license == first);
            self.sketch.license = Some(if same { Text::Same(first) } else { Text::PerLanguage(licenses) });
        }
    }

    /// Everything that is not in the script itself.
    pub(super) fn unknown_names(&mut self) {
        let mut missing = Vec::new();
        for (text, line) in self.script.values() {
            for name in text.split("{?").skip(1).filter_map(|rest| rest.split('}').next()) {
                let text = "The script gets these values from outside. The environment variables of the same names are used \
                            while building, where that is possible. With --define NAME=VALUE, the import enters them instead";
                missing.push((text, name.to_owned(), line.to_owned()));
            }
            for name in text.split('{').filter_map(text_name) {
                let name = name.trim_end_matches('}');
                if self.text_named(name, "").is_none() {
                    let text = "These texts are not in the script. Their names are used instead";
                    missing.push((text, name.to_owned(), line.to_owned()));
                }
            }
        }
        for (text, name, line) in missing {
            self.sketch.note_about(&line, text, &name);
        }
    }

    /// A text of the script in one language, or in any other if it does not exist there.
    fn text_named(&self, name: &str, language: &str) -> Option<&str> {
        let own = |wanted: Option<&str>| {
            let mut texts = self.script.texts.iter().rev();
            let found = texts.find(|(l, n, _)| *n == name && wanted.is_none_or(|wanted| l == wanted));
            found.map(|(.., text)| text.as_str())
        };
        let usual = || USUAL_TEXTS.iter().find(|(n, _)| *n == name).map(|(_, text)| *text);
        own(Some(language)).or_else(|| own(Some(""))).or_else(|| own(None)).or_else(usual)
    }

    /// The text of `{cm:Name,Argument}` in one language.
    fn message(&self, constant: &str, language: &str) -> Option<String> {
        let name = text_name(constant)?;
        let mut parts = split_outside(&constant[3..], ',').into_iter();
        let written = parts.next()?.trim();
        let mut text = self.text_named(&name, language).unwrap_or(written).to_owned();
        for (i, argument) in parts.enumerate() {
            text = text.replace(&format!("%{}", i + 1), &self.word(argument.trim(), language));
        }
        Some(text.replace("%n", "\n"))
    }

    /// A text for people in one language. Whatever is only known while installing is left out.
    fn word(&self, text: &str, language: &str) -> String {
        let mut constant = |name: &str| {
            Some(match name.strip_prefix('?') {
                Some(name) => name.to_owned(),
                None => self.message(name, language).unwrap_or_default(),
            })
        };
        fill(text, false, &mut constant).unwrap_or_default().trim().to_owned()
    }

    fn first_language(&self) -> &str {
        self.languages.first().map_or("", |(name, _)| name)
    }

    /// A text for people in all languages of the script. A single `&` only marks a letter for the keyboard.
    pub(super) fn words(&self, text: &str) -> Text {
        let clean = |text: String| text.replace("&&", "\u{0}").replace('&', "").replace('\u{0}', "&");
        let all =
            self.languages.iter().map(|(name, code)| ((*code).to_owned(), clean(self.word(text, name))));
        let all: BTreeMap<String, String> = all.collect();
        let mut different: Vec<&String> = all.values().collect();
        different.dedup();
        match different.as_slice() {
            [] => Text::Same(clean(self.word(text, ""))),
            [same] => Text::Same((*same).clone()),
            _ => Text::PerLanguage(all),
        }
    }

    /// A text of `[Setup]` for people.
    pub(super) fn text(&self, name: &str) -> String {
        self.directive(name).map(|(value, _)| self.word(&value, self.first_language())).unwrap_or_default()
    }

    /// A text without placeholders, for example a key of the registry.
    pub(super) fn plain(&self, text: &str) -> Result<String, String> {
        fill(text, false, &mut |name| self.message(name, self.first_language()))
    }

    /// A text that can contain placeholders, for example an argument. The error is a constant without a counterpart.
    pub(super) fn value(&mut self, text: &str, line: &str) -> Result<String, String> {
        let mut places = Vec::new();
        let filled = fill(text, true, &mut |name| {
            if let Some(name) = name.strip_prefix('?') {
                return Some(format!("{{env:{name}}}"));
            }
            if let Some(known) = place(name) {
                places.push((name.to_lowercase(), known));
                return Some(known.to_owned());
            }
            self.message(name, self.first_language()).map(|text| placeholder::escape(&text))
        })?;
        for (name, known) in places {
            self.compare_place(&name, known, line);
        }
        Ok(filled)
    }

    /// A remark if a folder belongs to one person in the script and to everybody here, or the other way round.
    fn compare_place(&mut self, constant: &str, known: &str, line: &str) {
        let text = match (self.sketch.scope, constant) {
            (Some("machine"), "userappdata" | "localappdata") => format!(
                "{{{constant}}} belongs to the person who runs the installer. As the program is for everybody, {known} is the \
                 folder that all share."
            ),
            (Some("user"), "commonappdata") => format!(
                "All people share {{{constant}}}. As the program is for a single person, {known} belongs to that person."
            ),
            _ => return,
        };
        self.sketch.note(line, text);
    }

    /// Where something is installed, such as `{app}/docs`.
    pub(super) fn target(&mut self, text: &str, line: &str) -> Result<String, String> {
        let path = self.value(text, line)?.replace('\\', "/").replace("{data}/Programs", "{programs}");
        Ok(path.trim_end_matches('/').to_owned())
    }

    /// Where something is while building, relative to the folder of the script.
    pub(super) fn source(&mut self, text: &str, line: &str) -> Option<String> {
        let text = text.trim();
        // Pictures and texts that come with Inno Setup, and folders of the author.
        if ["compiler:", "userdocs:"].iter().any(|prefix| text.to_lowercase().starts_with(prefix)) {
            return None;
        }
        let known = &mut |name: &str| name.strip_prefix('?').map(|name| format!("{{env:{name}}}"));
        let path = match fill(text, true, known) {
            Ok(path) => path.replace('\\', "/"),
            Err(what) => {
                let text = format!("Not taken over, because it depends on {}", shown(&what));
                self.sketch.note(line, text);
                return None;
            }
        };
        let own = self.folder.to_string_lossy().replace('\\', "/");
        let inside =
            path.get(..own.len()).filter(|start| !own.is_empty() && start.eq_ignore_ascii_case(&own));
        let path = match inside.and_then(|_| path[own.len()..].strip_prefix('/')) {
            Some(inside) => inside.trim_start_matches('/').to_owned(),
            None if path.starts_with('/') || path.get(1..2) == Some(":") => {
                self.sketch.note_about(line, "This path only exists on a single computer", &path);
                path
            }
            None if path.starts_with("{env:") => path,
            None => join(&self.base, &path),
        };
        Some(tidy(&path))
    }

    /// The same for settings that cannot contain placeholders.
    pub(super) fn fixed_source(&mut self, text: &str, line: &str) -> Option<String> {
        let path = self.source(text, line)?;
        if path.contains("{env:") {
            self.sketch.note_about(line, "Not taken over, because its folder is not in the script", text);
            return None;
        }
        Some(path)
    }
}

/// `dist/./a/../b` is `dist/b`.
fn tidy(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for (i, part) in path.split('/').enumerate() {
        match part {
            "" if i > 0 => {}
            "." => {}
            ".." if out
                .last()
                .is_some_and(|last| !["", ".."].contains(last) && !last.contains(['{', ':'])) =>
            {
                out.pop();
            }
            part => out.push(part),
        }
    }
    if out.is_empty() { ".".into() } else { out.join("/") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_become_short() {
        for (path, short) in [
            ("./dist/x.exe", "dist/x.exe"),
            ("build/../../bin//x", "../bin/x"),
            ("{env:DIR}/../x", "{env:DIR}/../x"),
            ("C:/../x", "C:/../x"),
            ("/x/./y", "/x/y"),
            ("./", "."),
        ] {
            assert_eq!(tidy(path), short, "{path}");
        }
    }
}
