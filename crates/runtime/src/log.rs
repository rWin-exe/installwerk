//! The log file. It is always written, because nobody can switch it on after something went wrong.

use std::{
    fs::File,
    io::Write,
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
    /// Starts a new log. A file that cannot be created is no reason to stop.
    pub fn create(path: PathBuf) -> Log {
        let open = |path: &Path| {
            path.parent().map(std::fs::create_dir_all).transpose().and_then(|_| File::create(path)).ok()
        };
        // The file may belong to another user of the computer; then this one gets a name of its own.
        let own = path.with_extension(format!("{}.log", std::process::id()));
        let (path, file) = match open(&path) {
            Some(file) => (path, Some(file)),
            None => (own.clone(), open(&own)),
        };
        Log { path, target: Mutex::new(file.map_or(Target::Nowhere, Target::File)) }
    }

    /// A log that another process writes.
    pub fn remote(send: impl Fn(&str) + Send + 'static) -> Log {
        Log { path: PathBuf::new(), target: Mutex::new(Target::Remote(Box::new(send))) }
    }

    /// The usual place: one log per program in the folder for temporary files. Administrators use a folder
    /// where nobody else can prepare anything.
    pub fn default_path(id: &str) -> PathBuf {
        let shared = if cfg!(target_os = "macos") { "/Library/Logs" } else { "/var/log" };
        let folder = if cfg!(unix) && crate::sys::is_admin() && Path::new(shared).is_dir() {
            PathBuf::from(shared)
        } else {
            std::env::temp_dir()
        };
        folder.join(format!("{id}-setup.log"))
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
