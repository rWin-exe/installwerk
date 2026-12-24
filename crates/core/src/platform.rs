//! Operating systems, processor architectures and combinations of both.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Windows,
    Macos,
    Linux,
    Freebsd,
}

impl Os {
    pub const ALL: [Os; 4] = [Os::Windows, Os::Macos, Os::Linux, Os::Freebsd];

    pub const fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(target_os = "freebsd") {
            Os::Freebsd
        } else {
            Os::Linux
        }
    }

    /// The name used in project files and file names.
    pub const fn key(self) -> &'static str {
        match self {
            Os::Windows => "windows",
            Os::Macos => "macos",
            Os::Linux => "linux",
            Os::Freebsd => "freebsd",
        }
    }

    /// The name shown to people.
    pub const fn label(self) -> &'static str {
        match self {
            Os::Windows => "Windows",
            Os::Macos => "macOS",
            Os::Linux => "Linux",
            Os::Freebsd => "FreeBSD",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    X64,
    Arm64,
}

impl Arch {
    pub const ALL: [Arch; 2] = [Arch::X64, Arch::Arm64];

    /// The architecture this program was compiled for.
    pub const fn compiled() -> Arch {
        if cfg!(target_arch = "aarch64") { Arch::Arm64 } else { Arch::X64 }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Arch::X64 => "x64",
            Arch::Arm64 => "arm64",
        }
    }
}

/// `windows`, `linux-arm64` and so on. Without an architecture it stands for all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Platform {
    pub os: Os,
    pub arch: Option<Arch>,
}

impl Platform {
    pub const fn new(os: Os, arch: Option<Arch>) -> Self {
        Platform { os, arch }
    }

    /// The system this program runs on.
    pub const fn current() -> Self {
        Platform { os: Os::current(), arch: Some(Arch::compiled()) }
    }

    /// Whether a program for `self` can be started on `computer`. On ARM processors, Windows and macOS translate
    /// programs for x64.
    pub fn runs_on(self, computer: Platform) -> bool {
        let translated = self.arch == Some(Arch::X64) && matches!(self.os, Os::Windows | Os::Macos);
        self.applies_to(computer) || (self.os == computer.os && translated)
    }

    /// Whether something meant for `self` applies to `target`. A target without architecture (a
    /// universal macOS build, for example) accepts everything for its system.
    pub fn applies_to(self, target: Platform) -> bool {
        self.os == target.os
            && match (self.arch, target.arch) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.os.key())?;
        if let Some(arch) = self.arch {
            write!(f, "-{}", arch.key())?;
        }
        Ok(())
    }
}

impl FromStr for Platform {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let (os, arch) = match s.split_once('-') {
            Some((os, arch)) => (os, Some(arch)),
            None => (s, None),
        };
        let os = Os::ALL.into_iter().find(|o| o.key() == os);
        let arch = match arch {
            None | Some("universal") => Some(None),
            Some(key) => Arch::ALL.into_iter().find(|a| a.key() == key).map(Some),
        };
        match (os, arch) {
            (Some(os), Some(arch)) => Ok(Platform { os, arch }),
            _ => Err(format!(
                "unknown system \"{s}\"; use windows, macos, linux or freebsd, optionally followed by -x64 or -arm64"
            )),
        }
    }
}

impl Serialize for Platform {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Platform {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?.parse().map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_systems_translate_programs() {
        let runs = |program: &str, computer: &str| {
            program.parse::<Platform>().unwrap().runs_on(computer.parse().unwrap())
        };
        assert!(runs("windows-x64", "windows-arm64") && !runs("windows-arm64", "windows-x64"));
        assert!(runs("macos", "macos-arm64") && runs("linux-x64", "linux-x64"));
        assert!(!runs("linux-x64", "linux-arm64") && !runs("windows-x64", "linux-x64"));
        assert!(!runs("freebsd-x64", "freebsd-arm64") && !runs("linux-x64", "freebsd-x64"));
    }

    #[test]
    fn parses_and_prints_the_same_name() {
        for name in ["windows", "windows-x64", "macos-arm64", "linux", "freebsd-x64"] {
            assert_eq!(name.parse::<Platform>().unwrap().to_string(), name);
        }
        assert_eq!("macos-universal".parse::<Platform>().unwrap().to_string(), "macos");
        assert!("win32".parse::<Platform>().is_err());
        assert!("linux-riscv".parse::<Platform>().is_err());
    }

    #[test]
    fn a_filter_without_architecture_covers_all() {
        let p = |s: &str| s.parse::<Platform>().unwrap();
        assert!(p("windows").applies_to(p("windows-arm64")));
        assert!(p("macos-arm64").applies_to(p("macos")));
        assert!(!p("linux-x64").applies_to(p("linux-arm64")));
        assert!(!p("linux").applies_to(p("windows")));
    }
}
