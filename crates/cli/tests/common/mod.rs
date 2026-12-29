//! What several tests need: runtimes, a project in a temporary folder and a look at what is installed.
#![allow(dead_code)]

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::OnceLock,
};
use tempfile::TempDir;

pub const EXE: &str = env::consts::EXE_SUFFIX;

/// Uses the runtimes in `INSTALLWERK_RUNTIMES` or compiles the one for this system.
pub fn runtimes() -> &'static Path {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        if let Some(folder) = env::var_os("INSTALLWERK_RUNTIMES") {
            return folder.into();
        }
        // On other systems than this one, somebody has compiled and copied it beforehand.
        if Path::new(env!("CARGO")).exists() {
            let status =
                Command::new(env!("CARGO")).args(["build", "-q", "-p", "installwerk-runtime"]).status();
            assert!(status.unwrap().success());
        }
        let built = Path::new(env!("CARGO_BIN_EXE_installwerk")).parent().unwrap();
        let folder = built.join("test-runtimes");
        fs::create_dir_all(&folder).unwrap();
        let name = match env::consts::OS {
            "macos" => "macos".to_owned(),
            os => format!("{os}-{}{EXE}", if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" }),
        };
        fs::copy(built.join(format!("installwerk-runtime{EXE}")), folder.join(name)).unwrap();
        folder
    })
}

pub struct Test {
    pub dir: TempDir,
    pub id: String,
}

impl Test {
    pub fn new(name: &str) -> Test {
        // The process number keeps parallel runs apart.
        Test {
            dir: tempfile::tempdir().unwrap(),
            id: format!("installwerk-test-{name}-{}", std::process::id()),
        }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn command(&self, program: impl AsRef<Path>, args: &[&str]) -> Output {
        let mut command = Command::new(program.as_ref());
        command.args(args).current_dir(self.dir.path()).env("INSTALLWERK_RUNTIMES", runtimes());
        if cfg!(unix) {
            command
                .env("HOME", self.path("home"))
                .env_remove("XDG_DATA_HOME")
                .env_remove("XDG_CONFIG_HOME")
                // Do not write into the metadata store of the desktop session of the developer.
                .env("GIO_USE_VFS", "local");
        }
        // Keys for updates are stored here.
        command.env("APPDATA", self.path("home"));
        loop {
            match command.output() {
                Ok(output) => return output,
                // While another test starts a program, Linux takes a new file for one that is still in use.
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(e) => panic!("cannot start {}: {e}", program.as_ref().display()),
            }
        }
    }

    pub fn installwerk(&self, args: &[&str]) -> String {
        let out = self.command(env!("CARGO_BIN_EXE_installwerk"), args);
        let text =
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "installwerk {args:?} failed:\n{text}");
        text
    }

    /// Where the record and the uninstaller are.
    pub fn state(&self) -> PathBuf {
        let base = match env::consts::OS {
            "windows" => PathBuf::from(env::var_os("LOCALAPPDATA").unwrap()).join("Installwerk"),
            "macos" => self.path("home/Library/Application Support/Installwerk"),
            _ => self.path("home/.local/share/installwerk"),
        };
        base.join(&self.id)
    }

    pub fn build(&self, version: &str) -> PathBuf {
        let project = self.path("installwerk.toml");
        let text = fs::read_to_string(&project).unwrap();
        let line = text.lines().find(|l| l.starts_with("version")).unwrap();
        fs::write(&project, text.replace(line, &format!("version = \"{version}\""))).unwrap();
        self.installwerk(&["build", "--fast"]);
        let mut built = fs::read_dir(self.path("out")).unwrap().map(|e| e.unwrap().path());
        let built = built.find(|p| p.to_string_lossy().contains(&format!("-{version}-")));
        self.unpack(&built.expect("the installer was built"))
    }

    /// The program to start. On macOS it is inside of an application bundle in an archive.
    pub fn unpack(&self, installer: &Path) -> PathBuf {
        if installer.extension().is_none_or(|e| e != "zip") {
            return installer.to_owned();
        }
        let folder = self.path("unpacked").join(installer.file_stem().unwrap());
        fs::create_dir_all(&folder).unwrap();
        let status = Command::new("ditto").args(["-x", "-k"]).arg(installer).arg(&folder).status().unwrap();
        assert!(status.success());
        let bundle = fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
        assert!(bundle.to_string_lossy().ends_with(".app"));
        bundle.join("Contents/MacOS/installer")
    }

    pub fn run(&self, program: &Path, args: &[&str]) -> i32 {
        let log = self.path("setup.log");
        let out = self.command(program, &[args, &["--log", log.to_str().unwrap()]].concat());
        let text = String::from_utf8_lossy(&out.stderr);
        if !text.is_empty() {
            println!("{}: {text}", program.display());
        }
        out.status.code().unwrap()
    }
}

/// Whether this is not Windows itself, but Wine, which leaves out a few things.
#[cfg(windows)]
pub fn is_imitation() -> bool {
    Path::new("C:\\windows\\system32\\winecfg.exe").exists()
}

/// The part of a log in which Windows Installer says what went wrong.
#[cfg(windows)]
pub fn log_of_windows_installer(path: &Path) -> String {
    let bytes = fs::read(path).unwrap_or_default();
    let units: Vec<u16> = bytes.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let text = if bytes.starts_with(&[0xff, 0xfe]) {
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let lines: Vec<&str> = text.lines().collect();
    let place = lines.iter().position(|line| line.contains("Return value 3")).unwrap_or(lines.len());
    lines[place.saturating_sub(40)..lines.len().min(place + 5)].join("\n")
}
