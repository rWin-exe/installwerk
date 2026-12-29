//! Taking over projects from other installers.
//!
//! Scripts can do anything, so not everything can be taken over. What is left out is written down with the line where it
//! is: a silent gap would only be noticed by the users.

mod condition;
mod inno;
mod preprocessor;
mod sketch;
mod writer;

use crate::arguments;
use anyhow::{Context, Result, bail};
use installwerk_core::lang::LANGUAGES;
use sketch::{APP, Service};
use std::{collections::BTreeMap, fmt, fs, path::Path};

/// A finished project file with everything that the author has to know.
#[derive(Clone, Debug)]
pub struct Imported {
    pub text: String,
    pub notes: Vec<Note>,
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
        _ => bail!("{} is no script of Inno Setup (.iss)", file.display()),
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

/// Common software that Installwerk can load by itself, from the file name of its installer in lower case.
fn known_software(file: &str) -> Option<String> {
    if file.contains("webview2") {
        return Some("webview2".into());
    }
    if file.contains("vcredist") || file.contains("vc_redist") {
        // Older ones are different software.
        let old = ["2005", "2008", "2010", "2012", "2013"].iter().any(|year| file.contains(year));
        return (!old).then(|| "vcredist".into());
    }
    let kinds = [
        ("windowsdesktop-runtime-", "dotnet-desktop"),
        ("aspnetcore-runtime-", "aspnetcore"),
        ("dotnet-runtime-", "dotnet"),
    ];
    let (rest, kind) = kinds.iter().find_map(|(start, kind)| Some((file.split_once(start)?.1, kind)))?;
    let major: u32 = rest.split('.').next()?.parse().ok()?;
    Some(format!("{kind}-{major}"))
}

/// `create Name binPath= "{app}\service.exe --run" start= auto`, the arguments of `sc.exe`.
fn service(args: &[String]) -> Option<Service> {
    let [verb, name, rest @ ..] = args else { return None };
    if !verb.eq_ignore_ascii_case("create") {
        return None;
    }
    // The value is either behind the sign or the next argument.
    let value = |wanted: &str| {
        let at = rest
            .iter()
            .position(|arg| arg.split('=').next().is_some_and(|n| n.eq_ignore_ascii_case(wanted)))?;
        let (_, inside) = rest[at].split_once('=')?;
        if inside.is_empty() { rest.get(at + 1).cloned() } else { Some(inside.to_owned()) }
    };
    let mut command = arguments::split(&value("binPath")?).into_iter();
    let program = command.next()?.replace('\\', "/");
    Some(Service {
        name: name.clone(),
        label: value("DisplayName").unwrap_or_default(),
        description: String::new(),
        program: program.strip_prefix(APP)?.to_owned(),
        args: command.collect(),
        // Without a word about it, somebody has to start the service.
        manual: value("start").is_none_or(|start| !start.to_lowercase().contains("auto")),
    })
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

    #[test]
    fn common_software_is_recognised() {
        for (file, id) in [
            ("vc_redist.x64.exe", Some("vcredist")),
            ("vcredist_2010_x64.exe", None),
            ("microsoftedgewebview2setup.exe", Some("webview2")),
            ("windowsdesktop-runtime-8.0.11-win-x64.exe", Some("dotnet-desktop-8")),
            ("dotnet-runtime-9.0.0-win-x64.exe", Some("dotnet-9")),
            ("driver.exe", None),
        ] {
            assert_eq!(known_software(file).as_deref(), id, "{file}");
        }
    }

    #[test]
    fn services_are_recognised() {
        let read = |text: &str| service(&arguments::split(text));
        let service =
            read(r#"create Sync binPath= "\"{app}\bin\Sync.exe\" --run" start= delayed-auto"#).unwrap();
        assert_eq!((service.name.as_str(), service.program.as_str()), ("Sync", "bin/Sync.exe"));
        assert_eq!((service.args, service.manual), (vec!["--run".to_owned()], false));
        assert!(read("create Sync binPath={app}\\Sync.exe DisplayName=x").unwrap().manual);
        assert_eq!(read("create Sync binPath= C:\\Sync.exe"), None);
        assert_eq!(read("start Sync"), None);
    }
}
