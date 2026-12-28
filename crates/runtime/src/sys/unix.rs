//! What macOS, Linux and FreeBSD have in common.

use crate::{elevate, engine::action::Action};
use anyhow::{Context, Result, ensure};
use installwerk_core::{
    record::Item,
    update::{is_local, is_protected},
};
use std::{
    ffi::{CStr, CString, OsStr},
    fs::{File, Metadata},
    io::{self, Read, Seek, SeekFrom, Write},
    ops::Range,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
};

pub fn home() -> PathBuf {
    match std::env::var_os("HOME").filter(|h| Path::new(h).is_absolute()) {
        Some(home) => home.into(),
        None => home_from_accounts().unwrap_or_else(|| "/".into()),
    }
}

fn home_from_accounts() -> Option<PathBuf> {
    // SAFETY: the returned record is read immediately, before anything else can replace it.
    unsafe {
        let user = libc::getpwuid(libc::getuid());
        if user.is_null() || (*user).pw_dir.is_null() {
            return None;
        }
        Some(OsStr::from_bytes(CStr::from_ptr((*user).pw_dir).to_bytes()).into())
    }
}

/// Whether this process has administrator rights.
pub fn is_admin() -> bool {
    // SAFETY: has no preconditions.
    unsafe { libc::geteuid() == 0 }
}

/// Free space for the current user in bytes. The folder must exist.
pub fn free_space(folder: &Path) -> Option<u64> {
    let path = CString::new(folder.as_os_str().as_bytes()).ok()?;
    // SAFETY: the structure is plain data and only used after the call succeeded.
    unsafe {
        let mut info: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut info) == 0)
            .then(|| (info.f_bavail as u64).saturating_mul(info.f_frsize as u64))
    }
}

/// Whatever root creates can only be changed by root.
pub fn create_folder(path: &Path, _: bool) -> io::Result<()> {
    std::fs::create_dir(path)
}

/// Writes a file; a `private` one can only be read by its owner, from the first moment on.
pub fn write_file(path: &Path, bytes: &[u8], private: bool) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mode = if private { 0o600 } else { 0o666 };
    let mut file =
        std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(mode).open(path)?;
    file.write_all(bytes)
}

pub fn set_executable(path: &Path, executable: bool) -> io::Result<()> {
    std::fs::set_permissions(path, PermissionsExt::from_mode(if executable { 0o755 } else { 0o644 }))
}

pub fn create_link(target: &str, path: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, path)
}

/// Makes sure that everything written so far survives a power failure.
pub fn flush() {
    // SAFETY: has no preconditions.
    unsafe { libc::sync() }
}

/// Files in use can be replaced and deleted on these systems.
pub fn is_in_use(_: &io::Error) -> bool {
    false
}

/// Whether it is worth trying again in a moment. A program that is just being started has copies of all open files
/// until then, and a new file cannot be started as long as anybody could still write into it.
pub fn may_pass(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::ExecutableFileBusy
}

/// There is nothing to wait for on these systems.
pub fn delete_later(_: &Path) -> bool {
    false
}

/// Nothing to protect against here; see the Windows version.
pub fn prepare_process() {}

/// Programs always have access to their terminal on these systems.
pub fn attach_console() {}

/// Never needed: running programs can be deleted on these systems.
pub fn discard_program(path: &Path) -> io::Result<()> {
    std::fs::remove_file(path)
}

pub fn clean_discarded(_: &Path) {}

/// Whether an open file is still the one at this place, and not a deleted or replaced one.
pub fn is_at(file: &File, path: &Path) -> bool {
    let place = |about: io::Result<Metadata>| about.ok().map(|m| (m.dev(), m.ino()));
    place(file.metadata()).is_some_and(|open| place(path.metadata()) == Some(open))
}

/// What a name on the disk stands for. Two names with the same result lead to the same file, folder or link.
pub fn identity(path: &Path) -> Option<(u64, u64)> {
    path.symlink_metadata().ok().map(|m| (m.dev(), m.ino()))
}

/// Whether a file can be started.
pub fn is_executable(about: &Metadata) -> bool {
    about.permissions().mode() & 0o100 != 0
}

/// Whether this process may create something in a folder.
pub fn is_writable(folder: &Path) -> bool {
    let Ok(path) = CString::new(folder.as_os_str().as_bytes()) else { return false };
    // SAFETY: the text ends with zero.
    unsafe { libc::access(path.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

/// Starts a program that keeps running after the installer has ended.
pub fn start_detached(program: &Path, args: &[&str], folder: &Path) -> io::Result<()> {
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    if folder.is_dir() {
        command.current_dir(folder);
    }
    command.spawn().map(|_| ())
}

/// Commands of the installation have no window here anyway.
pub fn hide_window(_: &mut std::process::Command) {}

/// Contents of a registry value. There is no registry on these systems.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RawValue;

pub fn write_raw_value(_: &str, _: &str, _: &RawValue) -> Result<()> {
    Ok(())
}

/// Marks lines in files of others, so that everybody can see where they come from.
const MARK: &str = "  # added by an installer";

/// Where the line of an installer is in a text file. Values can contain line breaks, so it may be several lines. Nobody
/// knows what else is in the file, so it does not have to be valid text.
fn find_line(contents: &[u8], text: &str) -> Option<Range<usize>> {
    let line = format!("{text}{MARK}");
    let after_breaks = contents.iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(i, _)| i + 1);
    std::iter::once(0)
        .chain(after_breaks)
        .map(|start| start..start + line.len())
        .find(|r| {
            contents.get(r.clone()) == Some(line.as_bytes())
                && [None, Some(&b'\n')].contains(&contents.get(r.end))
        })
        .map(|r| r.start..contents.len().min(r.end + 1))
}

/// Whether an installer has added a line, no matter which one.
pub fn has_marked_line(file: &Path, text: &str) -> bool {
    std::fs::read(file).is_ok_and(|contents| find_line(&contents, text).is_some())
}

/// Whether a line is there, no matter who has written it.
pub fn has_line(file: &Path, text: &str) -> bool {
    std::fs::read(file).is_ok_and(|contents| {
        contents.split(|b| *b == b'\n').any(|line| line.trim_ascii() == text.as_bytes())
            || find_line(&contents, text).is_some()
    })
}

/// Adds a line at the end of a text file. The rest of the file is never written again, because it belongs to others and
/// could not be restored if the disk were full.
pub fn add_line(file: &Path, text: &str) -> io::Result<()> {
    let mut out = File::options().read(true).append(true).create(true).open(file)?;
    let len = out.metadata()?.len();
    let mut last = *b"\n";
    if len > 0 {
        out.seek(SeekFrom::Start(len - 1))?;
        out.read_exact(&mut last)?;
    }
    let line = format!("{}{text}{MARK}\n", if last == *b"\n" { "" } else { "\n" });
    let result = out.write_all(line.as_bytes());
    if result.is_err() {
        // Half a line would be worse than none.
        let _ = out.set_len(len);
    }
    result
}

/// Removes our line again. A file that contained nothing else disappears.
pub fn remove_line(file: &Path, text: &str) -> io::Result<()> {
    let mut contents = match std::fs::read(file) {
        Ok(contents) => contents,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let Some(first) = find_line(&contents, text) else { return Ok(()) };
    // Some earlier versions have added lines with line breaks again and again.
    while let Some(line) = find_line(&contents, text) {
        contents.drain(line);
    }
    if contents.is_empty() && !file.is_symlink() {
        return std::fs::remove_file(file);
    }
    // Whatever comes behind moves up. The file only gets shorter, so it does not matter whether the disk is full.
    let mut out = File::options().write(true).open(file)?;
    out.seek(SeekFrom::Start(first.start as u64))?;
    out.write_all(&contents[first.start..])?;
    out.set_len(contents.len() as u64)
}

/// Files that shells read when somebody logs in: `main`, which is created if necessary, and all others that exist. Bash
/// ignores `.profile` as soon as it has a file of its own, and zsh never reads it.
pub fn profiles(main: &str) -> Vec<PathBuf> {
    let zsh = std::env::var_os("SHELL").is_some_and(|shell| Path::new(&shell).ends_with("zsh"));
    let home = home();
    [".profile", ".bash_profile", ".bash_login", ".zprofile"]
        .into_iter()
        .filter(|name| *name == main || (*name == ".zprofile" && zsh) || home.join(name).exists())
        .map(|name| home.join(name))
        .collect()
}

/// Makes commands in the folder of a person known to the shells. That is not necessary if they know it already, unless
/// they only do because of us.
pub fn search_path(bin: &Path, profiles: &[PathBuf]) -> Vec<Action> {
    let known = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|p| p == bin));
    let text = "export PATH=\"$HOME/.local/bin:$PATH\"";
    let needed = profiles.iter().filter(|file| !known || has_line(file, text));
    needed.map(|file| Action::Line { file: file.clone(), text: text.to_owned() }).collect()
}

/// Runs a program of the system and returns whether it was successful. Nothing it says is of interest, and nobody waits
/// for programs that it leaves running.
pub fn succeeds(program: &str, args: &[&str]) -> Result<bool> {
    use std::process::{Command, Stdio};
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    Ok(command.status().with_context(|| format!("cannot start {program}"))?.success())
}

/// Removes items that are not simply files.
pub fn remove_item(item: &Item) -> Result<()> {
    match item {
        Item::Line { file, text } => {
            remove_line(file, text).with_context(|| format!("cannot change {}", file.display()))
        }
        Item::Service { name, everyone } => super::remove_service(name, *everyone),
        // Everything else exists only on Windows.
        _ => Ok(()),
    }
}

/// The person who started an installation with administrator rights: number, group and personal folder.
pub fn invoking_user() -> Option<(u32, u32, PathBuf)> {
    let id = ["PKEXEC_UID", "SUDO_UID"].iter().find_map(|v| std::env::var(v).ok()?.parse::<u32>().ok());
    // `doas` only tells the name.
    let name = std::env::var("DOAS_USER").ok().and_then(|name| CString::new(name).ok());
    // SAFETY: the name ends with a zero, and the returned record is read immediately, before anything else can
    // replace it.
    unsafe {
        let user = match (id.or_else(super::console_user), name) {
            (Some(id), _) => libc::getpwuid(id),
            (None, Some(name)) => libc::getpwnam(name.as_ptr()),
            (None, None) => return None,
        };
        if user.is_null() || (*user).pw_uid == 0 || (*user).pw_dir.is_null() {
            return None;
        }
        let home = OsStr::from_bytes(CStr::from_ptr((*user).pw_dir).to_bytes()).into();
        Some(((*user).pw_uid, (*user).pw_gid, home))
    }
}

/// Asks a program to end and ends it after a while if it does not react.
pub fn end_process(id: u32, force: bool) {
    // SAFETY: has no preconditions; a wrong number only leads to an error.
    unsafe { libc::kill(id as i32, if force { libc::SIGKILL } else { libc::SIGTERM }) };
}

/// Waits for the engine that was started with administrator rights.
pub struct Listener {
    socket: UnixListener,
    folder: PathBuf,
}

impl Listener {
    pub fn new() -> io::Result<Self> {
        // Only this user may enter the folder, so nobody else can connect.
        let folder = (0..100)
            .map(|i| std::env::temp_dir().join(format!("installwerk-{}-{i}", std::process::id())))
            .find(|f| std::fs::DirBuilder::new().mode(0o700).create(f).is_ok())
            .ok_or(io::ErrorKind::AlreadyExists)?;
        let socket = UnixListener::bind(folder.join("engine"))?;
        Ok(Listener { socket, folder })
    }

    pub fn address(&self) -> String {
        self.folder.join("engine").to_string_lossy().into_owned()
    }

    pub fn accept(self) -> io::Result<(elevate::Reader, elevate::Writer)> {
        let stream = self.socket.accept()?.0;
        Ok((Box::new(stream.try_clone()?), Box::new(stream)))
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

pub fn connect(address: &str) -> io::Result<(elevate::Reader, elevate::Writer)> {
    let stream = UnixStream::connect(address)?;
    Ok((Box::new(stream.try_clone()?), Box::new(stream)))
}

/// The program that asks for the password; it ends when the engine ends.
pub struct Elevated(pub(super) std::process::Child);

impl Elevated {
    pub fn has_ended(&mut self) -> bool {
        !matches!(self.0.try_wait(), Ok(None))
    }
}

/// Files that an installation with administrator rights leaves in the folder of a person belong to them.
pub fn give_to_user(path: &Path) {
    if !is_admin() {
        return;
    }
    if let Some((user, group, home)) = invoking_user()
        && path.starts_with(&home)
    {
        let _ = std::os::unix::fs::lchown(path, Some(user), Some(group));
    }
}

/// Loads a file over an encrypted connection. The usual programs of the system do that, which saves every
/// installer an encryption library of its own. `step` receives finished and total bytes; zero means unknown.
pub fn fetch(url: &str, target: &Path, step: &mut dyn FnMut(u64, u64) -> Result<()>) -> Result<()> {
    use std::process::{Command, Stdio};
    ensure!(is_protected(url), "only encrypted connections are allowed");
    let allowed = if is_local(url) { "=http" } else { "=https" };
    let quiet = |mut command: Command| {
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()
    };
    let mut curl = Command::new("curl");
    curl.args([
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--retry",
        "2",
        "--connect-timeout",
        "20",
        // A connection that has fallen silent is given up after a minute.
        "--speed-limit",
        "1",
        "--speed-time",
        "60",
    ]);
    curl.args(["--proto", allowed, "--proto-redir", allowed, "--output"]).arg(target).arg(url);
    let mut wget = Command::new("wget");
    wget.args(["--quiet", "--https-only", "--tries=2", "--timeout=20", "-O"]).arg(target).arg(url);
    // A part of FreeBSD, where the other two are extras.
    let mut fetch = Command::new("/usr/bin/fetch");
    fetch.args(["-q", "-T", "20", "-o"]).arg(target).arg(url);
    let mut child = quiet(curl).or_else(|_| quiet(wget)).or_else(|_| quiet(fetch));
    let child = child.as_mut().map_err(|_| anyhow::anyhow!("neither curl nor wget is installed"))?;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if let Err(e) = step(target.metadata().map_or(0, |m| m.len()), 0) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let mut message = String::new();
    if let Some(mut errors) = child.stderr.take() {
        let _ = errors.read_to_string(&mut message);
    }
    ensure!(status.success(), "cannot load {url}: {}", message.trim());
    Ok(())
}

/// Signatures of single files are only known on Windows.
pub fn signed_by(_: &Path) -> Option<String> {
    None
}

pub fn registry_text(_: &str, _: &str) -> Option<String> {
    None
}

/// The folder in which temporary files are created.
pub fn private_base() -> PathBuf {
    std::env::temp_dir()
}

/// Creates a file that only the current user can read. Nothing may be at this place, not even a link.
pub fn create_private_file(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    File::options().write(true).create_new(true).mode(0o600).open(path)
}

/// Only the current user can enter this folder.
pub fn create_private(path: &Path) -> io::Result<()> {
    std::fs::DirBuilder::new().mode(0o700).create(path)
}

/// Nothing to do: the folder of the file is private already.
pub struct Protected;

pub fn protect(_: &Path) -> io::Result<Protected> {
    Ok(Protected)
}

/// Runs the installer of another program and returns its result.
pub fn run_installer(path: &Path, args: &[String]) -> Result<i32> {
    let mut command = if path.extension().is_some_and(|e| e == "pkg") {
        ensure!(is_admin(), crate::engine::reason::Reason::NeedsAdmin);
        let mut command = std::process::Command::new("/usr/sbin/installer");
        command.arg("-pkg").arg(path).args(["-target", "/"]);
        command
    } else {
        set_executable(path, true)?;
        std::process::Command::new(path)
    };
    command.args(args).stdin(std::process::Stdio::null());
    let status = crate::engine::journal::retry(|| command.status());
    Ok(status.with_context(|| format!("cannot start {}", path.display()))?.code().unwrap_or(-1))
}

/// Letters stay invisible as long as this exists.
pub struct HiddenTyping(Option<libc::termios>);

pub fn hide_typing() -> HiddenTyping {
    // SAFETY: the structure is plain data and only used if the terminal has filled it in.
    unsafe {
        let mut settings: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(libc::STDIN_FILENO, &mut settings) != 0 {
            return HiddenTyping(None);
        }
        let hidden = libc::termios { c_lflag: settings.c_lflag & !libc::ECHO, ..settings };
        libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &hidden);
        HiddenTyping(Some(settings))
    }
}

impl Drop for HiddenTyping {
    fn drop(&mut self) {
        if let Some(settings) = &self.0 {
            // SAFETY: restores what the terminal itself has reported.
            unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, settings) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_come_and_go_without_touching_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("profile");
        // Not every text file is valid UTF-8, and values can have several lines.
        let others: [&[u8]; 4] = [b"", b"# mine\n", b"# caf\xe9\nexport A='1'\n", b"\n\n"];
        for before in others {
            for line in ["export A='1'", "export B='one\ntwo'"] {
                std::fs::write(&file, before).unwrap();
                add_line(&file, line).unwrap();
                assert!(has_line(&file, line) && has_marked_line(&file, line), "{line}");
                let other = "export C='other'";
                add_line(&file, other).unwrap();
                remove_line(&file, line).unwrap();
                assert!(!has_marked_line(&file, line) && has_marked_line(&file, other), "{line}");
                remove_line(&file, other).unwrap();
                assert_eq!(std::fs::read(&file).unwrap_or_default(), before);
            }
        }
        std::fs::write(&file, "export A='1'\n").unwrap();
        assert!(has_line(&file, "export A='1'") && !has_marked_line(&file, "export A='1'"));
        remove_line(&file, "export A='1'").unwrap();
        assert!(has_line(&file, "export A='1'"), "what others have written stays");
    }

    #[test]
    fn links_to_a_file_with_lines_stay() {
        let dir = tempfile::tempdir().unwrap();
        let (file, link) = (dir.path().join("dotfiles"), dir.path().join("profile"));
        std::os::unix::fs::symlink(&file, &link).unwrap();
        add_line(&link, "export A='1'").unwrap();
        assert!(has_line(&file, "export A='1'"));
        remove_line(&link, "export A='1'").unwrap();
        assert!(link.is_symlink() && std::fs::read(&file).unwrap().is_empty());
    }
}
