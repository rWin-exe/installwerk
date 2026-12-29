//! The files of the program and the names that refer to them.

use super::Compiler;
use crate::{
    diagnostic::{Diagnostic, say, similar},
    edit::quoted,
    files::{self, Kind},
    project::{self, PerSystem},
    scaffold,
};
use installwerk_core::{
    Manifest, Os,
    container::{Content, Source},
    manifest::{Entry, When},
    placeholder,
};
use std::collections::BTreeMap;

impl Compiler<'_> {
    pub(super) fn files(&mut self, m: &mut Manifest) -> Vec<Vec<(usize, Source)>> {
        let project = &self.loaded.project;
        if project.files.is_empty() {
            self.messages.push(
                Diagnostic::error("files", say!("the project does not contain any files"))
                    .help(say!("add the folder with your finished program"))
                    .notation(say!("write a section [[files]] with a line such as from = \"dist\"")),
            );
        }
        // A later section wins over an earlier one, so a single file can get special treatment.
        let mut found: BTreeMap<String, (Entry, Option<Source>)> = BTreeMap::new();
        for (i, section) in project.files.iter().enumerate() {
            let field = format!("files[{i}]");
            let when = project::when(&section.only, &section.component, &section.option);
            self.condition(&when, &field);
            if !when.only.is_empty() && !when.only.iter().any(|p| p.applies_to(self.target)) {
                continue;
            }
            let section =
                project::Files { to: self.path(&section.to, &format!("{field}.to")), ..section.clone() };
            match files::collect(self.loaded, &section, &field, self.target, &self.version) {
                Err(d) => self.messages.push(d),
                Ok(list) => {
                    self.separate(&section.from);
                    for item in list {
                        let mut entry = Entry {
                            path: item.path.clone(),
                            keep: section.keep,
                            fill: section.fill,
                            when: self.narrow(&when),
                            ..Default::default()
                        };
                        let source = match item.kind {
                            Kind::File { source, executable } => {
                                entry.executable = executable;
                                if section.fill {
                                    self.template(&source, &field);
                                }
                                Some(Source { name: item.path.clone(), content: Content::File(source) })
                            }
                            Kind::Link { target } => {
                                entry.link = Some(target);
                                None
                            }
                            Kind::Folder => None,
                        };
                        self.valid_name(&item.path, &field);
                        found.insert(self.compare_key(&item.path), (entry, source));
                    }
                }
            }
        }

        let mut groups: BTreeMap<When, Vec<(usize, Source)>> = BTreeMap::new();
        for (entry, source) in found.into_values() {
            if let Some(source) = source {
                groups.entry(entry.when.clone()).or_default().push((m.entries.len(), source));
            }
            m.entries.push(entry);
        }
        groups.into_values().collect()
    }

    /// Finished installers in the folder with the program would be packed by the next one.
    pub(super) fn separate(&mut self, from: &str) {
        let known = |name: &str| files::build_value(name, self.target, &self.version);
        let real = |path: &str| self.loaded.folder.join(path).canonicalize().ok();
        let from = placeholder::expand(from, known).ok().and_then(|f| real(&f));
        if from.is_some() && from == real(&self.loaded.project.build.output) {
            self.messages.push(
                Diagnostic::warning(
                    "build.output",
                    say!("the finished installers end up in the folder with your program"),
                )
                .help(say!("the next installer would contain them; choose another folder"))
                .fix(say!("Use \"{}\"", scaffold::OTHER_OUTPUT), quoted(scaffold::OTHER_OUTPUT)),
            );
        }
    }

    /// Windows and macOS do not distinguish upper and lower case in file names.
    pub(super) fn compare_key(&self, path: &str) -> String {
        match self.target.os {
            Os::Windows | Os::Macos => path.to_lowercase(),
            Os::Linux | Os::Freebsd => path.to_owned(),
        }
    }

    pub(super) fn valid_name(&mut self, path: &str, field: &str) {
        if self.target.os != Os::Windows {
            return;
        }
        const RESERVED: [&str; 22] = [
            "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
            "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
        ];
        for part in placeholder::readable(path).split('/').skip(1) {
            let stem = part.split('.').next().unwrap_or_default().trim_end_matches(' ').to_lowercase();
            if part.contains(['<', '>', ':', '"', '|', '?', '*', '\\'])
                || part.ends_with(['.', ' '])
                || RESERVED.contains(&stem.as_str())
            {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.from"),
                        say!("Windows does not allow the name \"{}\"", part),
                    )
                    .help(say!("rename the file or leave it out"))
                    .notation(say!("files are left out with exclude = [\"…\"]")),
                );
            }
        }
    }

    /// Finds the file that a name such as `notes` refers to.
    pub(super) fn program(&mut self, m: &Manifest, name: &PerSystem, field: &str) -> Option<String> {
        let os = self.target.os;
        let wanted = name.get(os)?;
        let clean = wanted.replace('\\', "/");
        let clean = clean.trim_start_matches("{app}/").trim_start_matches("./").trim_end_matches('/');
        let endings: &[&str] = match os {
            Os::Windows => &[".exe", ".bat", ".cmd", ""],
            Os::Macos => &[".app", ""],
            Os::Linux | Os::Freebsd => &[""],
        };
        let exists = |path: &str| {
            let (path, inside) = (self.compare_key(path), self.compare_key(&format!("{path}/")));
            m.entries.iter().any(|e| {
                let e = self.compare_key(&e.path);
                e == path || e.starts_with(&inside)
            })
        };
        // Nobody expects that braces have to be doubled in the name of a program.
        let names = [clean.to_owned(), placeholder::escape(clean)];
        let paths = names.iter().flat_map(|name| endings.iter().map(move |e| format!("{{app}}/{name}{e}")));
        if let Some(path) = paths.into_iter().find(|p| exists(p)) {
            return Some(path);
        }
        if m.entries.is_empty() {
            return None; // There is already a message about the missing files.
        }
        let mut programs: Vec<String> = programs(m).iter().map(|p| short(p)).collect();
        programs.dedup();
        let d = Diagnostic::error(field, say!("\"{}\" is not among the files for {}", wanted, os.label()));
        let simple = |p: &str| p.replace([' ', '_'], "-");
        let simple_names: Vec<String> = programs.iter().map(|p| simple(p)).collect();
        let best = similar(&simple(&short(clean)), simple_names.iter().map(String::as_str))
            .and_then(|best| programs.iter().zip(&simple_names).find(|(_, s)| *s == best))
            .map(|(program, _)| program.clone());
        let each = |name: &str| say!("write one name for each system: { {} = \"{}\" }", os.key(), name);
        self.messages.push(match best {
            Some(best) if matches!(name, PerSystem::Same(_)) => d
                .help(say!("did you mean \"{}\"?", best))
                .notation(each(&best))
                .fix(say!("Use \"{}\"", best), quoted(&best)),
            Some(best) => d.help(say!("did you mean \"{}\"?", best)),
            None if programs.is_empty() => d.help(say!("none of the files is a program")),
            None => {
                programs.truncate(6);
                d.help(say!("programs found: {}. Each system can have its own name", programs.join(", ")))
                    .notation(each(&programs[0]))
            }
        });
        None
    }
}

/// Names of all programs among the files, relative to the installation folder.
pub fn programs(m: &Manifest) -> Vec<String> {
    let os = m.platform.map_or(Os::current(), |p| p.os);
    let mut programs: Vec<String> = m
        .entries
        .iter()
        .filter_map(|e| {
            let path = placeholder::inside_app(&e.path)?;
            match os {
                Os::Windows => {
                    let ending = path.rsplit('.').next().unwrap_or_default().to_lowercase();
                    ["exe", "bat", "cmd"].contains(&ending.as_str()).then_some(path)
                }
                Os::Macos if path.contains(".app/") => {
                    path.split_once(".app/").map(|(bundle, _)| format!("{bundle}.app"))
                }
                _ => e.executable.then_some(path),
            }
        })
        .collect();
    programs.dedup();
    programs
}

/// The name of a program without its ending, which is found automatically.
pub(super) fn short(program: &str) -> String {
    let endings = [".exe", ".bat", ".cmd", ".app"];
    endings.iter().find_map(|e| program.strip_suffix(e)).unwrap_or(program).to_owned()
}
