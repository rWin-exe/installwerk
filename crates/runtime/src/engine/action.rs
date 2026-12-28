//! Changes besides the files of the package: menu entries, registry values, services and so on.
//!
//! What has to be done differs between systems and is worked out in `sys`. How it is done, undone and
//! removed again is the same everywhere: first the journal, then the change, finally the record.

use super::{
    journal::{Change, Journal, remove_file, retry},
    reason::{Reason, explain},
};
use crate::{folders::Folders, log::Log, sys};
use anyhow::{Context, Error, Result, ensure};
use installwerk_core::{
    Manifest, Os, Platform,
    manifest::{Run, When},
    placeholder,
    record::{Choices, Item, Record},
};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver},
    },
    thread,
    time::Duration,
};

/// Everything needed to work out the actions for this computer.
pub struct Setting<'a> {
    pub manifest: &'a Manifest,
    pub choices: &'a Choices,
    pub folders: Folders,
    /// Folder of the record and the uninstaller.
    pub state: PathBuf,
    pub platform: Platform,
}

impl<'a> Setting<'a> {
    pub fn allows(&self, when: &When) -> bool {
        when.allows(self.platform, &self.choices.components, &self.choices.options)
    }

    pub fn everyone(&self) -> bool {
        self.choices.scope == installwerk_core::manifest::Scope::Machine
    }

    pub fn language(&self) -> &str {
        &self.choices.language
    }

    pub fn new(manifest: &'a Manifest, choices: &'a Choices, state: PathBuf) -> Self {
        let platform = Platform::new(Os::current(), Some(sys::native_arch()));
        let updater = manifest.updates.is_some().then(|| state.join(crate::engine::UNINSTALLER));
        let mut folders = Folders::of(choices);
        folders.updater = updater;
        Setting { manifest, choices, folders, state, platform }
    }

    /// Program and arguments with real paths. Names without folder mean programs of the system.
    pub fn run(&self, run: &Run) -> Result<Run> {
        let program = if run.program.contains('{') || run.program.contains('/') {
            self.folders.resolve(&run.program)?.to_string_lossy().into_owned()
        } else {
            run.program.clone()
        };
        let args = run.args.iter().map(|a| self.folders.fill(a)).collect::<Result<_>>()?;
        Ok(Run { program, args })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// A small file that is made on this computer.
    File {
        path: PathBuf,
        bytes: Vec<u8>,
        executable: bool,
        /// Nobody else may read it, because it contains a password.
        private: bool,
        /// Belongs to the user as soon as it exists.
        keep: bool,
    },
    #[cfg(unix)]
    Link {
        path: PathBuf,
        target: PathBuf,
    },
    #[cfg(windows)]
    Shortcut(sys::Shortcut),
    #[cfg(windows)]
    Registry {
        key: String,
        name: String,
        value: sys::Value,
    },
    #[cfg(windows)]
    SearchPath {
        folder: PathBuf,
        everyone: bool,
    },
    /// A line in a text file that others use as well, such as the profile of the shell.
    #[cfg(unix)]
    Line {
        file: PathBuf,
        text: String,
    },
    Service(sys::Service),
    Run {
        run: Run,
        undo: Option<Run>,
        optional: bool,
        folder: PathBuf,
        /// The command as the project describes it. Unlike the real one it cannot contain passwords.
        shown: String,
        /// The real one does contain a password.
        secret: bool,
    },
    /// A command that is not repeated this time. If an earlier installation has run it, what takes it back stays known.
    Done(Run),
}

impl Action {
    /// What the record remembers.
    pub fn item(&self) -> Option<Item> {
        Some(match self {
            Action::File { path, keep: true, .. } => Item::Keep(path.clone()),
            Action::File { path, .. } => Item::File(path.clone()),
            #[cfg(unix)]
            Action::Link { path, .. } => Item::File(path.clone()),
            #[cfg(windows)]
            Action::Shortcut(s) => Item::File(s.path.clone()),
            #[cfg(windows)]
            Action::Registry { key, name, .. } => Item::Registry { key: key.clone(), name: name.clone() },
            #[cfg(windows)]
            Action::SearchPath { folder, everyone } => {
                Item::SearchPath { folder: folder.clone(), everyone: *everyone }
            }
            #[cfg(unix)]
            Action::Line { file, text } => Item::Line { file: file.clone(), text: text.clone() },
            Action::Service(s) => Item::Service { name: s.name.clone(), everyone: s.everyone },
            Action::Run { undo, .. } => Item::Undo(undo.clone()?),
            Action::Done(undo) => Item::Undo(undo.clone()),
        })
    }

    /// `owned` lists what an earlier version has created. Returns whether the computer has to be restarted.
    pub fn apply(
        &self,
        journal: &mut Journal,
        items: &mut Vec<Item>,
        owned: &[Item],
        log: &Log,
    ) -> Result<bool> {
        let mut restart = false;
        // Shared things that are there already stay as they are. They only count as ours if we made them, or if another
        // installer did: then they have to stay until the last program that needs them is gone.
        if self.is_present() {
            items.extend(self.item().filter(|i| is_among(i, owned) || self.is_by_installer()));
            return Ok(restart);
        }
        match self {
            Action::File { path, bytes, executable, private, .. } => {
                make_room(journal, path)?;
                retry(|| sys::write_file(path, bytes, *private)).map_err(|e| explain(e, "write", path))?;
                if !private {
                    sys::set_executable(path, *executable).map_err(|e| explain(e, "change", path))?;
                }
            }
            #[cfg(unix)]
            Action::Link { path, target } => {
                make_room(journal, path)?;
                std::os::unix::fs::symlink(target, path).map_err(|e| explain(e, "create", path))?;
            }
            #[cfg(windows)]
            Action::Shortcut(shortcut) => {
                make_room(journal, &shortcut.path)?;
                shortcut.create().with_context(|| format!("cannot create {}", shortcut.path.display()))?;
            }
            #[cfg(windows)]
            Action::Registry { key, name, value } => {
                for new in sys::missing_keys(key) {
                    journal.announce([Change::RegistryKey(new.clone())])?;
                    items.push(Item::RegistryKey(new));
                }
                let before = sys::read_value(key, name);
                journal.announce([Change::Registry { key: key.clone(), name: name.clone(), before }])?;
                sys::write_value(key, name, value).with_context(|| format!("cannot write {key}\\{name}"))?;
            }
            #[cfg(windows)]
            Action::SearchPath { folder, everyone } => {
                journal.announce([Change::SearchPath { folder: folder.clone(), everyone: *everyone }])?;
                sys::add_search_path(folder, *everyone).context("cannot change the search path")?;
            }
            #[cfg(unix)]
            Action::Line { file, text } => {
                journal.announce([Change::Line { file: file.clone(), text: text.clone() }])?;
                sys::add_line(file, text).map_err(|e| explain(e, "write", file))?;
            }
            Action::Service(service) => {
                let before = service.current().context("cannot ask for the service")?;
                let known = self.item().is_some_and(|i| is_among(&i, owned));
                ensure!(
                    before.is_none() || known,
                    "there is already another service called {}",
                    service.name
                );
                journal.announce([Change::Service {
                    name: service.name.clone(),
                    everyone: service.everyone,
                    before,
                }])?;
                service.install().with_context(|| format!("cannot set up the service {}", service.name))?;
            }
            Action::Run { run, undo, optional, folder, shown, .. } => {
                if let Some(undo) = undo {
                    journal.announce([Change::Ran(undo.clone())])?;
                }
                log.write(format!("running {shown}"));
                match run_and_wait(run, folder) {
                    Ok(wanted) => restart = wanted,
                    Err(e) if *optional => log.write(format!("ignored: {e:#}")),
                    Err(e) => return Err(e),
                }
            }
            Action::Done(_) => {}
        }
        let item = self.item();
        if let Some(path) = item.as_ref().and_then(Item::path) {
            sys::give_to_user(path);
        }
        // Commands come first when uninstalling, because they need the files.
        items.extend(item);
        Ok(restart)
    }
}

impl Action {
    /// Commands whose effect the installed version relies on. Undoing an upgrade takes it back, so they are needed
    /// once more, this time with the old files. Those with passwords are not among them, because the journal is a file.
    pub fn again(&self, owned: &[Item]) -> Option<Change> {
        let Action::Run { run, undo: Some(undo), secret: false, .. } = self else { return None };
        owned.contains(&Item::Undo(undo.clone())).then(|| Change::Again(run.clone()))
    }

    /// Takes the effect of a command back while its files are still there. Settings stay.
    pub fn take_back(&self, log: &Log) -> Result<()> {
        let (Action::Run { optional, folder, .. }, Some(undo)) = (self, self.item()) else { return Ok(()) };
        match remove(&undo, folder, false, log) {
            Err(e) if *optional => log.write(format!("ignored: {e:#}")),
            result => return result,
        }
        Ok(())
    }

    fn is_present(&self) -> bool {
        match self {
            Action::File { path, keep: true, .. } => path.symlink_metadata().is_ok(),
            #[cfg(windows)]
            Action::SearchPath { folder, everyone } => sys::has_search_path(folder, *everyone),
            #[cfg(unix)]
            Action::Line { file, text } => sys::has_line(file, text),
            Action::Done(_) => true,
            _ => false,
        }
    }

    /// Whether an installer has made this, no matter which one.
    fn is_by_installer(&self) -> bool {
        match self {
            #[cfg(unix)]
            Action::Line { file, text } => sys::has_marked_line(file, text),
            _ => false,
        }
    }
}

/// Whether one of the other programs needs something as well. That is only possible for lines in files of the system.
pub fn is_shared(item: &Item, others: &[Record]) -> bool {
    matches!(item, Item::Line { .. }) && others.iter().any(|record| record.items.contains(item))
}

/// Whether something is on a list. Windows ignores case in the names of folders, services and registry keys.
pub fn is_among<'a>(item: &Item, items: impl IntoIterator<Item = &'a Item>) -> bool {
    let key = |item: &Item| match item {
        Item::Undo(_) => None,
        named => cfg!(windows).then(|| format!("{named:?}").to_lowercase()),
    };
    let wanted = key(item);
    items.into_iter().any(|other| other == item || (wanted.is_some() && key(other) == wanted))
}

/// Puts an existing file aside, so that a new one can take its place.
fn make_room(journal: &mut Journal, path: &Path) -> Result<()> {
    if path.symlink_metadata().is_err() {
        return journal.announce([Change::NewFile(path.to_owned())]);
    }
    let backup = super::plan::free_name(path);
    journal.announce([Change::Aside { path: path.to_owned(), backup: backup.clone() }])?;
    retry(|| fs::rename(path, &backup)).map_err(|e| explain(e, "replace", path))
}

/// Runs a program without a window. A result other than zero is a failure, except for the two with which programs
/// on Windows ask for a restart of the computer. Returns whether that has happened. What the program writes to its
/// error output explains a failure.
pub fn run_and_wait(run: &Run, folder: &Path) -> Result<bool> {
    let mut command = Command::new(&run.program);
    command.args(&run.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    if folder.is_dir() {
        command.current_dir(folder);
    }
    sys::hide_window(&mut command);
    let mut child = command.spawn().with_context(|| format!("cannot start {}", run.program))?;
    let errors = child.stderr.take().map(Listener::new);
    let status = child.wait().with_context(|| format!("cannot wait for {}", run.program))?;
    let restart = cfg!(windows) && matches!(status.code(), Some(3010 | 1641));
    if status.success() || restart {
        return Ok(restart);
    }
    let failure = format!("{} failed ({status})", run.program);
    let explanation = errors.map(Listener::text).unwrap_or_default();
    ensure!(!explanation.is_empty(), failure);
    Err(Error::new(Reason::Command(explanation)).context(failure))
}

/// Reads what a program writes, so that it never has to wait for that. It may leave others running in the background
/// that keep the connection open, so nobody can wait for the end of it either.
struct Listener {
    heard: Arc<Mutex<Vec<u8>>>,
    end: Receiver<()>,
}

impl Listener {
    /// More than anybody wants to read.
    const LIMIT: usize = 16 << 10;

    fn new(mut stream: impl Read + Send + 'static) -> Self {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let (sender, end) = mpsc::channel();
        let text = heard.clone();
        thread::spawn(move || {
            let mut buffer = [0; 4096];
            while let Ok(len @ 1..) = stream.read(&mut buffer) {
                let mut text = text.lock().unwrap_or_else(|e| e.into_inner());
                text.extend_from_slice(&buffer[..len]);
                // The reason for a failure is at the end.
                let excess = text.len().saturating_sub(Self::LIMIT);
                text.drain(..excess);
            }
            drop(sender);
        });
        Listener { heard, end }
    }

    /// What a program that has ended has written.
    fn text(self) -> String {
        let _ = self.end.recv_timeout(Duration::from_millis(500));
        let heard = self.heard.lock().unwrap_or_else(|e| e.into_inner());
        String::from_utf8_lossy(&heard).trim().to_owned()
    }
}

/// Removes one item of the record from the computer. Commands are told whether settings are deleted as well.
pub fn remove(item: &Item, folder: &Path, delete_settings: bool, log: &Log) -> Result<()> {
    match item {
        Item::File(path) | Item::Keep(path) => remove_file(path).map_err(|e| explain(e, "delete", path)),
        Item::Folder(path) => {
            // Folders with files of the user stay.
            let _ = fs::remove_dir(path);
            Ok(())
        }
        Item::Undo(run) => {
            let unknown = format!("{{{}}}", placeholder::DELETE_SETTINGS);
            let known = |arg: &String| arg.replace(&unknown, if delete_settings { "true" } else { "false" });
            let run = Run { args: run.args.iter().map(known).collect(), ..run.clone() };
            log.write(format!("running {} {:?}", run.program, run.args));
            run_and_wait(&run, folder).map(drop)
        }
        other => sys::remove_item(other),
    }
}
