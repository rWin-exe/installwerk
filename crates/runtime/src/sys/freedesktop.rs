//! What Linux and FreeBSD have in common: their desktops follow the same conventions.

use super::platform::{CONFIG, DATA, PROGRAMS, Service, describe_service};
pub use super::unix::*;
use crate::engine::action::{Action, Setting};
use anyhow::Result;
use installwerk_core::{
    freedesktop::{Layout, TextFile, shell_quote},
    manifest::{Data, Scope},
    record::Item,
};
use std::{
    ffi::OsString,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

pub(super) fn xdg(variable: &str, default: &str) -> PathBuf {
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
        "programs" => choose(home().join(".local/opt"), PROGRAMS),
        "home" => home(),
        "desktop" => user_folder("XDG_DESKTOP_DIR", "Desktop"),
        "documents" => user_folder("XDG_DOCUMENTS_DIR", "Documents"),
        "config" => choose(xdg("XDG_CONFIG_HOME", ".config"), CONFIG),
        "data" => choose(xdg("XDG_DATA_HOME", ".local/share"), DATA),
        "bin" => choose(home().join(".local/bin"), "/usr/local/bin"),
        "temp" => std::env::temp_dir(),
        _ => return None,
    })
}

pub fn state_folder(scope: Scope) -> PathBuf {
    match scope {
        Scope::User => xdg("XDG_DATA_HOME", ".local/share").join("installwerk"),
        Scope::Machine => Path::new(DATA).join("installwerk"),
    }
}

/// Runs a program in a new terminal window. The window stays until people have confirmed `close`, so that nobody misses
/// the result. Returns whether that was possible.
pub fn open_terminal(program: &Path, args: &[OsString], close: &str) -> bool {
    // The first two know what people or their distribution prefer.
    const TERMINALS: [(&str, &[&str]); 7] = [
        ("xdg-terminal-exec", &[]),
        ("x-terminal-emulator", &["-e"]),
        ("gnome-terminal", &["--"]),
        ("konsole", &["-e"]),
        ("xfce4-terminal", &["-x"]),
        ("mate-terminal", &["-x"]),
        ("xterm", &["-u8", "-e"]),
    ];
    const SCRIPT: &str = "close=$1; shift; \"$@\"; printf '\\n%s / Enter ' \"$close\"; read -r _";
    TERMINALS.iter().any(|(terminal, options)| {
        let mut command = Command::new(terminal);
        command.args(*options).args(["sh", "-c", SCRIPT, "sh", close]).arg(program).args(args);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
        let Ok(mut child) = command.spawn() else { return false };
        // Some of them pass the order on to a window that is open already and end at once.
        for _ in 0..25 {
            if let Ok(Some(status)) = child.try_wait() {
                return status.success();
            }
            thread::sleep(Duration::from_millis(20));
        }
        true
    })
}

/// Opens a file or web address with the program the user has chosen for it.
pub fn open(target: &str) -> std::io::Result<()> {
    start_detached(Path::new("xdg-open"), &[target], Path::new("/"))
}

pub fn launch(program: &Path, folder: &Path) -> std::io::Result<()> {
    start_detached(program, &[], folder)
}

/// The architecture of the computer.
pub fn native_arch() -> installwerk_core::Arch {
    installwerk_core::Arch::compiled()
}

/// Services that run have nothing to wait for on these systems.
pub fn is_service_awake(name: &str, everyone: bool) -> bool {
    super::platform::is_service_running(name, everyone)
}

/// Integration according to the freedesktop specifications.
pub fn integrate(setting: &Setting, read: &mut dyn FnMut(&Data) -> Result<Vec<u8>>) -> Result<Vec<Action>> {
    let m = setting.manifest;
    let id = m.app.id.as_str();
    let user = !setting.everyone();
    let share = if user { xdg("XDG_DATA_HOME", ".local/share") } else { "/usr/local/share".into() };
    let mut actions = Vec::new();
    let file = |path: PathBuf, text: String| Action::File {
        path,
        bytes: text.into_bytes(),
        executable: false,
        private: false,
        keep: false,
    };

    if let Some(data) = &m.icon_file {
        let path = share.join(format!("icons/hicolor/256x256/apps/{id}.png"));
        actions.push(Action::File {
            path,
            bytes: read(data)?,
            executable: false,
            private: false,
            keep: false,
        });
    }

    let desktop = match (user, invoking_user()) {
        (true, _) => folder("desktop", Scope::User),
        (false, Some((_, _, home))) => Some(home.join("Desktop")).filter(|d| d.is_dir()),
        (false, None) => None,
    };
    let autostart = if user { xdg("XDG_CONFIG_HOME", ".config") } else { Path::new(CONFIG).join("xdg") }
        .join("autostart");
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let layout = Layout {
        manifest: m,
        share: text(&share),
        autostart: text(&autostart),
        desktop: desktop.as_deref().map(text),
        icon: m.icon_file.is_some(),
        uninstaller: Some(text(&setting.state.join(crate::engine::UNINSTALLER))),
        language: setting.language(),
        fill: &|template| setting.folders.fill(template),
        allows: &|when| setting.allows(when),
    };
    for TextFile { path, text, executable } in layout.files()? {
        let bytes = text.into_bytes();
        actions.push(Action::File { path: path.into(), bytes, executable, private: false, keep: false });
    }

    let profiles = profiles(".profile");
    let commands: Vec<_> = m.terminal.iter().filter(|t| setting.allows(&t.when)).collect();
    if !commands.is_empty() {
        let bin = folder("bin", setting.choices.scope).expect("known folder");
        for command in commands {
            let target = setting.folders.resolve(&command.target)?;
            actions.push(Action::Link { path: bin.join(&command.name), target });
        }
        if user {
            actions.extend(search_path(&bin, &profiles));
        }
    }
    let mut variables = String::new();
    for v in m.variables.iter().filter(|v| setting.allows(&v.when)) {
        let text = format!("export {}={}", v.name, shell_quote(&setting.folders.fill(&v.value)?));
        if user {
            actions
                .extend(profiles.iter().map(|file| Action::Line { file: file.clone(), text: text.clone() }));
        } else {
            variables.push_str(&format!("{text}\n"));
        }
    }
    if !variables.is_empty() {
        actions.push(file(Path::new(CONFIG).join(format!("profile.d/{id}.sh")), variables));
    }

    for s in m.services.iter().filter(|s| setting.allows(&s.when)) {
        let TextFile { path, text, executable } = describe_service(&layout, s, user)?;
        let bytes = text.into_bytes();
        actions.push(Action::File { path: path.into(), bytes, executable, private: false, keep: false });
        actions.push(Action::Service(Service {
            name: s.name.clone(),
            automatic: s.automatic,
            everyone: !user,
        }));
    }
    Ok(actions)
}

/// Tells the desktop about new or removed entries. Without these programs it notices a little later.
pub fn refresh(items: &[Item]) {
    let mut done = Vec::new();
    for path in items.iter().filter_map(Item::path) {
        let folder = |levels: usize| path.ancestors().nth(levels).map(Path::to_owned);
        let task = match path.extension().and_then(|e| e.to_str()) {
            Some("desktop") if path.parent().is_some_and(|p| p.ends_with("applications")) => {
                folder(1).map(|f| ("update-desktop-database", vec!["-q".into()], f))
            }
            Some("xml") if path.parent().is_some_and(|p| p.ends_with("mime/packages")) => {
                folder(2).map(|f| ("update-mime-database", vec![], f))
            }
            Some("png") if path.components().any(|c| c.as_os_str() == "hicolor") => {
                folder(3).map(|f| ("gtk-update-icon-cache", vec!["-q".into(), "-t".to_owned()], f))
            }
            // Some desktops start icons only after they have been marked as trusted.
            Some("desktop") if path.is_file() && !path.starts_with(CONFIG) => {
                let args = vec!["set".into(), path.display().to_string(), "metadata::trusted".into()];
                Some(("gio", args, PathBuf::from("true")))
            }
            _ => None,
        };
        let Some(task) = task.filter(|t| !done.contains(t)) else { continue };
        let (program, args, folder) = &task;
        if folder.is_dir() || *program == "gio" {
            let mut command = std::process::Command::new(program);
            command.args(args).arg(folder).stdin(std::process::Stdio::null());
            let _ = command.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
        }
        done.push(task);
    }
}

/// The programs above leave their results in our folders, which would then stay forever.
pub fn remove_caches(items: &[Item]) {
    for folder in items.iter().filter_map(Item::folder) {
        if !["applications", "mime", "hicolor"].iter().any(|name| folder.ends_with(name)) {
            continue;
        }
        // One folder for each kind of file; only those without contents can be deleted.
        for kind in ["application", "audio", "font", "image", "message", "model", "text", "video"] {
            let _ = std::fs::remove_dir(folder.join(kind));
        }
        let entries: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().collect();
        // As long as there is anything else, the results are still needed.
        let others = entries.iter().any(|e| {
            let name = e.file_name();
            name != "packages" && !CACHES.contains(&name.to_string_lossy().as_ref())
        });
        let packages = std::fs::read_dir(folder.join("packages")).is_ok_and(|mut d| d.next().is_some());
        if !others && !packages {
            for entry in entries.iter().filter(|e| e.path().is_file()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Files that the programs in [`refresh`] create.
const CACHES: [&str; 15] = [
    "mimeinfo.cache",
    "intent.cache",
    "icon-theme.cache",
    "aliases",
    "generic-icons",
    "globs",
    "globs2",
    "icons",
    "magic",
    "mime.cache",
    "subclasses",
    "treemagic",
    "types",
    "version",
    "XMLnamespaces",
];

/// The program inside of a loaded installer.
pub fn unpack_installer(file: &Path) -> Result<PathBuf> {
    set_executable(file, true)?;
    Ok(file.to_owned())
}

/// Only needed on macOS.
pub fn console_user() -> Option<u32> {
    None
}

/// Starts the engine with administrator rights. The desktop asks for the password.
pub fn run_as_admin(exe: &Path, address: &str, _: &str) -> Result<Elevated> {
    use std::process::{Command, Stdio};
    let mut command = Command::new("pkexec");
    command
        .arg(exe)
        .args(["--engine", address])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = command.spawn().map_err(|_| crate::engine::reason::Reason::NeedsAdmin)?;
    Ok(Elevated(child))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_of_the_desktop_are_removed_when_nothing_else_is_left() {
        let dir = tempfile::tempdir().unwrap();
        let applications = dir.path().join("applications");
        std::fs::create_dir(&applications).unwrap();
        for cache in ["mimeinfo.cache", "intent.cache"] {
            std::fs::write(applications.join(cache), "").unwrap();
        }
        remove_caches(&[Item::Folder(applications.clone())]);
        assert_eq!(std::fs::read_dir(&applications).unwrap().count(), 0);
    }
}
