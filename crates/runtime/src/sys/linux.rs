//! Linux and other systems that follow the freedesktop conventions.

pub use super::unix::*;
use crate::engine::action::{Action, Setting};
use anyhow::{Context, Result, ensure};
use installwerk_core::{
    Text,
    lang::{self, Msg},
    manifest::{Data, FileType, Place, Scope},
    record::Item,
};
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

/// Integration according to the freedesktop specifications.
pub fn integrate(setting: &Setting, read: &mut dyn FnMut(&Data) -> Result<Vec<u8>>) -> Result<Vec<Action>> {
    let m = setting.manifest;
    let id = m.app.id.as_str();
    let user = !setting.everyone();
    let share = if user { xdg("XDG_DATA_HOME", ".local/share") } else { "/usr/local/share".into() };
    let mut actions = Vec::new();
    let file =
        |path: PathBuf, text: String| Action::File { path, bytes: text.into_bytes(), executable: false };

    let mut icon = String::new();
    if let Some(data) = &m.icon_file {
        let path = share.join(format!("icons/hicolor/256x256/apps/{id}.png"));
        actions.push(Action::File { path, bytes: read(data)?, executable: false });
        icon = id.to_owned();
    }

    let types: Vec<_> = m.file_types.iter().filter(|t| setting.allows(&t.when)).collect();
    let schemes: Vec<_> = m.url_schemes.iter().filter(|s| setting.allows(&s.when)).collect();
    if !types.is_empty() {
        actions.push(file(share.join(format!("mime/packages/{id}.xml")), mime_file(&types)));
    }

    // One menu entry for each program; file types and links belong to the entry of their program.
    let shortcuts: Vec<_> = m.shortcuts.iter().filter(|s| setting.allows(&s.when)).collect();
    let mut targets: Vec<&str> = Vec::new();
    let menu = shortcuts.iter().filter(|s| s.place == Place::Menu).map(|s| s.target.as_str());
    let handlers = types.iter().map(|t| t.target.as_str()).chain(schemes.iter().map(|s| s.target.as_str()));
    for target in menu.clone().chain(handlers) {
        if !targets.contains(&target) {
            targets.push(target);
        }
    }
    let entry =
        |name: &Text, target: &str, args: &[String], mimes: &[String], hidden: bool| -> Result<String> {
            let entry = DesktopEntry {
                name,
                comment: &m.app.description,
                program: setting.folders.resolve(target)?,
                args: args.iter().map(|a| setting.folders.fill(a)).collect::<Result<_>>()?,
                folder: &setting.choices.folder,
                icon: &icon,
                mimes,
                hidden,
                uninstaller: setting.state.join(crate::engine::UNINSTALLER),
                uninstall: lang::everywhere(Msg::Remove, &m.languages),
            };
            Ok(entry.to_text())
        };
    let app_name = Text::from(m.app.name.as_str());
    for (i, target) in targets.iter().enumerate() {
        let mimes: Vec<String> = types
            .iter()
            .filter(|t| t.target == *target)
            .map(|t| t.mime.clone())
            .chain(
                schemes
                    .iter()
                    .filter(|s| s.target == *target)
                    .map(|s| format!("x-scheme-handler/{}", s.scheme)),
            )
            .collect();
        let shortcut = shortcuts.iter().find(|s| s.place == Place::Menu && s.target == *target);
        let (name, args) = shortcut.map_or((&app_name, &[][..]), |s| (&s.name, &s.args[..]));
        let suffix = if i == 0 { String::new() } else { format!("-{}", i + 1) };
        let text = entry(name, target, args, &mimes, shortcut.is_none())?;
        actions.push(file(share.join(format!("applications/{id}{suffix}.desktop")), text));
    }
    let desktop = match (user, invoking_user()) {
        (true, _) => folder("desktop", Scope::User),
        (false, Some((_, _, home))) => Some(home.join("Desktop")),
        (false, None) => None,
    };
    let autostart =
        if user { xdg("XDG_CONFIG_HOME", ".config").join("autostart") } else { "/etc/xdg/autostart".into() };
    for (i, s) in shortcuts.iter().enumerate() {
        let text = entry(&s.name, &s.target, &s.args, &[], false)?;
        let name = s.name.get(setting.language()).replace('/', "-");
        match (s.place, &desktop) {
            (Place::Desktop, Some(desktop)) if desktop.is_dir() || user => {
                let path = desktop.join(format!("{name}.desktop"));
                actions.push(Action::File { path, bytes: text.into_bytes(), executable: true });
            }
            (Place::Autostart, _) => actions.push(file(autostart.join(format!("{id}-{i}.desktop")), text)),
            _ => {}
        }
    }

    let profile = home().join(".profile");
    let commands: Vec<_> = m.terminal.iter().filter(|t| setting.allows(&t.when)).collect();
    if !commands.is_empty() {
        let bin = folder("bin", setting.choices.scope).expect("known folder");
        for command in commands {
            let target = setting.folders.resolve(&command.target)?;
            actions.push(Action::Link { path: bin.join(&command.name), target });
        }
        let known = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|p| p == bin));
        if user && !known {
            let text = "export PATH=\"$HOME/.local/bin:$PATH\"".to_owned();
            actions.push(Action::Line { file: profile.clone(), text });
        }
    }
    let mut variables = String::new();
    for v in m.variables.iter().filter(|v| setting.allows(&v.when)) {
        let text = format!("export {}={}", v.name, shell_quote(&setting.folders.fill(&v.value)?));
        if user {
            actions.push(Action::Line { file: profile.clone(), text });
        } else {
            variables.push_str(&format!("{text}\n"));
        }
    }
    if !variables.is_empty() {
        actions.push(file(format!("/etc/profile.d/{id}.sh").into(), variables));
    }

    for s in m.services.iter().filter(|s| setting.allows(&s.when)) {
        let units = if user {
            xdg("XDG_CONFIG_HOME", ".config").join("systemd/user")
        } else {
            "/etc/systemd/system".into()
        };
        let program = setting.folders.resolve(&s.target)?;
        let args = s.args.iter().map(|a| setting.folders.fill(a)).collect::<Result<Vec<_>>>()?;
        let command: String = std::iter::once(program.to_string_lossy().into_owned())
            .chain(args)
            .map(|a| format!("\"{}\" ", a.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%")))
            .collect();
        let text = format!(
            "[Unit]\nDescription={}\n\n[Service]\nExecStart={}\nRestart=on-failure\n\n[Install]\nWantedBy={}\n",
            s.label,
            command.trim_end(),
            if user { "default.target" } else { "multi-user.target" }
        );
        actions.push(file(units.join(format!("{}.service", s.name)), text));
        actions.push(Action::Service(Service {
            name: s.name.clone(),
            automatic: s.automatic,
            everyone: !user,
        }));
    }
    Ok(actions)
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn mime_file(types: &[&FileType]) -> String {
    let safe =
        |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n",
    );
    for t in types {
        out.push_str(&format!("  <mime-type type=\"{}\">\n", safe(&t.mime)));
        out.push_str(&format!("    <comment>{}</comment>\n", safe(t.name.get("en"))));
        if let Text::PerLanguage(names) = &t.name {
            for (code, name) in names.iter().filter(|(c, _)| *c != "en") {
                out.push_str(&format!("    <comment xml:lang=\"{code}\">{}</comment>\n", safe(name)));
            }
        }
        out.push_str(&format!("    <glob pattern=\"*.{}\"/>\n  </mime-type>\n", safe(&t.extension)));
    }
    out + "</mime-info>\n"
}

struct DesktopEntry<'a> {
    name: &'a Text,
    comment: &'a Text,
    program: PathBuf,
    args: Vec<String>,
    folder: &'a Path,
    icon: &'a str,
    mimes: &'a [String],
    hidden: bool,
    uninstaller: PathBuf,
    uninstall: Text,
}

impl DesktopEntry<'_> {
    fn to_text(&self) -> String {
        let mut out = String::from("[Desktop Entry]\nType=Application\nVersion=1.5\n");
        let mut line = |key: &str, value: &str| out.push_str(&format!("{key}={}\n", escape(value)));
        localized(&mut line, "Name", self.name);
        localized(&mut line, "Comment", self.comment);
        let mut command = quote(&self.program.to_string_lossy());
        for arg in &self.args {
            command.push(' ');
            command.push_str(&quote(arg));
        }
        // The desktop puts files and links here.
        if !self.mimes.is_empty() {
            command.push_str(" %U");
        }
        line("Exec", &command);
        line("Path", &self.folder.to_string_lossy());
        if !self.icon.is_empty() {
            line("Icon", self.icon);
        }
        line("Terminal", "false");
        if self.hidden {
            line("NoDisplay", "true");
        } else {
            line("Categories", "Utility;");
        }
        if !self.mimes.is_empty() {
            line("MimeType", &format!("{};", self.mimes.join(";")));
        }
        if !self.hidden {
            line("Actions", "uninstall;");
            out.push_str("\n[Desktop Action uninstall]\n");
            let mut line = |key: &str, value: &str| out.push_str(&format!("{key}={}\n", escape(value)));
            localized(&mut line, "Name", &self.uninstall);
            line("Exec", &quote(&self.uninstaller.to_string_lossy()));
        }
        out
    }
}

fn localized(line: &mut dyn FnMut(&str, &str), key: &str, text: &Text) {
    if text.is_empty() {
        return;
    }
    line(key, text.get("en"));
    if let Text::PerLanguage(all) = text {
        for (code, value) in all.iter().filter(|(c, _)| *c != "en") {
            line(&format!("{key}[{}]", code.replace('-', "_")), value);
        }
    }
}

/// Quotes one part of a command line as the specification demands.
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '`' | '$' | '\\' => out.extend(['\\', c]),
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out + "\""
}

/// Values must not contain line breaks, and backslashes are doubled.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n").replace(['\r', '\t'], " ")
}

/// A background service managed by systemd. Its description is an ordinary file.
#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    pub name: String,
    pub automatic: bool,
    pub everyone: bool,
}

fn systemctl(everyone: bool, args: &[&str]) -> Result<bool> {
    let mut command = std::process::Command::new("systemctl");
    if !everyone {
        command.arg("--user");
    }
    let output = command.args(args).output().context("systemd is needed for background services")?;
    Ok(output.status.success())
}

/// In containers systemd is often installed but not running. Services are prepared then, but not started.
fn systemd_runs() -> bool {
    Path::new("/run/systemd/system").is_dir()
}

impl Service {
    /// The description file is replaced through the journal, so there is nothing else to remember.
    pub fn current(&self) -> Result<Option<String>> {
        Ok(None)
    }

    pub fn install(&self) -> Result<()> {
        let unit = format!("{}.service", self.name);
        if systemd_runs() {
            systemctl(self.everyone, &["daemon-reload"])?;
        }
        if self.automatic {
            ensure!(systemctl(self.everyone, &["enable", &unit])?, "systemd refused the service");
            if systemd_runs() {
                ensure!(systemctl(self.everyone, &["restart", &unit])?, "the service does not start");
            }
        }
        Ok(())
    }
}

pub fn restore_service(name: &str, everyone: bool, _: &str) -> Result<()> {
    start_service(name, everyone)
}

pub fn is_service_running(name: &str, everyone: bool) -> bool {
    systemd_runs()
        && systemctl(everyone, &["is-active", "--quiet", &format!("{name}.service")]).unwrap_or(false)
}

pub fn start_service(name: &str, everyone: bool) -> Result<()> {
    if systemd_runs() {
        systemctl(everyone, &["daemon-reload"])?;
        ensure!(systemctl(everyone, &["start", &format!("{name}.service")])?, "the service does not start");
    }
    Ok(())
}

pub fn stop_service(name: &str, everyone: bool) -> Result<()> {
    if systemd_runs() {
        ensure!(systemctl(everyone, &["stop", &format!("{name}.service")])?, "the service does not stop");
    }
    Ok(())
}

pub fn remove_service(name: &str, everyone: bool) -> Result<()> {
    let unit = format!("{name}.service");
    if systemd_runs() {
        systemctl(everyone, &["stop", &unit])?;
    }
    systemctl(everyone, &["disable", &unit])?;
    Ok(())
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
            Some("desktop") if path.is_file() && !path.starts_with("/etc") => {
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
    for folder in items.iter().filter_map(|i| if let Item::Folder(p) = i { Some(p) } else { None }) {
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
const CACHES: [&str; 14] = [
    "mimeinfo.cache",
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

/// Only needed on macOS.
pub fn console_user() -> Option<u32> {
    None
}

/// All running programs whose file can be seen.
pub fn processes() -> Vec<(u32, PathBuf)> {
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_str()?.parse().ok()?;
            let path = std::fs::read_link(e.path().join("exe")).ok()?;
            // The system adds this when the file has been replaced meanwhile.
            let text = path.to_string_lossy();
            Some((id, text.strip_suffix(" (deleted)").map_or(path.clone(), PathBuf::from)))
        })
        .collect()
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
    fn command_lines_are_quoted_twice() {
        assert_eq!(escape(&quote("/opt/My \"App\"/100%")), r#""/opt/My \\"App\\"/100%%""#);
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
    }
}
