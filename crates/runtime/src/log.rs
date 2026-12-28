//! The log file. It is always written, because nobody can switch it on after something went wrong.

use std::{
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Log {
    path: PathBuf,
    target: Mutex<Target>,
}

enum Target {
    File(File),
    /// Another process writes the file.
    Remote(Box<dyn Fn(&str) + Send>),
    Nowhere,
}

impl Log {
    /// Starts a new log in this file. One that cannot be created is no reason to stop.
    pub fn create(path: PathBuf) -> Log {
        Log::start(path, &|path| {
            path.parent().map(std::fs::create_dir_all).transpose()?;
            File::create(path)
        })
    }

    /// Starts a new log at the usual place: one per program in the folder for temporary files. Administrators use a
    /// folder where nobody else can prepare anything.
    pub fn of_program(id: &str) -> Log {
        let shared = Path::new(if cfg!(target_os = "macos") { "/Library/Logs" } else { "/var/log" });
        let admin = cfg!(unix) && crate::sys::is_admin() && shared.is_dir();
        let folder = if admin { shared.to_owned() } else { std::env::temp_dir() };
        // Everybody can create files in the folder for temporary files, for example a link to something that belongs
        // to this user. So the old log goes, and only a new file will do.
        Log::start(folder.join(format!("{id}-setup.log")), &|path| {
            let _ = std::fs::remove_file(path);
            crate::sys::create_private_file(path)
        })
    }

    /// The file may belong to another user of the computer; then this one gets a name of its own.
    fn start(path: PathBuf, open: &dyn Fn(&Path) -> io::Result<File>) -> Log {
        let own = path.with_extension(format!("{}.log", std::process::id()));
        let (path, file) = match open(&path) {
            Ok(file) => (path, Some(file)),
            Err(_) => (own.clone(), open(&own).ok()),
        };
        Log { path, target: Mutex::new(file.map_or(Target::Nowhere, Target::File)) }
    }

    /// A log that another process writes.
    pub fn remote(send: impl Fn(&str) + Send + 'static) -> Log {
        Log { path: PathBuf::new(), target: Mutex::new(Target::Remote(Box::new(send))) }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn write(&self, text: impl AsRef<str>) {
        match &mut *self.target.lock().unwrap_or_else(|e| e.into_inner()) {
            Target::File(file) => {
                let _ = writeln!(file, "{} {}", timestamp(SystemTime::now()), text.as_ref());
            }
            Target::Remote(send) => send(text.as_ref()),
            Target::Nowhere => {}
        }
    }
}

/// `2026-12-23T14:16:51Z`
pub fn timestamp(time: SystemTime) -> String {
    let seconds = time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Counting years from March puts the leap day at the end.
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[cfg(unix)]
    #[test]
    fn nobody_can_redirect_the_log_or_read_it() {
        use std::os::unix::fs::{MetadataExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let precious = dir.path().join("precious");
        std::fs::write(&precious, "mine").unwrap();
        let id = format!("installwerk-test-log-{}", std::process::id());
        let usual = Log::of_program(&id).path().to_owned();
        assert!(usual.ends_with(format!("{id}-setup.log")), "the old log is replaced");
        std::fs::remove_file(&usual).unwrap();
        symlink(&precious, &usual).unwrap();
        let log = Log::of_program(&id);
        log.write("hello");
        assert_eq!(std::fs::read_to_string(&precious).unwrap(), "mine");
        assert!(std::fs::read_to_string(log.path()).unwrap().ends_with("hello\n"));
        assert_eq!(log.path().metadata().unwrap().mode() & 0o777, 0o600);
        std::fs::remove_file(log.path()).unwrap();
    }

    #[test]
    fn timestamps_are_correct() {
        for (seconds, text) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_798_035_411, "2026-12-23T14:16:51Z"),
            (4_107_542_399, "2100-02-28T23:59:59Z"),
        ] {
            assert_eq!(timestamp(UNIX_EPOCH + Duration::from_secs(seconds)), text);
        }
    }
}
