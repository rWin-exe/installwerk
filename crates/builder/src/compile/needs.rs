//! What a program needs: a suitable computer, software of others and answers of the user.

use super::Compiler;
use crate::{
    diagnostic::{Diagnostic, say, similar},
    project::{self, Alternative},
    software,
};
use installwerk_core::{
    Arch, Manifest, Os, Text,
    container::{Content, Source},
    manifest::{self, Kind, Sign},
};
use std::{
    collections::BTreeSet,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

/// Known names of Windows versions and their builds.
const WINDOWS: [(&str, u32); 13] = [
    ("10", 10240),
    ("10 1809", 17763),
    ("10 2004", 19041),
    ("10 20h2", 19042),
    ("10 21h1", 19043),
    ("10 21h2", 19044),
    ("10 22h2", 19045),
    ("11", 22000),
    ("11 21h2", 22000),
    ("11 22h2", 22621),
    ("11 23h2", 22631),
    ("11 24h2", 26100),
    ("11 25h2", 26200),
];

/// `11`, `11 24H2`, `26100` and `10.0.26100` mean the build number.
pub fn windows_build(text: &str) -> Option<u32> {
    let text = text.trim().to_lowercase();
    let named = WINDOWS.iter().find(|(name, _)| *name == text).map(|(_, build)| *build);
    named.or_else(|| text.rsplit('.').next()?.parse().ok().filter(|build| *build >= 10240))
}

fn is_version(text: &str) -> bool {
    !text.is_empty() && text.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// What the main program reveals about itself.
#[derive(Default)]
struct Traces {
    /// Version of the compiler for Windows programs, for example `14.44`.
    compiler: Option<String>,
    /// Newest version of the C library whose functions are used.
    glibc: Option<String>,
    /// First release of the FreeBSD that it was built for.
    freebsd: Option<String>,
}

fn traces(program: &Path) -> Traces {
    // The interesting parts are always near the beginning.
    let mut head = Vec::new();
    let read = File::open(program).and_then(|f| f.take(4 << 20).read_to_end(&mut head));
    if read.is_err() {
        return Traces::default();
    }
    let int = |at: usize| Some(u32::from_le_bytes(head.get(at..at + 4)?.try_into().ok()?) as usize);
    if head.starts_with(b"MZ") {
        let optional = int(60).map(|pe| pe + 24);
        let compiler = optional.and_then(|o| head.get(o + 2..o + 4)).map(|v| format!("{}.{}", v[0], v[1]));
        return Traces { compiler, ..Default::default() };
    }
    if !head.starts_with(b"\x7fELF") {
        return Traces::default();
    }
    // A note with the number of the system: 1405000 stands for 14.5.
    let note = b"\x08\0\0\0\x04\0\0\0\x01\0\0\0FreeBSD\0";
    let note = head.windows(note.len()).position(|w| w == note).map(|at| at + note.len());
    let freebsd = note.and_then(int).map(|number| format!("{}.0", number / 100_000));
    // Kept as it is written in the program, because packages ask for exactly this name: "2.2.5", "2.34".
    let mut newest = Vec::new();
    let mark = b"GLIBC_";
    for at in head.windows(mark.len()).enumerate().filter(|(_, w)| w == mark).map(|(i, _)| i + mark.len()) {
        let text: String = head[at..]
            .iter()
            .take(8)
            .take_while(|c| c.is_ascii_digit() || **c == b'.')
            .map(|c| char::from(*c))
            .collect();
        newest = newest.max(text.split('.').map_while(|p| p.parse::<u32>().ok()).collect());
    }
    let glibc = (newest.len() > 1).then(|| newest.iter().map(u32::to_string).collect::<Vec<_>>().join("."));
    // Programs like this one contain both, so the system has to be known already.
    Traces { glibc, freebsd, ..Default::default() }
}

/// The oldest macOS that an application bundle asks for.
fn oldest_macos(bundle: &Path) -> Option<String> {
    let plist = std::fs::read_to_string(bundle.join("Contents/Info.plist")).ok()?;
    let rest = plist.split_once("<key>LSMinimumSystemVersion</key>")?.1;
    let version = rest.split_once("<string>")?.1.split_once("</string>")?.0.trim().to_owned();
    is_version(&version).then_some(version)
}

impl Compiler<'_> {
    /// The file of the main program on this computer.
    fn main_file(&self, m: &Manifest, groups: &[Vec<(usize, Source)>]) -> Option<PathBuf> {
        let main = m.app.main.as_ref()?;
        let inside = format!("{main}/Contents/Info.plist");
        let wanted = |i: usize| m.entries[i].path == *main || m.entries[i].path == inside;
        let source = groups.iter().flatten().find(|(i, _)| wanted(*i)).map(|(_, source)| source)?;
        match &source.content {
            Content::File(path) if path.ends_with("Contents/Info.plist") => {
                Some(path.parent()?.parent()?.to_owned())
            }
            Content::File(path) => Some(path.clone()),
            Content::Bytes(_) => None,
        }
    }

    /// Returns the installers of other software that become a part of the package.
    pub(super) fn requirements(
        &mut self,
        m: &mut Manifest,
        groups: &[Vec<(usize, Source)>],
    ) -> Vec<(usize, PathBuf)> {
        let project = &self.loaded.project;
        let wanted = &project.requirements;
        let main = self.main_file(m, groups);
        let traces = main.as_deref().map(traces).unwrap_or_default();
        if let Some(text) = &wanted.windows {
            m.requirements.windows = windows_build(text).filter(|_| self.target.os == Os::Windows);
            if windows_build(text).is_none() {
                let names: BTreeSet<&str> = WINDOWS.iter().map(|(name, _)| *name).collect();
                self.messages.push(
                    Diagnostic::error(
                        "requirements.windows",
                        say!("\"{}\" is not a known version of Windows", text),
                    )
                    .help(say!(
                        "possible are build numbers and {}",
                        names.into_iter().collect::<Vec<_>>().join(", ")
                    )),
                );
            }
        }
        for (field, value) in [
            ("requirements.macos", &wanted.macos),
            ("requirements.glibc", &wanted.glibc),
            ("requirements.freebsd", &wanted.freebsd),
        ] {
            if let Some(text) = value.as_ref().filter(|t| !is_version(t)) {
                self.messages.push(
                    Diagnostic::error(field, say!("\"{}\" is not a version", text))
                        .help(say!("write only numbers and dots, for example \"13.0\"")),
                );
            }
        }
        match self.target.os {
            Os::Macos => {
                m.requirements.macos = wanted.macos.clone().or_else(|| oldest_macos(main.as_deref()?));
            }
            Os::Linux => m.requirements.glibc = wanted.glibc.clone().or(traces.glibc),
            Os::Freebsd => m.requirements.freebsd = wanted.freebsd.clone().or(traces.freebsd),
            Os::Windows => {}
        }
        m.requirements.memory = wanted.memory.map(|gb| u64::from(gb) << 30);

        for (i, id) in wanted.software.iter().enumerate() {
            let windows = installwerk_core::Platform::new(Os::Windows, self.target.arch.or(Some(Arch::X64)));
            let Some(found) = software::known(id, windows, traces.compiler.as_deref()) else {
                let d = Diagnostic::error(
                    format!("requirements.software[{i}]"),
                    say!("\"{}\" is not among the known software", id),
                );
                self.messages.push(match similar(id, software::KNOWN) {
                    Some(best) => d.help(say!("did you mean \"{}\"?", best)),
                    None => d
                        .help(say!("known are {}", software::KNOWN.join(", ")))
                        .notation(say!("describe other software in a section [[software]]")),
                });
                continue;
            };
            if self.target.os == Os::Windows {
                m.requirements.software.push(found);
            }
        }
        let mut files = Vec::new();
        for (i, s) in project.software.iter().enumerate() {
            let field = format!("software[{i}]");
            let Some(when) = self.applies(&field, &s.only, &s.component, &s.option) else { continue };
            let found = self.signs(&s.found, &field);
            let mut entry = manifest::Software {
                name: s.name.clone(),
                found,
                args: s.args.clone(),
                when,
                ..Default::default()
            };
            if s.name.trim().is_empty() {
                self.messages.push(Diagnostic::error(format!("{field}.name"), say!("the name is empty")));
            }
            match (&s.from, &s.url) {
                (Some(from), None) => {
                    let path = self.loaded.folder.join(from.replace('\\', "/"));
                    if !path.is_file() {
                        self.messages.push(Diagnostic::error(
                            format!("{field}.from"),
                            say!("\"{}\" does not exist", from),
                        ));
                    }
                    entry.file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    files.push((m.requirements.software.len(), path));
                }
                (None, Some(url)) => {
                    if !url.starts_with("https://") {
                        self.messages.push(
                            Diagnostic::error(
                                format!("{field}.url"),
                                say!("the address has to start with https://"),
                            )
                            .help(say!("otherwise somebody could replace the file on its way")),
                        );
                    }
                    let sum = s.sha256.as_deref().unwrap_or_default().trim();
                    if sum.len() != 64 || !sum.chars().all(|c| c.is_ascii_hexdigit()) {
                        self.messages.push(
                            Diagnostic::error(
                                format!("{field}.sha256"),
                                say!("the checksum of the file is needed"),
                            )
                            .help(say!("it has 64 digits; most publishers show it next to the download")),
                        );
                    }
                    let file = url.split(['?', '#']).next().unwrap_or_default().rsplit('/').next();
                    (entry.url, entry.sha256) = (url.clone(), sum.to_lowercase());
                    entry.file = file.filter(|f| f.contains('.')).unwrap_or("setup.exe").to_owned();
                }
                _ => self.messages.push(
                    Diagnostic::error(&field, say!("it is not clear where the installer comes from"))
                        .help(say!("choose either a file of the project or an address")),
                ),
            }
            if s.args.is_empty() && entry.file.ends_with(".exe") {
                self.messages.push(
                    Diagnostic::warning(
                        format!("{field}.args"),
                        say!("without arguments, this installer may ask its own questions"),
                    )
                    .help(say!("common are /quiet, /silent or /S")),
                );
            }
            m.requirements.software.push(entry);
        }
        files
    }

    /// How software is recognised.
    fn signs(&mut self, found: &project::Found, field: &str) -> Vec<Sign> {
        let mut signs = Vec::new();
        if let Some(path) = &found.path {
            signs.push(Sign::Path(self.path(path, &format!("{field}.found.path"))));
        }
        signs.extend(found.command.clone().map(Sign::Command));
        if let Some(value) = &found.registry {
            let value = value.replace('/', "\\");
            let parts = value.rsplit_once('\\').filter(|(key, _)| key.contains('\\'));
            let Some((key, name)) = parts.filter(|(k, _)| k.starts_with("HKLM\\") || k.starts_with("HKCU\\"))
            else {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.found.registry"),
                        say!("\"{}\" does not name a value in the registry", value),
                    )
                    .help(say!("write it like HKLM\\Software\\Acme\\Version")),
                );
                return signs;
            };
            let version = found.version.clone().unwrap_or_default();
            signs.push(Sign::Registry { key: key.into(), name: name.into(), version });
        }
        if signs.is_empty() {
            self.messages.push(
                Diagnostic::error(
                    format!("{field}.found"),
                    say!("it is not clear how to recognise this software"),
                )
                .help(say!(
                    "name a path, a command or a registry value that only exists when it is installed"
                )),
            );
        }
        signs
    }

    /// Pages with questions of the project.
    pub(super) fn pages(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        for (i, page) in project.pages.iter().enumerate() {
            let field = format!("pages[{i}]");
            let when = self.applies(&field, &page.only, &page.component, &page.option);
            if page.title.is_empty() {
                self.messages
                    .push(Diagnostic::error(format!("{field}.title"), say!("the page needs a heading")));
            }
            if page.fields.is_empty() {
                self.messages.push(
                    Diagnostic::warning(&field, say!("the page does not contain any questions"))
                        .notation(say!("add a section [[pages.fields]] with id and label")),
                );
            }
            let questions: Vec<_> = page
                .fields
                .iter()
                .enumerate()
                .map(|(n, f)| self.question(f, &format!("{field}.fields[{n}]")))
                .collect();
            if let Some(when) = when.filter(|_| !questions.is_empty()) {
                let (title, text) = (page.title.clone(), page.text.clone().unwrap_or_default());
                m.forms.push(manifest::Form { title, text, questions, when });
            }
        }
    }

    fn question(&mut self, f: &project::Field, field: &str) -> manifest::Question {
        let id = &f.id;
        let all = || self.loaded.project.pages.iter().flat_map(|p| &p.fields);
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) {
            self.messages.push(
                Diagnostic::error(format!("{field}.id"), say!("\"{}\" cannot be used as short name", id))
                    .help(say!("use letters, digits and hyphens, for example \"docs\"")),
            );
        } else if all().filter(|other| other.id == *id).count() > 1 {
            self.messages.push(Diagnostic::error(format!("{field}.id"), say!("\"{}\" is used twice", id)));
        }
        if f.label.is_empty() {
            self.messages.push(Diagnostic::error(format!("{field}.label"), say!("the question is empty")));
        }
        let choices: Vec<manifest::Alternative> = f
            .choices
            .iter()
            .map(|c| match c {
                Alternative::Same(word) => {
                    manifest::Alternative { value: word.clone(), label: Text::from(word.as_str()) }
                }
                Alternative::Named { value, label } => {
                    manifest::Alternative { value: value.clone(), label: label.clone() }
                }
            })
            .collect();
        if f.kind == Kind::Choice && choices.len() < 2 {
            self.messages.push(
                Diagnostic::error(format!("{field}.choices"), say!("there is nothing to choose from"))
                    .help(say!("name at least two alternatives")),
            );
        }
        let mut default = f.default.to_string();
        if default.is_empty() && f.kind == Kind::Choice {
            default = choices.first().map(|c| c.value.clone()).unwrap_or_default();
        }
        if default.is_empty() && f.kind == Kind::Checkbox {
            default = "false".into();
        }
        let question = manifest::Question {
            id: id.clone(),
            label: f.label.clone(),
            help: f.help.clone().unwrap_or_default(),
            kind: f.kind,
            default: self.fill(&default, &format!("{field}.default")),
            required: f.required || f.kind == Kind::Choice,
            min: f.min,
            max: f.max,
            choices,
        };
        // Folders and files can only be checked on the computer of the user.
        let checkable = !matches!(f.kind, Kind::Folder | Kind::File) && !question.default.is_empty();
        if checkable && question.problem(&question.default).is_some() {
            self.messages.push(Diagnostic::error(
                format!("{field}.default"),
                say!("the suggested answer \"{}\" would not be accepted", default),
            ));
        }
        question
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_of_windows_have_several_names() {
        for (text, build) in [("10", 10240), ("11 24H2", 26100), ("19045", 19045), ("10.0.22631", 22631)] {
            assert_eq!(windows_build(text), Some(build), "{text}");
        }
        assert_eq!(windows_build("7"), None);
        assert_eq!(windows_build("eleven"), None);
    }

    #[test]
    fn programs_reveal_what_they_need() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        std::fs::write(&path, b"\x7fELF....GLIBC_2.4\0GLIBC_2.34\0GLIBC_2.17\0GLIBC_PRIVATE\0").unwrap();
        assert_eq!(traces(&path).glibc.as_deref(), Some("2.34"));
        std::fs::write(&path, b"\x7fELF....GLIBC_2.2.5\0GLIBC_PRIVATE\0").unwrap();
        assert_eq!(traces(&path).glibc.as_deref(), Some("2.2.5"), "there is no GLIBC_2.2 for this processor");
        assert_eq!(traces(&path).freebsd, None);
        let note = b"\x7fELF....\x08\0\0\0\x04\0\0\0\x01\0\0\0FreeBSD\0\x48\x70\x15\0FBSD_1.7\0";
        std::fs::write(&path, note).unwrap();
        assert_eq!(traces(&path).freebsd.as_deref(), Some("14.0"), "built with 14.5");
        assert_eq!(traces(&path).glibc, None);
        std::fs::write(&path, [&note[..], b"GLIBC_2.28\0"].concat()).unwrap();
        assert_eq!(traces(&path).glibc.as_deref(), Some("2.28"), "a program may talk about FreeBSD");
        let mut exe = vec![0; 200];
        exe[..2].copy_from_slice(b"MZ");
        exe[60] = 100;
        exe[126..128].copy_from_slice(&[14, 44]);
        std::fs::write(&path, exe).unwrap();
        assert_eq!(traces(&path).compiler.as_deref(), Some("14.44"));

        let bundle = dir.path().join("X.app");
        std::fs::create_dir_all(bundle.join("Contents")).unwrap();
        let plist = "<dict><key>LSMinimumSystemVersion</key>\n<string>12.3</string></dict>";
        std::fs::write(bundle.join("Contents/Info.plist"), plist).unwrap();
        assert_eq!(oldest_macos(&bundle).as_deref(), Some("12.3"));
    }
}
