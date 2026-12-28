//! Decides what the program does: install, uninstall or just show something.

use crate::{
    args::{Action, Args, HELP, Mode},
    elevate,
    engine::{self, Failed, Installer, Observer, action::Setting, reason::Reason},
    folders::Folders,
    gui::{self, NoWindow, Session},
    log::Log,
    requirements::{self, PrivateFolder},
    sys,
    text::{self, Line},
    update::{self, Memory},
};
use anyhow::{Context, Error, Result};
use installwerk_core::{
    Manifest,
    container::Package,
    lang::{self, Language, Msg, size},
    manifest::Scope,
    record::{Choices, RECORD_FILE, Record},
};
use installwerk_ui::wizard::Outcome;
use std::{
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
};

/// Exit codes; they are documented and must not change.
pub mod code {
    pub const OK: u8 = 0;
    pub const FAILED: u8 = 1;
    pub const USAGE: u8 = 2;
    pub const CANCELLED: u8 = 3;
    pub const NEEDS_ADMIN: u8 = 4;
    pub const IMPOSSIBLE: u8 = 5;
    pub const DAMAGED: u8 = 6;
    pub const RUNNING: u8 = 7;
    pub const RESTART: u8 = 10;
    /// Only an answer to the question whether there is a new version.
    pub const UPDATE: u8 = 11;
}

pub fn main() -> u8 {
    sys::prepare_process();
    // Internal, see `elevate`.
    let mut raw = std::env::args().skip(1);
    if raw.next().as_deref() == Some("--engine") {
        let exe = std::env::current_exe().unwrap_or_default();
        return elevate::serve(&raw.next().unwrap_or_default(), find_package(&exe).ok().flatten(), &exe);
    }
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            sys::attach_console();
            eprintln!("error: {message}");
            return code::USAGE;
        }
    };
    if args.mode != Mode::Auto || !matches!(args.action, Action::Install | Action::Uninstall) {
        sys::attach_console();
    }
    run(&args).unwrap_or_else(|e| {
        eprintln!("error: {e:#}");
        exit_code(&e)
    })
}

/// The command line asks for something that does not exist.
#[derive(Debug)]
pub struct Usage(pub String);

impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Usage {}

fn exit_code(error: &Error) -> u8 {
    if engine::is_damaged(error) {
        return code::DAMAGED;
    }
    if error.is::<Usage>() {
        return code::USAGE;
    }
    match error.downcast_ref() {
        Some(Reason::Cancelled) => code::CANCELLED,
        Some(Reason::NeedsAdmin) => code::NEEDS_ADMIN,
        Some(Reason::Running(_)) => code::RUNNING,
        Some(Reason::Newer(_) | Reason::Space { .. } | Reason::Full | Reason::System(..)) => code::IMPOSSIBLE,
        _ => code::FAILED,
    }
}

fn run(args: &Args) -> Result<u8> {
    let exe = std::env::current_exe().context("cannot find the program file")?;
    let Some(package) = find_package(&exe)? else {
        return without_package(args);
    };
    // The uninstaller carries a small package for its looks and lies next to the record.
    if let Some(state) = own_state(&exe) {
        return match &args.action {
            Action::Help => {
                println!("{HELP}");
                Ok(code::OK)
            }
            Action::Version => {
                println!("{} {}", package.manifest.app.name, package.manifest.app.version);
                Ok(code::OK)
            }
            Action::Update | Action::CheckUpdate | Action::OfferUpdate => update(args, package, &state),
            _ => uninstall(args, package, exe, &state),
        };
    }
    let manifest = &package.manifest;
    match &args.action {
        Action::Help => println!("{} {}\n\n{HELP}", manifest.app.name, manifest.app.version),
        Action::Version => println!("{} {}", manifest.app.name, manifest.app.version),
        Action::List => {
            for entry in &manifest.entries {
                let size = entry.data.as_ref().map_or(String::new(), |d| size(d.size, "en"));
                println!("{size:>9}  {}", entry.path);
            }
        }
        Action::Verify => {
            engine::verify(&package)?;
            println!("The file is complete and undamaged.");
        }
        Action::Extract(folder) => engine::extract(&package, folder)?,
        Action::Licenses => {
            let text = manifest.notices.as_ref().map(|n| package.read(n)).transpose()?.unwrap_or_default();
            // Written in one go; somebody who only looks at the beginning is no reason to fail.
            let _ = std::io::stdout().write_all(&text);
        }
        Action::Uninstall => {
            let record = engine::installed(manifest)?.context("the program is not installed")?;
            let state = Folders::new(record.choices.scope, PathBuf::new()).state(&manifest.app.id);
            return uninstall(args, package, exe, &state);
        }
        Action::CheckUpdate | Action::OfferUpdate => {
            anyhow::bail!(Usage("only the uninstaller on the computer looks for updates".into()))
        }
        Action::DryRun | Action::Install | Action::Update => return install(args, package, exe),
    }
    Ok(code::OK)
}

/// The package is attached to the program or a separate file: inside of application bundles in the folder for
/// resources, for their uninstallers next to the program.
fn find_package(exe: &Path) -> Result<Option<Package>> {
    if let Some(package) = Package::open(exe)? {
        return Ok(Some(package));
    }
    let folder = exe.parent().context("cannot find the program folder")?;
    let places = [folder.join(engine::UNINSTALLER_LOOKS), folder.join("../Resources/installer.pack")];
    match places.iter().find(|p| p.is_file()) {
        Some(path) => Package::open(path),
        None => Ok(None),
    }
}

fn without_package(args: &Args) -> Result<u8> {
    match args.action {
        Action::Help => {
            println!("{HELP}");
            Ok(code::OK)
        }
        Action::Version => {
            println!("Installwerk runtime {}", env!("CARGO_PKG_VERSION"));
            Ok(code::OK)
        }
        // Usually the end of the download is missing.
        _ => Err(installwerk_core::container::Damaged.into()),
    }
}

/// The folder of the record, if the running program is an uninstaller.
fn own_state(exe: &Path) -> Option<PathBuf> {
    exe.parent().filter(|p| p.join(RECORD_FILE).is_file()).map(Path::to_owned)
}

/// The suggestions of the project, changed by the command line.
pub fn choices(args: &Args, manifest: &Manifest, previous: Option<&Record>) -> Result<Choices> {
    let mut choices = Choices::suggested(manifest, previous);
    if let Some(scope) = args.scope {
        let allowed = &manifest.install.scopes;
        let problem = || Usage(format!("this program can only be installed for {}", name_of(allowed)));
        anyhow::ensure!(allowed.contains(&scope), problem());
        if previous.is_some_and(|p| p.choices.scope != scope) {
            choices.folder = PathBuf::new();
        }
        choices.scope = scope;
    }
    if let Some(folder) = &args.folder {
        choices.folder = std::path::absolute(folder).context("the folder is not valid")?;
    } else if choices.folder.as_os_str().is_empty() {
        choices.folder = default_folder(manifest, choices.scope)?;
    }
    let components: Vec<&str> = manifest.components.iter().map(|c| c.id.as_str()).collect();
    let options: Vec<&str> = manifest.options.iter().map(|o| o.id.as_str()).collect();
    if let Some(list) = &args.components {
        list.apply(&mut choices.components, &components).map_err(|e| Usage(format!("--components: {e}")))?;
        choices.components.extend(manifest.components.iter().filter(|c| c.required).map(|c| c.id.clone()));
    }
    if let Some(list) = &args.options {
        list.apply(&mut choices.options, &options).map_err(|e| Usage(format!("--options: {e}")))?;
    }
    choices.language = language(args, &manifest.languages, previous);
    // Suggestions may mention folders such as the documents of the user.
    let folders = Folders::of(&choices);
    for question in manifest.questions() {
        if choices.answers.get(&question.id) == Some(&question.default) {
            choices.answers.insert(question.id.clone(), folders.fill(&question.default)?);
        }
    }
    for (id, answer) in &args.answers {
        let known: Vec<&str> = manifest.questions().map(|q| q.id.as_str()).collect();
        let available = if known.is_empty() { "none".into() } else { known.join(", ") };
        let problem = || Usage(format!("--answer: there is no question \"{id}\"; available: {available}"));
        anyhow::ensure!(known.contains(&id.as_str()), problem());
        choices.answers.insert(id.clone(), answer.clone());
    }
    Ok(choices)
}

/// Without questions, everything has to be answered beforehand.
fn ensure_answered(manifest: &Manifest, choices: &Choices) -> Result<()> {
    let setting = Setting::new(manifest, choices, PathBuf::new());
    let language = Language::new("en", &Default::default());
    for question in manifest.forms.iter().filter(|f| setting.allows(&f.when)).flat_map(|f| &f.questions) {
        let answer = choices.answers.get(&question.id).map_or("", String::as_str);
        if let Some((msg, value)) = question.problem(answer) {
            let text = language.fill(msg, &[("value", &value)]);
            anyhow::bail!(Usage(format!("--answer {}=…: {text}", question.id)));
        }
    }
    Ok(())
}

fn name_of(scopes: &[Scope]) -> &'static str {
    if scopes.contains(&Scope::Machine) { "everyone (--scope machine)" } else { "one user (--scope user)" }
}

pub fn default_folder(manifest: &Manifest, scope: Scope) -> Result<PathBuf> {
    let template = match scope {
        Scope::User => &manifest.install.user_folder,
        Scope::Machine => &manifest.install.machine_folder,
    };
    Folders::new(scope, PathBuf::new()).resolve(template)
}

pub fn language(args: &Args, offered: &[String], previous: Option<&Record>) -> String {
    let wanted: Vec<String> = args.language.iter().cloned().chain(sys::languages()).collect();
    let known = previous.map(|r| r.choices.language.clone()).filter(|_| args.language.is_none());
    known
        .filter(|l| offered.contains(l))
        .or_else(|| lang::choose(&wanted, offered).map(str::to_owned))
        .unwrap_or_else(|| "en".into())
}

struct Quiet;
impl Observer for Quiet {}

/// Window, terminal or neither?
fn has_terminal() -> bool {
    cfg!(unix) && std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

/// The exit code for the outcome of the wizard. Closing the window without doing anything means "cancelled".
fn outcome_code(outcome: Option<Outcome>) -> u8 {
    match outcome {
        Some(Outcome::Done { restart: false } | Outcome::Left(_)) => code::OK,
        Some(Outcome::Done { restart: true }) => code::RESTART,
        Some(Outcome::Failed { .. }) => code::FAILED,
        Some(Outcome::Cancelled) | None => code::CANCELLED,
    }
}

fn install(args: &Args, package: Package, exe: PathBuf) -> Result<u8> {
    let manifest = &package.manifest;
    let previous = engine::installed(manifest)?;
    let choices = choices(args, manifest, previous.as_ref())?;
    let log = Log::create(args.log.clone().unwrap_or_else(|| Log::default_path(&manifest.app.id)));
    let save_answers = args.save_answers.clone();
    let at_once = args.action == Action::Update;
    let mut session =
        Session { package, exe, previous, choices, log, removing: false, at_once, save_answers };
    // The same file is started again with administrator rights later. Windows makes sure that nobody
    // exchanges it until then.
    let _guard = sys::protect(&session.exe);
    if args.action == Action::DryRun {
        session.save_answers(&session.choices)?;
        print_plan(&session)?;
        return Ok(code::OK);
    }
    if args.mode == Mode::Auto {
        if has_screen() {
            match gui::run(session) {
                Ok(outcome) => return Ok(outcome_code(outcome)),
                Err(NoWindow { error, session: back }) if has_terminal() => {
                    back.log.write(format!("no window: {error:#}"));
                    session = *back;
                }
                Err(e) => return Err(e.error),
            }
        } else if !has_terminal() {
            anyhow::bail!(
                "there is neither a screen nor a terminal; use --silent to install without questions"
            );
        }
    }
    let line = Line::new(&session.choices.language);
    let quiet = args.mode == Mode::Silent;
    requirements::ensure_system(&session.package.manifest.requirements)?;
    if !quiet && !args.yes {
        match text::ask(&session)? {
            Some(choices) => session.choices = choices,
            None => return Ok(code::CANCELLED),
        }
    } else {
        ensure_answered(&session.package.manifest, &session.choices)?;
    }
    session.save_answers(&session.choices)?;
    if session.choices.scope == Scope::Machine && !sys::is_admin() {
        if quiet {
            return Err(Reason::NeedsAdmin.into());
        }
        // A file that only this user can read, because command lines are visible to everybody.
        let folder = PrivateFolder::new()?;
        let file = folder.0.join("answers.json");
        std::fs::write(&file, serde_json::to_vec(&session.choices)?)?;
        let args = ["--yes".to_owned(), format!("--answers={}", file.display())];
        return again_as_admin(&session.exe, &args);
    }
    close_programs(&session)?;
    let observer: &dyn Observer = if quiet { &Quiet } else { &line };
    let installer =
        Installer { package: &session.package, runtime: &session.exe, observer, log: &session.log };
    let result = installer.install(&session.choices);
    line.end();
    let app = &session.package.manifest.app;
    let language = Language::new(&session.choices.language, &session.package.manifest.texts);
    match result {
        Ok(done) => {
            if !quiet {
                println!("{}", language.fill(Msg::DoneTitle, &[("name", &app.name)]));
            }
            Ok(if done.restart { code::RESTART } else { code::OK })
        }
        Err(Failed { error, problems }) => {
            for problem in &problems {
                eprintln!("not undone: {problem}");
            }
            eprintln!("log: {}", session.log.path().display());
            Err(error)
        }
    }
}

fn print_plan(session: &Session) -> Result<()> {
    let choices = &session.choices;
    let installer =
        Installer { package: &session.package, runtime: &session.exe, observer: &Quiet, log: &session.log };
    let plan = installer.plan(choices)?;
    println!("Folder: {}", choices.folder.display());
    for software in requirements::missing(&Setting::new(&session.package.manifest, choices, PathBuf::new())) {
        println!("install  {}", software.name);
    }
    for folder in &plan.folders {
        println!("create   {}", folder.display());
    }
    for file in &plan.files {
        let action = if file.backup.is_some() { "replace " } else { "write   " };
        println!("{action} {} ({})", file.path.display(), size(file.data.size, "en"));
    }
    for link in &plan.links {
        println!("link     {} -> {}", link.path.display(), link.target);
    }
    for aside in plan.in_the_way.iter().chain(&plan.obsolete) {
        println!("delete   {}", aside.path.display());
    }
    println!("{} to write, {} files unchanged. Nothing was changed.", size(plan.bytes, "en"), plan.unchanged);
    Ok(())
}

fn uninstall(args: &Args, package: Package, exe: PathBuf, state: &Path) -> Result<u8> {
    let record = Record::load(state)?.context("the program is not installed")?;
    let choices = Choices {
        language: language(args, &package.manifest.languages, Some(&record)),
        ..record.choices.clone()
    };
    let log = Log::create(args.log.clone().unwrap_or_else(|| Log::default_path(&record.app.id)));
    let mut session = Session {
        package,
        exe,
        previous: Some(record),
        choices,
        log,
        removing: true,
        at_once: false,
        save_answers: None,
    };
    if args.mode == Mode::Auto {
        if has_screen() {
            match gui::run(session) {
                Ok(outcome) => return Ok(outcome_code(outcome)),
                Err(NoWindow { session: back, .. }) if has_terminal() => session = *back,
                Err(e) => return Err(e.error),
            }
        } else if !has_terminal() {
            anyhow::bail!(
                "there is neither a screen nor a terminal; use --silent to uninstall without questions"
            );
        }
    }
    let quiet = args.mode == Mode::Silent;
    let mut delete_settings = args.delete_settings;
    if !quiet && !args.yes {
        match text::ask_to_remove(&session)? {
            Some(answer) => delete_settings |= answer,
            None => return Ok(code::CANCELLED),
        }
    }
    let record = session.previous.as_ref().expect("set above");
    if record.choices.scope == Scope::Machine && !sys::is_admin() {
        if quiet {
            return Err(Reason::NeedsAdmin.into());
        }
        let mut again = vec!["--uninstall".to_owned(), "--yes".into()];
        again.extend(delete_settings.then(|| "--delete-settings".into()));
        return again_as_admin(&session.exe, &again);
    }
    close_programs(&session)?;
    let left = engine::uninstall(state, delete_settings, &Quiet, &session.log)?;
    for path in &left {
        eprintln!("not deleted: {}", path.display());
    }
    if !quiet {
        let language = Language::new(&session.choices.language, &session.package.manifest.texts);
        println!("{}", language.fill(Msg::UninstallDone, &[("name", &record.app.name)]));
    }
    Ok(if left.is_empty() { code::OK } else { code::FAILED })
}

/// Looks for a new version of the program in `state` and installs it.
fn update(args: &Args, package: Package, state: &Path) -> Result<u8> {
    let record = Record::load(state)?.context("the program is not installed")?;
    let language = language(args, &package.manifest.languages, Some(&record));
    let log = Log::create(args.log.clone().unwrap_or_else(|| Log::default_path(&record.app.id)));
    let personal = Folders::new(Scope::User, PathBuf::new()).state(&record.app.id);
    let mut memory = Memory::load(&personal);
    let mut found = None;
    match args.action {
        Action::CheckUpdate => {
            let release = update::search(&package.manifest, &record)?;
            if let Some(release) = &release {
                println!("{}", update::describe(release, &language)?);
            }
            return Ok(if release.is_some() { code::UPDATE } else { code::OK });
        }
        Action::OfferUpdate => {
            // Nobody has asked for this search, so nobody hears about its problems either.
            if !has_screen() || !memory.is_due() {
                return Ok(code::OK);
            }
            match update::search(&package.manifest, &record) {
                Ok(Some(release)) if !memory.is_skipped(&release.version) => found = Some(release),
                Ok(_) => return Ok(code::OK),
                Err(e) => {
                    log.write(format!("no answer about updates: {e:#}"));
                    return Ok(code::OK);
                }
            }
        }
        _ => {}
    }
    if args.mode == Mode::Auto && has_screen() {
        let error = match gui::run_update(package, record, &language, log, memory, found) {
            Ok(started) => return Ok(if started { code::OK } else { code::CANCELLED }),
            Err(error) if has_terminal() => error,
            Err(error) => return Err(error),
        };
        eprintln!("no window: {error:#}");
        anyhow::bail!("use --text or --silent to update without a window");
    }
    let quiet = args.mode == Mode::Silent;
    let texts = Language::new(&language, &package.manifest.texts);
    let app = &record.app;
    let Some(release) = update::search(&package.manifest, &record)? else {
        if !quiet {
            println!("{}", texts.fill(Msg::NewsLatestText, &[("name", &app.name), ("old", &app.version)]));
        }
        return Ok(code::OK);
    };
    let line = Line::new(&language);
    if !quiet {
        let values = [("name", app.name.as_str()), ("version", &release.version)];
        println!("{}\n\n{}\n", texts.fill(Msg::NewsTitle, &values), release.notes.get(&language));
        if !args.yes && !text::confirm(&texts)? {
            return Ok(code::CANCELLED);
        }
    }
    let observer: &dyn Observer = if quiet { &Quiet } else { &line };
    let loaded = update::load(&package.manifest, &release, observer, &log)?;
    line.end();
    let code = loaded.install(if quiet { &["--silent"] } else { &["--text", "--yes"] })?;
    // This very program has just been replaced. Windows can only delete it after its end.
    let old = state.join(engine::UNINSTALLER).with_extension(engine::REPLACED);
    if old.is_file() {
        let _ = sys::discard_program(&old);
    }
    Ok(code)
}

/// Without a window, open programs are only asked to close. Whoever has unsaved work keeps it.
fn close_programs(session: &Session) -> Result<()> {
    let Some(record) = &session.previous else { return Ok(()) };
    if !engine::open_programs(record).is_empty() && !engine::close_programs(record, false, &session.log) {
        let paths = engine::open_programs(record).into_iter().map(|(_, path)| path).collect();
        return Err(Reason::Running(paths).into());
    }
    Ok(())
}

/// In the terminal, `sudo` asks for the password, or its smaller relative that some systems have instead.
fn again_as_admin(exe: &Path, args: &[String]) -> Result<u8> {
    if cfg!(windows) {
        return Err(Reason::NeedsAdmin.into());
    }
    let start = |program: &str| std::process::Command::new(program).arg(exe).args(args).status();
    let status = start("sudo").or_else(|_| start("doas")).map_err(|_| Reason::NeedsAdmin)?;
    Ok(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(code::FAILED))
}

/// On Linux and FreeBSD it is known beforehand; the other systems always have a screen or say so when opening the
/// window.
fn has_screen() -> bool {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    !cfg!(all(unix, not(target_os = "macos"))) || set("DISPLAY") || set("WAYLAND_DISPLAY")
}
