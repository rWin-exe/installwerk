//! macOS.

pub use super::unix::*;
use crate::engine::action::{Action, Setting};
use anyhow::{Context, Result, ensure};
use installwerk_core::{
    freedesktop::shell_quote,
    manifest::{Data, Place, Requirements, Scope},
    record::Item,
    text::escape_xml,
    version,
};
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

/// Names of the needed and the installed system if the latter is too old.
pub fn too_old(requirements: &Requirements) -> Option<(String, String)> {
    let needed = requirements.macos.as_deref()?;
    let output = std::process::Command::new("/usr/bin/sw_vers").arg("-productVersion").output().ok()?;
    let found = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let too_old = version::compare(&found, needed) == std::cmp::Ordering::Less;
    (!found.is_empty() && too_old).then(|| (format!("macOS {needed}"), format!("macOS {found}")))
}

/// Memory of the computer in bytes.
pub fn memory() -> Option<u64> {
    let (mut bytes, mut size) = (0u64, size_of::<u64>());
    // SAFETY: the name ends with zero and the result has the announced size.
    let result = unsafe {
        let name = c"hw.memsize".as_ptr();
        libc::sysctlbyname(name, (&raw mut bytes).cast(), &mut size, std::ptr::null_mut(), 0)
    };
    (result == 0).then_some(bytes)
}

/// The architecture of the computer, even if this program runs in the translation for Intel programs.
pub fn native_arch() -> installwerk_core::Arch {
    use installwerk_core::Arch;
    let (mut translated, mut size) = (0i32, size_of::<i32>());
    // SAFETY: the name ends with zero and the result has the announced size.
    let ok = unsafe {
        libc::sysctlbyname(
            c"sysctl.proc_translated".as_ptr(),
            (&raw mut translated).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if ok == 0 && translated == 1 { Arch::Arm64 } else { Arch::compiled() }
}

/// Integration for macOS. File types and links are described inside of application bundles, so there is nothing to do
/// for them here.
pub fn integrate(setting: &Setting, _: &mut dyn FnMut(&Data) -> Result<Vec<u8>>) -> Result<Vec<Action>> {
    let m = setting.manifest;
    let id = m.app.id.as_str();
    let everyone = setting.everyone();
    let library = if everyone { PathBuf::from("/Library") } else { home().join("Library") };
    let mut actions = Vec::new();
    let file = |path: PathBuf, text: String| Action::File {
        path,
        bytes: text.into_bytes(),
        executable: false,
        private: false,
        keep: false,
    };

    let desktop = if everyone { invoking_user().map(|(_, _, home)| home) } else { Some(home()) };
    for (i, s) in m.shortcuts.iter().filter(|s| setting.allows(&s.when)).enumerate() {
        let target = setting.folders.resolve(&s.target)?;
        let bundle = target.extension().is_some_and(|e| e == "app");
        match (s.place, &desktop) {
            (Place::Desktop, Some(home)) => {
                let name = s.name.get(setting.language()).replace(['/', ':'], "-");
                let name = if bundle { format!("{name}.app") } else { name };
                actions.push(Action::Link { path: home.join("Desktop").join(name), target });
            }
            (Place::Autostart, _) => {
                let label = format!("{id}.autostart.{i}");
                let target = target.to_string_lossy().into_owned();
                let mut command = if bundle { vec!["/usr/bin/open".into(), target] } else { vec![target] };
                if bundle && !s.args.is_empty() {
                    command.push("--args".into());
                }
                for arg in &s.args {
                    command.push(setting.folders.fill(arg)?);
                }
                let path = library.join(format!("LaunchAgents/{label}.plist"));
                actions.push(file(path, agent(&label, &command, true, false)));
            }
            _ => {}
        }
    }

    let profiles = profiles(".zprofile");
    let commands: Vec<_> = m.terminal.iter().filter(|t| setting.allows(&t.when)).collect();
    if !commands.is_empty() {
        let bin = folder("bin", setting.choices.scope).expect("known folder");
        for command in commands {
            let target = setting.folders.resolve(&command.target)?;
            actions.push(Action::Link { path: bin.join(&command.name), target });
        }
        if !everyone {
            actions.extend(search_path(&bin, &profiles));
        }
    }
    let shared = [PathBuf::from("/etc/zprofile")];
    for v in m.variables.iter().filter(|v| setting.allows(&v.when)) {
        let text = format!("export {}={}", v.name, shell_quote(&setting.folders.fill(&v.value)?));
        let files = if everyone { &shared[..] } else { &profiles };
        actions.extend(files.iter().map(|file| Action::Line { file: file.clone(), text: text.clone() }));
    }
    for s in m.services.iter().filter(|s| setting.allows(&s.when)) {
        let mut command = vec![setting.folders.resolve(&s.target)?.to_string_lossy().into_owned()];
        for arg in &s.args {
            command.push(setting.folders.fill(arg)?);
        }
        actions.push(file(service_file(&s.name, everyone), agent(&s.name, &command, s.automatic, true)));
        actions.push(Action::Service(Service { name: s.name.clone(), automatic: s.automatic, everyone }));
    }
    Ok(actions)
}

/// The program inside of a loaded installer, which is an application in an archive.
pub fn unpack_installer(file: &Path) -> Result<PathBuf> {
    let folder = file.with_file_name("unpacked");
    let status =
        std::process::Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(file).arg(&folder).status();
    ensure!(status.context("cannot unpack the installer")?.success(), "cannot unpack the installer");
    let bundles = std::fs::read_dir(&folder)?.flatten().map(|e| e.path());
    let bundle = bundles.into_iter().find(|p| p.extension().is_some_and(|e| e == "app"));
    Ok(bundle.context("there is no application in the archive")?.join("Contents/MacOS/installer"))
}

/// The description that macOS wants for programs it starts by itself.
fn agent(label: &str, command: &[String], automatic: bool, keep_alive: bool) -> String {
    let parts: String = command.iter().map(|c| format!("\t\t<string>{}</string>\n", escape_xml(c))).collect();
    let restart = if keep_alive {
        "\t<key>KeepAlive</key>\n\t<dict>\n\t\t<key>SuccessfulExit</key>\n\t\t<false/>\n\t</dict>\n"
    } else {
        ""
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\t<key>Label</key>\n\t<string>{}</string>\n\
         \t<key>ProgramArguments</key>\n\t<array>\n{parts}\t</array>\n\t<key>RunAtLoad</key>\n\t<{automatic}/>\n\
         {restart}</dict>\n</plist>\n",
        escape_xml(label)
    )
}

/// A background service managed by launchd. Its description is an ordinary file.
#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    pub name: String,
    pub automatic: bool,
    pub everyone: bool,
}

fn service_file(name: &str, everyone: bool) -> PathBuf {
    let folder =
        if everyone { PathBuf::from("/Library/LaunchDaemons") } else { home().join("Library/LaunchAgents") };
    folder.join(format!("{name}.plist"))
}

fn domain(everyone: bool) -> String {
    // SAFETY: has no preconditions.
    if everyone { "system".into() } else { format!("gui/{}", unsafe { libc::getuid() }) }
}

fn launchctl(args: &[&str]) -> Result<bool> {
    succeeds("/bin/launchctl", args)
}

impl Service {
    /// The description file is replaced through the journal, so there is nothing else to remember.
    pub fn current(&self) -> Result<Option<String>> {
        Ok(None)
    }

    pub fn install(&self) -> Result<()> {
        // An older version of the description may still be loaded.
        let _ = stop_service(&self.name, self.everyone);
        start_service(&self.name, self.everyone)
    }
}

pub fn restore_service(name: &str, everyone: bool, _: &str) -> Result<()> {
    start_service(name, everyone)
}

/// Whether launchd knows the service. It may still wait until somebody needs it.
pub fn is_service_running(name: &str, everyone: bool) -> bool {
    launchctl(&["print", &format!("{}/{name}", domain(everyone))]).unwrap_or(false)
}

/// Whether the program of the service runs.
pub fn is_service_awake(name: &str, everyone: bool) -> bool {
    let place = format!("{}/{name}", domain(everyone));
    let output = std::process::Command::new("/bin/launchctl").args(["print", &place]).output();
    output.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("state = running"))
}

pub fn start_service(name: &str, everyone: bool) -> Result<()> {
    if is_service_running(name, everyone) {
        let started = launchctl(&["kickstart", &format!("{}/{name}", domain(everyone))])?;
        ensure!(started, "the service does not start");
        return Ok(());
    }
    let file = service_file(name, everyone);
    ensure!(
        launchctl(&["bootstrap", &domain(everyone), &file.to_string_lossy()])?,
        "launchd refused the service"
    );
    Ok(())
}

pub fn stop_service(name: &str, everyone: bool) -> Result<()> {
    launchctl(&["bootout", &format!("{}/{name}", domain(everyone))])?;
    // Ending takes a moment, and starting again fails until then.
    for _ in 0..50 {
        if !is_service_running(name, everyone) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Ok(())
}

pub fn remove_service(name: &str, everyone: bool) -> Result<()> {
    stop_service(name, everyone)
}

/// Makes the file types and links of new application bundles known at once.
pub fn refresh(items: &[Item]) {
    let register = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
    for path in items.iter().filter_map(Item::path) {
        if path.extension().is_some_and(|e| e == "app") && path.is_dir() {
            let _ = std::process::Command::new(register).arg("-f").arg(path).output();
        }
    }
}

/// Only needed on Linux.
pub fn remove_caches(_: &[Item]) {}

/// The person in front of the screen.
pub fn console_user() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/dev/console").ok().map(|m| m.uid())
}

/// All running programs whose file can be seen.
pub fn processes() -> Vec<(u32, PathBuf)> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let mut ids = vec![0i32; 8192];
    // SAFETY: the buffer has the announced size.
    let count = unsafe { libc::proc_listallpids(ids.as_mut_ptr().cast(), size_of_val(&ids[..]) as i32) };
    ids.truncate(count.max(0) as usize);
    ids.into_iter()
        .filter(|id| *id > 0)
        .filter_map(|id| {
            let mut buffer = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
            // SAFETY: the buffer has the announced size.
            let len = unsafe { libc::proc_pidpath(id, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
            (len > 0).then(|| (id as u32, PathBuf::from(OsStr::from_bytes(&buffer[..len as usize]))))
        })
        .collect()
}

/// Programs that run in the background: `own` services and, for administrators, all of the computer. The list of an
/// ordinary user also contains programs with windows.
pub fn service_processes(own: &[&str]) -> Vec<u32> {
    let Ok(output) = std::process::Command::new("/bin/launchctl").arg("list").output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            // Process, last result and name; services that do not run have a dash instead of the process.
            let mut parts = line.split('\t');
            let id = parts.next()?.parse().ok()?;
            (is_admin() || own.contains(&parts.nth(1)?)).then_some(id)
        })
        .collect()
}

/// There is no common way to ask for that here.
pub fn wants_restart(_: std::time::SystemTime) -> bool {
    false
}

/// Starts the engine with administrator rights. The system asks for the password.
pub fn run_as_admin(exe: &Path, address: &str, prompt: &str) -> Result<Elevated> {
    use std::process::{Command, Stdio};
    let quoted = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let script = format!(
        "do shell script (quoted form of {}) & \" --engine \" & (quoted form of {}) with prompt {} with administrator privileges",
        quoted(&exe.to_string_lossy()),
        quoted(address),
        quoted(prompt)
    );
    let mut command = Command::new("/usr/bin/osascript");
    command.args(["-e", &script]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    Ok(Elevated(command.spawn().context("cannot ask for administrator rights")?))
}
