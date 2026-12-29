//! `installwerk test`: installs, repairs, upgrades and removes a program on trial, and tells what is left behind.
//!
//! Nothing here knows how installers work inside. It only uses what everybody can: their documented options and the
//! record of the installation. So older versions can be tried as well.

#[cfg(windows)]
mod registry;
mod state;

use anyhow::{Context, Result, bail, ensure};
use installwerk_core::{
    Manifest, Os, Platform,
    container::{Package, file_hash},
    manifest::Scope,
    record::{Item, Record},
};
use state::{Changes, Place, State, outermost, own_names, usual_places};
use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

/// What to try.
#[derive(Debug, Default)]
pub struct Order {
    pub installers: Vec<PathBuf>,
    /// An older version, to try the upgrade as well.
    pub from: Option<PathBuf>,
    pub scope: Option<Scope>,
    /// Passed on to the installers.
    pub options: Vec<OsString>,
}

/// Returns whether nothing is wrong with the installers for this system.
pub fn run(order: &Order) -> Result<bool> {
    let mut fine = true;
    let mut tried = 0;
    for file in &order.installers {
        let folder = tempfile::tempdir().context("cannot create a temporary folder")?;
        let setup = prepare(file, folder.path())?;
        let package = find_package(&setup).with_context(|| file.display().to_string())?;
        let platform = package.manifest.platform.unwrap_or(Platform::current());
        if !platform.runs_on(Platform::current()) {
            println!("{}: skipped, because it is for {platform}", file.display());
            continue;
        }
        let from = order.from.as_ref().map(|old| prepare(old, folder.path())).transpose()?;
        println!("{} {} ({})", package.manifest.app.name, package.manifest.app.version, file.display());
        fine &= Trial::new(order, package.manifest, setup, from, folder)?.run()?;
        tried += 1;
    }
    ensure!(tried > 0, "none of these installers is for this system ({})", Platform::current());
    Ok(fine)
}

/// The program to start. On macOS it is inside of an application, usually in an archive. Downloaded files may not have
/// the right to be started yet.
fn prepare(file: &Path, folder: &Path) -> Result<PathBuf> {
    ensure!(file.exists(), "there is no file {}", file.display());
    let file = std::path::absolute(file)?;
    let is = |ending: &str| file.extension().is_some_and(|e| e.eq_ignore_ascii_case(ending));
    if is("app") {
        return Ok(file.join("Contents/MacOS/installer"));
    }
    if is("zip") && cfg!(target_os = "macos") {
        let unpacked = tempfile::tempdir_in(folder)?.keep();
        let status = Command::new("ditto").args(["-x", "-k"]).arg(&file).arg(&unpacked).status()?;
        ensure!(status.success(), "{} cannot be unpacked", file.display());
        let mut entries = fs::read_dir(&unpacked)?.flatten().map(|entry| entry.path());
        let bundle = entries.find(|path| path.extension().is_some_and(|e| e == "app"));
        let bundle = bundle.with_context(|| format!("{} contains no installer", file.display()))?;
        return Ok(bundle.join("Contents/MacOS/installer"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if file.is_file() && file.metadata()?.permissions().mode() & 0o100 == 0 {
            let copy = tempfile::tempdir_in(folder)?.keep().join(file.file_name().unwrap_or_default());
            fs::copy(&file, &copy).with_context(|| format!("cannot copy {}", file.display()))?;
            fs::set_permissions(&copy, fs::Permissions::from_mode(0o755))?;
            return Ok(copy);
        }
    }
    Ok(file)
}

fn find_package(setup: &Path) -> Result<Package> {
    let beside = setup.parent().unwrap_or(setup).join("../Resources/installer.pack");
    let found = match Package::open(setup)? {
        None if beside.is_file() => Package::open(&beside)?,
        found => found,
    };
    let ending = setup.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let is_package = ["msi", "deb", "rpm", "zst", "xbps", "eopkg", "pisi", "tar", "txz", "apk", "pkg"]
        .contains(&ending.as_str());
    found.context(if is_package {
        "the system itself installs this package. Only installers can be tried"
    } else {
        "this is no installer that was made with Installwerk"
    })
}

/// How a program has ended.
struct Answer {
    code: Option<i32>,
    said: String,
    complained: String,
    duration: Duration,
}

struct Trial<'a> {
    order: &'a Order,
    manifest: Manifest,
    setup: PathBuf,
    from: Option<PathBuf>,
    /// For everything that is only needed during the trial.
    folder: TempDir,
    /// A personal folder of its own, so that the real one stays out of it.
    home: Option<PathBuf>,
    scope: Scope,
    places: Vec<Place>,
    before: State,
    /// Whether a program is installed that has to go, whatever happens.
    installed: bool,
    problems: usize,
}

impl<'a> Trial<'a> {
    fn new(
        order: &'a Order,
        manifest: Manifest,
        setup: PathBuf,
        from: Option<PathBuf>,
        folder: TempDir,
    ) -> Result<Self> {
        let usual = manifest.install.scopes.first().copied().unwrap_or_default();
        let scope = order.scope.unwrap_or(usual);
        // Windows does not ask programs where the personal folder is. On Linux, the same goes for services of a person.
        let possible = match Os::current() {
            Os::Windows => false,
            Os::Macos => true,
            Os::Linux | Os::Freebsd => manifest.services.is_empty(),
        };
        let home = (possible && scope == Scope::User).then(|| folder.path().join("home"));
        if let Some(home) = &home {
            // Everybody has these folders, and commands may rely on them.
            let usual: &[&str] = match Os::current() {
                Os::Macos => &["Library/Application Support", "Library/Preferences"],
                _ => &[".config", ".local/share"],
            };
            for name in usual.iter().chain(&["Desktop", "Documents"]) {
                fs::create_dir_all(home.join(name))?;
            }
        }
        Ok(Trial {
            order,
            manifest,
            setup,
            from,
            folder,
            home,
            scope,
            places: Vec::new(),
            before: State::default(),
            installed: false,
            problems: 0,
        })
    }

    fn run(mut self) -> Result<bool> {
        let result = self.steps();
        // Whatever has gone wrong, nobody wants to find the program on this computer later.
        if self.installed {
            let _ = self.uninstall();
        }
        result?;
        println!();
        match self.problems {
            0 => println!("The installer is fine."),
            1 => println!("The installer has a problem."),
            n => println!("The installer has {n} problems."),
        }
        Ok(self.problems == 0)
    }

    fn steps(&mut self) -> Result<()> {
        let answer = self.start(&self.setup, &["--verify"])?;
        if answer.code != Some(0) {
            self.problem("The file is damaged:", &lines(&answer.complained));
            return Ok(());
        }
        self.ok("The file is complete and undamaged.");
        self.keep_clear()?;
        let from = self.from.clone();
        self.places = match &self.home {
            Some(home) => vec![Place::whole(home)],
            None => {
                self.note("It is tried on this very computer. Only the usual places are watched.");
                usual_places(self.scope, &self.personal_folder(), &own_names(&self.manifest))
            }
        };
        let Some(answer) = self.plan()? else { return Ok(()) };
        self.places.extend(watched_folder(&answer));
        self.before = self.state();

        if !self.install(&self.setup.clone(), "Installed")? {
            return Ok(());
        }
        let fresh = self.state();
        self.repair(&fresh)?;
        if !self.remove()? {
            return Ok(());
        }
        match from {
            Some(old) => self.upgrade(&old, &fresh),
            None => Ok(()),
        }
    }

    /// The trial ends with uninstalling, so it must not meet a real installation.
    fn keep_clear(&self) -> Result<()> {
        if let Some((_, record)) = self.record()? {
            bail!(
                "{} {} is installed on this computer, in {}. The trial would remove it, so uninstall it first or use \
                 another computer.",
                record.app.name,
                record.app.version,
                record.choices.folder.display()
            );
        }
        Ok(())
    }

    /// Asks the installer what it is going to do. `None` if it cannot do it.
    fn plan(&mut self) -> Result<Option<String>> {
        let answer = self.start(&self.setup, &["--dry-run"])?;
        if answer.code != Some(0) {
            self.failure("The installer refuses to work:", &answer);
            return Ok(None);
        }
        // Something is there although the program is not installed, for example the settings of a developer.
        let taken = |line: &&str| line.starts_with("replace ") || line.starts_with("delete ");
        let mut there: Vec<&str> = answer.said.lines().filter(taken).collect();
        let last = answer.said.lines().last().unwrap_or_default();
        let unchanged =
            last.split(", ").nth(1).and_then(|text| text.split(' ').next()?.parse::<usize>().ok());
        if unchanged.is_some_and(|n| n > 0) {
            there.push("files with the right contents or settings");
        }
        ensure!(
            there.is_empty(),
            "some files of the program are here already, and the trial would delete them:\n  {}\nMove them away or use \
             another computer.",
            there.join("\n  ")
        );
        for software in answer.said.lines().filter_map(|line| line.strip_prefix("install ")) {
            self.note(&format!("{} is installed as well and stays.", software.trim()));
        }
        Ok(Some(answer.said))
    }

    /// Returns whether the program is installed.
    fn install(&mut self, setup: &Path, what: &str) -> Result<bool> {
        self.installed = true;
        let answer = self.start(setup, &["--silent"])?;
        if !matches!(answer.code, Some(0 | 10)) {
            self.failure("The installation has failed:", &answer);
            // It should have undone everything itself.
            self.installed = self.record()?.is_some();
            if !self.installed {
                self.compare("After the failure, ")?;
            }
            return Ok(false);
        }
        let Some((_, record)) = self.record()? else {
            self.installed = false;
            self.problem("The installer has reported success, but the program is not installed.", &[]);
            return Ok(false);
        };
        let files = record.items.iter().filter(|i| matches!(i, Item::File(_) | Item::Keep(_)));
        let folder = self.shown(&record.choices.folder.display().to_string());
        self.ok(&format!(
            "{what} {} in {}: {} files, the program is in {folder}",
            record.app.version,
            seconds(answer.duration),
            files.count()
        ));
        if answer.code == Some(10) {
            self.note("The computer has to be restarted afterwards.");
        }
        let missing: Vec<String> =
            record.items.iter().filter_map(Item::path).filter(|p| !exists(p)).map(show).collect();
        if !missing.is_empty() {
            self.problem("Something is missing right after the installation:", &missing);
        }
        Ok(true)
    }

    /// Installing the same version once more must not make a difference.
    fn repair(&mut self, fresh: &State) -> Result<()> {
        let answer = self.start(&self.setup, &["--silent"])?;
        if !matches!(answer.code, Some(0 | 10)) {
            self.failure("The repair has failed:", &answer);
            return Ok(());
        }
        let Changes { new, gone, .. } =
            self.without_record(self.state()).since(&self.without_record(fresh.clone()));
        if new.is_empty() && gone.is_empty() {
            self.ok(&format!("Repaired in {}. Nothing was added or lost.", seconds(answer.duration)));
        }
        if !new.is_empty() {
            self.problem("The repair has added something:", &new);
        }
        if !gone.is_empty() {
            self.problem("The repair has removed something:", &gone);
        }
        Ok(())
    }

    /// Returns whether the program is gone.
    fn remove(&mut self) -> Result<bool> {
        let recorded = self.record()?.map(|(_, record)| record.items).unwrap_or_default();
        let Some(answer) = self.uninstall()? else { return Ok(false) };
        if answer.code != Some(0) {
            self.failure("Uninstalling has failed:", &answer);
            if self.home.is_none() && self.record()?.is_some() {
                self.note("The program is still on this computer.");
            }
            return Ok(false);
        }
        self.ok(&format!("Removed in {}.", seconds(answer.duration)));
        self.compare_with(&recorded, "")?;
        Ok(true)
    }

    fn uninstall(&mut self) -> Result<Option<Answer>> {
        self.installed = false;
        let Some((state, _)) = self.record()? else { return Ok(None) };
        let program = state.join(format!("uninstall{}", env::consts::EXE_SUFFIX));
        self.run_program(&program, ["--silent", "--delete-settings"].map(OsString::from).to_vec()).map(Some)
    }

    /// From an older version to this one, as most people will do it.
    fn upgrade(&mut self, old: &Path, fresh: &State) -> Result<()> {
        println!();
        if !self.install(old, "Installed")? {
            return Ok(());
        }
        // The same as somebody who changes the settings. Every format can cope with another empty line at the end.
        let mut settings = Vec::new();
        for item in self.record()?.map(|(_, record)| record.items).unwrap_or_default() {
            if let Item::Keep(path) = item
                && File::options().append(true).open(&path).and_then(|mut f| f.write_all(b"\n")).is_ok()
            {
                settings.push((file_hash(&path)?, path));
            }
        }
        if !self.install(&self.setup.clone(), "Upgraded to")? {
            return Ok(());
        }
        let version = self.record()?.map(|(_, record)| record.app.version).unwrap_or_default();
        if version != self.manifest.app.version {
            self.problem(&format!("After the upgrade, version {version} is installed."), &[]);
        }
        // A command may bring the settings up to date. But they must not be the ones from the package again.
        let packed: Vec<&str> =
            self.manifest.entries.iter().filter_map(|e| Some(e.data.as_ref()?.sha256.as_str())).collect();
        let is_lost = |(hash, path): &(String, PathBuf)| match file_hash(path) {
            Ok(now) => now != *hash && packed.contains(&now.as_str()),
            Err(_) => true,
        };
        let lost: Vec<String> = settings.iter().filter(|s| is_lost(s)).map(|(_, path)| show(path)).collect();
        if !lost.is_empty() {
            self.problem("The upgrade has replaced or deleted settings of the user:", &lost);
        } else if !settings.is_empty() {
            self.ok("Settings of the user have survived.");
        }
        let changes = self.without_record(self.state()).since(&self.without_record(fresh.clone()));
        for (text, names) in [
            ("After the upgrade there is something that a new installation does not have:", &changes.new),
            ("After the upgrade something is missing that a new installation has:", &changes.gone),
        ] {
            if !names.is_empty() {
                self.note(text);
                self.details(names);
            }
        }
        self.remove().map(|_| ())
    }

    /// Whether the computer is as it was before.
    fn compare(&mut self, beginning: &str) -> Result<()> {
        self.compare_with(&[], beginning)
    }

    fn compare_with(&mut self, recorded: &[Item], beginning: &str) -> Result<()> {
        // Windows cannot delete a running uninstaller, so that takes a moment.
        let start = Instant::now();
        let mut changes = self.state().since(&self.before);
        while !changes.is_empty() && start.elapsed() < Duration::from_secs(if cfg!(windows) { 15 } else { 1 })
        {
            thread::sleep(Duration::from_millis(200));
            changes = self.state().since(&self.before);
        }
        let sentence = |text: &str| match beginning {
            "" => text.to_owned(),
            beginning => format!("{beginning}{}{}", text[..1].to_lowercase(), &text[1..]),
        };
        if changes.is_empty() {
            self.ok(&sentence("The computer is as it was before."));
            return Ok(());
        }
        if !changes.new.is_empty() {
            self.problem(&sentence("Something is left behind:"), &changes.new);
            let known: Vec<String> = recorded.iter().filter_map(Item::path).map(show).collect();
            if outermost(&changes.new).iter().any(|name| !known.contains(name)) {
                self.explain("The installer has not made this itself. If one of its commands has, give it an \"undo\".");
            }
        }
        if !changes.gone.is_empty() {
            self.problem(&sentence("Something is gone that was here before:"), &changes.gone);
        }
        if !changes.changed.is_empty() {
            self.problem(&sentence("Something has changed that belongs to others:"), &changes.changed);
        }
        Ok(())
    }

    /// The record of the program and the folder that contains it.
    fn record(&self) -> Result<Option<(PathBuf, Record)>> {
        for scope in &self.manifest.install.scopes {
            let state = self.state_folder(*scope).join(&self.manifest.app.id);
            if let Some(record) = Record::load(&state)? {
                return Ok(Some((state, record)));
            }
        }
        Ok(None)
    }

    /// Where installers keep their records.
    fn state_folder(&self, scope: Scope) -> PathBuf {
        let var = |name: &str| env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let home = self.personal_folder();
        match (Os::current(), scope) {
            (Os::Windows, Scope::User) => var("LOCALAPPDATA").unwrap_or_default().join("Installwerk"),
            (Os::Windows, Scope::Machine) => {
                var("CommonProgramFiles").unwrap_or_default().join("Installwerk")
            }
            (Os::Macos, Scope::User) => home.join("Library/Application Support/Installwerk"),
            (Os::Macos, Scope::Machine) => "/Library/Application Support/Installwerk".into(),
            (Os::Linux | Os::Freebsd, Scope::User) => {
                let own = var("XDG_DATA_HOME").filter(|_| self.home.is_none());
                own.unwrap_or_else(|| home.join(".local/share")).join("installwerk")
            }
            (Os::Linux, Scope::Machine) => "/var/lib/installwerk".into(),
            (Os::Freebsd, Scope::Machine) => "/var/db/installwerk".into(),
        }
    }

    fn personal_folder(&self) -> PathBuf {
        self.home.clone().or_else(env::home_dir).unwrap_or_default()
    }

    fn state(&self) -> State {
        let state = State::take(&self.places, &self.manifest, self.scope);
        // Tools of the system remember things there, and it can be emptied at any time.
        let caches = [".cache", "Library/Caches"].map(|name| self.personal_folder().join(name));
        caches.iter().fold(state, |state, folder| state.without(folder))
    }

    /// The record itself is written anew every time.
    fn without_record(&self, state: State) -> State {
        self.manifest
            .install
            .scopes
            .iter()
            .fold(state, |state, scope| state.without(&self.state_folder(*scope)))
    }

    /// Starts an installer with the options that everybody has asked for.
    fn start(&self, setup: &Path, options: &[&str]) -> Result<Answer> {
        let mut args: Vec<OsString> = options.iter().map(OsString::from).collect();
        if let Some(scope) = self.order.scope {
            let name = if scope == Scope::User { "user" } else { "machine" };
            args.extend(["--scope", name].map(OsString::from));
        }
        args.extend(self.order.options.iter().cloned());
        self.run_program(setup, args)
    }

    fn run_program(&self, program: &Path, mut args: Vec<OsString>) -> Result<Answer> {
        // Files instead of pipes, because a program that keeps running in the background could hold on to them.
        let file = |name: &str| self.folder.path().join(name);
        args.extend(["--log".into(), file("setup.log").into_os_string()]);
        let mut command = Command::new(program);
        command.args(args).current_dir(self.folder.path()).stdin(Stdio::null());
        if let Some(home) = &self.home {
            command.env("HOME", home);
            for name in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME"] {
                command.env_remove(name);
            }
            // Desktops of the GNOME family would remember something about the files in a place of their own.
            command.env("GIO_USE_VFS", "local");
        }
        let _ = fs::remove_file(file("setup.log"));
        command.stdout(File::create(file("said"))?).stderr(File::create(file("complained"))?);
        let start = Instant::now();
        let status = loop {
            match command.status() {
                // A virus scanner or a program that is just being started holds on to the new file for a moment.
                Err(e) if e.kind() == ErrorKind::ExecutableFileBusy && start.elapsed().as_secs() < 5 => {
                    thread::sleep(Duration::from_millis(50));
                }
                status => break status.with_context(|| format!("cannot start {}", program.display()))?,
            }
        };
        let read = |name| fs::read(file(name)).map(|b| String::from_utf8_lossy(&b).into_owned());
        Ok(Answer {
            code: status.code(),
            said: read("said")?,
            complained: read("complained")?,
            duration: start.elapsed(),
        })
    }

    /// Explains why an installer has not done its work.
    fn failure(&mut self, text: &str, answer: &Answer) {
        let mut details = lines(&answer.complained);
        match answer.code {
            Some(4) => details.push(match Os::current() {
                Os::Windows => "Open the terminal as administrator and start the trial there.".into(),
                _ => "Start the trial with sudo.".into(),
            }),
            Some(2) => details.push(
                "Options for the installer itself come at the end, behind two hyphens: -- --answer …".into(),
            ),
            _ => {
                let log = fs::read(self.folder.path().join("setup.log")).unwrap_or_default();
                let log = lines(&String::from_utf8_lossy(&log));
                details.push("The end of its log:".into());
                details.extend(log.iter().skip(log.len().saturating_sub(12)).map(|line| format!("  {line}")));
            }
        }
        self.problem(text, &[]);
        details.iter().for_each(|line| self.explain(line));
    }

    fn ok(&self, text: &str) {
        println!("  ok       {text}");
    }

    fn note(&self, text: &str) {
        println!("  note     {text}");
    }

    fn problem(&mut self, text: &str, names: &[String]) {
        self.problems += 1;
        println!("  problem  {text}");
        self.details(names);
    }

    fn details(&self, names: &[String]) {
        const MOST: usize = 12;
        let names = outermost(names);
        names.iter().take(MOST).for_each(|name| self.explain(&self.shown(name)));
        if names.len() > MOST {
            self.explain(&format!("and {} more", names.len() - MOST));
        }
    }

    fn explain(&self, text: &str) {
        println!("             {text}");
    }

    /// Paths are easier to read if they begin at the personal folder.
    fn shown(&self, path: &str) -> String {
        let home = self.personal_folder().display().to_string();
        path.strip_prefix(&home)
            .filter(|_| !home.is_empty())
            .map_or_else(|| path.to_owned(), |rest| format!("~{rest}"))
    }
}

/// The installation folder may be somewhere else. What does not exist yet has to be gone afterwards.
fn watched_folder(plan: &str) -> Option<Place> {
    let folder = plan.lines().find_map(|line| line.strip_prefix("Folder: ")).map(PathBuf::from)?;
    let new = folder.ancestors().take_while(|folder| !exists(folder)).last();
    Some(Place::whole(new.unwrap_or(&folder)))
}

fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

fn show(path: impl AsRef<Path>) -> String {
    path.as_ref().display().to_string()
}

fn lines(text: &str) -> Vec<String> {
    text.lines().filter(|line| !line.trim().is_empty()).map(str::to_owned).collect()
}

fn seconds(duration: Duration) -> String {
    format!("{:.1} s", duration.as_secs_f32())
}
