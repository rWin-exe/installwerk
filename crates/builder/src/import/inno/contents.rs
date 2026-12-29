//! What ends up on the computer: files, shortcuts and values in the registry.

use super::{Reader, is_address, script::Entry};
use crate::{
    arguments,
    import::sketch::{APP, Command, Data, Files, Place, RegistryValue, Run, Shortcut, join},
};

const ONLY_LATER: &str = "Not taken over, because it is only known while installing";

impl Reader<'_> {
    pub(super) fn files(&mut self) {
        for entry in self.entries("files") {
            // These are only there for the code of the script.
            if entry.flag("dontcopy") {
                continue;
            }
            let line = &entry.line;
            let raw = entry.get("source");
            if entry.flag("external") {
                self.sketch.note_about(line, "Files that lie next to the installer cannot be used", raw);
                continue;
            }
            let Some(condition) = self.condition(&entry) else { continue };
            let Some(source) = self.source(raw, line) else { continue };
            let raw = source.as_str();
            let destination = entry.get("destdir");
            if destination.to_lowercase().starts_with("{tmp}") {
                let name = if entry.has("destname") { entry.get("destname") } else { file_name(&source) };
                self.temporary.push((name.to_lowercase(), source.clone()));
                continue;
            }
            if entry.flag("skipifsourcedoesntexist") && !source.contains('{') && !self.is_there(&source) {
                self.sketch.note_about(line, "Left out, because it is not there", raw);
                continue;
            }
            self.explain(line, &condition, "and always installs it", raw);
            let to = self.target(destination, line).or_else(|what| {
                let text = format!(
                    "Installwerk has no counterpart of {what}. The folder of the program takes its place"
                );
                self.sketch.note_about(line, text, raw);
                self.target(&destination.replace(&what, "{app}"), line)
            });
            let to = to.unwrap_or_else(|_| "{app}".into());
            let rename = match self.value(entry.get("destname"), line) {
                Ok(name) => Some(name).filter(|name| !name.is_empty()),
                Err(_) => {
                    self.sketch.note_about(
                        line,
                        "Not renamed, because the name is only known while installing",
                        raw,
                    );
                    None
                }
            };
            let patterns =
                entry.get("excludes").split(',').map(str::trim).filter(|pattern| !pattern.is_empty());
            let (unknown, patterns): (Vec<&str>, Vec<&str>) =
                patterns.partition(|pattern| pattern.contains('{'));
            for pattern in unknown {
                self.sketch.note_about(
                    line,
                    "Not left out, because it is not known what this means",
                    pattern,
                );
            }
            let installed = join(&to, rename.as_deref().unwrap_or(file_name(&source)));
            self.remarks(&entry, &installed);
            if entry.flag("regserver") {
                let file = installed.replace('/', "\\");
                let run = |args: &[&str]| Run {
                    program: "regsvr32".into(),
                    args: args.iter().map(|arg| (*arg).to_owned()).chain([file.clone()]).collect(),
                };
                let (run, undo) = (run(&["/s"]), Some(run(&["/u", "/s"])));
                self.sketch.commands.push(Command {
                    run,
                    undo,
                    optional: false,
                    when: condition.when.clone(),
                });
            }
            self.sketch.files.push(Files {
                from: pattern(&source, entry.flag("recursesubdirs")),
                to,
                rename,
                exclude: patterns.into_iter().map(exclude).collect(),
                keep: entry.flag("onlyifdoesntexist"),
                when: condition.when,
            });
        }
    }

    /// What Installwerk does differently with a file.
    fn remarks(&mut self, entry: &Entry, installed: &str) {
        let mut remark = |applies: bool, text: &str, thing: &str| {
            if applies {
                self.sketch.note_about(&entry.line, text, thing);
            }
        };
        remark(
            entry.flag("uninsneveruninstall") && !entry.flag("onlyifdoesntexist"),
            "The script leaves these files behind when uninstalling. With keep = true, Installwerk does that as well, but then \
             updates do not replace them",
            installed,
        );
        remark(entry.flag("isreadme"), "The last page does not offer to read this", installed);
        let registers = entry.flag("regtypelib") || entry.flag("gacinstall") || entry.has("fontinstall");
        remark(registers, "The file is copied, but not registered with Windows", installed);
        remark(entry.has("permissions"), "Installwerk does not change who may write here", installed);
        for name in ["beforeinstall", "afterinstall"] {
            remark(entry.has(name), "This code of the script belongs to a file", entry.get(name));
        }
    }

    fn is_there(&self, source: &str) -> bool {
        let (folder, name) = source.rsplit_once('/').unwrap_or(("", source));
        if name.contains(['*', '?']) {
            return self.folder.join(folder).read_dir().is_ok_and(|mut entries| entries.next().is_some());
        }
        self.folder.join(source).exists()
    }

    pub(super) fn icons(&mut self) {
        for entry in self.entries("icons") {
            let line = &entry.line;
            let whole = entry.get("name");
            let name = super::script::split_outside(whole, '\\').pop().unwrap_or(whole);
            let folder = whole.trim_start_matches('{').split('}').next().unwrap_or_default().to_lowercase();
            let place = match folder.as_str() {
                "group" | "autoprograms" | "commonprograms" | "userprograms" => Place::Menu,
                "autodesktop" | "commondesktop" | "userdesktop" => Place::Desktop,
                "autostartup" | "commonstartup" | "userstartup" => Place::Autostart,
                // This bar has disappeared from Windows.
                _ if whole.to_lowercase().contains("quick launch") => continue,
                _ => {
                    self.sketch.note_about(line, "Installwerk makes no shortcuts at this place", whole);
                    continue;
                }
            };
            let file = entry.get("filename");
            // Windows has a list for that.
            if file.eq_ignore_ascii_case("{uninstallexe}") {
                continue;
            }
            let Some(condition) = self.condition(&entry) else { continue };
            let target =
                self.target(file, line).ok().and_then(|target| target.strip_prefix(APP).map(str::to_owned));
            let Some(target) = target.filter(|_| !is_address(file)) else {
                let text = "Shortcuts can only open something in the folder of the program, and not this";
                self.sketch.note_about(line, text, file);
                continue;
            };
            self.explain(line, &condition, "and always creates this shortcut", whole);
            let args = self.value(entry.get("parameters"), line).unwrap_or_else(|_| {
                let text = "The arguments of this shortcut are missing, because they are only known while installing";
                self.sketch.note_about(line, text, whole);
                String::new()
            });
            if entry.has("hotkey") {
                self.sketch.note_about(line, "Shortcuts have no keys", entry.get("hotkey"));
            }
            let icon = entry.get("iconfilename");
            if !icon.is_empty() && !icon.eq_ignore_ascii_case(file) {
                self.sketch.note_about(
                    line,
                    "Shortcuts show the picture of their program, not one of their own",
                    icon,
                );
            }
            let start = entry.get("workingdir").trim_end_matches('\\');
            let own = file.rsplit_once('\\').map_or("", |(folder, _)| folder);
            if !["", "{app}", own].iter().any(|folder| folder.eq_ignore_ascii_case(start)) {
                self.sketch.note_about(
                    line,
                    "Shortcuts start a program in its own folder, not in this one",
                    start,
                );
            }
            let name = self.words(name);
            let args = arguments::split(&args);
            self.sketch.shortcuts.push(Shortcut { place, name, target, args, when: condition.when });
        }
    }

    pub(super) fn registry(&mut self) {
        for mut entry in self.entries("registry") {
            let line = entry.line.clone();
            let root = entry.get("root").to_uppercase();
            let shown = format!("{root}\\{}\\{}", entry.get("subkey"), entry.get("valuename"));
            let shown = shown.trim_end_matches('\\');
            let (Ok(key), Ok(name)) = (self.plain(entry.get("subkey")), self.plain(entry.get("valuename")))
            else {
                self.sketch.note_about(&line, ONLY_LATER, shown);
                continue;
            };
            let kind = entry.get("valuetype").to_lowercase();
            if kind.is_empty() || kind == "none" {
                if entry.flag("deletekey") || entry.flag("deletevalue") {
                    self.sketch.note_about(
                        &line,
                        "Installwerk does not delete anything from the registry",
                        shown,
                    );
                }
                continue;
            }
            // Many scripts write the same twice: for administrators and for everybody else.
            let by_scope =
                self.sketch.scope == Some("ask") && entry.get("check").to_lowercase().contains("isadmin");
            if by_scope {
                entry.values.retain(|(name, _)| name != "check");
            }
            let Some(condition) = self.condition(&entry) else { continue };
            let Some(key) = self.key(&root, key.trim_matches('\\'), by_scope, &line) else {
                self.sketch.note_about(&line, "This part of the registry cannot be used", shown);
                continue;
            };
            let data = match self.data(&kind, entry.get("valuedata"), &key, &line) {
                Ok(Some(data)) => data,
                Ok(None) => {
                    self.sketch.note_about(&line, "Installwerk cannot write this kind of value", shown);
                    continue;
                }
                Err(_) => {
                    self.sketch.note_about(&line, ONLY_LATER, shown);
                    continue;
                }
            };
            self.explain(&line, &condition, "and always writes this value", shown);
            if entry.flag("createvalueifdoesntexist")
                && !key.to_lowercase().starts_with("software\\classes\\.")
            {
                let text = "The script leaves these values alone if they exist already, but Installwerk replaces them";
                self.sketch.note_about(&line, text, shown);
            }
            let value = RegistryValue { key, name, data, when: condition.when, line };
            let is_same = |other: &RegistryValue| (&other.key, &other.name) == (&value.key, &value.name);
            if !self.sketch.registry.iter().any(is_same) {
                self.sketch.registry.push(value);
            }
        }
    }

    /// The key for a project file. It only names a root if that does not depend on who gets the program.
    fn key(&mut self, root: &str, key: &str, by_scope: bool, line: &str) -> Option<String> {
        let is_narrow = root.ends_with("32") || (self.is_narrow && !root.ends_with("64"));
        let scope = if by_scope { root.get(..4) } else { None };
        let root = match root.trim_end_matches("32").trim_end_matches("64") {
            "HKCR" | "HKEY_CLASSES_ROOT" => return Some(format!("Software\\Classes\\{key}")),
            "HKA" => "",
            _ if scope.is_some() => "",
            "HKLM" | "HKEY_LOCAL_MACHINE" if self.sketch.scope == Some("machine") => "",
            "HKLM" | "HKEY_LOCAL_MACHINE" => "HKLM\\",
            "HKCU" | "HKEY_CURRENT_USER" if self.sketch.scope == Some("user") => "",
            "HKCU" | "HKEY_CURRENT_USER" => "HKCU\\",
            _ => return None,
        };
        // Programs for 32 bits have a part of their own, except for what they share with others.
        let lower = key.to_lowercase();
        let shared = ["software\\classes", "software\\microsoft\\windows\\", "software\\wow6432node"];
        let is_own = lower.starts_with("software\\") && !shared.iter().any(|start| lower.starts_with(start));
        if is_narrow && is_own && root.is_empty() {
            match self.sketch.scope {
                Some("machine") => {
                    return Some(format!("Software\\WOW6432Node\\{}", &key["software\\".len()..]));
                }
                Some("ask") => {
                    let text = "If the program is installed for everybody, programs for 32 bits do not find these values. They look \
                                in Software\\WOW6432Node";
                    self.sketch.note_about(line, text, key);
                }
                _ => {}
            }
        }
        Some(format!("{root}{key}"))
    }

    /// `None` if Installwerk cannot write such a value. The error is a constant without a counterpart.
    fn data(&mut self, kind: &str, text: &str, key: &str, line: &str) -> Result<Option<Data>, String> {
        let text = text.replace("{olddata}", "");
        // Functions that add a folder to the search path get it as their argument.
        let argument = text.strip_prefix("{code:").and_then(|rest| rest.strip_suffix('}')?.split_once('|'));
        let text = match argument {
            Some((_, folder)) if key.to_lowercase().ends_with("environment") => folder,
            _ => &text,
        };
        Ok(match kind {
            "string" | "expandsz" => Some(Data::Text(self.value(text, line)?)),
            "multisz" => {
                let texts = text.split("{break}").filter(|part| !part.is_empty());
                Some(Data::List(texts.map(|text| self.value(text, line)).collect::<Result<_, _>>()?))
            }
            "dword" => number(self.plain(text)?.trim()).map(Data::Number),
            _ => None,
        })
    }
}

pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// `dist/*` with everything below is the folder `dist`.
fn pattern(source: &str, is_deep: bool) -> String {
    let (folder, name) = source.rsplit_once('/').unwrap_or(("", source));
    match name {
        "*" | "*.*" if is_deep && folder.is_empty() => ".".into(),
        "*" | "*.*" if is_deep => folder.to_owned(),
        "*" | "*.*" => join(folder, "*"),
        name if is_deep && name.contains(['*', '?']) => join(&join(folder, "**"), name),
        _ => source.to_owned(),
    }
}

/// `\logs` only means the one at the top, `logs` any of them, and `a\b` the end of a path.
fn exclude(pattern: &str) -> String {
    let clean = pattern.replace('\\', "/");
    match clean.strip_prefix('/') {
        Some(top) if top.contains('/') => top.to_owned(),
        Some(top) => format!("./{top}"),
        None if clean.contains('/') => format!("**/{clean}"),
        None => clean,
    }
}

/// `$1F`, `0x1F` and `31`.
fn number(text: &str) -> Option<u32> {
    let hex = text.strip_prefix('$').or_else(|| text.strip_prefix("0x"));
    hex.map_or_else(|| text.parse().ok(), |hex| u32::from_str_radix(hex, 16).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_keep_their_meaning() {
        for (source, is_deep, expected) in [
            ("dist/*", true, "dist"),
            ("dist/*.*", false, "dist/*"),
            ("*", true, "."),
            ("dist/*.dll", true, "dist/**/*.dll"),
            ("dist/*.dll", false, "dist/*.dll"),
            ("dist/notes.exe", true, "dist/notes.exe"),
        ] {
            assert_eq!(pattern(source, is_deep), expected, "{source}");
        }
        let excluded = ["*.pdb", "\\logs", "\\logs\\*", "a\\b"].map(exclude);
        assert_eq!(excluded, ["*.pdb", "./logs", "logs/*", "**/a/b"]);
        assert_eq!(["$1F", "0x1f", "31", "x"].map(number), [Some(31), Some(31), Some(31), None]);
    }
}
