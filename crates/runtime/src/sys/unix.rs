//! What macOS and Linux have in common.

use std::{
    ffi::{CStr, CString, OsStr},
    io,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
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
