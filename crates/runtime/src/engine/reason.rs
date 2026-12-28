//! Failures that people can do something about. The wizard shows them in their language.

use crate::sys;
use installwerk_core::lang::size;
use std::{
    fmt, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Cancelled,
    /// A newer version is installed.
    Newer(String),
    Space {
        needed: u64,
        free: u64,
    },
    /// The space ran out in between, for example because of a quota or another program.
    Full,
    Access(PathBuf),
    InUse(PathBuf),
    /// Something that is not ours occupies the place.
    Occupied(PathBuf),
    /// Not a path where a folder can be.
    Folder(PathBuf),
    NeedsAdmin,
    /// These programs have to be closed first.
    Running(Vec<PathBuf>),
    /// The computer is too old: names of the needed and the installed system.
    System(String, String),
    /// Software of others could not be installed: its name and what went wrong.
    Software(String, Trouble),
    /// A new version of the program could not be loaded.
    Update(Trouble),
    /// A command of the project has explained in its own words why it failed.
    Command(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Download,
    /// The file is not the one that the author of the project meant.
    Signature,
    /// Its installer reported this result.
    Code(i32),
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::Cancelled => f.write_str("cancelled"),
            Reason::Newer(version) => write!(f, "a newer version ({version}) is already installed"),
            Reason::Space { needed, free } => {
                write!(f, "not enough space: {} needed, {} available", size(*needed, "en"), size(*free, "en"))
            }
            Reason::Full => f.write_str("not enough space on the disk"),
            Reason::Access(path) => write!(f, "access denied: {}", path.display()),
            Reason::InUse(path) => write!(f, "{} is used by another program", path.display()),
            Reason::Occupied(path) => write!(f, "{} exists and is not part of the program", path.display()),
            Reason::Folder(path) => write!(f, "{} cannot be used as folder", path.display()),
            Reason::NeedsAdmin => f.write_str("administrator rights are needed"),
            Reason::Running(paths) => {
                let names: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
                write!(f, "please close first: {}", names.join(", "))
            }
            Reason::System(needed, found) => write!(f, "{needed} is needed, but this is {found}"),
            Reason::Command(text) => f.write_str(text),
            Reason::Software(name, trouble) => write!(f, "cannot install {name}: {trouble}"),
            Reason::Update(trouble) => write!(f, "no update: {trouble}"),
        }
    }
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Trouble::Download => f.write_str("the download failed"),
            Trouble::Signature => f.write_str("the file is not genuine"),
            Trouble::Code(code) => write!(f, "its installer ended with {code}"),
        }
    }
}

impl std::error::Error for Reason {}

/// Adds the affected path to an error and recognises the common causes.
pub fn explain(error: io::Error, action: &str, path: &Path) -> anyhow::Error {
    if sys::is_in_use(&error) {
        return Reason::InUse(path.to_owned()).into();
    }
    match error.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            Reason::Access(path.to_owned()).into()
        }
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Reason::Full.into(),
        _ => anyhow::Error::new(error).context(format!("cannot {action} {}", path.display())),
    }
}
