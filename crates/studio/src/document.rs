//! The project that is being edited: form and text view work on the same source text.

use installwerk_builder::{Diagnostic, load};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use toml_edit::DocumentMut;

pub struct Document {
    pub file: PathBuf,
    /// The contents of the text view. May contain mistakes while somebody is typing.
    pub text: String,
    /// The last version without mistakes in the notation; the form shows this one.
    pub toml: DocumentMut,
    /// Why the text cannot be read at the moment.
    pub broken: Option<Diagnostic>,
    /// Counts changes.
    pub revision: u64,
    saved: String,
    /// The file ends its lines like Windows does. It stays that way, or version control would show every line as new.
    windows_lines: bool,
    undo: Vec<String>,
    redo: Vec<String>,
    last: Option<(String, Instant)>,
}

impl Document {
    pub fn open(file: &Path) -> anyhow::Result<Document> {
        let (text, windows_lines) = read_file(file)?;
        Ok(Document { windows_lines, ..Self::new(file, text.clone(), text) })
    }

    /// `saved` is what the file contains.
    pub fn new(file: &Path, text: String, saved: String) -> Document {
        let mut document = Document {
            file: file.to_owned(),
            text: String::new(),
            toml: DocumentMut::new(),
            broken: None,
            revision: 0,
            saved,
            windows_lines: false,
            undo: Vec::new(),
            redo: Vec::new(),
            last: None,
        };
        document.read(text);
        document
    }

    pub fn folder(&self) -> &Path {
        self.file.parent().unwrap_or(Path::new("."))
    }

    fn read(&mut self, text: String) {
        match text.parse() {
            Ok(toml) => {
                self.toml = toml;
                self.broken = None;
            }
            Err(_) => self.broken = load::parse(&text).err(),
        }
        self.text = text;
        self.revision += 1;
    }

    /// Remembers the current state for "undo". Typing in the same place counts as one step.
    fn remember(&mut self, place: &str) {
        let now = Instant::now();
        let continues = matches!(&self.last, Some((p, time))
            if p == place && now.duration_since(*time) < Duration::from_millis(1200));
        if !continues {
            self.undo.push(self.text.clone());
            // Nobody goes back further, and the memory is limited.
            if self.undo.len() > 300 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last = Some((place.to_owned(), now));
    }

    /// Changes settings from the form. `place` names what is being changed.
    pub fn edit(&mut self, place: &str, change: impl FnOnce(&mut DocumentMut)) {
        let mut toml = self.toml.clone();
        change(&mut toml);
        let text = toml.to_string();
        if text != self.text {
            self.remember(place);
            self.toml = toml;
            self.text = text;
            self.broken = None;
            self.revision += 1;
        }
    }

    /// Takes over the contents of the text view.
    pub fn type_text(&mut self, text: String) {
        if text != self.text {
            self.remember("text");
            self.read(text);
        }
    }

    /// Which setting was changed last.
    pub fn last_place(&self) -> Option<&str> {
        self.last.as_ref().map(|(place, _)| place.as_str())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(text) = self.undo.pop() {
            self.redo.push(self.text.clone());
            self.last = None;
            self.read(text);
        }
    }

    pub fn redo(&mut self) {
        if let Some(text) = self.redo.pop() {
            self.undo.push(self.text.clone());
            self.last = None;
            self.read(text);
        }
    }

    /// Whether another program has written the file in the meantime.
    pub fn changed_outside(&self) -> bool {
        read_file(&self.file).is_ok_and(|(text, _)| text != self.saved)
    }

    /// Takes over the contents of the file.
    pub fn reload(&mut self) -> anyhow::Result<()> {
        let (text, windows_lines) = read_file(&self.file)?;
        self.windows_lines = windows_lines;
        self.saved.clone_from(&text);
        self.type_text(text);
        Ok(())
    }

    pub fn is_changed(&self) -> bool {
        self.text != self.saved
    }

    /// Writes the file. An unfinished write never destroys the old version.
    pub fn save(&mut self) -> anyhow::Result<()> {
        // Only the contents change: a link stays a link, and the rights stay the same.
        let file = self.file.canonicalize().unwrap_or_else(|_| self.file.clone());
        let unfinished = file.with_extension("toml.unfinished");
        let text = if self.windows_lines { self.text.replace('\n', "\r\n") } else { self.text.clone() };
        let written = std::fs::write(&unfinished, text).and_then(|()| {
            if let Ok(about) = file.metadata() {
                std::fs::set_permissions(&unfinished, about.permissions())?;
            }
            std::fs::rename(&unfinished, &file)
        });
        if let Err(e) = written {
            let _ = std::fs::remove_file(&unfinished);
            return Err(e.into());
        }
        self.saved = self.text.clone();
        Ok(())
    }
}

/// The text with simple line breaks, and whether the file has those of Windows.
fn read_file(file: &Path) -> std::io::Result<(String, bool)> {
    let text = std::fs::read_to_string(file)?;
    Ok((text.replace("\r\n", "\n"), text.contains("\r\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use installwerk_builder::edit;

    fn document() -> Document {
        let text = "[app]\nname = \"A\"\nversion = \"1\"\n".to_owned();
        Document::new(Path::new("/x/installwerk.toml"), text.clone(), text)
    }

    #[test]
    fn typing_in_one_field_is_one_step() {
        let mut d = document();
        for name in ["Ab", "Abc", "Abcd"] {
            d.edit("app.name", |t| edit::set(t, "app.name", name));
        }
        d.edit("app.version", |t| edit::set(t, "app.version", "2"));
        assert!(d.is_changed());
        d.undo();
        assert_eq!(edit::text(&d.toml, "app.name").as_deref(), Some("Abcd"));
        d.undo();
        assert_eq!(edit::text(&d.toml, "app.name").as_deref(), Some("A"));
        assert!(!d.is_changed() && !d.can_undo());
        d.redo();
        d.redo();
        assert_eq!(edit::text(&d.toml, "app.version").as_deref(), Some("2"));
    }

    #[test]
    fn mistakes_in_the_text_do_not_destroy_the_form() {
        let mut d = document();
        d.type_text("[app]\nname = \"A".into());
        assert!(d.broken.is_some());
        assert_eq!(
            edit::text(&d.toml, "app.version").as_deref(),
            Some("1"),
            "the form shows the last good state"
        );
        d.type_text("[app]\nname = \"B\"\nversion = \"1\"\n".into());
        assert!(d.broken.is_none());
        assert_eq!(edit::text(&d.toml, "app.name").as_deref(), Some("B"));
    }

    #[test]
    fn saving_replaces_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("installwerk.toml");
        std::fs::write(&file, "[app]\r\nname = \"A\"\r\n").unwrap();
        let mut d = Document::open(&file).unwrap();
        d.edit("app.name", |t| edit::set(t, "app.name", "B"));
        d.save().unwrap();
        assert!(!d.is_changed());
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "[app]\r\nname = \"B\"\r\n",
            "nothing else changes"
        );
        assert!(!d.changed_outside());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn links_and_rights_survive_saving() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("shared.toml"), dir.path().join("installwerk.toml"));
        std::fs::write(&real, "[app]\nname = \"A\"\n").unwrap();
        std::fs::set_permissions(&real, PermissionsExt::from_mode(0o640)).unwrap();
        symlink("shared.toml", &link).unwrap();
        let mut d = Document::open(&link).unwrap();
        d.edit("app.name", |t| edit::set(t, "app.name", "B"));
        d.save().unwrap();
        assert!(link.is_symlink() && std::fs::read_to_string(&real).unwrap().contains("\"B\""));
        assert_eq!(real.metadata().unwrap().permissions().mode() & 0o777, 0o640);
    }
}
