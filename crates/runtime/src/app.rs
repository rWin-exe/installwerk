//! Decides what the program does: install, uninstall or just show something.

use crate::{
    args::{Action, Args, HELP, Mode},
    engine::{self, Failed, Installer, Observer, reason::Reason, reason::size},
    folders::Folders,
    log::Log,
    record::{Choices, RECORD_FILE, Record},
    sys,
};
use anyhow::{Context, Error, Result};
use installwerk_core::{Manifest, container::Package, lang, manifest::Scope};
use std::path::{Path, PathBuf};

/// Exit codes; they are documented and must not change.
pub mod code {
    pub const OK: u8 = 0;
    pub const FAILED: u8 = 1;
    pub const USAGE: u8 = 2;
    pub const CANCELLED: u8 = 3;
    pub const NEEDS_ADMIN: u8 = 4;
    pub const IMPOSSIBLE: u8 = 5;
    pub const DAMAGED: u8 = 6;
    pub const RESTART: u8 = 10;
}

pub fn main() -> u8 {
    sys::prepare_process();
    // Internal, see `sys::discard_program`.
    let mut raw = std::env::args_os().skip(1);
    if raw.next().is_some_and(|a| a == "--discard") {
        if let Some(path) = raw.next() {
            sys::finish_discarding(Path::new(&path));
        }
        return code::OK;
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

fn exit_code(error: &Error) -> u8 {
    if engine::is_damaged(error) {
        return code::DAMAGED;
    }
    match error.downcast_ref() {
        Some(Reason::Cancelled) => code::CANCELLED,
        Some(Reason::NeedsAdmin) => code::NEEDS_ADMIN,
        Some(Reason::Newer(_) | Reason::Space { .. }) => code::IMPOSSIBLE,
        _ => code::FAILED,
    }
}

fn run(args: &Args) -> Result<u8> {
    let exe = std::env::current_exe().context("cannot find the program file")?;
    let Some(package) = find_package(&exe)? else {
        return without_package(args, &exe);
    };
    let manifest = &package.manifest;
    match &args.action {
        Action::Help => println!("{} {}\n\n{HELP}", manifest.app.name, manifest.app.version),
        Action::Version => println!("{} {}", manifest.app.name, manifest.app.version),
        Action::List => {
            for entry in &manifest.entries {
                let size = entry.data.as_ref().map_or(String::new(), |d| size(d.size));
                println!("{size:>9}  {}", entry.path);
            }
        }
        Action::Verify => {
            engine::verify(&package)?;
            println!("The file is complete and undamaged.");
        }
        Action::Extract(folder) => engine::extract(&package, folder)?,
        Action::Uninstall => {
            let record = engine::installed(manifest)?.context("the program is not installed")?;
            let state = Folders::new(record.choices.scope, PathBuf::new()).state(&manifest.app.id);
            return uninstall(args, record, &state);
        }
        Action::DryRun | Action::Install => return install(args, &package, &exe),
    }
    Ok(code::OK)
}

/// The package is attached to the program or, inside of application bundles, a separate file.
fn find_package(exe: &Path) -> Result<Option<Package>> {
    if let Some(package) = Package::open(exe)? {
        return Ok(Some(package));
    }
    let beside = exe.parent().and_then(Path::parent).map(|p| p.join("Resources/installer.pack"));
    match beside.filter(|p| p.is_file()) {
        Some(path) => Package::open(&path),
        None => Ok(None),
    }
}

fn without_package(args: &Args, exe: &Path) -> Result<u8> {
    let state = exe.parent().context("cannot find the program folder")?;
    match (&args.action, Record::load(state)?) {
        (Action::Help, _) => {
            println!("{HELP}");
            Ok(code::OK)
        }
        (Action::Version, record) => {
            let app = record.map(|r| r.app).unwrap_or_default();
            println!("{} {}", app.name, app.version);
            Ok(code::OK)
        }
        (_, Some(record)) => uninstall(args, record, state),
        (_, None) => {
            // Either the bare runtime was started or the end of the download is missing.
            Err(installwerk_core::container::Damaged.into())
        }
    }
}

/// The suggestions of the project, changed by the command line.
pub fn choices(args: &Args, manifest: &Manifest, previous: Option<&Record>) -> Result<Choices> {
    let mut choices = Choices::suggested(manifest, previous);
    if let Some(scope) = args.scope {
        let allowed = &manifest.install.scopes;
        anyhow::ensure!(
            allowed.contains(&scope),
            "this program can only be installed for {}",
            name_of(allowed)
        );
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
        list.apply(&mut choices.components, &components).map_err(|e| anyhow::anyhow!("--components: {e}"))?;
        choices.components.extend(manifest.components.iter().filter(|c| c.required).map(|c| c.id.clone()));
    }
    if let Some(list) = &args.options {
        list.apply(&mut choices.options, &options).map_err(|e| anyhow::anyhow!("--options: {e}"))?;
    }
    choices.language = language(args, &manifest.languages, previous);
    Ok(choices)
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

fn install(args: &Args, package: &Package, exe: &Path) -> Result<u8> {
    let manifest = &package.manifest;
    let previous = engine::installed(manifest)?;
    let choices = choices(args, manifest, previous.as_ref())?;
    let log = Log::create(args.log.clone().unwrap_or_else(|| Log::default_path(&manifest.app.id)));
    let installer = Installer { package, runtime: exe, observer: &Quiet, log: &log };
    if args.action == Action::DryRun {
        print_plan(&installer, &choices)?;
        return Ok(code::OK);
    }
    if choices.scope == Scope::Machine && !sys::is_admin() {
        return Err(Reason::NeedsAdmin.into());
    }
    match installer.install(&choices) {
        Ok(done) => Ok(if done.restart { code::RESTART } else { code::OK }),
        Err(Failed { error, problems }) => {
            for problem in &problems {
                eprintln!("not undone: {problem}");
            }
            eprintln!("log: {}", log.path().display());
            Err(error)
        }
    }
}

fn print_plan(installer: &Installer, choices: &Choices) -> Result<()> {
    let plan = installer.plan(choices)?;
    println!("Folder: {}", choices.folder.display());
    for folder in &plan.folders {
        println!("create   {}", folder.display());
    }
    for file in &plan.files {
        let action = if file.backup.is_some() { "replace " } else { "write   " };
        println!("{action} {} ({})", file.path.display(), size(file.data.size));
    }
    for link in &plan.links {
        println!("link     {} -> {}", link.path.display(), link.target);
    }
    for path in &plan.obsolete {
        println!("delete   {}", path.display());
    }
    println!("{} to write, {} files unchanged. Nothing was changed.", size(plan.bytes), plan.unchanged);
    Ok(())
}

fn uninstall(args: &Args, record: Record, state: &Path) -> Result<u8> {
    if record.choices.scope == Scope::Machine && !sys::is_admin() {
        return Err(Reason::NeedsAdmin.into());
    }
    let log = Log::create(args.log.clone().unwrap_or_else(|| Log::default_path(&record.app.id)));
    let left = engine::uninstall(&record, state, args.delete_settings, &Quiet, &log)?;
    for path in &left {
        eprintln!("not deleted: {}", path.display());
    }
    Ok(if left.is_empty() { code::OK } else { code::FAILED })
}

/// Where the record of the running uninstaller is, if this is one.
pub fn own_record(exe: &Path) -> Option<PathBuf> {
    exe.parent().map(|p| p.join(RECORD_FILE)).filter(|p| p.is_file())
}
