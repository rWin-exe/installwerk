//! Choosing files and folders. The answer of the system's dialog arrives later.

use installwerk_ui::{
    dialogs::{self, Pick},
    egui::Context,
};
use std::{
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
};

/// What a path is chosen for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wish {
    /// The folder with a finished program becomes a new project.
    New,
    /// An existing project file.
    Open,
    /// One more entry in the list of files.
    AddFiles,
    /// The value of a setting.
    Setting(String),
    /// Folder for a copy of the key for updates.
    SaveKey,
    /// Such a copy.
    LoadKey,
}

#[derive(Clone, Default)]
pub struct Picker {
    answers: Arc<Mutex<Vec<(Wish, PathBuf)>>>,
    /// Some computers have no dialogs; then the path has to be typed.
    typing: Arc<Mutex<Option<(Wish, String)>>>,
}

impl Picker {
    pub fn ask(&self, wish: Wish, what: Pick, start: &Path, ctx: &Context) {
        if !dialogs::available() {
            let text = format!("{}{}", start.display(), std::path::MAIN_SEPARATOR);
            *self.typing.lock().unwrap_or_else(|e| e.into_inner()) = Some((wish, text));
            return;
        }
        let (picker, ctx) = (self.clone(), ctx.clone());
        dialogs::pick(what, start.to_owned(), move |path| {
            picker.answer(wish, path);
            ctx.request_repaint();
        });
    }

    pub fn answer(&self, wish: Wish, path: PathBuf) {
        self.answers.lock().unwrap_or_else(|e| e.into_inner()).push((wish, path));
    }

    pub fn answers(&self) -> Vec<(Wish, PathBuf)> {
        std::mem::take(&mut *self.answers.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The path that is being typed at the moment.
    pub fn typing(&self) -> Option<(Wish, String)> {
        self.typing.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_typing(&self, typing: Option<(Wish, String)>) {
        *self.typing.lock().unwrap_or_else(|e| e.into_inner()) = typing;
    }
}

/// How a project in `folder` refers to `path`: relative if possible, always with `/`.
pub fn relative(folder: &Path, path: &Path) -> String {
    let parts = |p: &Path| -> Vec<_> {
        p.components().filter(|c| *c != Component::CurDir).map(|c| c.as_os_str().to_owned()).collect()
    };
    let (base, target) = (parts(folder), parts(path));
    let common = base.iter().zip(&target).take_while(|(a, b)| a == b).count();
    if common == 0 {
        return path.to_string_lossy().replace('\\', "/");
    }
    let up = base[common..].iter().map(|_| "..".to_owned());
    let down = target[common..].iter().map(|p| p.to_string_lossy().into_owned());
    let text = up.chain(down).collect::<Vec<_>>().join("/");
    if text.is_empty() { ".".into() } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_become_relative_to_the_project() {
        let base = std::env::temp_dir().join("notes");
        assert_eq!(relative(&base, &base.join("dist").join("linux")), "dist/linux");
        assert_eq!(relative(&base, &base), ".");
        assert_eq!(relative(&base.join("setup"), &base.join("dist")), "../dist");
    }
}
