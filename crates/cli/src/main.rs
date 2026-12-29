//! The `installwerk` command.

mod trial;

use anyhow::{Context, Result, bail};
use clap::{CommandFactory, Parser, Subcommand};
use clap_mangen::Man;
use installwerk_builder::{
    Diagnostic, Loaded, Severity,
    build::{self, Runtimes},
    compile,
    edit::{self, toml_edit::DocumentMut},
    import, keys, load,
    project::{self, Format},
    publish, scaffold,
};
use installwerk_core::{
    Platform,
    container::Level,
    lang::{self, Language, Msg},
    manifest::Scope,
};
use std::{
    ffi::OsString,
    io::{BufRead, IsTerminal, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

/// Build installers for Windows, macOS, Linux and FreeBSD from one simple file.
#[derive(Parser)]
#[command(version, about, disable_help_subcommand = true)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a project: looks at your program and asks a few questions
    New {
        /// Folder with the finished program, for example "dist"
        folder: Option<String>,
        /// Take all suggestions without asking
        #[arg(long)]
        yes: bool,
        /// Replace an existing project file
        #[arg(long)]
        force: bool,
    },
    /// Take over the script of another installer: Inno Setup (.iss) or NSIS (.nsi)
    Import {
        /// The script; the project file is written next to it
        script: PathBuf,
        /// A value that the script gets from outside, like /D of its compiler; can be repeated
        #[arg(long, value_name = "NAME=VALUE", value_parser = definition)]
        define: Vec<(String, String)>,
        /// Replace an existing project file
        #[arg(long)]
        force: bool,
    },
    /// Look for mistakes without building anything
    Check {
        /// Project file or folder
        #[arg(default_value = ".")]
        project: PathBuf,
        /// One JSON object per line, for editors and automation
        #[arg(long)]
        json: bool,
    },
    /// Build the installers
    Build {
        /// Project file or folder
        #[arg(default_value = ".")]
        project: PathBuf,
        /// Build only for this system, for example windows-x64; can be repeated
        #[arg(long)]
        target: Vec<Platform>,
        /// Build only this form: installer, portable, dmg, msi, deb, rpm, pacman, xbps, eopkg, pisi, gpkg, slackware,
        /// apk or pkg; can be repeated
        #[arg(long, value_parser = format)]
        format: Vec<Format>,
        /// Compress less, which is much faster
        #[arg(long)]
        fast: bool,
        /// Leave out the digital signatures, for example to try something out
        #[arg(long)]
        unsigned: bool,
    },
    /// Try finished installers: install, repair, upgrade and remove the program, and tell what is left behind
    Test {
        /// Finished installers; those for other systems are skipped
        #[arg(required = true)]
        installers: Vec<PathBuf>,
        /// Installer of an older version, to try the upgrade as well
        #[arg(long, value_name = "INSTALLER")]
        from: Option<PathBuf>,
        /// Who gets the program: user or machine. Without a choice, it is what the project suggests
        #[arg(long, value_parser = scope)]
        scope: Option<Scope>,
        /// Options for the installer itself, for example: -- --answer port=80
        #[arg(last = true)]
        options: Vec<OsString>,
    },
    /// Create the key that protects updates, or copy it from and to other computers
    Key {
        /// Project file or folder
        #[arg(default_value = ".")]
        project: PathBuf,
        /// Write a copy into this file, for a safe place or another computer
        #[arg(long, value_name = "FILE")]
        export: Option<PathBuf>,
        /// Take over the key from such a file
        #[arg(long, value_name = "FILE", conflicts_with = "export")]
        import: Option<PathBuf>,
    },
    /// Print the JSON Schema of project files, for completion in editors
    Schema,
    /// Print all texts of the installer, ready to be changed in the project file
    Texts {
        /// Language, for example "de"
        #[arg(default_value = "en")]
        language: String,
    },
    /// Print a completion script for your shell
    Completions {
        /// Shell, for example bash, zsh, fish, powershell or elvish
        shell: clap_complete::Shell,
    },
    /// Print a manual page in the roff format
    Man,
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(1)
        }
    }
}

/// Returns whether everything is in order.
fn run(args: Args) -> Result<bool> {
    match args.command {
        Command::New { folder, yes, force } => new(folder, yes, force),
        Command::Import { script, define, force } => take_over(&script, define, force),
        Command::Check { project, json } => check(&project, json),
        Command::Build { project, target, format, fast, unsigned } => {
            build(&project, &target, &format, fast, unsigned)
        }
        Command::Test { installers, from, scope, options } => {
            trial::run(&trial::Order { installers, from, scope, options })
        }
        Command::Key { project, export, import } => key(&project, export.as_deref(), import.as_deref()),
        Command::Schema => {
            // Written in one go; somebody who only looks at the beginning is no reason to fail.
            let _ = std::io::stdout().write_all(format!("{:#}\n", project::schema()).as_bytes());
            Ok(true)
        }
        Command::Texts { language } => {
            if !lang::is_known(&language) {
                let known: Vec<&str> = lang::LANGUAGES.iter().map(|(code, _)| *code).collect();
                bail!("the language \"{language}\" is not available; known are {}", known.join(", "));
            }
            let texts = Language::new(&language, &Default::default());
            let lines = Msg::ALL.iter().map(|m| format!("{} = {}\n", m.key(), edit::quoted(texts.get(*m))));
            let all = format!("[texts.{language}]\n{}", lines.collect::<String>());
            let _ = std::io::stdout().write_all(all.as_bytes());
            Ok(true)
        }
        Command::Completions { shell } => {
            let mut script = Vec::new();
            clap_complete::generate(shell, &mut Args::command(), "installwerk", &mut script);
            let _ = std::io::stdout().write_all(&script);
            Ok(true)
        }
        Command::Man => {
            let _ = std::io::stdout().write_all(manual()?.as_bytes());
            Ok(true)
        }
    }
}

/// A single page about all commands. On its own, the library would refer to a page for each of them.
fn manual() -> Result<String> {
    let text = |write: &dyn Fn(&mut dyn Write) -> std::io::Result<()>| -> Result<String> {
        let mut out = Vec::new();
        write(&mut out)?;
        // Every part begins with the same two lines about apostrophes.
        let text = String::from_utf8(out)?;
        let lines = text.lines().filter(|l| !l.starts_with(".ie ") && !l.starts_with(".el "));
        Ok(lines.map(|line| format!("{line}\n")).collect())
    };
    // The same option in every command would only be in the way.
    let mut all = Args::command().mut_subcommands(|command| command.disable_help_flag(true));
    all.build();
    let page = Man::new(all.clone());
    let mut out = String::from(".ie \\n(.g .ds Aq \\(aq\n.el .ds Aq '\n");
    out += &text(&|w| page.render_title(w))?;
    out += &text(&|w| page.render_name_section(w))?;
    out += &text(&|w| page.render_synopsis_section(w))?;
    out += &text(&|w| page.render_options_section(w))?;
    out += ".SH COMMANDS\n";
    for command in all.get_subcommands() {
        let page = Man::new(command.clone());
        let heading = format!(".SS {}\n", command.get_bin_name().unwrap_or_else(|| command.get_name()));
        out += &text(&|w| page.render_synopsis_section(w))?.replace(".SH SYNOPSIS\n", &heading);
        out += &text(&|w| page.render_description_section(w))?.replace(".SH DESCRIPTION\n", ".PP\n");
        out += &text(&|w| page.render_options_section(w))?.replace(".SH OPTIONS\n", "");
    }
    Ok(out)
}

fn new(folder: Option<String>, yes: bool, force: bool) -> Result<bool> {
    let file = Path::new(load::FILE_NAME);
    if file.exists() && !force {
        bail!("{} already exists; use --force to replace it", load::FILE_NAME);
    }
    let ask = !yes && std::io::stdin().is_terminal();
    let root = Path::new(".");
    let folder = match folder {
        Some(folder) => folder,
        None => {
            let guess = scaffold::guess_folder(root).unwrap_or_else(|| "dist".into());
            question("Folder with your finished program", &guess, ask)?
        }
    };
    if !root.join(&folder).is_dir() {
        bail!("the folder \"{folder}\" does not exist; build your program first or name another folder");
    }
    let mut draft = scaffold::inspect(root, &folder);
    draft.name = question("Name of the program", &draft.name, ask)?;
    draft.version = question("Version", &draft.version, ask)?;
    draft.publisher = question("Publisher (you or your company)", &draft.publisher, ask)?;
    std::fs::write(file, draft.to_toml())?;
    println!("Created {}.", load::FILE_NAME);
    let ok = check(root, false)?;
    if ok {
        println!("Next step: installwerk build");
    }
    Ok(ok)
}

/// Writes a project file for the script of another installer.
fn take_over(script: &Path, definitions: Vec<(String, String)>, force: bool) -> Result<bool> {
    let file = script.with_file_name(load::FILE_NAME);
    if file.exists() && !force {
        bail!("{} already exists; use --force to replace it", file.display());
    }
    let imported = import::import(script, &definitions.into_iter().collect())?;
    std::fs::write(&file, imported.text).with_context(|| format!("cannot write {}", file.display()))?;
    println!("Created {}.", file.display());
    if !imported.notes.is_empty() {
        println!(
            "\nThese parts of {} need your attention. The list is in the project file as well:\n",
            script.display()
        );
        imported.notes.iter().for_each(|note| println!("- {note}"));
        println!();
    }
    check(&file, false)
}

fn question(text: &str, default: &str, ask: bool) -> Result<String> {
    if !ask {
        return Ok(default.to_owned());
    }
    if default.is_empty() {
        print!("{text}: ")
    } else {
        print!("{text} [{default}]: ")
    }
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    let line = line.trim();
    Ok(if line.is_empty() { default.to_owned() } else { line.to_owned() })
}

fn scope(text: &str) -> Result<Scope, String> {
    match text {
        "user" => Ok(Scope::User),
        "machine" => Ok(Scope::Machine),
        _ => Err("possible are user, machine".into()),
    }
}

fn definition(text: &str) -> Result<(String, String), String> {
    let parts = text.split_once('=').filter(|(name, _)| !name.trim().is_empty());
    let (name, value) = parts.ok_or("write NAME=VALUE, for example Version=1.2")?;
    Ok((name.trim().to_owned(), value.to_owned()))
}

fn format(text: &str) -> Result<Format, String> {
    let names = || Format::ALL.map(Format::key).join(", ");
    Format::ALL.into_iter().find(|f| f.key() == text).ok_or_else(|| format!("possible are {}", names()))
}

fn build(path: &Path, only: &[Platform], formats: &[Format], fast: bool, unsigned: bool) -> Result<bool> {
    let mut loaded = match Loaded::open(path)? {
        Ok(loaded) => loaded,
        Err(p) => {
            report(&p.file, &p.text, &[*p.diagnostic]);
            return Ok(false);
        }
    };
    if !only.is_empty() {
        loaded.project.build.targets = only.to_vec();
    }
    if !formats.is_empty() {
        loaded.project.build.formats = formats.to_vec();
    }
    loaded.partial = !only.is_empty() || !formats.is_empty();
    if unsigned {
        loaded.project.signing = Default::default();
    }
    let messages = compile::check(&loaded);
    if messages.iter().any(|m| m.severity == Severity::Error) {
        report(&loaded.file, &loaded.text, &messages);
        return Ok(false);
    }
    for m in messages.iter().filter(|m| m.severity == Severity::Warning) {
        eprintln!("{}", m.render(&loaded.file.display().to_string(), &loaded.text));
    }
    let runtimes = Runtimes::find();
    let level = fast.then_some(Level::Fast);
    let live = std::io::stderr().is_terminal();
    let jobs = build::jobs(&loaded);
    if jobs.is_empty() {
        bail!("none of the chosen forms exists for these systems");
    }
    let mut finished = Vec::new();
    for (target, format) in jobs {
        let start = Instant::now();
        let built = build::build(&loaded, target, format, level, &runtimes, &mut |done, total| {
            if live && total > 0 {
                eprint!("\r{target}: {:3} %", done * 100 / total);
            }
        })?;
        if live {
            eprint!("\r");
        }
        println!(
            "{target}: {} ({}, unpacked {}, {:.1} s)",
            built.path.strip_prefix(".").unwrap_or(&built.path).display(),
            lang::size(built.size, "en"),
            lang::size(built.unpacked, "en"),
            start.elapsed().as_secs_f32()
        );
        finished.push(built);
    }
    for file in publish::finish(&loaded, &finished)? {
        println!("{}", file.strip_prefix(".").unwrap_or(&file).display());
    }
    Ok(true)
}

/// Creates the key for updates or copies it.
fn key(path: &Path, export: Option<&Path>, import: Option<&Path>) -> Result<bool> {
    let loaded = match Loaded::open(path)? {
        Ok(loaded) => loaded,
        Err(p) => {
            report(&p.file, &p.text, &[*p.diagnostic]);
            return Ok(false);
        }
    };
    let name = &loaded.project.app.name;
    let known = loaded.project.publish.key.as_deref();
    if let Some(file) = import {
        let text =
            std::fs::read_to_string(file).with_context(|| format!("cannot read {}", file.display()))?;
        let key = keys::Key::parse(&text).with_context(|| file.display().to_string())?;
        if known.is_some_and(|k| k != key.public) {
            bail!("this key belongs to another project");
        }
        println!("The secret half is now in {}", keys::store(&key, name)?.display());
        if known.is_none() {
            write_key(&loaded, &key.public)?;
        }
        return Ok(true);
    }
    let key = match known {
        Some(public) => keys::find(public)?,
        None => {
            let key = keys::create(name)?;
            write_key(&loaded, &key.public)?;
            println!("A new key protects the updates of {name}. Its public half is in the project.");
            key
        }
    };
    match export {
        Some(file) => {
            keys::export(&key, name, file)?;
            println!("The copy is in {}. Whoever has it can publish updates.", file.display());
        }
        None => {
            println!("The secret half is in {}", keys::place(&key.public)?.display());
            println!("Keep a copy in a safe place: installwerk key --export FILE");
        }
    }
    Ok(true)
}

/// Enters the public half into the project; everything else stays as it is.
fn write_key(loaded: &Loaded, public: &str) -> Result<()> {
    let mut document: DocumentMut = loaded.text.parse().context("the project file cannot be read")?;
    edit::set(&mut document, "publish.key", public);
    std::fs::write(&loaded.file, document.to_string())
        .with_context(|| format!("cannot write {}", loaded.file.display()))
}

fn check(path: &Path, json: bool) -> Result<bool> {
    let (file, text, messages) = match Loaded::open(path)? {
        Ok(loaded) => {
            let messages = compile::check(&loaded);
            (loaded.file, loaded.text, messages)
        }
        Err(p) => (p.file, p.text, vec![*p.diagnostic]),
    };
    let ok = !messages.iter().any(|m| m.severity == Severity::Error);
    if json {
        for m in &messages {
            println!("{}", serde_json::to_string(m)?);
        }
    } else {
        report(&file, &text, &messages);
    }
    Ok(ok)
}

fn report(file: &Path, text: &str, messages: &[Diagnostic]) {
    let name = file.strip_prefix(".").unwrap_or(file).display().to_string();
    for m in messages {
        eprintln!("{}", m.render(&name, text));
    }
    let count = |s| messages.iter().filter(|m| m.severity == s).count();
    match (count(Severity::Error), count(Severity::Warning)) {
        (0, 0) => println!("The project is fine."),
        (0, w) => println!("The project can be built. Warnings: {w}"),
        (e, _) => println!("The project cannot be built yet. Errors: {e}"),
    }
}
