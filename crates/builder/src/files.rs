//! Finding the files that a `[[files]]` section means.

use crate::{
    diagnostic::{Diagnostic, Phrase, mistake, say, similar},
    edit::quoted,
    load::Loaded,
    project::Files,
};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use installwerk_core::{Os, Platform, placeholder};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use walkdir::WalkDir;

/// Left behind by file managers; nobody wants them in an installer.
const JUNK: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub kind: Kind,
    /// Path on the target computer with `/` and placeholders. Braces in the names of files are doubled.
    pub path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    File { source: PathBuf, executable: bool },
    Link { target: String },
    Folder,
}

/// The value of placeholders that describe the build itself.
pub fn build_value(name: &str, target: Platform, version: &str) -> Option<String> {
    match name {
        "os" => Some(target.os.key().into()),
        "arch" => Some(target.arch.map_or("universal", |a| a.key()).into()),
        "target" => Some(target.to_string()),
        "version" => Some(version.into()),
        _ => std::env::var(name.strip_prefix("env:")?).ok(),
    }
}

/// Lists everything that belongs to one section. `field` is its name for messages.
pub fn collect(
    loaded: &Loaded,
    section: &Files,
    field: &str,
    target: Platform,
    version: &str,
) -> Result<Vec<Found>, Diagnostic> {
    let folder = loaded.folder.as_path();
    let from_field = format!("{field}.from");
    let from = placeholder::expand(&section.from, |name| build_value(name, target, version))
        .map_err(|e| {
            Diagnostic::error(&from_field, mistake(&e))
                .help(say!("known are {os}, {arch}, {target}, {version} and {env:NAME}"))
        })?
        .replace('\\', "/");
    let from = from.trim_end_matches('/');
    if from.is_empty() {
        return Err(Diagnostic::error(from_field, say!("this must name a folder, a file or a pattern")));
    }
    let to = section.to.replace('\\', "/");
    let to = to.trim_end_matches('/');
    let exclude = patterns(&section.exclude).map_err(|e| Diagnostic::error(format!("{field}.exclude"), e))?;

    let own: Vec<PathBuf> = loaded.own_files().iter().filter_map(|p| p.canonicalize().ok()).collect();
    let mut found = Vec::new();
    if from.contains(['*', '?', '[']) {
        let fixed: Vec<&str> = from.split('/').take_while(|p| !p.contains(['*', '?', '['])).collect();
        let base = folder.join(fixed.join("/"));
        let pattern = from.split('/').skip(fixed.len()).collect::<Vec<_>>().join("/");
        let include = patterns_exact(&pattern).map_err(|e| Diagnostic::error(&from_field, e))?;
        if !base.is_dir() {
            return Err(missing(folder, &section.from, &fixed.join("/"), &from_field, target));
        }
        walk(&base, target, &own, &mut |relative, kind| {
            if include.is_match(relative) && !exclude.is_match(relative) && kind != Kind::Folder {
                found.push(Found { kind, path: join(to, &placeholder::escape(relative)) });
            }
        })
        .map_err(|e| Diagnostic::error(&from_field, e))?;
    } else {
        let source = folder.join(from);
        let name = from.rsplit('/').next().unwrap_or(from);
        if source.is_dir() {
            // An application bundle is one thing; its folder has to stay around the contents.
            let to =
                if name.ends_with(".app") { join(to, &placeholder::escape(name)) } else { to.to_owned() };
            walk(&source, target, &own, &mut |relative, kind| {
                if !exclude.is_match(relative) {
                    found.push(Found { kind, path: join(&to, &placeholder::escape(relative)) });
                }
            })
            .map_err(|e| Diagnostic::error(&from_field, e))?;
        } else if source.is_file() {
            let name = match &section.rename {
                Some(name) => new_name(name, &format!("{field}.rename"), target, version)?,
                None => placeholder::escape(name),
            };
            let kind = file(&source).map_err(|e| Diagnostic::error(&from_field, e))?;
            found.push(Found { kind, path: join(to, &name) });
        } else {
            return Err(missing(folder, &section.from, from, &from_field, target));
        }
    }
    if section.rename.is_some() && (found.len() != 1 || !folder.join(from).is_file()) {
        return Err(Diagnostic::error(format!("{field}.rename"), say!("only a single file can be renamed"))
            .help(say!("the source has to be exactly one file")));
    }
    drop_empty_folders(&mut found);
    if found.is_empty() {
        return Err(Diagnostic::error(from_field, say!("\"{}\" contains no files", from))
            .help(say!("build your program first, or check the pattern and what is left out")));
    }
    if let Some(value) = section.executable {
        for f in &mut found {
            if let Kind::File { executable, .. } = &mut f.kind {
                *executable = value;
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

/// The name that the author wants for a file.
fn new_name(name: &str, field: &str, target: Platform, version: &str) -> Result<String, Diagnostic> {
    let known = |name: &str| build_value(name, target, version).map(|value| placeholder::escape(&value));
    let name = placeholder::refine(&name.replace('\\', "/"), known).map_err(|e| {
        Diagnostic::error(field, mistake(&e))
            .help(say!("known are {os}, {arch}, {target}, {version} and {env:NAME}"))
    })?;
    if name.split('/').any(|part| ["", ".", ".."].contains(&part)) {
        return Err(Diagnostic::error(field, say!("a path must not contain \"..\" or \".\"")));
    }
    Ok(name)
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_owned() } else { format!("{folder}/{name}") }
}

/// Folders are created together with their files; only those without any contents need an entry.
fn drop_empty_folders(found: &mut Vec<Found>) {
    let parents: std::collections::HashSet<String> = found
        .iter()
        .flat_map(|f| f.path.match_indices('/').map(|(i, _)| f.path[..i].to_owned()).collect::<Vec<_>>())
        .collect();
    found.retain(|f| f.kind != Kind::Folder || !parents.contains(&f.path));
}

/// Visits everything in a folder except for `own`, the files of the project itself.
fn walk(
    base: &Path,
    target: Platform,
    own: &[PathBuf],
    add: &mut dyn FnMut(&str, Kind),
) -> Result<(), Phrase> {
    let is_own = |path: &Path| {
        own.iter().any(|o| o.file_name() == path.file_name() && path.canonicalize().is_ok_and(|p| p == *o))
    };
    let walker = WalkDir::new(base).min_depth(1).sort_by_file_name().follow_links(target.os == Os::Windows);
    for item in walker.into_iter().filter_entry(|item| !is_own(item.path())) {
        let item = item.map_err(|e| say!("{}", e))?;
        if item.file_name().to_str().is_some_and(|n| JUNK.contains(&n)) {
            continue;
        }
        let relative = item.path().strip_prefix(base).expect("inside the base folder");
        let Some(relative) = relative.to_str() else {
            return Err(say!("the file name {} contains invalid characters", relative.display()));
        };
        let relative = relative.replace('\\', "/");
        if item.file_type().is_dir() {
            add(&relative, Kind::Folder);
        } else if item.path_is_symlink() && target.os != Os::Windows {
            let link = fs::read_link(item.path()).map_err(|e| say!("{}", e))?;
            let inside = link.is_relative()
                && item
                    .path()
                    .parent()
                    .and_then(|p| p.join(&link).canonicalize().ok())
                    .is_some_and(|real| base.canonicalize().is_ok_and(|b| real.starts_with(b)));
            if inside {
                add(&relative, Kind::Link { target: link.to_string_lossy().replace('\\', "/") });
            } else if item.path().is_file() {
                add(&relative, file(item.path())?);
            } else {
                return Err(say!("the link {} points outside of the folder", item.path().display()));
            }
        } else {
            add(&relative, file(item.path())?);
        }
    }
    Ok(())
}

fn file(path: &Path) -> Result<Kind, Phrase> {
    let mut head = [0; 4];
    let read = fs::File::open(path)
        .and_then(|f| f.take(4).read(&mut head))
        .map_err(|e| say!("cannot read {}: {}", path.display(), e))?;
    let head = &head[..read];
    let program = head.starts_with(b"#!")
        || head == b"\x7fELF"
        || matches!(head, [0xcf | 0xce, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe | 0xbf]);
    Ok(Kind::File { source: path.to_owned(), executable: program || marked_executable(path) })
}

#[cfg(unix)]
fn marked_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn marked_executable(_: &Path) -> bool {
    false
}

/// `*.pdb` means every such file, `logs` every such folder, `./logs` only the one at the top and `docs/*.txt` exactly
/// that.
pub(crate) fn patterns(list: &[String]) -> Result<GlobSet, Phrase> {
    let mut set = GlobSetBuilder::new();
    for pattern in list {
        let pattern = pattern.replace('\\', "/");
        let pattern = pattern.trim_matches('/');
        let whole = match pattern.strip_prefix("./") {
            Some(top) => top.to_owned(),
            None if pattern.contains('/') => pattern.to_owned(),
            None => format!("**/{pattern}"),
        };
        for glob in [format!("{whole}/**"), whole] {
            set.add(glob_of(&glob)?);
        }
    }
    set.build().map_err(|e| say!("{}", e))
}

fn patterns_exact(pattern: &str) -> Result<GlobSet, Phrase> {
    GlobSetBuilder::new().add(glob_of(pattern)?).build().map_err(|e| say!("{}", e))
}

fn glob_of(pattern: &str) -> Result<globset::Glob, Phrase> {
    GlobBuilder::new(pattern)
        .literal_separator(true)
        .build()
        .map_err(|e| say!("the pattern \"{}\" is not valid: {}", pattern, e.kind()))
}

/// Says which part of a path does not exist and what is there instead. `raw` is the path as the author
/// wrote it, with placeholders.
fn missing(folder: &Path, raw: &str, path: &str, field: &str, target: Platform) -> Diagnostic {
    let raw = raw.replace('\\', "/");
    let raw_parts: Vec<&str> = raw.trim_end_matches('/').split('/').collect();
    let mut parent = String::new();
    for (i, part) in path.split('/').enumerate() {
        let here = folder.join(&parent);
        let current = join(&parent, part);
        if here.join(part).exists() {
            parent = current;
            continue;
        }
        let depends_on_system = raw_parts.iter().take(i + 1).any(|p| p.contains('{'));
        let message = if depends_on_system {
            say!("\"{}\" does not exist (needed for {})", current, target)
        } else {
            say!("\"{}\" does not exist", current)
        };
        let mut names: Vec<String> = fs::read_dir(&here)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.') && n != crate::load::FILE_NAME)
            .collect();
        names.sort();
        let d = Diagnostic::error(field, message);
        let top = parent.is_empty();
        return if let Some(best) = similar(part, names.iter().map(String::as_str)) {
            let mut fixed = raw_parts.clone();
            if i < fixed.len() {
                fixed[i] = best;
            }
            let fixed = fixed.join("/");
            let help = if top {
                say!("the project folder contains \"{}\"; did you mean \"{}\"?", best, fixed)
            } else {
                say!("\"{}\" contains \"{}\"; did you mean \"{}\"?", parent, best, fixed)
            };
            d.help(help).fix(say!("Use \"{}\"", fixed), quoted(&fixed))
        } else if names.is_empty() && top {
            d.help(say!("the project folder is empty; build your program first"))
        } else if names.is_empty() {
            d.help(say!("\"{}\" is empty; build your program first", parent))
        } else {
            names.truncate(8);
            let names = names.join(", ");
            d.help(if top {
                say!("the project folder contains: {}", names)
            } else {
                say!("\"{}\" contains: {}", parent, names)
            })
        };
    }
    Diagnostic::error(field, say!("\"{}\" cannot be read", path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for f in files {
            let path = dir.path().join(f);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, f).unwrap();
        }
        dir
    }

    fn find(dir: &tempfile::TempDir, toml: &str, target: &str) -> Result<Vec<Found>, Diagnostic> {
        let section: Files = toml::from_str(toml).unwrap();
        let project = "[app]\nid = \"a\"\nname = \"A\"\nversion = \"1\"\n".to_owned();
        let loaded = Loaded::from_text(&dir.path().join("installwerk.toml"), project).unwrap();
        collect(&loaded, &section, "files[0]", target.parse().unwrap(), "1.0")
    }

    fn paths(dir: &tempfile::TempDir, toml: &str, target: &str) -> Result<Vec<String>, Diagnostic> {
        find(dir, toml, target).map(|v| v.into_iter().map(|f| f.path).collect())
    }

    #[test]
    fn folders_files_and_patterns() {
        let dir = tree(&[
            "dist/linux/notes",
            "dist/linux/lib/a.so",
            "dist/linux/notes.pdb",
            "dist/linux/logs/x.log",
            "docs/de/a.md",
            "docs/b.md",
            "docs/c.txt",
            "dist/macos/Notes.app/Contents/Info.plist",
            "dist/macos/.DS_Store",
        ]);
        let p = |toml: &str, target: &str| paths(&dir, toml, target).unwrap();
        assert_eq!(
            p("from = \"dist/{os}\"\nexclude = [\"*.pdb\", \"logs\"]", "linux-x64"),
            ["{app}/lib/a.so", "{app}/notes"]
        );
        assert_eq!(p("from = \"docs\"\nexclude = [\"./*.md\", \"./c.txt\"]", "linux-x64"), ["{app}/de/a.md"]);
        assert_eq!(
            p("from = \"docs/**/*.md\"\nto = \"{app}/manual\"", "windows"),
            ["{app}/manual/b.md", "{app}/manual/de/a.md"]
        );
        assert_eq!(p("from = \"docs/c.txt\"\nrename = \"README.txt\"", "windows"), ["{app}/README.txt"]);
        assert_eq!(p("from = \"dist/{os}\"", "macos"), ["{app}/Notes.app/Contents/Info.plist"]);
        assert_eq!(p("from = \"dist/macos/Notes.app\"", "macos"), ["{app}/Notes.app/Contents/Info.plist"]);
    }

    /// Otherwise they would be taken for placeholders on the computer of the user.
    #[test]
    fn braces_in_file_names_are_doubled() {
        let dir = tree(&["dist/{{name}}.tpl", "dist/a{b}.txt", "dist/{x}/y"]);
        let all = ["{app}/a{{b}}.txt", "{app}/{{x}}/y", "{app}/{{{{name}}}}.tpl"];
        for toml in ["from = \"dist\"", "from = \"dist/**/*\""] {
            assert_eq!(paths(&dir, toml, "linux").unwrap(), all, "{toml}");
        }
        assert_eq!(paths(&dir, "from = \"dist/a{{b}}.txt\"", "linux").unwrap(), all[..1]);
    }

    #[test]
    fn new_names_are_checked() {
        let dir = tree(&["a.txt"]);
        let rename = |name: &str| paths(&dir, &format!("from = \"a.txt\"\nrename = '{name}'"), "linux");
        assert_eq!(rename("notes-{version}.txt").unwrap(), ["{app}/notes-1.0.txt"]);
        assert_eq!(rename("docs\\b.txt").unwrap(), ["{app}/docs/b.txt"]);
        for bad in ["../b.txt", "", "docs/", "{app}/b.txt"] {
            assert_eq!(rename(bad).unwrap_err().field, "files[0].rename", "{bad}");
        }
    }

    /// Otherwise every installer would contain the one before, and grow with each build.
    #[test]
    fn the_project_does_not_pack_itself() {
        let dir =
            tree(&["notes", "installwerk.toml", "out/Setup.exe", "docs/out/a.txt", "docs/installwerk.toml"]);
        let p = |toml: &str| paths(&dir, toml, "linux").unwrap();
        let rest = ["{app}/docs/installwerk.toml", "{app}/docs/out/a.txt", "{app}/notes"];
        for from in [".", "./", "**/*"] {
            assert_eq!(p(&format!("from = \"{from}\"")), rest, "{from}");
        }
        assert_eq!(p("from = \"installwerk.toml\""), ["{app}/installwerk.toml"], "on purpose it is fine");
    }

    #[test]
    fn missing_folders_come_with_a_suggestion() {
        let dir = tree(&["dist/windows/notes.exe", "dist/linux/notes"]);
        let help =
            |toml: &str, target: &str| paths(&dir, toml, target).unwrap_err().help.unwrap().to_string();
        assert!(help("from = \"dist/window\"", "windows").contains("did you mean \"dist/windows\"?"));
        assert!(help("from = \"dits/{os}\"", "linux").contains("did you mean \"dist/{os}\"?"));
        assert!(help("from = \"dist/{os}\"", "macos").contains("contains: linux, windows"));
        assert!(help("from = \"dist/{system}\"", "macos").contains("{os}"));
        assert!(paths(&dir, "from = \"dist\"\nrename = \"x\"", "linux").is_err());
        assert!(paths(&dir, "from = \"dist\"\nexclude = [\"*\"]", "linux").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn links_stay_links_where_the_system_knows_them() {
        let dir = tree(&["dist/lib.so.1", "outside.txt"]);
        std::os::unix::fs::symlink("lib.so.1", dir.path().join("dist/lib.so")).unwrap();
        std::os::unix::fs::symlink("../outside.txt", dir.path().join("dist/copy.txt")).unwrap();
        let get = |target: &str| find(&dir, "from = \"dist\"", target).unwrap();
        let linux = get("linux");
        assert_eq!(linux[1].kind, Kind::Link { target: "lib.so.1".into() });
        assert!(matches!(&linux[0].kind, Kind::File { .. }), "a link that leaves the folder is copied");
        assert!(get("windows").iter().all(|f| matches!(f.kind, Kind::File { .. })));
    }
}
