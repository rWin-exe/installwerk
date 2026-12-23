//! Texts of the Studio. The English ones are in the source code, `lang/de.json` contains the German ones.

use installwerk_builder::diagnostic::{self, Phrase};
use std::{cell::Cell, collections::HashMap, sync::OnceLock};

thread_local! {
    /// Only the thread of the window shows texts.
    static GERMAN: Cell<bool> = const { Cell::new(false) };
}

pub const LANGUAGES: [(&str, &str); 2] = [("en", "English"), ("de", "Deutsch")];

fn german() -> &'static HashMap<String, String> {
    static TABLE: OnceLock<HashMap<String, String>> = OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(include_str!("../lang/de.json")).expect("tested"))
}

pub fn set(code: &str) {
    GERMAN.set(code.starts_with("de"));
}

pub fn code() -> &'static str {
    if GERMAN.get() { "de" } else { "en" }
}

/// The text in the language of the user.
pub fn t(english: &str) -> &str {
    if !GERMAN.get() {
        return english;
    }
    german().get(english).map_or(english, String::as_str)
}

/// Fills `{0}`, `{1}` and so on.
pub fn fill(text: &str, values: &[&str]) -> String {
    values.iter().enumerate().fold(text.to_owned(), |t, (i, v)| t.replace(&format!("{{{i}}}"), v))
}

/// A message about the project in the language of the user.
pub fn phrase(phrase: &Phrase) -> String {
    phrase.fill(t(phrase.text))
}

/// What went wrong, from the outside to the inside.
pub fn causes(causes: &[Phrase]) -> String {
    causes.iter().map(phrase).collect::<Vec<_>>().join(": ")
}

pub fn failure(error: &anyhow::Error) -> String {
    causes(&diagnostic::causes(error))
}

/// `1.5 MB` in the notation of the language.
pub fn size(bytes: u64) -> String {
    installwerk_core::lang::size(bytes, code())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fs, path::Path};

    /// Text literals that follow directly after `start`, for example after `t(`.
    fn literals(source: &str, start: &str, all: &mut BTreeSet<String>) {
        for (i, _) in source.match_indices(start) {
            let before = source[..i].chars().next_back().unwrap_or(' ');
            if before.is_alphanumeric() || before == '_' || before == '.' {
                continue;
            }
            // Long texts start on the next line.
            let Some(rest) = source[i + start.len()..].trim_start().strip_prefix('"') else { continue };
            let mut text = String::new();
            let mut chars = rest.chars();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => match chars.next() {
                        Some('\n') => chars = chars.as_str().trim_start().chars(),
                        Some('n') => text.push('\n'),
                        Some(c) => text.push(c),
                        None => break,
                    },
                    c => text.push(c),
                }
            }
            all.insert(text);
        }
    }

    fn used() -> BTreeSet<String> {
        let mut all = BTreeSet::new();
        for (folder, start) in [("src", "t("), ("../builder/src", "say!(")] {
            let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join(folder)];
            while let Some(folder) = folders.pop() {
                for entry in fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
                    if entry.is_dir() {
                        folders.push(entry);
                    } else {
                        let source = fs::read_to_string(&entry).unwrap().replace("\r\n", "\n");
                        literals(source.split("#[cfg(test)]").next().unwrap(), start, &mut all);
                    }
                }
            }
        }
        for setting in installwerk_builder::project::settings() {
            all.insert(setting.help);
            all.extend(setting.values.into_iter().map(|(_, help)| help));
        }
        all.extend(installwerk_core::placeholder::FOLDERS.iter().map(|(_, meaning)| (*meaning).to_owned()));
        // Technical messages of the system have nothing to translate.
        all.remove("{}");
        all.remove("");
        all
    }

    #[test]
    fn every_text_has_a_translation() {
        let used = used();
        let known: BTreeSet<String> = german().keys().cloned().collect();
        let missing: Vec<_> = used.difference(&known).collect();
        let unused: Vec<_> = known.difference(&used).collect();
        if std::env::var_os("LIST_TEXTS").is_some() {
            println!("{}", serde_json::to_string_pretty(&missing).unwrap());
        }
        assert!(missing.is_empty(), "missing in de.json: {missing:#?}");
        assert!(unused.is_empty(), "no longer needed in de.json: {unused:#?}");
        assert!(used.len() > 200, "the search for texts works");
    }

    #[test]
    fn translations_keep_all_gaps() {
        for (english, german) in german() {
            let count = |t: &str| t.matches('{').count();
            assert_eq!(count(english), count(german), "{english} / {german}");
        }
    }
}
