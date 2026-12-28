//! Looks for new versions and installs them. The program that also uninstalls does this, because it is
//! always there and does not depend on the installed program.

use crate::{
    app::{Usage, code},
    engine::{
        Observer,
        reason::{Reason, Trouble},
    },
    log::Log,
    requirements::PrivateFolder,
    sys,
};
use anyhow::{Context, Error, Result, bail, ensure};
use installwerk_core::{
    Manifest, Platform,
    container::file_hash,
    record::{Record, Stage},
    update::{Download, Release},
    version,
};
use serde::{Deserialize, Serialize, de::IgnoredAny};
use std::{
    cmp::Ordering,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// More than enough for a description, but too little to fill a disk.
const LIMIT: u64 = 4 << 20;
/// Beginning of the names of folders with loaded installers.
const FOLDER: &str = "update";

/// How long to wait before each search that nobody has asked for. Right after somebody has logged in, there is often no
/// connection yet.
const PAUSES: [Duration; 4] =
    [Duration::ZERO, Duration::from_secs(30), Duration::from_secs(120), Duration::from_secs(600)];

/// Asks the web for the latest version. `None` means that there is nothing newer for this computer.
pub fn search(manifest: &Manifest, record: &Record) -> Result<Option<Release>> {
    let missing = || Usage("this program does not know where to look for updates".into());
    let updates = manifest.updates.as_ref().with_context(missing)?;
    PrivateFolder::remove_old(FOLDER, Duration::from_secs(24 * 60 * 60));
    let folder = PrivateFolder::new()?;
    let file = folder.0.join("update.json");
    fetch(&updates.feed, &file, &mut |done, _| {
        ensure!(done < LIMIT, "the description of the update is too large");
        Ok(())
    })?;
    ensure!(file.metadata()?.len() < LIMIT, "the description of the update is too large");
    let bytes = fs::read(&file)?;
    // Some networks answer every question with a page of their own until somebody has logged in.
    let is_answer = serde_json::from_slice::<IgnoredAny>(&bytes).is_ok();
    let trouble = if is_answer { Trouble::Signature } else { Trouble::Download };
    let release = Release::verified(&bytes, &updates.key).context(Reason::Update(trouble))?;
    ensure!(release.id == record.app.id, "the description belongs to another program: {}", release.id);
    let newer = version::compare(&release.version, &record.app.version) == Ordering::Greater;
    let fits = release.installer(platform(manifest)).is_some();
    Ok((newer && fits).then_some(release))
}

/// Searches without being asked. `None` means that there was no answer.
pub fn search_patiently(manifest: &Manifest, record: &Record, log: &Log) -> Option<Option<Release>> {
    persistently(&PAUSES, log, || search(manifest, record))
}

fn persistently<T>(pauses: &[Duration], log: &Log, mut ask: impl FnMut() -> Result<T>) -> Option<T> {
    pauses.iter().find_map(|pause| {
        thread::sleep(*pause);
        ask().inspect_err(|e| log.write(format!("no answer about updates: {e:#}"))).ok()
    })
}

/// The system that the installed program was made for.
fn platform(manifest: &Manifest) -> Platform {
    manifest.platform.unwrap_or(Platform::current())
}

/// Loads a file. Whatever goes wrong has to do with the connection, unless somebody wants to stop.
fn fetch(url: &str, target: &Path, step: &mut dyn FnMut(u64, u64) -> Result<()>) -> Result<()> {
    sys::fetch(url, target, step).map_err(|error| match error.is::<Reason>() {
        true => error,
        false => error.context(Reason::Update(Trouble::Download)),
    })
}

/// A loaded and checked installer.
pub struct Loaded {
    folder: PrivateFolder,
    program: PathBuf,
    /// Keeps the file from being changed until it has been started.
    _guard: Box<dyn std::any::Any + Send>,
}

/// Loads the installer for this computer.
pub fn load(manifest: &Manifest, release: &Release, observer: &dyn Observer, log: &Log) -> Result<Loaded> {
    let file = release.installer(platform(manifest)).context("there is no new version for this system")?;
    log.write(format!("loading {} {} from {}", release.id, release.version, file.url));
    observer.stage(Stage::Download);
    let folder = PrivateFolder::named(FOLDER)?;
    let path = folder.0.join(file_name(file));
    fetch(&file.url, &path, &mut |done, _| {
        ensure!(done <= file.size, "the file is larger than announced");
        observer.progress(done, file.size);
        if observer.cancelled() { Err(Reason::Cancelled.into()) } else { Ok(()) }
    })?;
    // From here on nobody can replace the file any more.
    let guard = sys::protect(&path)?;
    let hash = file_hash(&path)?;
    let genuine = hash == file.sha256.to_lowercase();
    ensure!(
        genuine,
        Error::msg(format!("its checksum is {hash}")).context(Reason::Update(Trouble::Signature))
    );
    log.write("the file is complete and genuine");
    let program = sys::unpack_installer(&path)?;
    Ok(Loaded { folder, program, _guard: Box::new(guard) })
}

/// The last part of the address, if it is harmless.
fn file_name(file: &Download) -> String {
    let name = file.url.rsplit('/').next().unwrap_or_default().replace("%20", "-");
    let harmless = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    let name: String = name.chars().filter(|c| harmless(*c)).collect();
    if name.trim_matches('.').is_empty() { "setup.exe".into() } else { name }
}

impl Loaded {
    /// Installs without a window and returns the exit code.
    pub fn install(&self, args: &[&str]) -> Result<u8> {
        let status = Command::new(&self.program).arg("--update").args(args).status();
        let status = status.with_context(|| format!("cannot start {}", self.program.display()))?;
        Ok(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(code::FAILED))
    }

    /// Hands over to the window of the new installer, which will replace this program.
    pub fn start(self) -> Result<()> {
        let mut command = Command::new(&self.program);
        command.arg("--update").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command.spawn().with_context(|| format!("cannot start {}", self.program.display()))?;
        // It is still needed; the next search removes it.
        std::mem::forget(self.folder);
        Ok(())
    }
}

/// Seconds since 1970.
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// What is remembered between two searches, separately for each person.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// Seconds since 1970.
    checked: u64,
    skipped: Option<String>,
    #[serde(skip)]
    file: PathBuf,
}

pub const MEMORY_FILE: &str = "update.json";

impl Memory {
    /// `folder` belongs to the user, even if the program was installed for everyone.
    pub fn load(folder: &Path) -> Memory {
        let file = folder.join(MEMORY_FILE);
        let text = fs::read(&file).unwrap_or_default();
        Memory { file, ..serde_json::from_slice(&text).unwrap_or_default() }
    }

    fn save(&self) {
        if let Some(folder) = self.file.parent() {
            let _ = fs::create_dir_all(folder);
        }
        let _ = fs::write(&self.file, serde_json::to_vec(self).unwrap_or_default());
    }

    /// Whether the last search was long enough ago.
    pub fn is_due(&self) -> bool {
        // A little less than a day, so that a computer that is used every morning looks every morning.
        now().abs_diff(self.checked) > 20 * 60 * 60
    }

    /// There was an answer, so nobody has to ask again today.
    pub fn remember_search(&mut self) {
        self.checked = now();
        self.save();
    }

    pub fn skip(&mut self, version: &str) {
        self.skipped = Some(version.to_owned());
        self.save();
    }

    pub fn is_skipped(&self, version: &str) -> bool {
        self.skipped.as_deref() == Some(version)
    }
}

/// One line for other programs.
pub fn describe(release: &Release, language: &str) -> Result<String> {
    if release.version.is_empty() {
        bail!("the version is missing");
    }
    let news = release.notes.get(language);
    Ok(serde_json::json!({ "version": release.version, "news": news }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_once_a_day_and_remembers_skipped_versions() {
        let dir = tempfile::tempdir().unwrap();
        let mut memory = Memory::load(&dir.path().join("notes"));
        assert!(memory.is_due() && memory.is_due(), "only an answer counts");
        memory.remember_search();
        assert!(!memory.is_due());
        memory.skip("2.0");
        let memory = Memory::load(&dir.path().join("notes"));
        assert!(memory.is_skipped("2.0") && !memory.is_skipped("2.1") && memory.checked > 0);
    }

    #[test]
    fn a_missing_connection_is_no_reason_to_give_up() {
        let log = Log::remote(|_| {});
        let mut attempts = 0;
        let mut ask = |works_at: i32| {
            attempts = 0;
            persistently(&[Duration::ZERO; 3], &log, || {
                attempts += 1;
                ensure!(attempts == works_at, "no connection");
                Ok(attempts)
            })
        };
        assert_eq!((ask(1), ask(3), ask(4)), (Some(1), Some(3), None));
    }

    #[test]
    fn names_from_the_web_stay_in_their_folder() {
        let name = |url: &str| file_name(&Download { url: url.into(), ..Default::default() });
        assert_eq!(name("https://a.example/My%20Setup-1.0.exe"), "My-Setup-1.0.exe");
        assert_eq!(name("https://a.example/..%2f..%2fx.exe"), "..2f..2fx.exe");
        assert_eq!(name("https://a.example/.."), "setup.exe");
    }
}
