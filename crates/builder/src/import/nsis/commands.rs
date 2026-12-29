//! What single commands do to the computer.

use super::{Reader, flow::Mode, source::Statement};
use crate::{
    arguments,
    import::{
        MAY_MISS,
        paths::{APP, file_name, join},
        programs::{self, Start},
        sketch::{Command, Data, Files, Place, RegistryValue, Run, Service, Shortcut, When},
    },
};
use std::collections::HashSet;

const ONLY_LATER: &str = "Not taken over, because it is only known while installing";
const UNDO: &str = "When uninstalling, Installwerk only deletes what it has installed. More is possible with the undo of a command";

/// Folders of Windows whose programs are found by their name.
const SYSTEM: [&str; 5] =
    ["$sysdir\\", "$windir\\sysnative\\", "$windir\\system32\\", "$windir\\syswow64\\", "$windir\\"];

/// Beginnings of macros and plugins that only calculate, ask or show something.
const HARMLESS: [&str; 38] = [
    "advsplash::",
    "banner::",
    "bannertrimpath",
    "bgimage::",
    "configread",
    "debug",
    "dialer::",
    "dir",
    "disablex64",
    "drivespace",
    "enablex64",
    "file",
    "findprocdll::",
    "get",
    "installoptions::",
    "killprocdll::",
    "langdll::",
    "line",
    "locate",
    "memento",
    "mui_",
    "multiuser_",
    "nsd_",
    "nsdialogs::",
    "nsprocess::",
    "refresh",
    "select",
    "splash::",
    "startmenu::",
    "str",
    "textcompare",
    "trim",
    "un.",
    "unselect",
    "updatefileassoc",
    "userinfo::",
    "version",
    "word",
];

/// Commands that use variables without changing them.
const ONLY_READ: [&str; 21] = [
    "abort",
    "call",
    "copyfiles",
    "createdirectory",
    "createshortcut",
    "delete",
    "deleteregkey",
    "deleteregvalue",
    "detailprint",
    "exec",
    "execshell",
    "file",
    "fileclose",
    "filewrite",
    "goto",
    "messagebox",
    "push",
    "regdll",
    "rename",
    "rmdir",
    "setoutpath",
];

/// The words behind a command and its options. Later ones may begin with a slash as well.
fn rest(statement: &Statement) -> Vec<&str> {
    let words = statement.words[1..].iter().map(String::as_str);
    words.skip_while(|word| word.starts_with('/')).collect()
}

/// Whether something happens that an author would miss.
pub fn matter(statements: &[Statement], is_undo: bool) -> bool {
    statements.iter().any(|statement| {
        let command = statement.command();
        let decides = ["messagebox", "abort", "quit"].contains(&command.as_str());
        let changes = [
            "exec",
            "nsexec::",
            "file",
            "writereg",
            "writeini",
            "createshortcut",
            "delete",
            "rmdir",
            "copyfiles",
        ];
        (decides && !is_undo) || changes.iter().any(|start| command.starts_with(start))
    })
}

impl Reader<'_> {
    pub(super) fn command(&mut self, statement: &Statement, when: &When, unclear: Option<&str>, mode: Mode) {
        let line = statement.line.as_str();
        let first = statement.word(1).to_owned();
        let command = statement.command();
        self.mode = mode;
        // Settings for everything that follows.
        match command.as_str() {
            "setregview" => self.is_narrow = first != "64",
            "setshellvarcontext" => self.is_for_all = first.eq_ignore_ascii_case("all"),
            "setoutpath" => self.out = self.target(&first, line),
            "setoverwrite" => self.keeps = first.eq_ignore_ascii_case("off"),
            "strcpy" => {
                let is_whole = statement.words.len() == 3;
                let value = self.current(statement.word(2)).filter(|_| is_whole && unclear.is_none());
                if first.eq_ignore_ascii_case("$instdir") {
                    if let Some(folder) = value.filter(|_| mode == Mode::Prepare) {
                        self.install_dir(&folder, line);
                    }
                } else {
                    self.variables.insert(first.trim_start_matches('$').to_lowercase(), value);
                }
                return;
            }
            _ => {}
        }
        match mode {
            Mode::Prepare => {}
            Mode::Install => self.install_command(&command, statement, when, unclear),
            Mode::Uninstall => self.uninstall_command(&command, statement),
        }
        // Whatever other commands write into a variable is only known while installing.
        let only_reads = ONLY_READ.contains(&command.as_str())
            || ["write", "if", "str", "int"]
                .iter()
                .any(|start| command.starts_with(start) && command != "strlen")
            || command.ends_with(':');
        for name in
            statement.words[1..].iter().filter(|_| !only_reads).filter_map(|word| word.strip_prefix('$'))
        {
            if let Some(value) = self.variables.get_mut(&name.to_lowercase()) {
                *value = None;
            }
        }
    }

    fn install_command(&mut self, command: &str, statement: &Statement, when: &When, unclear: Option<&str>) {
        let line = statement.line.as_str();
        let first = statement.word(1);
        let note = |reader: &mut Self, text: &str, thing: &str| reader.sketch.note_about(line, text, thing);
        match command {
            "file" => self.file(statement, when, unclear),
            "createshortcut" => self.shortcut(statement, when, unclear),
            "writeuninstaller" => {
                let file = self.target(first, line).unwrap_or_default();
                let folder = self.out.clone().unwrap_or_default();
                self.made.push(if file.starts_with('{') { file } else { join(&folder, &file) });
            }
            "writeinistr" if first.to_lowercase().ends_with(".url") => {
                let file = self.target(first, line);
                self.made.extend(file);
                let text =
                    "Links to web pages are not made. A file that ends in .url can be one of the [[files]]";
                note(self, text, &self.word(statement.word(4), "en"));
            }
            "writeinistr" => {
                let text = "Installwerk does not change single lines of a file. [[files]] with fill = true writes it as a whole";
                note(self, text, first);
            }
            "fileopen" if ["w", "a"].contains(&statement.word(3)) => {
                note(
                    self,
                    "Installwerk writes files as a whole: see [[files]] with fill = true",
                    statement.word(2),
                );
            }
            _ if command.starts_with("writereg") => self.registry(command, statement, when, unclear),
            "deleteregkey" | "deleteregvalue" => {
                let key = rest(statement).join("\\");
                note(self, "Installwerk does not delete anything from the registry", &key);
            }
            "delete" | "rmdir" => {
                let target = rest(statement).first().copied().unwrap_or_default();
                if self.target(target, line).is_ok_and(|path| path.starts_with("{app}")) {
                    let text = "Files that a new version no longer has disappear by themselves, if Installwerk has installed them";
                    note(self, text, target);
                }
            }
            "rename" | "copyfiles" => {
                let text = "Installwerk does not move or copy files that are on the computer already";
                note(self, text, &rest(statement).join(" "));
            }
            "createdirectory" => {
                if let Ok(folder) = self.target(first, line) {
                    self.folders.push((line.to_owned(), first.to_owned(), folder));
                }
            }
            "exec"
            | "execwait"
            | "nsexec::exec"
            | "nsexec::exectolog"
            | "nsexec::exectostack"
            | "execdos::exec"
            | "execshell"
            | "execshellwait" => {
                let start = self.start(command, statement, when, unclear);
                self.starts.push(start);
            }
            "regdll" => {
                let Ok(file) = self.value(first, line) else { return note(self, ONLY_LATER, first) };
                let run = |args: &[&str]| Run {
                    program: "regsvr32".into(),
                    args: args.iter().map(|arg| (*arg).to_owned()).chain([file.clone()]).collect(),
                };
                let (run, undo) = (run(&["/s"]), Some(run(&["/u", "/s"])));
                self.sketch.commands.push(Command { run, undo, optional: false, when: when.clone() });
            }
            "envar::addvalue" | "envar::addvalueex" => {
                self.variable(first, statement.word(2), when, line);
            }
            _ if command.starts_with("envar::") => {}
            // `${EnvVarUpdate} $0 "PATH" "A" "HKLM" "$INSTDIR\bin"`
            "${envvarupdate}" => {
                if !statement.word(3).eq_ignore_ascii_case("r") {
                    self.variable(statement.word(2), statement.word(5), when, line);
                }
            }
            "simplesc::installservice" => {
                let (name, label, start) = (statement.word(1), statement.word(2), statement.word(4));
                let file = self.value(statement.word(5), line).unwrap_or_default();
                let mut command = arguments::split(&file).into_iter();
                let program = command.next().unwrap_or_default().replace('\\', "/");
                match program.strip_prefix(APP) {
                    Some(program) => self.sketch.services.push(Service {
                        name: name.to_owned(),
                        label: label.to_owned(),
                        description: String::new(),
                        program: program.to_owned(),
                        args: command.collect(),
                        manual: start != "2",
                    }),
                    None => note(self, ONLY_LATER, &statement.text()),
                }
            }
            "simplesc::setservicedescription" => {
                let service = self.sketch.services.iter_mut().find(|service| service.name == first);
                if let Some(service) = service {
                    service.description = statement.word(2).to_owned();
                }
            }
            _ if command.starts_with("simplesc::") => {}
            _ if command.ends_with("::addauthorizedapplication") => {
                self.firewall(statement.word(2), first, when, line);
            }
            "simplefc::addapplication" => self.firewall(first, statement.word(2), when, line),
            _ if command.starts_with("accesscontrol::") => {
                note(self, "Installwerk does not change who may write here", first);
            }
            "nsisdl::download"
            | "nsisdl::download_quiet"
            | "inetc::get"
            | "inetload::load"
            | "nscurl::http" => {
                let address = statement.words.iter().find(|word| word.contains("://"));
                let text =
                    "Installwerk only loads software of others if it is missing: see [[software]] with url";
                note(self, text, address.map_or("", String::as_str));
            }
            // `!insertmacro APP_ASSOCIATE "note" "Acme.Note" "Acme note" "$INSTDIR\Notes.exe,0" "Open" "…"`
            "!insertmacro" if first.eq_ignore_ascii_case("app_associate") => {
                let word = |i: usize| statement.word(i).to_owned();
                let class = format!("Software\\Classes\\{}", word(3));
                for (key, value) in [
                    (format!("Software\\Classes\\.{}", word(2).trim_start_matches('.')), word(3)),
                    (class.clone(), word(4)),
                    (format!("{class}\\shell\\open\\command"), word(7)),
                ] {
                    if let Ok(text) = self.value(&value, line) {
                        let (name, data, line) = (String::new(), Data::Text(text), line.to_owned());
                        self.sketch.registry.push(RegistryValue {
                            key,
                            name,
                            data,
                            when: when.clone(),
                            line,
                        });
                    }
                }
            }
            _ => {
                let name = if command == "!insertmacro" { first.to_lowercase() } else { command.to_owned() };
                let name = name.trim_start_matches("${").trim_end_matches('}');
                let is_foreign =
                    command == "!insertmacro" || command.starts_with("${") || command.contains("::");
                let is_harmless = HARMLESS.iter().any(|start| name.starts_with(start))
                    // Tells the desktop about new file types.
                    || statement.text().contains("SHChangeNotify");
                if is_foreign && !is_harmless {
                    note(self, "The import does not know what this does", &statement.text());
                }
            }
        }
    }

    /// `File [/nonfatal] [/r] [/x PATTERN] FILES` or `File /oname=NAME FILE`
    fn file(&mut self, statement: &Statement, when: &When, unclear: Option<&str>) {
        let line = statement.line.as_str();
        let (mut is_deep, mut may_miss, mut new_name) = (false, false, None);
        let (mut exclude, mut paths) = (Vec::new(), Vec::new());
        let mut words = statement.words[1..].iter();
        while let Some(word) = words.next() {
            match word.to_ascii_lowercase().as_str() {
                "/r" => is_deep = true,
                "/nonfatal" => may_miss = true,
                "/a" => {}
                // Only names count here, and paths never match.
                "/x" => exclude.extend(words.next().filter(|name| !name.contains(['\\', '/'])).cloned()),
                lower if lower.starts_with("/oname=") => new_name = Some(word["/oname=".len()..].to_owned()),
                _ => paths.push(word),
            }
        }
        for raw in paths {
            let Some(source) = self.source(raw, &statement.base, line) else { continue };
            let to = self.out.clone().or_else(|what| {
                let text = format!(
                    "Installwerk has no counterpart of {what}. The folder of the program takes its place"
                );
                self.sketch.note_about(line, text, &source);
                Ok::<_, String>("{app}".to_owned())
            });
            let mut to = to.unwrap_or_default();
            let mut rename = None;
            if let Some(name) = &new_name {
                let Ok(name) = self.target(name, line) else {
                    self.sketch.note_about(line, ONLY_LATER, &statement.text());
                    continue;
                };
                // The new name can be a whole path.
                let path = if name.starts_with('{') { name } else { join(&to, &name) };
                let (folder, name) = path.rsplit_once('/').unwrap_or(("{app}", &path));
                rename = Some(name.to_owned()).filter(|name| name != file_name(&source));
                to = folder.to_owned();
            }
            if to.starts_with("{temp}") {
                self.temporary.push(rename.as_deref().unwrap_or(file_name(&source)).to_lowercase());
                continue;
            }
            let (folder, name) = source.rsplit_once('/').unwrap_or(("", &source));
            let is_there = match name.contains(['*', '?']) {
                true => self.folder.join(folder).is_dir(),
                false => self.folder.join(&source).exists(),
            };
            if may_miss && !is_there && !source.contains('{') {
                self.sketch.note_about(line, MAY_MISS, &source);
            }
            if let Some(unclear) = unclear {
                let text = format!(
                    "Only applies if {unclear}. Installwerk cannot check that and always installs it"
                );
                self.sketch.note_about(line, text, &source);
            }
            let (from, to) = match name {
                "*" | "*.*" if is_deep && folder.is_empty() => (".".to_owned(), to),
                "*" | "*.*" if is_deep => (folder.to_owned(), to),
                "*.*" => (join(folder, "*"), to),
                name if is_deep && name.contains(['*', '?']) => (join(&join(folder, "**"), name), to),
                // A folder is installed together with its name.
                name if is_deep && !self.folder.join(&source).is_file() => (source.clone(), join(&to, name)),
                _ => (source.clone(), to),
            };
            let exclude = if is_deep || name.contains('*') { exclude.clone() } else { Vec::new() };
            self.sketch.files.push(Files { from, to, rename, exclude, keep: self.keeps, when: when.clone() });
        }
    }

    /// `CreateShortcut LINK TARGET [ARGUMENTS [ICON [INDEX [OPTIONS [KEYS [DESCRIPTION]]]]]]`
    fn shortcut(&mut self, statement: &Statement, when: &When, unclear: Option<&str>) {
        let line = statement.line.as_str();
        let words = rest(statement);
        let word = |i: usize| words.get(i).copied().unwrap_or_default();
        let link = word(0).to_lowercase();
        let place = match ["$smprograms", "$startmenu", "$desktop", "$smstartup", "$quicklaunch"]
            .iter()
            .position(|folder| link.starts_with(folder))
        {
            Some(0 | 1) => Place::Menu,
            Some(2) => Place::Desktop,
            Some(3) => Place::Autostart,
            // This bar has disappeared from Windows.
            Some(_) => return,
            None => {
                return self.sketch.note_about(line, "Installwerk makes no shortcuts at this place", word(0));
            }
        };
        let target = self.target(word(1), line).unwrap_or_default();
        let Some(target) = target.strip_prefix(APP).map(str::to_owned) else {
            let text = "Shortcuts can only open something in the folder of the program, and not this";
            return self.sketch.note_about(line, text, word(1));
        };
        if let Some(unclear) = unclear {
            let text = format!(
                "Only applies if {unclear}. Installwerk cannot check that and always creates this shortcut"
            );
            self.sketch.note_about(line, text, word(0));
        }
        let args = self.value(word(2), line).unwrap_or_else(|_| {
            let text =
                "The arguments of this shortcut are missing, because they are only known while installing";
            self.sketch.note_about(line, text, word(0));
            String::new()
        });
        if !word(3).is_empty() && !word(3).eq_ignore_ascii_case(word(1)) {
            self.sketch.note_about(
                line,
                "Shortcuts show the picture of their program, not one of their own",
                word(3),
            );
        }
        if !word(6).is_empty() {
            self.sketch.note_about(line, "Shortcuts have no keys", word(6));
        }
        let own = join("{app}", target.rsplit_once('/').map_or("", |(folder, _)| folder));
        if self.out.as_ref().is_ok_and(|out| *out != own) && !statement.word(1).starts_with('/') {
            let start = self.out.clone().unwrap_or_default();
            self.sketch.note_about(
                line,
                "Shortcuts start a program in its own folder, not in this one",
                &start,
            );
        }
        let name = word(0).rsplit('\\').next().unwrap_or_default();
        let is_link = name.to_ascii_lowercase().ends_with(".lnk");
        let name = if is_link { &name[..name.len() - ".lnk".len()] } else { name };
        let (name, args) = (self.words(name, line), arguments::split(&args));
        self.sketch.shortcuts.push(Shortcut { place, name, target, args, when: when.clone() });
    }

    /// `WriteRegStr ROOT KEY NAME VALUE`
    fn registry(&mut self, command: &str, statement: &Statement, when: &When, unclear: Option<&str>) {
        let line = statement.line.as_str();
        let words = rest(statement);
        let word = |i: usize| words.get(i).copied().unwrap_or_default();
        let shown = [word(0), word(1), word(2)].join("\\");
        let shown = shown.trim_end_matches('\\');
        let (Ok(key), Ok(name)) = (self.plain(word(1)), self.plain(word(2))) else {
            return self.sketch.note_about(line, ONLY_LATER, shown);
        };
        let key = key.trim_matches('\\');
        // The list of installed programs says a lot about this one.
        const LIST: &str = "\\currentversion\\uninstall\\";
        if let Some(at) = key.to_ascii_lowercase().find(LIST) {
            self.listed.insert("/key".into(), key[at + LIST.len()..].to_owned());
            // Paths are compared with those of the project later.
            let value = match name.to_lowercase().as_str() {
                "displayicon" => self.value(word(3), line).unwrap_or_default(),
                _ => word(3).to_owned(),
            };
            self.listed.insert(name.to_lowercase(), value);
            return;
        }
        let Some(key) = self.sketch.key(&word(0).to_uppercase(), key, self.is_narrow, false, line) else {
            return self.sketch.note_about(line, "This part of the registry cannot be used", shown);
        };
        let data = match command {
            "writeregstr" | "writeregexpandstr" => {
                self.value(word(3), line).map(|text| Some(Data::Text(text)))
            }
            "writeregdword" => self.plain(word(3)).map(|text| number(&text).map(Data::Number)),
            _ => Ok(None),
        };
        let data = match data {
            Ok(Some(data)) => data,
            Ok(None) => {
                return self.sketch.note_about(line, "Installwerk cannot write this kind of value", shown);
            }
            Err(_) => return self.sketch.note_about(line, ONLY_LATER, shown),
        };
        if let Some(unclear) = unclear {
            let text = format!(
                "Only applies if {unclear}. Installwerk cannot check that and always writes this value"
            );
            self.sketch.note_about(line, text, shown);
        }
        let value = RegistryValue { key, name, data, when: when.clone(), line: line.to_owned() };
        // Later values replace earlier ones.
        self.sketch.registry.retain(|other| (&other.key, &other.name) != (&value.key, &value.name));
        self.sketch.registry.push(value);
    }

    /// Lets others reach a program through the firewall of Windows.
    fn firewall(&mut self, name: &str, program: &str, when: &When, line: &str) {
        let (Ok(name), Ok(program)) = (self.value(name, line), self.value(program, line)) else {
            return self.sketch.note_about(line, ONLY_LATER, program);
        };
        let run = |words: &str, more: &[String]| Run {
            program: "netsh".into(),
            args: "advfirewall firewall"
                .split(' ')
                .chain(words.split(' '))
                .map(str::to_owned)
                .chain([format!("name={name}")])
                .chain(more.iter().cloned())
                .collect(),
        };
        let more = ["dir=in".to_owned(), "action=allow".to_owned(), format!("program={program}")];
        let (run, undo) = (run("add rule", &more), Some(run("delete rule", &[])));
        self.sketch.commands.push(Command { run, undo, optional: true, when: when.clone() });
    }

    /// Something that is added to an environment variable.
    fn variable(&mut self, name: &str, value: &str, when: &When, line: &str) {
        let Ok(text) = self.value(value, line) else {
            return self.sketch.note_about(line, ONLY_LATER, value);
        };
        self.sketch.registry.push(RegistryValue {
            key: "Environment".into(),
            name: name.to_owned(),
            data: Data::Text(text),
            when: when.clone(),
            line: line.to_owned(),
        });
    }

    /// A program with its arguments, for example `ExecWait '"$INSTDIR\tool.exe" --install'`.
    fn start(&mut self, command: &str, statement: &Statement, when: &When, unclear: Option<&str>) -> Start {
        let words = rest(statement);
        let text = match (command.starts_with("execshell"), words.as_slice()) {
            // `ExecShell VERB FILE ARGUMENTS`
            (true, [_, file, arguments, ..]) => format!("\"{file}\" {arguments}"),
            (true, [_, file]) => format!("\"{file}\""),
            (false, [text, ..]) => (*text).to_owned(),
            _ => String::new(),
        };
        let text = self.current(&text).unwrap_or(text);
        let quoted = text.strip_prefix('"').unwrap_or(&text);
        let lower = quoted.to_ascii_lowercase();
        let system = SYSTEM.iter().find(|folder| lower.starts_with(**folder));
        let clean = match system {
            Some(folder) => text.replacen(&quoted[..folder.len()], "", 1),
            None => text.clone(),
        };
        let run = match self.value(&clean, &statement.line) {
            Ok(value) if value.contains("://") => Err(value),
            Ok(value) => {
                let mut words = arguments::split(&value).into_iter();
                let program = words.next().unwrap_or_default().replace('\\', "/");
                Ok(Run { program: programs::program(&program), args: words.collect() })
            }
            Err(what) => Err(what),
        };
        Start {
            line: statement.line.clone(),
            shown: clean,
            run,
            waits: !["exec", "execshell"].contains(&command),
            when: when.clone(),
            unclear: unclear.map(str::to_owned),
        }
    }

    /// Only what goes further than the usual tidying up is interesting.
    fn uninstall_command(&mut self, command: &str, statement: &Statement) {
        let line = statement.line.as_str();
        let words = rest(statement);
        let first = words.first().copied().unwrap_or_default();
        match command {
            "exec"
            | "execwait"
            | "nsexec::exec"
            | "nsexec::exectolog"
            | "nsexec::exectostack"
            | "execdos::exec"
            | "execshell"
            | "execshellwait" => {
                let start = self.start(command, statement, &When::default(), None);
                self.stops.push(start);
            }
            "delete" | "rmdir" => {
                let is_deep = statement.words[1..].iter().any(|word| word.eq_ignore_ascii_case("/r"));
                let lower = first.to_lowercase();
                let shortcuts = ["$smprograms", "$startmenu", "$desktop", "$smstartup", "$quicklaunch"];
                let is_shortcut = shortcuts.iter().any(|folder| lower.starts_with(folder));
                let is_known = self.target(first, line).is_ok_and(|path| self.is_installed(&path));
                if !is_shortcut && !is_known && (command == "delete" || is_deep) {
                    self.sketch.note_about(line, UNDO, first);
                }
            }
            "deleteregkey" => {
                let shown = words.join("\\");
                let key = words
                    .get(1)
                    .and_then(|key| self.plain(key).ok())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let written: HashSet<String> =
                    self.sketch.registry.iter().map(RegistryValue::place).collect();
                let own =
                    |place: &String| place.replace("wow6432node\\", "").starts_with(key.trim_matches('\\'));
                let is_list = key.contains("\\currentversion\\uninstall\\");
                if !is_list && !written.iter().any(own) {
                    self.sketch.note_about(line, UNDO, &shown);
                }
            }
            _ => {}
        }
    }

    /// Whether Installwerk deletes this file by itself.
    fn is_installed(&self, path: &str) -> bool {
        let is_made = self.made.iter().any(|made| made.eq_ignore_ascii_case(path));
        is_made
            || self.sketch.files.iter().any(|file| {
                let name = file.rename.as_deref().unwrap_or(file_name(&file.from));
                let is_whole = name.contains('*') || !name.contains('.');
                join(&file.to, name).eq_ignore_ascii_case(path)
                    || (is_whole && path != "{app}" && path.starts_with(&file.to) && !path.contains('*'))
            })
    }
}

/// `31` or `0x1F`. A zero in front stands for a number of base eight.
fn number(text: &str) -> Option<u32> {
    let text = text.trim();
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
    match (hex, text.strip_prefix('0')) {
        (Some(hex), _) => u32::from_str_radix(hex, 16).ok(),
        (None, Some(octal)) if !octal.is_empty() => u32::from_str_radix(octal, 8).ok(),
        _ => text.parse::<u32>().ok().or_else(|| text.parse::<i32>().ok().map(|number| number as u32)),
    }
}
