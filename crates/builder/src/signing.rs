//! Digital signatures. Installwerk calls a program of your choice for each file, so every certificate and
//! every key works: from a file, on a USB stick or in the cloud.

use crate::{
    diagnostic::{Diagnostic, Explain, mistake, say},
    edit::quoted,
    load::Loaded,
    packages::{Node, Tree},
};
use anyhow::{Context, Result, bail, ensure};
use installwerk_core::{
    Os,
    container::{Content, signed_fields},
    placeholder,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The command for one system.
#[derive(Clone, Debug)]
pub struct Signer {
    command: Vec<String>,
    /// Relative paths in the command start here.
    folder: PathBuf,
}

impl Signer {
    pub fn new(loaded: &Loaded, os: Os) -> Option<Signer> {
        let command = command(loaded, os)?.trim();
        let folder = std::path::absolute(&loaded.folder).unwrap_or_else(|_| loaded.folder.clone());
        (!command.is_empty()).then(|| Signer { command: split(command), folder })
    }

    /// Lets the program sign the file in its place.
    pub fn sign(&self, file: &Path) -> Result<()> {
        let file = std::path::absolute(file)?;
        let path = file.to_str();
        let path =
            path.ok_or_else(|| say!("\"{}\" contains letters that cannot be passed on", file.display()))?;
        let fill = |part: &String| {
            placeholder::expand(part, |name| match name.strip_prefix("env:") {
                Some(variable) => std::env::var(variable).ok(),
                None => (name == "file").then(|| path.to_owned()),
            })
            .map_err(|e| mistake(&e))
        };
        let parts: Vec<String> = self.command.iter().map(fill).collect::<Result<_, _>>()?;
        let (program, args) = parts.split_first().context("the command for signing is empty")?;
        let output = Command::new(program)
            .args(args)
            .current_dir(&self.folder)
            .stdin(Stdio::null())
            .output()
            .explain(|| say!("cannot start \"{}\" to sign {}", program, file.display()))?;
        if !output.status.success() {
            // The command itself may contain a password, its messages usually do not.
            let text = [output.stderr, output.stdout].concat();
            let text = String::from_utf8_lossy(&text);
            bail!(say!("\"{}\" could not sign {}:\n{}", program, file.display(), text.trim()));
        }
        Ok(())
    }

    /// Signs a program for Windows that is still in memory. Returns what has changed: the two places in its
    /// head and everything that was appended.
    pub fn sign_program(&self, program: &[u8], folder: &Path) -> Result<Vec<u8>> {
        let path = folder.join("uninstall.exe");
        fs::write(&path, program).explain(|| say!("cannot write {}", path.display()))?;
        self.sign(&path)?;
        let signed = fs::read(&path)?;
        fs::remove_file(&path)?;
        let (checksum, directory) = signed_fields(program).context("this is not a program for Windows")?;
        ensure!(signed.len() > program.len(), say!("the program for signing did not add a signature"));
        let mut expected = program.to_vec();
        for range in [checksum..checksum + 4, directory..directory + 8] {
            expected[range.clone()].copy_from_slice(&signed[range]);
        }
        ensure!(
            signed.starts_with(&expected),
            say!("the program for signing changed more than the signature")
        );
        let fields = [&signed[checksum..checksum + 4], &signed[directory..directory + 8]].concat();
        Ok([&fields, &signed[program.len()..]].concat())
    }

    /// Signs an application for the Mac, which is a folder.
    pub fn sign_application(&self, name: &str, tree: Tree, folder: &Path) -> Result<Tree> {
        for (path, node) in &tree.nodes {
            let target = folder.join(path);
            match node {
                Node::Folder => fs::create_dir_all(&target)?,
                Node::File { content, executable } => {
                    match content {
                        Content::Bytes(bytes) => fs::write(&target, bytes)?,
                        Content::File(source) => drop(fs::copy(source, &target)?),
                    }
                    set_executable(&target, *executable)?;
                }
                Node::Link(_) => bail!("the installer contains no links"),
            }
        }
        let app = folder.join(name);
        self.sign(&app)?;
        let mut signed = Tree::default();
        for entry in walkdir::WalkDir::new(&app).sort_by_file_name() {
            let entry = entry?;
            let relative = entry.path().strip_prefix(folder)?;
            let parts: Vec<_> = relative.components().map(|c| c.as_os_str().to_string_lossy()).collect();
            let path = parts.join("/");
            let node = if entry.file_type().is_dir() {
                Node::Folder
            } else {
                let executable = matches!(tree.nodes.get(&path), Some(Node::File { executable: true, .. }));
                Node::File { content: Content::Bytes(fs::read(entry.path())?), executable }
            };
            signed.add(&path, node);
        }
        fs::remove_dir_all(&app)?;
        Ok(signed)
    }
}

#[cfg(unix)]
fn set_executable(path: &Path, executable: bool) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if executable { 0o755 } else { 0o644 };
    Ok(fs::set_permissions(path, PermissionsExt::from_mode(mode))?)
}

#[cfg(not(unix))]
fn set_executable(_: &Path, _: bool) -> Result<()> {
    Ok(())
}

fn command(loaded: &Loaded, os: Os) -> Option<&str> {
    let signing = &loaded.project.signing;
    match os {
        Os::Windows => signing.windows.as_deref(),
        Os::Macos => signing.macos.as_deref(),
        Os::Linux => signing.linux.as_deref(),
        Os::Freebsd => signing.freebsd.as_deref(),
    }
}

pub fn check(loaded: &Loaded) -> Vec<Diagnostic> {
    let mut messages = Vec::new();
    for os in Os::ALL {
        let field = format!("signing.{}", os.key());
        let Some(command) = command(loaded, os).filter(|c| !c.trim().is_empty()) else { continue };
        let mut mentioned = false;
        let result = placeholder::expand(command, |name| {
            mentioned |= name == "file";
            // Whether a variable is set only matters while building.
            (name == "file" || name.starts_with("env:")).then(String::new)
        });
        if let Err(e) = result {
            messages.push(Diagnostic::error(field, mistake(&e)));
        } else if !mentioned {
            messages.push(
                Diagnostic::error(field, say!("the command does not say where the file belongs"))
                    .help(say!("write {file} in its place"))
                    .fix(say!("Append the file"), quoted(&format!("{command} \"{{file}}\""))),
            );
        }
    }
    messages
}

/// Splits a command line at its spaces. Parts with spaces are in quotes.
pub fn split(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            c if c.is_whitespace() && !quoted => out.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word);
    out
}
