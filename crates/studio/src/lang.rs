//! Texts of the Studio. The English ones are in the source code, the other languages are files in `lang`. A test
//! makes sure that nothing is missing there, because half a translation is worse than none.

use installwerk_builder::diagnostic::{self, Phrase};
use std::{cell::Cell, collections::HashMap, sync::OnceLock};

thread_local! {
    /// Only the thread of the window shows texts.
    static CODE: Cell<&'static str> = const { Cell::new("en") };
}

macro_rules! languages {
    ($($code:literal $name:literal $file:literal),* $(,)?) => {
        /// Code and own name of every language of the Studio.
        pub const LANGUAGES: &[(&str, &str)] = &[("en", "English"), $(($code, $name)),*];

        fn table(code: &str) -> Option<&'static HashMap<String, String>> {
            match code {
                $(
                    $code => {
                        static TABLE: OnceLock<HashMap<String, String>> = OnceLock::new();
                        Some(TABLE.get_or_init(|| {
                            serde_json::from_str(include_str!($file)).expect("language files are tested")
                        }))
                    }
                )*
                _ => None,
            }
        }
    };
}

languages! {
    "id" "Bahasa Indonesia" "../lang/id.json",
    "ms" "Bahasa Melayu" "../lang/ms.json",
    "ca" "Català" "../lang/ca.json",
    "cs" "Čeština" "../lang/cs.json",
    "da" "Dansk" "../lang/da.json",
    "de" "Deutsch" "../lang/de.json",
    "et" "Eesti" "../lang/et.json",
    "es" "Español" "../lang/es.json",
    "fr" "Français" "../lang/fr.json",
    "hr" "Hrvatski" "../lang/hr.json",
    "it" "Italiano" "../lang/it.json",
    "lv" "Latviešu" "../lang/lv.json",
    "lt" "Lietuvių" "../lang/lt.json",
    "hu" "Magyar" "../lang/hu.json",
    "nl" "Nederlands" "../lang/nl.json",
    "nb" "Norsk" "../lang/nb.json",
    "pl" "Polski" "../lang/pl.json",
    "pt-BR" "Português (Brasil)" "../lang/pt-BR.json",
    "pt-PT" "Português (Portugal)" "../lang/pt-PT.json",
    "ro" "Română" "../lang/ro.json",
    "sk" "Slovenčina" "../lang/sk.json",
    "sl" "Slovenščina" "../lang/sl.json",
    "sr-Latn" "Srpski" "../lang/sr-Latn.json",
    "fi" "Suomi" "../lang/fi.json",
    "sv" "Svenska" "../lang/sv.json",
    "vi" "Tiếng Việt" "../lang/vi.json",
    "tr" "Türkçe" "../lang/tr.json",
    "el" "Ελληνικά" "../lang/el.json",
    "bg" "Български" "../lang/bg.json",
    "ru" "Русский" "../lang/ru.json",
    "sr" "Српски" "../lang/sr.json",
    "uk" "Українська" "../lang/uk.json",
    "he" "עברית" "../lang/he.json",
    "ur" "اردو" "../lang/ur.json",
    "ar" "العربية" "../lang/ar.json",
    "fa" "فارسی" "../lang/fa.json",
    "hi" "हिन्दी" "../lang/hi.json",
    "bn" "বাংলা" "../lang/bn.json",
    "th" "ไทย" "../lang/th.json",
    "ja" "日本語" "../lang/ja.json",
    "ko" "한국어" "../lang/ko.json",
    "zh-CN" "简体中文" "../lang/zh-CN.json",
    "zh-TW" "繁體中文" "../lang/zh-TW.json",
}

/// Chooses the first of these languages that the Studio speaks.
pub fn set(wanted: &[String]) {
    // The same rules as in the installer; without a match the first one, which is English.
    let offered: Vec<String> = LANGUAGES.iter().map(|(code, _)| (*code).to_owned()).collect();
    let found = installwerk_core::lang::choose(wanted, &offered).unwrap_or("en");
    CODE.set(LANGUAGES.iter().find(|(code, _)| *code == found).map_or("en", |(code, _)| *code));
}

pub fn code() -> &'static str {
    CODE.get()
}

/// The text in the language of the user.
pub fn t(english: &str) -> &str {
    let code = code();
    if code == "en" {
        return english;
    }
    table(code).and_then(|table| table.get(english)).map_or(english, String::as_str)
}

/// Texts with a shortcut at their end, like "Save (Ctrl+S)". A Mac has another key for it.
pub fn shortcut(text: &str) -> String {
    if cfg!(target_os = "macos") { with_mac_key(text) } else { text.to_owned() }
}

fn with_mac_key(text: &str) -> String {
    let plus = text.rfind('+');
    let open = plus.and_then(|plus| text[..plus].rfind(['(', '（']));
    match (open.and_then(|open| text[open..].chars().next().map(|c| open + c.len_utf8())), plus) {
        (Some(start), Some(plus)) => format!("{}Cmd{}", &text[..start], &text[plus..]),
        _ => text.to_owned(),
    }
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
    fn shortcuts_have_the_right_key_on_a_mac() {
        assert_eq!(with_mac_key("Speichern (Strg+S)"), "Speichern (Cmd+S)");
        for (code, _) in LANGUAGES {
            set(&[(*code).to_owned()]);
            for (text, key) in [("Save (Ctrl+S)", "S"), ("Search (Ctrl+F)", "F")] {
                let text = with_mac_key(t(text));
                assert!(text.contains(&format!("Cmd+{key}")) && !text.contains("trl"), "{code}: {text}");
            }
        }
        set(&[]);
    }

    #[test]
    fn the_studio_speaks_every_language_of_the_installer() {
        let codes = |all: &[(&'static str, &str)]| all.iter().map(|(c, _)| *c).collect::<BTreeSet<_>>();
        assert_eq!(codes(LANGUAGES), codes(installwerk_core::lang::LANGUAGES));
    }

    #[test]
    fn the_language_of_the_computer_is_found() {
        for (system, code) in [
            (&["de_AT.UTF-8"][..], "de"),
            (&["es"], "es"),
            (&["xx-XX", "fr-CA", "de"], "fr"),
            (&["zh-Hant-TW"], "zh-TW"),
            (&["xx_XX"], "en"),
            (&[], "en"),
        ] {
            set(&system.iter().map(|s| s.to_string()).collect::<Vec<_>>());
            assert_eq!(super::code(), code, "{system:?}");
        }
        set(&[]);
    }

    #[test]
    fn every_text_has_a_translation() {
        let used = used();
        for (code, _) in LANGUAGES {
            if *code == "en" {
                continue;
            }
            let table = table(code).expect("language has a table");
            let known: BTreeSet<String> = table.keys().cloned().collect();
            let missing: Vec<_> = used.difference(&known).collect();
            let unused: Vec<_> = known.difference(&used).collect();
            if std::env::var_os("LIST_TEXTS").is_some() {
                println!("{code}: {}", serde_json::to_string_pretty(&missing).unwrap());
            }
            assert!(missing.is_empty(), "missing in {code}.json: {missing:#?}");
            assert!(unused.is_empty(), "no longer needed in {code}.json: {unused:#?}");
            for (english, text) in table {
                assert!(!text.trim().is_empty(), "{code}.json: \"{english}\" is empty");
            }
        }
        assert!(used.len() > 200, "the search for texts works");
    }

    #[test]
    fn translations_keep_all_gaps() {
        for (code, _) in LANGUAGES {
            if *code == "en" {
                continue;
            }
            for (english, translated) in table(code).expect("language has a table") {
                let count = |t: &str| t.matches('{').count();
                assert_eq!(count(english), count(translated), "{code}: {english} / {translated}");
            }
        }
    }
}
