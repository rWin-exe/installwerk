//! Paths of a script and what they are in a project.

use super::sketch::Sketch;
use std::path::Path;

/// Folder of the program in the notation of project files.
pub const APP: &str = "{app}/";

impl Sketch {
    /// Where something is while building, relative to the folder of the script. `base` is where the script looks.
    pub fn source(&mut self, folder: &Path, base: &str, path: &str, line: &str) -> String {
        let path = path.replace('\\', "/");
        let own = folder.to_string_lossy().replace('\\', "/");
        let start = path.get(..own.len()).filter(|start| !own.is_empty() && start.eq_ignore_ascii_case(&own));
        let path = match start.and_then(|_| path[own.len()..].strip_prefix('/')) {
            Some(inside) => inside.trim_start_matches('/').to_owned(),
            None if path.starts_with('/') || path.get(1..2) == Some(":") => {
                self.note_about(line, "This path only exists on a single computer", &path);
                path
            }
            None if path.starts_with("{env:") => path,
            None => join(base, &path),
        };
        tidy(&path)
    }
}

/// `dist/./a/../b` is `dist/b`.
fn tidy(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for (i, part) in path.split('/').enumerate() {
        match part {
            "" if i > 0 => {}
            "." => {}
            ".." if out
                .last()
                .is_some_and(|last| !["", ".."].contains(last) && !last.contains(['{', ':'])) =>
            {
                out.pop();
            }
            part => out.push(part),
        }
    }
    if out.is_empty() { ".".into() } else { out.join("/") }
}

pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub fn is_program(path: &str) -> bool {
    [".exe", ".bat", ".cmd"].iter().any(|ending| path.to_lowercase().ends_with(ending))
}

pub fn join(folder: &str, name: &str) -> String {
    match (folder, name) {
        (folder, "") => folder.to_owned(),
        ("", name) => name.to_owned(),
        (folder, name) => format!("{folder}/{name}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_become_short() {
        for (path, short) in [
            ("./dist/x.exe", "dist/x.exe"),
            ("build/../../bin//x", "../bin/x"),
            ("{env:DIR}/../x", "{env:DIR}/../x"),
            ("C:/../x", "C:/../x"),
            ("/x/./y", "/x/y"),
            ("./", "."),
        ] {
            assert_eq!(tidy(path), short, "{path}");
        }
    }
}
