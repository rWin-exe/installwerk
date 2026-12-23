//! Failures that people can do something about. The wizard shows them in their language.

use crate::sys;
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
    Access(PathBuf),
    InUse(PathBuf),
    /// Something that is not ours occupies the place.
    Occupied(PathBuf),
    /// Not a path where a folder can be.
    Folder(PathBuf),
    NeedsAdmin,
    /// These programs have to be closed first.
    Running(Vec<PathBuf>),
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::Cancelled => f.write_str("cancelled"),
            Reason::Newer(version) => write!(f, "a newer version ({version}) is already installed"),
            Reason::Space { needed, free } => {
                write!(f, "not enough space: {} needed, {} available", size(*needed), size(*free))
            }
            Reason::Access(path) => write!(f, "access denied: {}", path.display()),
            Reason::InUse(path) => write!(f, "{} is used by another program", path.display()),
            Reason::Occupied(path) => write!(f, "{} exists and is not part of the program", path.display()),
            Reason::Folder(path) => write!(f, "{} cannot be used as folder", path.display()),
            Reason::NeedsAdmin => f.write_str("administrator rights are needed"),
            Reason::Running(paths) => {
                let names: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
                write!(f, "please close first: {}", names.join(", "))
            }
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
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            Reason::Space { needed: 0, free: 0 }.into()
        }
        _ => anyhow::Error::new(error).context(format!("cannot {action} {}", path.display())),
    }
}

/// `12.3 MB`
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 999.5 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if value < 9.95 && unit > 0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{:.0} {}", value.ceil(), UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sizes_are_short() {
        for (bytes, text) in [
            (0, "0 KB"),
            (1, "1 KB"),
            (999_000, "999 KB"),
            (1_500_000, "1.5 MB"),
            (52_300_000, "53 MB"),
            (4_200_000_000, "4.2 GB"),
        ] {
            assert_eq!(super::size(bytes), text);
        }
    }
}
