//! FreeBSD. Whatever does not belong to the system itself is in `/usr/local` there.

pub use super::freedesktop::*;
use anyhow::{Context, Result, ensure};
use installwerk_core::{
    freedesktop::{Layout, TextFile, rc_name},
    manifest::{self, Requirements},
    version,
};
use std::{
    ffi::{CStr, OsStr, c_int},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Command,
    ptr::null,
    time::SystemTime,
};

/// Folders for programs that everybody can use.
pub(super) const PROGRAMS: &str = "/usr/local/lib";
pub(super) const CONFIG: &str = "/usr/local/etc";
pub(super) const DATA: &str = "/var/db";

/// Names of the needed and the installed system if the latter is too old.
pub fn too_old(requirements: &Requirements) -> Option<(String, String)> {
    let needed = requirements.freebsd.as_deref()?;
    // 1405000 stands for 14.5.
    let number = number::<c_int>(c"kern.osreldate")?;
    let found = format!("{}.{}", number / 100_000, number / 1_000 % 100);
    let name = |version: &str| format!("FreeBSD {version}");
    (version::compare(&found, needed) == std::cmp::Ordering::Less).then(|| (name(needed), name(&found)))
}

/// Memory of the computer in bytes.
pub fn memory() -> Option<u64> {
    number(c"hw.physmem")
}

/// Asks the system for a number with a name.
fn number<T: Copy + Default>(name: &CStr) -> Option<T> {
    let mut value = T::default();
    let mut size = size_of::<T>();
    // SAFETY: the system writes at most `size` bytes, and every pattern of bits is a number.
    let result = unsafe { libc::sysctlbyname(name.as_ptr(), (&raw mut value).cast(), &mut size, null(), 0) };
    (result == 0 && size == size_of::<T>()).then_some(value)
}

/// Asks the system for a list whose length nobody knows beforehand.
fn list(question: &[c_int]) -> Vec<u8> {
    let ask = |answer: *mut u8, size: &mut usize| {
        let count = question.len() as u32;
        // SAFETY: the system writes at most `size` bytes. Without a place for the answer, it only tells its size.
        unsafe { libc::sysctl(question.as_ptr(), count, answer.cast(), size, null(), 0) == 0 }
    };
    // The list may grow between both questions.
    for _ in 0..5 {
        let mut size = 0;
        if !ask(std::ptr::null_mut(), &mut size) {
            break;
        }
        size += size / 4;
        let mut answer = vec![0; size];
        if ask(answer.as_mut_ptr(), &mut size) {
            answer.truncate(size);
            return answer;
        }
    }
    Vec::new()
}

/// The numbers of all processes, each with the one of its parent.
fn relations() -> Vec<(u32, u32)> {
    const SIZE: usize = size_of::<libc::kinfo_proc>();
    let all = list(&[libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PROC]);
    let read = |entry: &[u8; SIZE]| {
        // SAFETY: the structure is plain data and exactly as long.
        let entry = unsafe { entry.as_ptr().cast::<libc::kinfo_proc>().read_unaligned() };
        (entry.ki_pid as u32, entry.ki_ppid as u32)
    };
    all.as_chunks::<SIZE>().0.iter().map(read).collect()
}

fn file_of(id: u32) -> Option<PathBuf> {
    let path = list(&[libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PATHNAME, id as c_int]);
    let path = path.split(|b| *b == 0).next().filter(|p| !p.is_empty())?;
    Some(OsStr::from_bytes(path).into())
}

/// All running programs whose file can be seen.
pub fn processes() -> Vec<(u32, PathBuf)> {
    relations().into_iter().filter_map(|(id, _)| Some((id, file_of(id)?))).collect()
}

/// There are no services of single users.
pub(super) fn describe_service(layout: &Layout, service: &manifest::Service, user: bool) -> Result<TextFile> {
    ensure!(!user, "background services need an installation for everyone");
    let path = format!("{CONFIG}/rc.d/{}", service.name);
    Ok(TextFile { path, text: layout.rc_script(service)?, executable: true })
}

/// A background service. The script that starts it is an ordinary file.
#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    pub name: String,
    pub automatic: bool,
    pub everyone: bool,
}

fn succeeds(program: &str, args: &[&str]) -> Result<bool> {
    let output = Command::new(program).args(args).output();
    Ok(output.with_context(|| format!("cannot start {program}"))?.status.success())
}

/// With `one` in front of the order, it does not matter whether the service starts together with the computer.
fn order(name: &str, order: &str) -> Result<bool> {
    succeeds("/usr/sbin/service", &[name, &format!("one{order}")])
}

impl Service {
    /// The script is replaced through the journal, so there is nothing else to remember.
    pub fn current(&self) -> Result<Option<String>> {
        Ok(None)
    }

    pub fn install(&self) -> Result<()> {
        if self.automatic {
            let setting = format!("{}_enable=YES", rc_name(&self.name));
            ensure!(succeeds("/usr/sbin/sysrc", &["-q", &setting])?, "the system refused the service");
            stop_service(&self.name, self.everyone)?;
            start_service(&self.name, self.everyone)?;
        }
        Ok(())
    }
}

pub fn restore_service(name: &str, everyone: bool, _: &str) -> Result<()> {
    start_service(name, everyone)
}

pub fn is_service_running(name: &str, _: bool) -> bool {
    order(name, "status").unwrap_or(false)
}

pub fn start_service(name: &str, everyone: bool) -> Result<()> {
    let started = is_service_running(name, everyone) || order(name, "start")?;
    ensure!(started, "the service does not start");
    Ok(())
}

pub fn stop_service(name: &str, everyone: bool) -> Result<()> {
    let stopped = !is_service_running(name, everyone) || order(name, "stop")?;
    ensure!(stopped, "the service does not stop");
    Ok(())
}

pub fn remove_service(name: &str, everyone: bool) -> Result<()> {
    stop_service(name, everyone)?;
    // It may never have been there.
    succeeds("/usr/sbin/sysrc", &["-q", "-x", &format!("{}_enable", rc_name(name))])?;
    Ok(())
}

/// Programs that run as a service: those that `daemon` watches over, like all of ours, and those that have written
/// down their number at the usual place.
pub fn service_processes(_: &[&str]) -> Vec<u32> {
    let noted = std::fs::read_dir("/var/run").into_iter().flatten().flatten().map(|e| e.path());
    let noted = noted.filter(|path| path.extension().is_some_and(|e| e == "pid"));
    let mut ids: Vec<u32> =
        noted.filter_map(|path| std::fs::read_to_string(path).ok()?.trim().parse().ok()).collect();
    let watched = |parent: u32| file_of(parent).is_some_and(|path| path == Path::new("/usr/sbin/daemon"));
    ids.extend(relations().into_iter().filter(|(_, parent)| watched(*parent)).map(|(id, _)| id));
    ids
}

/// Nobody has agreed on a way to ask for that.
pub fn wants_restart(_: SystemTime) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_very_process_is_among_all() {
        let own = std::process::id();
        let (_, path) = processes().into_iter().find(|(id, _)| *id == own).unwrap();
        assert_eq!(path, std::env::current_exe().unwrap());
        assert!(relations().contains(&(own, std::os::unix::process::parent_id())));
        assert!(!service_processes(&[]).contains(&own));
    }
}
