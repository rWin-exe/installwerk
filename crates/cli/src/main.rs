//! The `installwerk` command.

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use installwerk_builder::{Diagnostic, Loaded, Severity, compile, load, project, scaffold};
use std::{
    io::{BufRead, IsTerminal, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

/// Build installers for Windows, macOS and Linux from one simple file.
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
    /// Look for mistakes without building anything
    Check {
        /// Project file or folder
        #[arg(default_value = ".")]
        project: PathBuf,
        /// One JSON object per line, for editors and automation
        #[arg(long)]
        json: bool,
    },
    /// Print the JSON Schema of project files, for completion in editors
    Schema,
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
        Command::Check { project, json } => check(&project, json),
        Command::Schema => {
            // Written in one go; somebody who only looks at the beginning is no reason to fail.
            let _ = std::io::stdout().write_all(format!("{:#}\n", project::schema()).as_bytes());
            Ok(true)
        }
    }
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
            let guess = scaffold::guess_folder(root).unwrap_or("dist");
            question("Folder with your finished program", guess, ask)?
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
