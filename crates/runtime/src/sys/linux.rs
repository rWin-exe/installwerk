//! Linux.

pub use super::freedesktop::*;
use anyhow::{Context, Result, ensure};
use installwerk_core::{
    freedesktop::{Layout, TextFile},
    manifest::{self, Requirements},
    version,
};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Folders for programs that everybody can use.
pub(super) const PROGRAMS: &str = "/opt";
pub(super) const CONFIG: &str = "/etc";
pub(super) const DATA: &str = "/var/lib";

/// Names of the needed and the installed system if the latter is too old. The version of the C library is the
/// best measure, because it decides whether programs can be started at all.
pub fn too_old(requirements: &Requirements) -> Option<(String, String)> {
    // SAFETY: the function has no preconditions and returns a constant text.
    let found = unsafe { std::ffi::CStr::from_ptr(libc::gnu_get_libc_version()) }.to_string_lossy();
    let needed = requirements.glibc.as_deref()?;
    let name = |version: &str| format!("Linux (glibc {version})");
    (version::compare(&found, needed) == std::cmp::Ordering::Less).then(|| (name(needed), name(&found)))
}

/// Memory of the computer in bytes.
pub fn memory() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find_map(|l| l.strip_prefix("MemTotal:"))?;
    Some(line.trim().trim_end_matches("kB").trim().parse::<u64>().ok()? * 1024)
}

pub(super) fn describe_service(layout: &Layout, service: &manifest::Service, user: bool) -> Result<TextFile> {
    let units = if user {
        xdg("XDG_CONFIG_HOME", ".config").join("systemd/user")
    } else {
        "/etc/systemd/system".into()
    };
    let path = units.join(format!("{}.service", service.name)).to_string_lossy().into_owned();
    Ok(TextFile { path, text: layout.unit(service, user)?, executable: false })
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

/// Programs that run as a service: all of the computer, and `own` ones of this user. Some desktops start ordinary
/// programs as services of the user as well, so others do not count there.
pub fn service_processes(own: &[&str]) -> Vec<u32> {
    let mut ids = main_processes(true, "*.service");
    ids.extend(own.iter().flat_map(|name| main_processes(false, &format!("{name}.service"))));
    ids
}

fn main_processes(everyone: bool, units: &str) -> Vec<u32> {
    let mut command = std::process::Command::new("systemctl");
    if !everyone {
        command.arg("--user");
    }
    let Ok(output) = command.args(["show", "--property=MainPID", units]).output() else { return Vec::new() };
    let text = String::from_utf8_lossy(&output.stdout);
    // Units that do not run have no process, which is written as zero.
    let ids = text.lines().filter_map(|line| line.strip_prefix("MainPID=")?.parse().ok());
    ids.filter(|id| *id != 0).collect()
}

/// Debian, Ubuntu and their relatives have a file for programs that need a restart of the computer.
pub fn wants_restart(since: SystemTime) -> bool {
    is_newer(Path::new("/run/reboot-required"), since)
}

fn is_newer(file: &Path, than: SystemTime) -> bool {
    std::fs::metadata(file).and_then(|m| m.modified()).is_ok_and(|time| time >= than)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_a_new_request_for_a_restart_counts() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let minute = Duration::from_secs(60);
        assert!(is_newer(file.path(), SystemTime::now() - minute));
        assert!(!is_newer(file.path(), SystemTime::now() + minute));
        assert!(!is_newer(&file.path().join("missing"), SystemTime::UNIX_EPOCH));
    }
}
