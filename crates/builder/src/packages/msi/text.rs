//! Paths and texts in the notation of Windows Installer: `{app}/bin` becomes `[INSTALLDIR]bin`.

use crate::diagnostic::mistake;
use anyhow::Result;
use installwerk_core::placeholder;
use std::collections::BTreeMap;

/// The property with the installation folder. Whoever installs the package can set it.
pub const APP: &str = "INSTALLDIR";
/// The same without the backslash that Windows adds to every folder.
pub const APP_TEXT: &str = "APPFOLDER";

struct Folder {
    /// The name in projects
    name: &'static str,
    /// With a backslash at the end
    path: &'static str,
    /// Without it, if that is possible
    text: Option<&'static str>,
}

const fn folder(name: &'static str, path: &'static str, text: Option<&'static str>) -> Folder {
    Folder { name, path, text }
}

const FOLDERS: [Folder; 9] = [
    folder("app", "[INSTALLDIR]", Some("[APPFOLDER]")),
    folder("programs", "[ProgramFiles64Folder]", None),
    folder("config", "[CommonAppDataFolder]", None),
    folder("data", "[CommonAppDataFolder]", None),
    folder("desktop", "[DesktopFolder]", None),
    folder("bin", "[CommonFiles64Folder]Installwerk\\bin\\", Some("[CommonFiles64Folder]Installwerk\\bin")),
    // These belong to whoever installs the package.
    folder("documents", "[PersonalFolder]", None),
    folder("home", "[%USERPROFILE]\\", Some("[%USERPROFILE]")),
    folder("temp", "[TempFolder]", None),
];

enum Piece {
    Letters(String),
    Folder(&'static Folder),
}

/// A text from the project with its placeholders.
pub struct Template(Vec<Piece>);

impl Template {
    /// Only folders remain, because everything else is known already.
    pub fn new(text: &str, answers: &BTreeMap<String, String>) -> Result<Template> {
        // Nobody can type these two letters, so they show where a folder begins and ends.
        let marked = placeholder::expand(text, |name| match name.strip_prefix("answer:") {
            Some(id) => answers.get(id).cloned(),
            // Settings stay when somebody removes a package.
            None if name == placeholder::DELETE_SETTINGS => Some("false".into()),
            None => FOLDERS.iter().any(|f| f.name == name).then(|| format!("\u{1}{name}\u{2}")),
        })
        .map_err(|e| mistake(&e))?;
        let mut pieces = Vec::new();
        for (i, part) in marked.split(['\u{1}', '\u{2}']).enumerate().filter(|(_, part)| !part.is_empty()) {
            // Every second part is the name of a folder.
            let folder = FOLDERS.iter().find(|f| i % 2 == 1 && f.name == part);
            pieces.push(folder.map_or_else(|| Piece::Letters(part.to_owned()), Piece::Folder));
        }
        Ok(Template(pieces))
    }

    /// Calls `letter` for every sign and `folder` for every folder, with the information whether it ends with a
    /// backslash. The separator after a folder is left out if the folder has its own.
    fn walk(&self, mut letter: impl FnMut(char), mut folder: impl FnMut(&str, bool)) {
        let mut pieces = self.0.iter().peekable();
        let mut skip = false;
        while let Some(piece) = pieces.next() {
            match piece {
                Piece::Letters(text) => text.chars().skip(usize::from(skip)).for_each(&mut letter),
                Piece::Folder(place) => {
                    skip =
                        matches!(pieces.peek(), Some(Piece::Letters(next)) if next.starts_with(['/', '\\']));
                    match place.text.filter(|_| !skip) {
                        Some(text) => folder(text, false),
                        None => folder(place.path, true),
                    }
                    continue;
                }
            }
            skip = false;
        }
    }

    pub fn text(&self) -> String {
        let out = std::cell::RefCell::new(String::new());
        self.walk(|c| push(&mut out.borrow_mut(), c), |folder, _| out.borrow_mut().push_str(folder));
        out.into_inner()
    }

    /// With backslashes between the names.
    pub fn path(&self) -> String {
        let out = std::cell::RefCell::new(String::new());
        self.walk(
            |c| push(&mut out.borrow_mut(), if c == '/' { '\\' } else { c }),
            |folder, _| out.borrow_mut().push_str(folder),
        );
        out.into_inner()
    }

    /// One part of a command line, quoted the way Windows programs take it apart. Folders may contain spaces.
    pub fn argument(&self) -> String {
        let quoted = self.0.is_empty()
            || self.0.iter().any(|piece| match piece {
                Piece::Letters(text) => text.contains([' ', '\t', '"']),
                Piece::Folder(_) => true,
            });
        if !quoted {
            return self.text();
        }
        // The text so far, and the number of backslashes at its end
        let out = std::cell::RefCell::new((String::from("\""), 0));
        self.walk(
            |c| {
                let (out, slashes) = &mut *out.borrow_mut();
                match c {
                    '\\' => *slashes += 1,
                    '"' => {
                        out.extend(std::iter::repeat_n('\\', *slashes + 1));
                        *slashes = 0;
                    }
                    _ => *slashes = 0,
                }
                push(out, c);
            },
            |folder, slash| {
                let (out, slashes) = &mut *out.borrow_mut();
                out.push_str(folder);
                *slashes = usize::from(slash);
            },
        );
        let (mut out, slashes) = out.into_inner();
        out.extend(std::iter::repeat_n('\\', slashes));
        out + "\""
    }

    /// The folder at the beginning and everything behind it.
    pub fn place(&self) -> Option<(&'static str, Vec<String>)> {
        let Some(Piece::Folder(first)) = self.0.first() else { return None };
        let mut rest = String::new();
        for piece in &self.0[1..] {
            let Piece::Letters(text) = piece else { return None };
            rest.push_str(text);
        }
        let parts: Vec<String> =
            rest.split(['/', '\\']).filter(|p| !p.is_empty()).map(str::to_owned).collect();
        parts.iter().all(|p| p != ".." && p != ".").then_some((first.name, parts))
    }
}

/// Square and curly brackets have a meaning of their own.
fn push(out: &mut String, c: char) {
    if "[]{}".contains(c) {
        out.extend(['[', '\\', c, ']']);
    } else {
        out.push(c);
    }
}

/// A text that stays as it is.
pub fn literal(text: &str) -> String {
    let mut out = String::new();
    text.chars().for_each(|c| push(&mut out, c));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template(text: &str) -> Template {
        let answers = BTreeMap::from([("port".to_owned(), "80 80".to_owned())]);
        Template::new(text, &answers).unwrap()
    }

    #[test]
    fn texts_and_paths_keep_their_meaning() {
        for (from, text, path) in [
            ("plain", "plain", "plain"),
            ("{app}", "[APPFOLDER]", "[APPFOLDER]"),
            ("{app}/bin/a b.exe", "[INSTALLDIR]bin/a b.exe", "[INSTALLDIR]bin\\a b.exe"),
            ("it's {app}!", "it's [APPFOLDER]!", "it's [APPFOLDER]!"),
            ("{data}/x", "[CommonAppDataFolder]x", "[CommonAppDataFolder]x"),
            ("{home}/x", "[%USERPROFILE]\\x", "[%USERPROFILE]\\x"),
            ("{answer:port}{{1}}[2]", "80 80[\\{]1[\\}][\\[]2[\\]]", "80 80[\\{]1[\\}][\\[]2[\\]]"),
            ("{delete_settings}", "false", "false"),
            (
                "{app};{bin}",
                "[APPFOLDER];[CommonFiles64Folder]Installwerk\\bin",
                "[APPFOLDER];[CommonFiles64Folder]Installwerk\\bin",
            ),
        ] {
            assert_eq!(
                (template(from).text().as_str(), template(from).path().as_str()),
                (text, path),
                "{from}"
            );
        }
        assert!(Template::new("{nope}", &BTreeMap::new()).is_err());
    }

    #[test]
    fn arguments_arrive_as_they_are() {
        for (from, expected) in [
            ("--fast", "--fast"),
            ("", "\"\""),
            ("say \"hi\"", "\"say \\\"hi\\\"\""),
            ("C:\\my dir\\", "\"C:\\my dir\\\\\""),
            ("{app}", "\"[APPFOLDER]\""),
            // This folder ends with a backslash, which would protect the quotation mark.
            ("--data={data}", "\"--data=[CommonAppDataFolder]\\\""),
            ("--data={data}/", "\"--data=[CommonAppDataFolder]\\\""),
            ("{app}/a[1].ini", "\"[INSTALLDIR]a[\\[]1[\\]].ini\""),
        ] {
            assert_eq!(template(from).argument(), expected, "{from}");
        }
    }

    #[test]
    fn places_are_a_folder_and_what_follows() {
        let place = |text: &str| template(text).place().map(|(folder, parts)| (folder, parts.join("|")));
        assert_eq!(place("{app}/a/b c.txt"), Some(("app", "a|b c.txt".into())));
        assert_eq!(place("{data}"), Some(("data", String::new())));
        assert_eq!(place("C:/x"), None);
        assert_eq!(place("{app}/../x"), None);
        assert_eq!(place("{app}/{data}"), None);
    }
}
