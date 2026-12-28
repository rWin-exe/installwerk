//! Installing, upgrading, repairing and uninstalling.

pub mod action;
pub mod journal;
pub mod plan;
pub mod reason;

use crate::{
    folders::Folders,
    log::{Log, timestamp},
    requirements,
};
use action::{Action, Setting, is_among};
use anyhow::{Context, Error, Result, ensure};
use installwerk_core::{
    Manifest,
    container::{Damaged, Package, signed_fields},
    manifest::{Command, Kind, Occasion, Run, Scope},
    placeholder,
    record::{Choices, Item, RECORD_FILE, Record, Stage},
    version,
};
use journal::{Journal, remove_file, retry};
use plan::{Plan, PlannedFile};
use reason::{Reason, explain};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

/// The connection to the user interface.
pub trait Observer: Sync {
    fn stage(&self, _stage: Stage) {}
    /// `done` of `total` bytes are finished. A total of zero means that it is not known.
    fn progress(&self, _done: u64, _total: u64) {}
    /// Name of the software that the next stage is about.
    fn about(&self, _name: &str) {}
    /// Asked again and again; `true` undoes everything.
    fn cancelled(&self) -> bool {
        false
    }
}

/// Why an installation did not work out.
#[derive(Debug)]
pub struct Failed {
    pub error: Error,
    /// What could not be undone; empty means that everything is as before.
    pub problems: Vec<String>,
}

impl From<Error> for Failed {
    fn from(error: Error) -> Self {
        Failed { error, problems: Vec::new() }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Done {
    /// Some files are still in use and will be replaced when the computer starts again.
    pub restart: bool,
}

pub struct Installer<'a> {
    pub package: &'a Package,
    /// The program without its package; it stays on the computer as uninstaller.
    pub runtime: &'a Path,
    pub observer: &'a dyn Observer,
    pub log: &'a Log,
}

/// Ending of an old uninstaller that is being replaced.
pub const REPLACED: &str = "iw-old";
/// Name of the uninstaller in the state folder.
pub const UNINSTALLER: &str = if cfg!(windows) { "uninstall.exe" } else { "uninstall" };
/// Its package, where that cannot be attached to the program.
pub const UNINSTALLER_LOOKS: &str = "uninstall.pack";

/// The record of an installed program, looked up in all scopes the installer can use.
pub fn installed(manifest: &Manifest) -> Result<Option<Record>> {
    for scope in &manifest.install.scopes {
        let state = Folders::new(*scope, PathBuf::new()).state(&manifest.app.id);
        if let Some(record) = Record::load(&state)? {
            return Ok(Some(record));
        }
    }
    Ok(None)
}

impl Installer<'_> {
    fn manifest(&self) -> &Manifest {
        &self.package.manifest
    }

    /// What an installation would do right now.
    pub fn plan(&self, choices: &Choices) -> Result<Plan> {
        let state = Folders::new(choices.scope, choices.folder.clone()).state(&self.manifest().app.id);
        let previous = Record::load(&state)?;
        if let Some(record) = &previous {
            self.check_version(record)?;
        }
        let choices = &with_known_folder(choices, previous.as_ref());
        let actions = self.actions(choices, &state, previous.as_ref())?;
        Plan::new(&self.setting(choices, &state), previous.as_ref(), &Record::others(&state), &actions)
    }

    fn setting<'a>(&'a self, choices: &'a Choices, state: &Path) -> Setting<'a> {
        Setting::new(self.manifest(), choices, state.to_owned())
    }

    /// Whether a command runs this time. The program is new, another version replaces it, or it is repaired.
    fn is_due(&self, command: &Command, setting: &Setting, previous: Option<&Record>) -> bool {
        let Some(record) = previous else { return command.on != Occasion::Upgrade };
        // A part that is chosen later is new as well. Those that nobody can leave out belong to the program itself.
        let manifest = self.manifest();
        let required = manifest.components.iter().filter(|c| c.required).map(|c| c.id.clone());
        let components = record.choices.components.iter().cloned().chain(required).collect();
        let new = !command.when.allows(setting.platform, &components, &record.choices.options);
        match command.on {
            Occasion::Both => true,
            Occasion::Install => new,
            Occasion::Upgrade => !new && record.app.version != manifest.app.version,
        }
    }

    /// Commands that run before any file is copied.
    fn first_actions(
        &self,
        choices: &Choices,
        state: &Path,
        previous: Option<&Record>,
    ) -> Result<Vec<Action>> {
        let setting = self.setting(choices, state);
        let due = |c: &Command| self.is_due(c, &setting, previous);
        commands(&setting, |c| c.before && setting.allows(&c.when), due)
    }

    /// Commands of parts that have been deselected. Their effect is still there and has to go with the files.
    fn dropped(&self, choices: &Choices, state: &Path, owned: &[Item]) -> Result<Vec<Action>> {
        let setting = self.setting(choices, state);
        let mut actions = commands(&setting, |c| c.undo.is_some() && !setting.allows(&c.when), |_| true)?;
        actions.retain(|a| a.item().is_some_and(|i| owned.contains(&i)));
        Ok(actions)
    }

    /// Everything besides the files of the package, in the order in which it is done.
    pub fn actions(&self, choices: &Choices, state: &Path, previous: Option<&Record>) -> Result<Vec<Action>> {
        let setting = self.setting(choices, state);
        let mut actions = self.filled_files(&setting)?;
        actions.extend(crate::sys::integrate(&setting, &mut |data| self.package.read(data))?);
        // This version may describe a command in another way. What an earlier one has done stays as it was recorded.
        let known = undos(&setting, |_| true)?;
        let once = previous.iter().flat_map(|record| &record.once).filter(|undo| !known.contains(undo));
        actions.extend(once.cloned().map(Action::Done));
        let due = |c: &Command| self.is_due(c, &setting, previous);
        actions.extend(commands(&setting, |c| !c.before && setting.allows(&c.when), due)?);
        Ok(actions)
    }

    /// Files whose placeholders are replaced on this computer, for example by the answers of the user.
    fn filled_files(&self, setting: &Setting) -> Result<Vec<Action>> {
        let mine = self.manifest().entries.iter().filter(|e| e.fill && setting.allows(&e.when));
        mine.filter_map(|entry| Some((entry, entry.data.as_ref()?)))
            .map(|(entry, data)| {
                let text =
                    String::from_utf8(self.package.read(data)?).context("only texts can be filled in")?;
                let ending = entry.path.rsplit('.').next().unwrap_or_default().to_lowercase();
                let mut secret = false;
                let text = placeholder::expand_known(&text, |name| {
                    let id = name.strip_prefix("answer:");
                    let question = self.manifest().questions().find(|q| Some(q.id.as_str()) == id);
                    secret |= question.is_some_and(|q| q.kind == Kind::Password);
                    Some(placeholder::escape_for(&ending, &setting.folders.value(name)?))
                });
                // A program for everyone is started by everyone, so everyone has to be able to read it.
                let private = secret && !setting.everyone();
                Ok(Action::File {
                    path: setting.folders.resolve(&entry.path)?,
                    bytes: text.into_bytes(),
                    executable: entry.executable,
                    private,
                    keep: entry.keep,
                })
            })
            .collect()
    }

    fn check_version(&self, record: &Record) -> Result<()> {
        let older = version::compare(&self.manifest().app.version, &record.app.version) == Ordering::Less;
        ensure!(!older || self.manifest().install.allow_downgrade, Reason::Newer(record.app.version.clone()));
        Ok(())
    }

    /// Installs, upgrades or repairs, depending on what is there. On failure everything is undone.
    pub fn install(&self, choices: &Choices) -> Result<Done, Failed> {
        let app = &self.manifest().app;
        self.observer.stage(Stage::Prepare);
        self.log.write(format!("installing {} {} to {}", app.name, app.version, choices.folder.display()));
        self.log.write(format!("choices: {:?}", choices.without_secrets(self.manifest())));
        let state = Folders::new(choices.scope, choices.folder.clone()).state(&app.id);
        let mut journal = Journal::open(&state, self.log)?;
        let result = self.run(choices, &state, &mut journal).and_then(|finished| {
            journal.commit()?;
            Ok(finished)
        });
        match result {
            Ok(Finished { plan, old, folder, restart }) => {
                let left = journal.clean_up(self.log);
                self.remove_old_items(&plan, &old, &state, &folder);
                // The system updates its lists only as long as the folders exist.
                let touched = [old, plan.items].concat();
                crate::sys::refresh(&touched);
                remove_folders(plan.old_folders.iter());
                crate::sys::remove_caches(&touched);
                remove_folders(plan.old_folders.iter());
                self.log.write("finished");
                // The old uninstaller may still run, because it has started this update. That alone is no
                // reason to restart the computer.
                Ok(Done { restart: restart || left.iter().any(|p| !p.starts_with(&state)) })
            }
            Err(error) => {
                self.log.write(format!("failed: {error:#}"));
                self.observer.stage(Stage::Undo);
                let problems = journal.undo(self.log);
                if problems.is_empty() {
                    let _ = journal.remove();
                    self.log.write("all changes undone");
                }
                Err(Failed { error, problems })
            }
        }
    }

    fn run(&self, choices: &Choices, state: &Path, journal: &mut Journal) -> Result<Finished> {
        let start = SystemTime::now();
        requirements::ensure_system(&self.manifest().requirements)?;
        let previous = Record::load(state)?;
        if let Some(record) = &previous {
            self.check_version(record)?;
            self.log.write(format!("version {} is installed", record.app.version));
        }
        let choices = &with_known_folder(choices, previous.as_ref());
        let actions = self.actions(choices, state, previous.as_ref())?;
        let others = Record::others(state);
        let mut plan = Plan::new(&self.setting(choices, state), previous.as_ref(), &others, &actions)?;
        plan.check_space(&choices.folder)?;
        self.log.write(format!(
            "{} files to write, {} unchanged, {} obsolete",
            plan.files.len(),
            plan.unchanged,
            plan.obsolete.len()
        ));

        let mut restart =
            requirements::provide(&self.setting(choices, state), self.package, self.observer, self.log)?;
        self.checkpoint()?;
        self.observer.stage(Stage::Prepare);

        // Changes are undone in reverse order. What is announced before the files happens when they are back.
        let owned = previous.as_ref().map_or(&[][..], |r| &r.items);
        let dropped = self.dropped(choices, state, owned)?;
        journal.announce(actions.iter().chain(&dropped).filter_map(|a| a.again(owned)))?;
        journal.announce(plan.changes())?;
        self.checkpoint()?;

        // Services hold on to their files, and commands may prepare the ground.
        let mut stopped = Vec::new();
        for item in owned {
            if let Item::Service { name, everyone } = item
                && crate::sys::is_service_running(name, *everyone)
            {
                stopped.extend(crate::sys::is_service_awake(name, *everyone).then_some(item));
                journal.announce([journal::Change::Stopped { name: name.clone(), everyone: *everyone }])?;
                crate::sys::stop_service(name, *everyone).with_context(|| format!("cannot stop {name}"))?;
            }
        }
        for action in self.first_actions(choices, state, previous.as_ref())? {
            restart |= action.apply(journal, &mut plan.items, owned, self.log)?;
            self.checkpoint()?;
        }

        for action in dropped.iter().rev() {
            action.take_back(self.log)?;
            self.checkpoint()?;
        }

        self.observer.stage(Stage::Files);
        for aside in &plan.in_the_way {
            put_aside(&aside.path, Some(&aside.backup))?;
            self.checkpoint()?;
        }
        for folder in &plan.folders {
            let programs = choices.scope == Scope::Machine && choices.folder.starts_with(folder);
            match crate::sys::create_folder(folder, programs) {
                // Another installer needs the same folder and was faster. Programs for everyone are different: only a
                // folder of our own is safe from others.
                Err(e) if e.kind() == ErrorKind::AlreadyExists && !programs && folder.is_dir() => {}
                result => result.map_err(|e| explain(e, "create", folder))?,
            }
            self.checkpoint()?;
        }
        self.write_files(&plan)?;
        for link in &plan.links {
            put_aside(&link.path, link.backup.as_deref())?;
            crate::sys::create_link(&link.target, &link.path)
                .map_err(|e| explain(e, "create", &link.path))?;
            self.checkpoint()?;
        }

        self.observer.stage(Stage::System);
        // Keys that an earlier version created are still ours. They come before the values, so that
        // uninstalling deletes them after the values.
        plan.items.extend(owned.iter().filter(|i| matches!(i, Item::RegistryKey(_))).cloned());
        for action in &actions {
            restart |= action.apply(journal, &mut plan.items, owned, self.log)?;
            self.checkpoint()?;
        }
        // Not every service starts by itself, but whoever has started this one still wants it.
        for item in stopped.into_iter().filter(|item| is_among(item, &plan.items)) {
            if let Item::Service { name, everyone } = item
                && !crate::sys::is_service_awake(name, *everyone)
            {
                crate::sys::start_service(name, *everyone)
                    .with_context(|| format!("cannot start {name} again"))?;
            }
        }
        restart |= crate::sys::wants_restart(start);
        for aside in &plan.obsolete {
            put_aside(&aside.path, Some(&aside.backup))?;
            self.checkpoint()?;
        }

        self.observer.stage(Stage::Cleanup);
        self.remember(choices, state, &plan, journal)?;
        self.checkpoint()?;
        let folder = choices.folder.clone();
        Ok(Finished { plan, old: previous.map(|r| r.items).unwrap_or_default(), folder, restart })
    }

    /// Integrations of the old version that the new one no longer has. The new version is valid already, so
    /// problems are only noted.
    fn remove_old_items(&self, plan: &Plan, old: &[Item], state: &Path, folder: &Path) {
        let others = Record::others(state);
        let new: Vec<&Item> = plan.items.iter().filter(|i| i.path().is_none()).collect();
        for item in old.iter().rev().filter(|i| i.path().is_none() && !is_among(i, new.iter().copied())) {
            // The new version has replaced the commands, and those of deselected parts are taken back already.
            if matches!(item, Item::Undo(_)) || action::is_shared(item, &others) {
                continue;
            }
            self.log.write(format!("removing {item:?}"));
            if let Err(e) = action::remove(item, folder, false, self.log) {
                self.log.write(format!("not removed: {e:#}"));
            }
        }
        // Keys that are empty now; all others stay as they are.
        for item in old.iter().rev().filter(|i| matches!(i, Item::RegistryKey(_))) {
            let _ = action::remove(item, folder, false, self.log);
        }
    }

    fn checkpoint(&self) -> Result<()> {
        ensure!(!self.observer.cancelled(), Reason::Cancelled);
        Ok(())
    }

    /// Writes all files in the order of the package, so that every block is unpacked only once.
    fn write_files(&self, plan: &Plan) -> Result<()> {
        let mut done = 0;
        let mut start = 0;
        self.observer.progress(0, plan.bytes);
        while start < plan.files.len() {
            let group = plan.files[start].data.group;
            let len = plan.files[start..].iter().take_while(|f| f.data.group == group).count();
            let files = &plan.files[start..start + len];
            let mut wanted: Vec<_> = files.iter().map(|f| &f.data).collect();
            wanted.dedup();
            let mut reader = self.package.read_group(group, &wanted)?;
            let mut written: Option<&PlannedFile> = None;
            for file in files {
                put_aside(&file.path, file.backup.as_deref())?;
                match written {
                    // The package contains identical files only once.
                    Some(same) if same.data == file.data => {
                        fs::copy(&same.path, &file.path).map_err(|e| explain(e, "write", &file.path))?;
                        done += file.data.size;
                    }
                    _ => {
                        let mut out = retry(|| File::create_new(&file.path))
                            .map_err(|e| explain(e, "create", &file.path))?;
                        reader.read(&file.data, &mut |bytes| {
                            // Small steps keep the progress smooth and cancelling immediate.
                            for part in bytes.chunks(1 << 20) {
                                self.checkpoint()?;
                                out.write_all(part).map_err(|e| explain(e, "write", &file.path))?;
                                done += part.len() as u64;
                                self.observer.progress(done, plan.bytes);
                            }
                            Ok(())
                        })?;
                        written = Some(file);
                    }
                }
                crate::sys::set_executable(&file.path, file.executable)
                    .map_err(|e| explain(e, "change", &file.path))?;
                self.observer.progress(done, plan.bytes);
                self.checkpoint()?;
            }
            start += len;
        }
        Ok(())
    }

    /// Leaves uninstaller and record on the computer.
    fn remember(&self, choices: &Choices, state: &Path, plan: &Plan, journal: &mut Journal) -> Result<()> {
        let manifest = self.manifest();
        let known = manifest.components.iter().map(|c| &c.id).chain(manifest.options.iter().map(|o| &o.id));
        let repeated = undos(&self.setting(choices, state), |c| c.on != Occasion::Install)?;
        let once = plan.items.iter().filter_map(|item| match item {
            Item::Undo(undo) if !repeated.contains(undo) => Some(undo.clone()),
            _ => None,
        });
        let record = Record {
            app: manifest.app.clone(),
            choices: choices.without_secrets(manifest),
            known: known.cloned().collect(),
            installed_at: timestamp(SystemTime::now()),
            // Folders above the record come first, so that uninstalling deletes them last.
            items: journal.new_folders.iter().cloned().map(Item::Folder).chain(plan.items.clone()).collect(),
            once: once.collect(),
        };
        // Inside of application bundles the package is a separate file; then the whole program is the runtime.
        let separate = self.package.path() != self.runtime;
        let len = if separate { u64::MAX } else { self.package.runtime_len() };
        let mut runtime = Vec::new();
        File::open(self.runtime)
            .and_then(|f| f.take(len).read_to_end(&mut runtime))
            .context("cannot read the installer")?;
        let mut looks = manifest.uninstaller.as_ref().map(|p| self.package.read(p)).transpose()?;
        if !separate {
            runtime.extend(looks.take().unwrap_or_default());
        }
        if let Some(signature) = &manifest.uninstaller_signature {
            // It was signed on its own. Signing the installer has changed these places since.
            let signature = self.package.read(signature)?;
            let (checksum, directory) =
                signed_fields(&runtime).context("the head of the program is damaged")?;
            runtime[checksum..checksum + 4].copy_from_slice(&signature[..4]);
            runtime[directory..directory + 8].copy_from_slice(&signature[4..12]);
            runtime.extend(&signature[12..]);
        }
        let files = [
            Some((UNINSTALLER, runtime)),
            looks.map(|l| (UNINSTALLER_LOOKS, l)),
            Some((RECORD_FILE, record.to_bytes())),
        ];
        for (name, bytes) in files.into_iter().flatten() {
            let path = state.join(name);
            replace(journal, &path, &bytes)?;
            crate::sys::set_executable(&path, name == UNINSTALLER)
                .map_err(|e| explain(e, "change", &path))?;
            self.checkpoint()?;
        }
        Ok(())
    }
}

/// A new installation, before the old one is cleaned up.
struct Finished {
    plan: Plan,
    /// What the old version had created.
    old: Vec<Item>,
    /// Where the program is now.
    folder: PathBuf,
    /// Software of others or a command wants the computer to be restarted.
    restart: bool,
}

/// The same folder can have several names: Windows and macOS ignore case, and links lead to it as well. Whoever chooses
/// another name of the present folder does not want to move the program, so the known one remains.
fn with_known_folder(choices: &Choices, previous: Option<&Record>) -> Choices {
    let place = |folder: &Path| crate::sys::identity(&folder.canonicalize().ok()?);
    let known = previous.map(|r| &r.choices.folder);
    let same = |known: &&PathBuf| place(known).is_some_and(|p| place(&choices.folder) == Some(p));
    let folder = known.filter(same).unwrap_or(&choices.folder).clone();
    Choices { folder, ..choices.clone() }
}

/// The wanted commands. Those that are not due only stay known with what takes them back.
fn commands(
    setting: &Setting,
    wanted: impl Fn(&Command) -> bool,
    due: impl Fn(&Command) -> bool,
) -> Result<Vec<Action>> {
    let mine = setting.manifest.commands.iter().filter(|c| wanted(c));
    let passwords = setting.manifest.questions().filter(|q| q.kind == Kind::Password);
    let passwords: Vec<String> = passwords.map(|q| format!("{{answer:{}}}", q.id)).collect();
    let actions = mine.map(|command| {
        let undo = command.undo.as_ref().map(|u| setting.run(u)).transpose()?;
        if !due(command) {
            return Ok(undo.map(Action::Done));
        }
        Ok(Some(Action::Run {
            secret: command.run.args.iter().any(|arg| passwords.iter().any(|p| arg.contains(p))),
            run: setting.run(&command.run)?,
            undo,
            optional: command.optional,
            folder: setting.choices.folder.clone(),
            shown: format!("{} {}", command.run.program, command.run.args.join(" ")),
        }))
    });
    actions.filter_map(Result::transpose).collect()
}

/// What takes the wanted commands back.
fn undos(setting: &Setting, wanted: impl Fn(&Command) -> bool) -> Result<Vec<Run>> {
    let mine = setting.manifest.commands.iter().filter(|c| wanted(c));
    mine.filter_map(|c| c.undo.as_ref()).map(|undo| setting.run(undo)).collect()
}

/// Deletes folders that are empty. Those with files of the user stay.
fn remove_folders(folders: impl Iterator<Item = impl AsRef<Path>>) {
    for folder in folders {
        let _ = fs::remove_dir(folder);
    }
}

/// Moves an existing file out of the way.
fn put_aside(path: &Path, backup: Option<&Path>) -> Result<()> {
    match backup {
        Some(backup) => retry(|| fs::rename(path, backup)).map_err(|e| explain(e, "replace", path)),
        None => Ok(()),
    }
}

/// Writes a single file through the journal.
fn replace(journal: &mut Journal, path: &Path, bytes: &[u8]) -> Result<()> {
    if path.symlink_metadata().is_ok() {
        let backup = path.with_extension(REPLACED);
        remove_file(&backup).map_err(|e| explain(e, "replace", &backup))?;
        journal.announce([journal::Change::Aside { path: path.to_owned(), backup: backup.clone() }])?;
        put_aside(path, Some(&backup))?;
    } else {
        journal.announce([journal::Change::NewFile(path.to_owned())])?;
    }
    retry(|| fs::write(path, bytes)).map_err(|e| explain(e, "write", path))
}

/// Programs of an installed version that are still open. Only the exact file counts, never a similar name.
/// Services do not: nobody sees them, so nobody could close them. The installation or one of its commands stops them.
pub fn open_programs(record: &Record) -> Vec<(u32, PathBuf)> {
    let key = |p: &Path| {
        let text = p.to_string_lossy().into_owned();
        if cfg!(windows) { text.to_lowercase() } else { text }
    };
    // Unix reports the real place of a program, even if it was started through a link to its folder.
    let mut real: BTreeMap<&Path, PathBuf> = BTreeMap::new();
    let mut files = BTreeSet::new();
    for path in record.items.iter().filter_map(|i| if let Item::File(p) = i { Some(p) } else { None }) {
        files.insert(key(path));
        if let (true, Some(folder), Some(name)) = (cfg!(unix), path.parent(), path.file_name()) {
            let folder = real
                .entry(folder)
                .or_insert_with(|| folder.canonicalize().unwrap_or_else(|_| folder.to_owned()));
            files.insert(key(&folder.join(name)));
        }
    }
    let own = std::process::id();
    let mut open = crate::sys::processes();
    open.retain(|(id, path)| *id != own && files.contains(&key(path)));
    if !open.is_empty() {
        let mine = record.items.iter().filter_map(|i| match i {
            Item::Service { name, .. } => Some(name.as_str()),
            _ => None,
        });
        let services = crate::sys::service_processes(&mine.collect::<Vec<_>>());
        open.retain(|(id, _)| !services.contains(id));
    }
    open
}

/// Asks open programs to close and waits until they have done so. They may ask themselves what to do with unsaved work.
/// With `force` they are ended without asking. Returns whether all of them are closed.
pub fn close_programs(record: &Record, force: bool, log: &Log) -> bool {
    for (id, path) in open_programs(record) {
        log.write(format!("closing {} ({id}), by force: {force}", path.display()));
        crate::sys::end_process(id, force);
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(if force { 5 } else { 10 }) {
        if open_programs(record).is_empty() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Removes an installed program. Nothing stops this halfway: whatever cannot be deleted is returned.
pub fn uninstall(
    state: &Path,
    delete_settings: bool,
    observer: &dyn Observer,
    log: &Log,
) -> Result<Vec<PathBuf>> {
    // Finishes or undoes an interrupted installation first and locks out others. Only then it is certain what is there.
    let journal = Journal::open(state, log)?;
    let Some(record) = Record::load(state)? else {
        log.write("nothing is installed any more");
        journal.remove()?;
        return Ok(Vec::new());
    };
    log.write(format!("removing {} {}", record.app.name, record.app.version));
    observer.stage(Stage::Files);
    let others = Record::others(state);
    let mut left = Vec::new();
    let total = record.items.len() as u64;
    for (done, item) in record.items.iter().rev().enumerate() {
        observer.progress(done as u64, total);
        if let (Item::Keep(path), false) = (item, delete_settings) {
            log.write(format!("keeping {}", path.display()));
            continue;
        }
        // Folders come last, when the system has updated its lists.
        if matches!(item, Item::Folder(_)) {
            continue;
        }
        if action::is_shared(item, &others) {
            log.write(format!("another program still needs {item:?}"));
            continue;
        }
        if let Err(e) = action::remove(item, &record.choices.folder, delete_settings, log) {
            log.write(format!("not removed: {e:#}"));
            match item.path() {
                Some(path) if !crate::sys::delete_later(path) => left.push(path.to_owned()),
                _ => {}
            }
        }
    }
    observer.stage(Stage::Cleanup);
    let uninstaller = state.join(UNINSTALLER);
    // Windows does not delete running programs, and the uninstaller usually is one.
    if uninstaller.exists()
        && let Err(e) = fs::remove_file(&uninstaller).or_else(|_| crate::sys::discard_program(&uninstaller))
    {
        log.write(format!("cannot delete {}: {e}", uninstaller.display()));
    }
    let _ = remove_file(&state.join(UNINSTALLER_LOOKS));
    // What this person was told about updates.
    let personal = Folders::new(Scope::User, PathBuf::new()).state(&record.app.id);
    for folder in [state, &personal] {
        let _ = remove_file(&folder.join(crate::update::MEMORY_FILE));
    }
    let _ = remove_file(&uninstaller.with_extension(REPLACED));
    if personal != state {
        let _ = fs::remove_dir(&personal);
    }
    // Too much is gone already to call this a failure that changed nothing.
    let file = state.join(RECORD_FILE);
    if let Err(e) = remove_file(&file) {
        log.write(format!("cannot delete {}: {e}", file.display()));
        left.push(file);
    }
    if let Err(e) = journal.remove() {
        log.write(format!("{e:#}"));
    }
    crate::sys::refresh(&record.items);
    let folders = || record.items.iter().rev().filter_map(Item::folder);
    remove_folders(folders());
    crate::sys::remove_caches(&record.items);
    remove_folders(folders());
    observer.progress(total, total);
    log.write("finished");
    Ok(left)
}

/// Checks every file in the package.
pub fn verify(package: &Package) -> Result<()> {
    for data in package.manifest.requirements.software.iter().filter_map(|s| s.data.as_ref()) {
        package.read(data)?;
    }
    extract_each(package, &mut |_| Ok(None))
}

/// Unpacks the package without installing anything.
pub fn extract(package: &Package, folder: &Path) -> Result<()> {
    extract_each(package, &mut |template| {
        // `{app}` becomes the folder itself, the others get folders of their own.
        let relative = placeholder::expand(template, |name| match name {
            "app" => Some(String::new()),
            other => Some(other.replace(':', "-")),
        })?;
        let relative: PathBuf = Path::new(&relative)
            .components()
            .filter(|c| matches!(c, std::path::Component::Normal(_)))
            .collect();
        Ok(Some(folder.join(relative)))
    })
}

fn extract_each(package: &Package, place: &mut dyn FnMut(&str) -> Result<Option<PathBuf>>) -> Result<()> {
    let mut entries: Vec<_> =
        package.manifest.entries.iter().filter_map(|e| Some((e, e.data.as_ref()?))).collect();
    entries.sort_by_key(|(_, data)| data.order());
    for group in 0..package.manifest.groups.len() {
        let mine: Vec<_> = entries.iter().filter(|(_, d)| d.group == group).collect();
        let mut wanted: Vec<_> = mine.iter().map(|(_, d)| *d).collect();
        wanted.dedup();
        let mut reader = package.read_group(group, &wanted)?;
        let mut last: Option<(&installwerk_core::manifest::Data, Option<PathBuf>)> = None;
        for (entry, data) in mine {
            let target = place(&entry.path)?;
            if let Some(parent) = target.as_ref().and_then(|t| t.parent()) {
                fs::create_dir_all(parent).map_err(|e| explain(e, "create", parent))?;
            }
            match (&last, &target) {
                (Some((same, Some(from))), Some(to)) if *same == *data => {
                    fs::copy(from, to).map_err(|e| explain(e, "write", to))?;
                }
                (Some((same, _)), _) if *same == *data => {}
                _ => {
                    let mut out = match &target {
                        Some(path) => Some(File::create(path).map_err(|e| explain(e, "create", path))?),
                        None => None,
                    };
                    reader.read(data, &mut |bytes| {
                        if let Some(out) = &mut out {
                            out.write_all(bytes)?;
                        }
                        Ok(())
                    })?;
                }
            }
            if let Some(path) = &target {
                crate::sys::set_executable(path, entry.executable).map_err(|e| explain(e, "change", path))?;
            }
            last = Some((data, target));
        }
    }
    Ok(())
}

/// Whether an error means that the download is broken.
pub fn is_damaged(error: &Error) -> bool {
    error.is::<Damaged>() || error.chain().any(|e| e.is::<Damaged>())
}
