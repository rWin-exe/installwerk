//! macOS.

pub use super::unix::*;
use installwerk_core::manifest::Scope;
use std::path::{Path, PathBuf};

pub fn folder(name: &str, scope: Scope) -> Option<PathBuf> {
    let user = scope == Scope::User;
    let choose = |own: &str, shared: &str| if user { home().join(own) } else { PathBuf::from(shared) };
    Some(match name {
        "programs" => choose("Applications", "/Applications"),
        "home" => home(),
        "desktop" => home().join("Desktop"),
        "documents" => home().join("Documents"),
        "config" | "data" => choose("Library/Application Support", "/Library/Application Support"),
        "bin" => choose(".local/bin", "/usr/local/bin"),
        "temp" => std::env::temp_dir(),
        _ => return None,
    })
}

pub fn state_folder(scope: Scope) -> PathBuf {
    folder("data", scope).expect("known folder").join("Installwerk")
}

/// Languages the user prefers, the best one first.
pub fn languages() -> Vec<String> {
    let output =
        std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLanguages"]).output();
    let text = output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    text.lines()
        .map(|l| l.trim().trim_matches([',', '"']).to_owned())
        .filter(|l| !l.is_empty() && !l.starts_with(['(', ')']))
        .collect()
}

/// Opens a file or web address with the program the user has chosen for it.
pub fn open(target: &str) -> std::io::Result<()> {
    start_detached(Path::new("/usr/bin/open"), &[target], Path::new("/"))
}

pub fn launch(program: &Path, folder: &Path) -> std::io::Result<()> {
    match program.to_str() {
        Some(path) if path.ends_with(".app") => open(path),
        _ => start_detached(program, &[], folder),
    }
}

pub fn can_pick_folder() -> bool {
    true
}

/// Lets the user choose a folder; `answer` is only called if they do.
pub fn pick_folder(start: PathBuf, answer: impl FnOnce(PathBuf) + Send + 'static) {
    if let Some(folder) = rfd::FileDialog::new().set_directory(start).pick_folder() {
        answer(folder);
    }
}
