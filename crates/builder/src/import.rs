//! Taking over projects from other installers.
//!
//! Scripts can do anything, so not everything can be taken over. What is left out is written down with the line where it
//! is: a silent gap would only be noticed by the users.

mod condition;
mod inno;
mod nsis;
mod paths;
mod preprocessor;
mod programs;
mod registry;
mod sketch;
mod writer;

use anyhow::{Context, Result, bail};
use installwerk_core::lang::LANGUAGES;
use std::{collections::BTreeMap, fmt, fs, path::Path};

/// A remark about values that the compiler of a script gets on the command line.
const OUTSIDE: &str = "The script gets these values from outside. The environment variables of the same names are used \
                       while building, where that is possible. With --define NAME=VALUE, the import enters them instead";

/// A remark about names of texts that belong to a file which is not there.
const NO_TEXT: &str = "These texts are not in the script. Their names are used instead";

/// A remark about files that a script can do without.
const MAY_MISS: &str = "The script goes on if these files are missing, but Installwerk does not. If they are not needed, delete \
                        their entries in [[files]]";

/// A finished project file with everything that the author has to know.
#[derive(Clone, Debug)]
pub struct Imported {
    pub text: String,
    pub notes: Vec<Note>,
}

impl Imported {
    /// The line of the text, counted from one, in which the list of everything that needs attention begins.
    pub fn remarks(&self) -> Option<usize> {
        Some(self.text.lines().position(|line| line.starts_with(writer::REMARKS))? + 1)
    }
}

/// Something that could not be taken over, or not completely.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// Where it is in the script. In included files, the name of the file is in front.
    pub lines: Vec<String>,
    pub text: String,
    /// What it is about, for example names of files.
    pub things: Vec<String>,
}

impl Note {
    /// The number of a line. General remarks come first, and included files last.
    fn order(line: Option<&String>) -> (u8, usize) {
        line.map_or((0, 0), |line| line.parse().map_or((2, 0), |number| (1, number)))
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        /// More than this would only hide what matters.
        const LONGEST: usize = 200;
        match self.lines.as_slice() {
            [] => {}
            [line] => write!(f, "Line {line}: ")?,
            [first @ .., last] if first.len() < 5 => write!(f, "Lines {} and {last}: ", first.join(", "))?,
            [first, .., last] => write!(f, "{} lines from {first} to {last}: ", self.lines.len())?,
        }
        f.write_str(&self.text)?;
        let mut length = 0;
        for (i, thing) in self.things.iter().enumerate() {
            length += thing.len();
            if i > 0 && length > LONGEST {
                return write!(f, " and {} more", self.things.len() - i);
            }
            write!(f, "{}{thing}", if i == 0 { ": " } else { ", " })?;
        }
        Ok(())
    }
}

/// Turns a script into a project file. Its paths start at the folder of the script. `definitions` are the values that the
/// compiler of the script would get on the command line.
pub fn import(file: &Path, definitions: &BTreeMap<String, String>) -> Result<Imported> {
    let bytes = fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
    let text = decode(&bytes);
    // Paths in the script can be complete ones.
    let file = std::path::absolute(file)?;
    let folder = file.parent().unwrap_or(Path::new(""));
    let ending = file.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let sketch = match ending.as_str() {
        "iss" => inno::read(&text, folder, definitions),
        "nsi" => nsis::read(&text, folder, definitions),
        _ => bail!("{} is no script of Inno Setup (.iss) or NSIS (.nsi)", file.display()),
    };
    Ok(sketch.finish(&file.file_name().unwrap_or_default().to_string_lossy()))
}

/// Scripts are UTF-8, UTF-16 or, if they are old, in the encoding of Western Europe.
fn decode(bytes: &[u8]) -> String {
    let wide = |bytes: &[u8], unit: fn([u8; 2]) -> u16| {
        String::from_utf16_lossy(&bytes.as_chunks().0.iter().map(|pair| unit(*pair)).collect::<Vec<_>>())
    };
    match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes.iter().map(|byte| western(*byte)).collect(),
        },
    }
}

/// The current year. Around New Year's Eve it can be the wrong one for some hours.
fn year() -> u64 {
    let days =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
            / 86_400;
    1970 + (days as f64 / 365.2425) as u64
}

/// Windows-1252 is Latin-1 except for 32 places.
fn western(byte: u8) -> char {
    const SPECIAL: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
        '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => SPECIAL[usize::from(byte - 0x80)],
        byte => char::from(byte),
    }
}

/// English names of languages without spaces and hyphens, and their codes.
const NAMES: [(&str, &str); 60] = [
    ("arabic", "ar"),
    ("bengali", "bn"),
    ("brazilianportuguese", "pt-BR"),
    ("bulgarian", "bg"),
    ("catalan", "ca"),
    ("chinesesimplified", "zh-CN"),
    ("chinesetraditional", "zh-TW"),
    ("croatian", "hr"),
    ("czech", "cs"),
    ("danish", "da"),
    ("default", "en"),
    ("dutch", "nl"),
    ("english", "en"),
    ("estonian", "et"),
    ("farsi", "fa"),
    ("finnish", "fi"),
    ("french", "fr"),
    ("german", "de"),
    ("greek", "el"),
    ("hebrew", "he"),
    ("hindi", "hi"),
    ("hungarian", "hu"),
    ("indonesian", "id"),
    ("italian", "it"),
    ("japanese", "ja"),
    ("korean", "ko"),
    ("latvian", "lv"),
    ("lithuanian", "lt"),
    ("malay", "ms"),
    ("malaysian", "ms"),
    ("norwegian", "nb"),
    ("norwegiannynorsk", "nb"),
    ("persian", "fa"),
    ("polish", "pl"),
    ("portuguese", "pt-PT"),
    ("portuguesebr", "pt-BR"),
    ("ptb", "pt-BR"),
    ("romanian", "ro"),
    ("russian", "ru"),
    ("serbian", "sr"),
    ("serbiancyrillic", "sr"),
    ("serbianlatin", "sr-Latn"),
    ("simpchinese", "zh-CN"),
    ("simplifiedchinese", "zh-CN"),
    ("slovak", "sk"),
    ("slovenian", "sl"),
    ("spanish", "es"),
    ("spanishinternational", "es"),
    ("swedish", "sv"),
    ("thai", "th"),
    ("tradchinese", "zh-TW"),
    ("traditionalchinese", "zh-TW"),
    ("turkish", "tr"),
    ("ukrainian", "uk"),
    ("urdu", "ur"),
    ("vietnamese", "vi"),
    ("no", "nb"),
    ("pt", "pt-PT"),
    ("zh", "zh-CN"),
    ("zhhans", "zh-CN"),
];

/// The code of a language that both know, from its English name such as `BrazilianPortuguese` or from a code.
fn language(name: &str) -> Option<&'static str> {
    let plain = |text: &str| text.to_lowercase().replace(['-', '_', ' '], "");
    let wanted = plain(name);
    let by_name = NAMES.iter().find(|(name, _)| *name == wanted).map(|(_, code)| *code);
    by_name.or_else(|| LANGUAGES.iter().map(|(code, _)| *code).find(|code| plain(code) == wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_scripts_can_be_read() {
        let wide: Vec<u8> = "\u{feff}Ä €".encode_utf16().flat_map(u16::to_le_bytes).collect();
        for bytes in ["Ä €".as_bytes(), b"\xef\xbb\xbf\xc3\x84 \xe2\x82\xac", b"\xc4 \x80", &wide] {
            assert_eq!(decode(bytes), "Ä €", "{bytes:?}");
        }
    }

    #[test]
    fn languages_have_several_names() {
        for (name, code) in [
            ("BrazilianPortuguese", Some("pt-BR")),
            ("PortugueseBR", Some("pt-BR")),
            ("pt_br", Some("pt-BR")),
            ("SimpChinese", Some("zh-CN")),
            ("de", Some("de")),
            ("isl", None),
        ] {
            assert_eq!(language(name), code, "{name}");
        }
        // Whatever the names stand for has to exist.
        assert!(NAMES.iter().all(|(_, code)| installwerk_core::lang::is_known(code)));
    }
}
