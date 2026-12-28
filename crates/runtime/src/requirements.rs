//! What a program needs besides its own files: a suitable computer and software of others.

use crate::{
    engine::{
        Observer,
        action::Setting,
        reason::{Reason, Trouble},
    },
    folders::Folders,
    log::Log,
    sys,
};
use anyhow::{Context, Result, ensure};
use installwerk_core::{
    container::{Package, file_hash},
    manifest::{Requirements, Scope, Sign, Software},
    record::Stage,
    version,
};
use std::{
    cmp::Ordering,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

/// No installer of other software is larger. A broken or hostile server must not fill the disk.
const LARGEST: u64 = 8 << 30;

/// Something this computer does not offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lack {
    /// What is needed and what was found, both as names for people.
    System(String, String),
    /// Memory in bytes, needed and found. People may try it anyway.
    Memory(u64, u64),
}

pub fn lacks(requirements: &Requirements) -> Vec<Lack> {
    let system = sys::too_old(requirements).map(|(needed, found)| Lack::System(needed, found));
    let memory = requirements.memory.zip(sys::memory()).and_then(|(needed, found)| {
        // Graphics cards and firmware keep a part for themselves, so the full amount is never visible.
        (found < needed / 10 * 9).then_some(Lack::Memory(needed, found))
    });
    system.into_iter().chain(memory).collect()
}

/// Refuses to install where the program cannot work.
pub fn ensure_system(requirements: &Requirements) -> Result<()> {
    match lacks(requirements).into_iter().find(|l| matches!(l, Lack::System(..))) {
        Some(Lack::System(needed, found)) => Err(Reason::System(needed, found).into()),
        _ => Ok(()),
    }
}

/// Software that is needed for these choices and not there yet.
pub fn missing<'a>(setting: &Setting<'a>) -> Vec<&'a Software> {
    let needed = setting.manifest.requirements.software.iter().filter(|s| setting.allows(&s.when));
    needed.filter(|s| !s.found.iter().any(|sign| is_there(sign, &setting.folders))).collect()
}

fn is_there(sign: &Sign, folders: &Folders) -> bool {
    match sign {
        Sign::Path(template) => {
            let found = |folders: &Folders| folders.fill(template).is_ok_and(|p| path_exists(Path::new(&p)));
            // Something installed for everybody counts for one person as well.
            found(folders) || (folders.scope == Scope::User && found(&folders.with_scope(Scope::Machine)))
        }
        Sign::Command(name) => {
            let names =
                if cfg!(windows) { vec![format!("{name}.exe"), name.clone()] } else { vec![name.clone()] };
            let paths = std::env::var_os("PATH").unwrap_or_default();
            std::env::split_paths(&paths).any(|folder| names.iter().any(|n| folder.join(n).is_file()))
        }
        Sign::Registry { key, name, version: wanted } => {
            let found = sys::registry_text(key, name).unwrap_or_default();
            let found = found.trim_start_matches(['v', 'V']);
            // Some programs write zeros when they are removed.
            !found.trim_matches(['0', '.']).is_empty()
                && (wanted.is_empty() || version::compare(found, wanted) != Ordering::Less)
        }
    }
}

/// A star at the end of the name stands for anything.
fn path_exists(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let Some(start) = name.strip_suffix('*') else { return path.exists() };
    let entries = path.parent().and_then(|p| fs::read_dir(p).ok()).into_iter().flatten().flatten();
    entries.into_iter().any(|e| e.file_name().to_string_lossy().starts_with(start))
}

/// Runs the installers of missing software. Returns whether the computer has to be restarted afterwards.
pub fn provide(setting: &Setting, package: &Package, observer: &dyn Observer, log: &Log) -> Result<bool> {
    let mut restart = false;
    for software in missing(setting) {
        log.write(format!("{} is missing", software.name));
        let explain = |trouble| Reason::Software(software.name.clone(), trouble);
        observer.about(&software.name);
        let folder = PrivateFolder::new().context("cannot create a folder for temporary files")?;
        let name = Path::new(&software.file).file_name().context("the installer has no name")?;
        let path = folder.0.join(name);
        match &software.data {
            Some(data) => fs::write(&path, package.read(data)?)?,
            None => {
                observer.stage(Stage::Download);
                log.write(format!("downloading {}", software.url));
                let step = &mut |done, total| {
                    ensure!(done < LARGEST, "the file is too large");
                    observer.progress(done, total);
                    ensure!(!observer.cancelled(), Reason::Cancelled);
                    Ok(())
                };
                if let Err(e) = sys::fetch(&software.url, &path, step) {
                    ensure!(!observer.cancelled(), Reason::Cancelled);
                    log.write(format!("{e:#}"));
                    return Err(explain(Trouble::Download).into());
                }
            }
        }
        // From here on nobody can replace the file any more.
        let _guard = sys::protect(&path)?;
        ensure!(is_genuine(software, &path, log), explain(Trouble::Signature));
        observer.stage(Stage::Software);
        log.write(format!("running {} {:?}", path.display(), software.args));
        let code = sys::run_installer(&path, &software.args)?;
        log.write(format!("{} ended with {code}", software.name));
        match code {
            0 => {}
            // Windows Installer: a newer version is there already.
            1638 => {}
            // The same: finished, but some files are only replaced when the computer starts again.
            3010 | 1641 => restart = true,
            1602 => return Err(Reason::Cancelled.into()),
            _ => return Err(explain(Trouble::Code(code)).into()),
        }
    }
    Ok(restart)
}

fn is_genuine(software: &Software, path: &Path, log: &Log) -> bool {
    if software.data.is_some() {
        // The package has checked its contents already.
        return true;
    }
    if !software.sha256.is_empty() {
        let found = file_hash(path).unwrap_or_default();
        log.write(format!("checksum: {found}"));
        return found.eq_ignore_ascii_case(&software.sha256);
    }
    let signer = sys::signed_by(path);
    log.write(format!("signed by: {}", signer.as_deref().unwrap_or("nobody")));
    !software.publisher.is_empty() && signer.as_deref() == Some(software.publisher.as_str())
}

/// A folder that nobody else can prepare or change. It disappears together with its contents.
pub struct PrivateFolder(pub PathBuf);

impl PrivateFolder {
    pub fn new() -> Result<Self> {
        Self::named("work")
    }

    /// `kind` is a part of the name, so that folders that were left behind can be found again.
    pub fn named(kind: &str) -> Result<Self> {
        let base = sys::private_base();
        fs::create_dir_all(&base)?;
        for i in 0..100 {
            let path = base.join(format!("installwerk-{kind}-{}-{i}", std::process::id()));
            if sys::create_private(&path).is_ok() {
                return Ok(PrivateFolder(path));
            }
        }
        anyhow::bail!("no free name in {}", base.display())
    }

    /// Removes folders that nobody has touched for a while. Those of other people stay, as they are protected.
    pub fn remove_old(kind: &str, age: Duration) {
        for entry in fs::read_dir(sys::private_base()).into_iter().flatten().flatten() {
            let ours = entry.file_name().to_string_lossy().starts_with(&format!("installwerk-{kind}-"));
            let changed = entry.metadata().and_then(|m| m.modified());
            if ours && changed.is_ok_and(|c| c.elapsed().is_ok_and(|e| e > age)) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}

impl Drop for PrivateFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use installwerk_core::record::Choices;

    fn machine() -> Folders {
        Folders::new(Scope::Machine, PathBuf::new())
    }

    #[test]
    fn software_is_recognised_by_its_traces() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("8.0.11")).unwrap();
        let folders = machine();
        let path = |name: &str| Sign::Path(dir.path().join(name).to_string_lossy().replace('\\', "/"));
        assert!(is_there(&path("8.0.11"), &folders) && is_there(&path("8.*"), &folders));
        assert!(!is_there(&path("9.*"), &folders) && !is_there(&path("8"), &folders));
        assert!(!is_there(&Sign::Command("no-such-program".into()), &folders));
        assert!(is_there(&Sign::Command(if cfg!(windows) { "cmd" } else { "sh" }.into()), &folders));
        let value = |key: &str| Sign::Registry { key: key.into(), name: "x".into(), version: String::new() };
        assert!(!is_there(&value("HKLM\\Software\\Installwerk\\does not exist"), &folders));
    }

    /// A program that is just being started has copies of all open files for a moment. That may well be a file that
    /// somebody has just written, and nobody can start it until then.
    #[cfg(unix)]
    #[test]
    fn installers_start_as_soon_as_nobody_writes_into_them_any_more() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("setup.sh");
        fs::write(&path, "#!/bin/sh\nexit 7\n").unwrap();
        let copy = fs::File::options().append(true).open(&path).unwrap();
        let other = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(copy);
        });
        assert_eq!(sys::run_installer(&path, &[]).unwrap(), 7);
        other.join().unwrap();
    }

    #[test]
    fn paths_of_software_use_the_choices_and_answers_of_this_installation() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("marker"), "x").unwrap();
        let mut choices = Choices::default();
        choices.answers.insert("place".into(), dir.path().to_string_lossy().into_owned());
        let folders = Folders::of(&choices);
        assert!(is_there(&Sign::Path("{answer:place}/marker".into()), &folders));
        assert!(is_there(&Sign::Path("{answer:place}/mark*".into()), &folders));
        assert!(!is_there(&Sign::Path("{answer:place}/missing".into()), &folders));
        assert!(!is_there(&Sign::Path("{answer:place}/marker".into()), &machine()));
    }

    #[test]
    fn this_computer_fulfils_modest_requirements() {
        let modest = Requirements {
            windows: Some(10240),
            macos: Some("10.13".into()),
            glibc: Some("2.17".into()),
            freebsd: Some("12.0".into()),
            memory: Some(1 << 28),
            ..Default::default()
        };
        assert_eq!(lacks(&modest), []);
        let absurd = Requirements {
            windows: Some(999_999),
            macos: Some("99".into()),
            glibc: Some("9.9".into()),
            freebsd: Some("99".into()),
            memory: Some(1 << 60),
            ..Default::default()
        };
        assert_eq!(lacks(&absurd).len(), 2);
        assert!(ensure_system(&absurd).is_err());
    }

    /// Only runs where the network may be used, as in continuous integration.
    #[test]
    fn downloads_are_complete_and_genuine() {
        if std::env::var_os("INSTALLWERK_TEST_NETWORK").is_none() {
            return;
        }
        let folder = PrivateFolder::new().unwrap();
        let path = folder.0.join("file");
        let log = Log::remote(|_| {});
        let load = |url: &str| sys::fetch(url, &path, &mut |_, _| Ok(()));
        // This text will never change.
        load("https://www.rfc-editor.org/rfc/rfc2119.txt").unwrap();
        let mut software = Software {
            sha256: "3c2ceb7bfc84cd34720f4a5271338ab9d8280d34bdd1eb250c64306202f2ed8b".into(),
            ..Default::default()
        };
        assert!(is_genuine(&software, &path, &log));
        software.sha256 = software.sha256.replace('a', "b");
        assert!(!is_genuine(&software, &path, &log));
        if cfg!(windows) {
            load("https://go.microsoft.com/fwlink/p/?LinkId=2124703").unwrap();
            let publisher = |name: &str| Software { publisher: name.into(), ..Default::default() };
            assert!(is_genuine(&publisher("Microsoft Corporation"), &path, &log));
            assert!(!is_genuine(&publisher("Somebody Else"), &path, &log));
        }
        assert!(load("https://www.rfc-editor.org/no-such-file").is_err());
        assert!(load("http://www.rfc-editor.org/rfc/rfc2119.txt").is_err());
        assert!(
            sys::fetch("https://www.rfc-editor.org/rfc/rfc2119.txt", &path, &mut |_, _| anyhow::bail!(
                "stop"
            ))
            .is_err()
        );
    }

    #[test]
    fn a_private_folder_disappears() {
        // Other tests run at the same time and would take over the name as soon as it is free.
        let folder = PrivateFolder::named("disappearing").unwrap();
        let path = folder.0.clone();
        fs::write(path.join("x"), "x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        }
        drop(folder);
        assert!(!path.exists());
    }
}
