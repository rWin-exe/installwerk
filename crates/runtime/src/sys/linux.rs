//! Linux and other systems that follow the freedesktop conventions.

pub use super::unix::*;
use installwerk_core::manifest::Scope;
use std::path::{Path, PathBuf};

fn xdg(variable: &str, default: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(default))
}

/// Folders such as the desktop can be renamed and translated; this file knows their real names.
fn user_folder(key: &str, default: &str) -> PathBuf {
    let config = std::fs::read_to_string(xdg("XDG_CONFIG_HOME", ".config").join("user-dirs.dirs"));
    let value = config.ok().and_then(|text| {
        let line = text.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))?;
        let path = line.trim().trim_matches('"').replace("$HOME", &home().to_string_lossy());
        Some(PathBuf::from(path)).filter(|p| p.is_absolute())
    });
    value.unwrap_or_else(|| home().join(default))
}

pub fn folder(name: &str, scope: Scope) -> Option<PathBuf> {
    let user = scope == Scope::User;
    let choose = |own: PathBuf, shared: &str| if user { own } else { PathBuf::from(shared) };
    Some(match name {
        "programs" => choose(home().join(".local/opt"), "/opt"),
        "home" => home(),
        "desktop" => user_folder("XDG_DESKTOP_DIR", "Desktop"),
        "documents" => user_folder("XDG_DOCUMENTS_DIR", "Documents"),
        "config" => choose(xdg("XDG_CONFIG_HOME", ".config"), "/etc"),
        "data" => choose(xdg("XDG_DATA_HOME", ".local/share"), "/var/lib"),
        "bin" => choose(home().join(".local/bin"), "/usr/local/bin"),
        "temp" => std::env::temp_dir(),
        _ => return None,
    })
}

pub fn state_folder(scope: Scope) -> PathBuf {
    match scope {
        Scope::User => xdg("XDG_DATA_HOME", ".local/share").join("installwerk"),
        Scope::Machine => Path::new("/var/lib/installwerk").into(),
    }
}

/// Languages the user prefers, the best one first.
pub fn languages() -> Vec<String> {
    let list = std::env::var("LANGUAGE").unwrap_or_default();
    let single = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|v| !v.is_empty());
    list.split(':')
        .map(str::to_owned)
        .chain(single)
        .map(|l| l.split(['.', '@']).next().unwrap_or_default().replace('_', "-"))
        .filter(|l| !l.is_empty() && l != "C" && l != "POSIX")
        .collect()
}

/// Opens a file or web address with the program the user has chosen for it.
pub fn open(target: &str) -> std::io::Result<()> {
    start_detached(Path::new("xdg-open"), &[target], Path::new("/"))
}

pub fn launch(program: &Path, folder: &Path) -> std::io::Result<()> {
    start_detached(program, &[], folder)
}

/// The dialogs of the desktop come from small programs that nearly every desktop has.
fn picker() -> Option<&'static str> {
    static FOUND: std::sync::OnceLock<Option<&str>> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| {
        let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("KDE"));
        let order = if kde { ["kdialog", "zenity"] } else { ["zenity", "kdialog"] };
        let paths = std::env::var_os("PATH")?;
        order.into_iter().find(|name| std::env::split_paths(&paths).any(|p| p.join(name).is_file()))
    })
}

pub fn can_pick_folder() -> bool {
    picker().is_some()
}

/// Lets the user choose a folder; `answer` is only called if they do.
pub fn pick_folder(start: PathBuf, answer: impl FnOnce(PathBuf) + Send + 'static) {
    let Some(program) = picker() else { return };
    std::thread::spawn(move || {
        let start = format!("{}/", start.display());
        let mut command = std::process::Command::new(program);
        if program == "zenity" {
            command.args(["--file-selection", "--directory", "--filename"]).arg(&start);
        } else {
            command.arg("--getexistingdirectory").arg(&start);
        }
        let Ok(output) = command.output() else { return };
        let text = String::from_utf8_lossy(&output.stdout);
        let path = PathBuf::from(text.trim_end_matches('\n'));
        if output.status.success() && path.is_absolute() {
            answer(path);
        }
    });
}

/// The architecture of the computer.
pub fn native_arch() -> installwerk_core::Arch {
    installwerk_core::Arch::compiled()
}
