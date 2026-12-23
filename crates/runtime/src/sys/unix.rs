//! What macOS and Linux have in common.

use crate::elevate::{Reader, Writer};
use anyhow::{Context, Result};
use installwerk_core::record::Item;
use std::{
    ffi::{CStr, CString, OsStr},
    io,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, PermissionsExt},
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

pub fn has_line(file: &Path, text: &str) -> bool {
    std::fs::read_to_string(file).is_ok_and(|t| t.lines().any(|l| l.trim_end_matches(MARK).trim() == text))
}

/// Adds a line at the end of a text file.
pub fn add_line(file: &Path, text: &str) -> io::Result<()> {
    let mut contents = match std::fs::read_to_string(file) {
        Ok(contents) => contents,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if !contents.is_empty() && !contents.ends_with('\n') {
        contents.push('\n');
    }
    contents.push_str(&format!("{text}{MARK}\n"));
    std::fs::write(file, contents)
}

/// Removes our line again. A file that contained nothing else disappears.
pub fn remove_line(file: &Path, text: &str) -> io::Result<()> {
    let contents = match std::fs::read_to_string(file) {
        Ok(contents) => contents,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let line = format!("{text}{MARK}");
    let kept: String = contents.lines().filter(|l| *l != line).map(|l| format!("{l}\n")).collect();
    if kept.is_empty() { std::fs::remove_file(file) } else { std::fs::write(file, kept) }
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
    let id = id.or_else(super::console_user).filter(|id| *id != 0)?;
    // SAFETY: the returned record is read immediately, before anything else can replace it.
    unsafe {
        let user = libc::getpwuid(id);
        if user.is_null() || (*user).pw_dir.is_null() {
            return None;
        }
        let home = OsStr::from_bytes(CStr::from_ptr((*user).pw_dir).to_bytes()).into();
        Some((id, (*user).pw_gid, home))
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

    pub fn accept(self) -> io::Result<(Reader, Writer)> {
        let stream = self.socket.accept()?.0;
        Ok((Box::new(stream.try_clone()?), Box::new(stream)))
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

pub fn connect(address: &str) -> io::Result<(Reader, Writer)> {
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
