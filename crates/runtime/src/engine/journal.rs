//! The journal: every change is written down before it is made, so that it can be undone at any time, even
//! after a power failure.

use crate::{log::Log, sys};
use anyhow::{Context, Result, bail};
use installwerk_core::{
    manifest::Run,
    record::{Item, Record},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

/// A change together with everything needed to undo it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    /// Nothing was at this place before.
    NewFile(PathBuf),
    NewFolder(PathBuf),
    /// The existing file was put aside.
    Aside {
        path: PathBuf,
        backup: PathBuf,
    },
    /// A registry value with its former contents.
    Registry {
        key: String,
        name: String,
        before: Option<sys::RawValue>,
    },
    RegistryKey(String),
    SearchPath {
        folder: PathBuf,
        everyone: bool,
    },
    Line {
        file: PathBuf,
        text: String,
    },
    /// A service with its former configuration.
    Service {
        name: String,
        everyone: bool,
        before: Option<String>,
    },
    /// A service that was running and had to stop.
    Stopped {
        name: String,
        everyone: bool,
    },
    /// The command that takes back what another one did.
    Ran(Run),
    /// A command that the installed version has run already. It has to run again as soon as the old files are back.
    Again(Run),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    Change(Change),
    /// From here on the new state is valid; only the backups are left to delete.
    Done,
}

const NAME: &str = "journal";
/// How long to wait for the lock.
const PATIENCE: Duration = Duration::from_secs(2);

pub struct Journal {
    file: File,
    path: PathBuf,
    changes: Vec<Change>,
    /// Folders above the journal that did not exist before, parents first.
    pub new_folders: Vec<PathBuf>,
}

impl Journal {
    /// Opens the journal of an installation and makes sure that nobody else is working on it. If the last
    /// run was interrupted, its changes are undone first.
    pub fn open(state: &Path, log: &Log) -> Result<Journal> {
        let path = state.join(NAME);
        let mut new_folders = Vec::new();
        let start = Instant::now();
        let mut file = loop {
            let missing = state.ancestors().skip(1).take_while(|p| !p.exists()).map(Path::to_owned);
            let missing: Vec<PathBuf> = missing.collect();
            if missing.len() > new_folders.len() {
                new_folders = missing;
            }
            let too_late = start.elapsed() > PATIENCE;
            match create(state, &path) {
                // Whoever had the lock before may have deleted this journal at the end.
                Ok(file) if file.try_lock().is_ok() => {
                    if too_late || sys::is_at(&file, &path) {
                        break file;
                    }
                }
                // A program that is just being started has copies of all open files for a moment, and with them the
                // lock. Only whoever keeps it for longer is another installation.
                Ok(_) if too_late => bail!("another installation of this program is still running"),
                Err(e) if too_late || !has_vanished(&e) => return Err(e),
                _ => {}
            }
            thread::sleep(Duration::from_millis(10));
        };
        new_folders.reverse();
        if let Some(shared) = state.parent() {
            sys::clean_discarded(shared);
        }
        let mut text = String::new();
        io::Read::read_to_string(&mut file, &mut text).context("cannot read the journal")?;
        let mut journal = Journal { file, path, changes: Vec::new(), new_folders };
        let mut done = false;
        // The last line may be incomplete; what it announces has not happened yet.
        for line in text.lines().map_while(|l| serde_json::from_str(l).ok()) {
            match line {
                Line::Change(change) => journal.changes.push(change),
                Line::Done => done = true,
            }
        }
        if done {
            log.write("the last run was interrupted while cleaning up; finishing it");
            journal.delete_backups(log);
        } else if !journal.changes.is_empty() {
            log.write("the last run was interrupted; undoing its changes");
            for problem in journal.undo(log) {
                log.write(format!("not undone: {problem}"));
            }
        }
        journal.clear()?;
        Ok(journal)
    }

    /// Announces changes. When this returns, they are safely on the disk.
    pub fn announce(&mut self, changes: impl IntoIterator<Item = Change>) -> Result<()> {
        let mut text = Vec::new();
        for change in changes {
            serde_json::to_writer(&mut text, &Line::Change(change.clone()))?;
            text.push(b'\n');
            self.changes.push(change);
        }
        self.append(&text)
    }

    fn append(&mut self, text: &[u8]) -> Result<()> {
        self.file.write_all(text).and_then(|_| self.file.sync_data()).context("cannot write the journal")
    }

    /// Declares the new state valid. From here on nothing is undone any more, not even after a power failure.
    pub fn commit(&mut self) -> Result<()> {
        sys::flush();
        let len = self.file.metadata().context("cannot read the journal")?.len();
        self.append(b"\"done\"\n").inspect_err(|_| {
            // Undoing comes next, and if that is interrupted as well, the next run has to go on with it.
            let _ = self.file.set_len(len);
        })
    }

    /// Removes the backups after a [`commit`](Self::commit). Returns those that are still in use. The new state is
    /// valid already, so problems are only noted; the next run tries again.
    pub fn clean_up(mut self, log: &Log) -> Vec<PathBuf> {
        let left = self.delete_backups(log);
        if let Err(e) = self.remove() {
            log.write(format!("{e:#}"));
        }
        left
    }

    /// Undoes everything, newest first. Returns descriptions of what could not be undone.
    pub fn undo(&mut self, log: &Log) -> Vec<String> {
        let mut problems = Vec::new();
        let others = self.path.parent().map(Record::others).unwrap_or_default();
        for change in std::mem::take(&mut self.changes).into_iter().rev() {
            if let Err(e) = undo(&change, &others, log) {
                log.write(format!("cannot undo {change:?}: {e}"));
                problems.push(format!("{change:?}: {e}"));
            }
        }
        problems
    }

    fn delete_backups(&mut self, log: &Log) -> Vec<PathBuf> {
        let mut left = Vec::new();
        for change in std::mem::take(&mut self.changes) {
            let Change::Aside { backup, .. } = change else { continue };
            // A whole folder is only put aside if everything in it belongs to the old version.
            let folder = backup.symlink_metadata().is_ok_and(|m| m.is_dir());
            let result = if folder { fs::remove_dir_all(&backup) } else { remove_file(&backup) };
            if let Err(e) = result {
                log.write(format!("cannot delete {} yet: {e}", backup.display()));
                sys::delete_later(&backup);
                left.push(backup);
            }
        }
        left
    }

    fn clear(&mut self) -> Result<()> {
        self.file.set_len(0).context("cannot write the journal")?;
        io::Seek::rewind(&mut self.file).context("cannot write the journal")
    }

    /// Deletes the journal and the folders that were only created for it.
    pub fn remove(self) -> Result<()> {
        let Journal { file, path, new_folders, .. } = self;
        // Without the lock, this could already be the journal of somebody else.
        remove_file(&path).with_context(|| format!("cannot delete {}", path.display()))?;
        drop(file);
        let state = path.parent().into_iter();
        let shared = path.parent().and_then(Path::parent).into_iter();
        for folder in state.chain(shared).chain(new_folders.iter().rev().map(PathBuf::as_path)) {
            // Folders that contain something stay.
            let _ = fs::remove_dir(folder);
        }
        Ok(())
    }
}

/// Opens the journal of the last run or creates a new one.
fn create(state: &Path, path: &Path) -> Result<File> {
    fs::create_dir_all(state).with_context(|| format!("cannot create {}", state.display()))?;
    let mut options = File::options();
    options.create(true).truncate(false).read(true).write(true);
    options.open(path).with_context(|| format!("cannot write {}", path.display()))
}

/// Whether a folder may have disappeared while something was created in it: installers that end at the same moment
/// delete the folders that they leave empty. macOS calls such a folder invalid.
fn has_vanished(error: &anyhow::Error) -> bool {
    use io::ErrorKind::{AlreadyExists, InvalidInput, NotFound};
    let error = error.downcast_ref::<io::Error>();
    error.is_some_and(|e| sys::may_pass(e) || matches!(e.kind(), NotFound | AlreadyExists | InvalidInput))
}

fn undo(change: &Change, others: &[Record], log: &Log) -> Result<()> {
    let item = match change {
        Change::Registry { key, name, before: Some(before) } => {
            return sys::write_raw_value(key, name, before).context("cannot restore the registry");
        }
        Change::Registry { key, name, before: None } => {
            Item::Registry { key: key.clone(), name: name.clone() }
        }
        Change::RegistryKey(key) => Item::RegistryKey(key.clone()),
        Change::SearchPath { folder, everyone } => {
            Item::SearchPath { folder: folder.clone(), everyone: *everyone }
        }
        Change::Line { file, text } => Item::Line { file: file.clone(), text: text.clone() },
        Change::Service { name, everyone, before: Some(before) } => {
            return sys::restore_service(name, *everyone, before).context("cannot restore the service");
        }
        Change::Service { name, everyone, before: None } => {
            Item::Service { name: name.clone(), everyone: *everyone }
        }
        Change::Stopped { name, everyone } => {
            return sys::start_service(name, *everyone).context("cannot start the service again");
        }
        Change::Ran(run) => Item::Undo(run.clone()),
        Change::Again(run) => {
            log.write(format!("running {} again", run.program));
            return super::action::run_and_wait(run, Path::new("")).map(drop);
        }
        Change::NewFile(_) | Change::NewFolder(_) | Change::Aside { .. } => return Ok(undo_file(change)?),
    };
    // Another program may have been installed since the interruption.
    if super::action::is_shared(&item, others) {
        return Ok(());
    }
    // Whoever undoes an installation wants to keep everything else.
    super::action::remove(&item, Path::new(""), false, log)
}

fn undo_file(change: &Change) -> io::Result<()> {
    match change {
        // The old version has a folder here that was not put aside yet.
        Change::NewFile(path) if path.symlink_metadata().is_ok_and(|m| m.is_dir()) => Ok(()),
        Change::NewFile(path) => remove_file(path),
        Change::NewFolder(path) => match fs::remove_dir(path) {
            // Somebody else may have put something into it; then it has to stay.
            Err(e) if is_missing(&e) || e.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
            result => result,
        },
        Change::Aside { path, backup } => {
            // Without a backup the change was only announced, so the original is still in place.
            if backup.symlink_metadata().is_err() {
                return Ok(());
            }
            remove_file(path)?;
            retry(|| fs::rename(backup, path))
        }
        _ => Ok(()),
    }
}

/// Deletes a file or link; one that does not exist is fine.
pub fn remove_file(path: &Path) -> io::Result<()> {
    let mut result = fs::remove_file(path);
    #[cfg(windows)]
    if matches!(&result, Err(e) if e.kind() == io::ErrorKind::PermissionDenied) {
        // Windows refuses to delete files that are marked as read-only.
        if let Ok(mut permissions) = fs::metadata(path).map(|m| m.permissions())
            && permissions.readonly()
        {
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            fs::set_permissions(path, permissions)?;
        }
    }
    if result.is_err() {
        result = retry(|| fs::remove_file(path));
    }
    match result {
        Err(e) if is_missing(&e) => Ok(()),
        result => result,
    }
}

/// Whether nothing is at a place, or a file where there would have to be a folder.
pub fn is_missing(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
}

/// Virus scanners open new files for a moment, and programs keep theirs until they have really ended. Waiting
/// briefly is enough then.
pub fn retry<T>(mut action: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut wait = Duration::from_millis(20);
    loop {
        match action() {
            Err(e) if sys::may_pass(&e) && wait < Duration::from_secs(1) => {
                thread::sleep(wait);
                wait *= 2;
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The disk may be full just before the end. Then the old state remains, now and after the next start.
    #[test]
    fn whatever_cannot_be_completed_is_undone() {
        let dir = tempfile::tempdir().unwrap();
        let (state, new) = (dir.path().join("state/notes"), dir.path().join("new"));
        let log = Log::create(dir.path().join("setup.log"));
        let mut journal = Journal::open(&state, &log).unwrap();
        journal.announce([Change::NewFile(new.clone())]).unwrap();
        fs::write(&new, "").unwrap();
        // Nothing can be written through this one.
        journal.file = File::open(&journal.path).unwrap();
        journal.commit().unwrap_err();
        assert_eq!(journal.undo(&log), Vec::<String>::new());
        assert!(!new.exists());

        fs::write(&new, "").unwrap();
        drop(journal);
        Journal::open(&state, &log).unwrap().remove().unwrap();
        assert!(!new.exists() && !state.exists());
    }

    #[test]
    fn after_the_end_only_the_backups_disappear() {
        let dir = tempfile::tempdir().unwrap();
        let (state, new, old) = (dir.path().join("notes"), dir.path().join("new"), dir.path().join("old"));
        let log = Log::create(dir.path().join("setup.log"));
        let mut journal = Journal::open(&state, &log).unwrap();
        fs::write(&new, "new").unwrap();
        fs::write(&old, "old").unwrap();
        journal.announce([Change::Aside { path: new.clone(), backup: old.clone() }]).unwrap();
        journal.commit().unwrap();
        // As if the computer had been switched off now.
        drop(journal);
        Journal::open(&state, &log).unwrap().remove().unwrap();
        assert!(new.exists() && !old.exists());
    }
}
