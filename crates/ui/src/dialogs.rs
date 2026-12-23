//! File dialogs of the operating system.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Folder,
    /// A file with one of these endings; an empty list allows all.
    File(&'static [&'static str]),
}

/// Whether dialogs work on this computer. Paths can always be typed as well.
#[cfg(any(windows, target_os = "macos"))]
pub fn available() -> bool {
    true
}

/// Lets the user choose; `answer` is only called if they do.
#[cfg(any(windows, target_os = "macos"))]
pub fn pick(what: Pick, start: PathBuf, answer: impl FnOnce(PathBuf) + Send + 'static) {
    let dialog = rfd::FileDialog::new().set_directory(start);
    let chosen = match what {
        Pick::Folder => dialog.pick_folder(),
        Pick::File([]) => dialog.pick_file(),
        Pick::File(endings) => dialog.add_filter(endings.join(", "), endings).pick_file(),
    };
    if let Some(path) = chosen {
        answer(path);
    }
}

/// The dialogs of Linux desktops come from small programs that nearly every desktop has.
#[cfg(all(unix, not(target_os = "macos")))]
fn helper() -> Option<&'static str> {
    static FOUND: std::sync::OnceLock<Option<&str>> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| {
        let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("KDE"));
        let order = if kde { ["kdialog", "zenity"] } else { ["zenity", "kdialog"] };
        let paths = std::env::var_os("PATH")?;
        order.into_iter().find(|name| std::env::split_paths(&paths).any(|p| p.join(name).is_file()))
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn available() -> bool {
    helper().is_some()
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn pick(what: Pick, start: PathBuf, answer: impl FnOnce(PathBuf) + Send + 'static) {
    let Some(program) = helper() else { return };
    std::thread::spawn(move || {
        let start = format!("{}/", start.display());
        let mut command = std::process::Command::new(program);
        let patterns =
            |endings: &[&str]| endings.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(" ");
        match (program, what) {
            ("zenity", Pick::Folder) => {
                command.args(["--file-selection", "--directory", "--filename", &start]);
            }
            ("zenity", Pick::File(endings)) => {
                command.args(["--file-selection", "--filename", &start]);
                if !endings.is_empty() {
                    command.arg(format!("--file-filter={}", patterns(endings)));
                }
            }
            (_, Pick::Folder) => {
                command.args(["--getexistingdirectory", &start]);
            }
            (_, Pick::File(endings)) => {
                command.args(["--getopenfilename", &start]);
                if !endings.is_empty() {
                    command.arg(patterns(endings));
                }
            }
        }
        let Ok(output) = command.output() else { return };
        let text = String::from_utf8_lossy(&output.stdout);
        let path = PathBuf::from(text.trim_end_matches('\n'));
        if output.status.success() && path.is_absolute() {
            answer(path);
        }
    });
}
