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
    undo: Vec<String>,
    redo: Vec<String>,
    last: Option<(String, Instant)>,
}

impl Document {
    pub fn open(file: &Path) -> anyhow::Result<Document> {
        let text = std::fs::read_to_string(file)?.replace("\r\n", "\n");
        Ok(Self::new(file, text.clone(), text))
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
        std::fs::read_to_string(&self.file).is_ok_and(|text| text.replace("\r\n", "\n") != self.saved)
    }

    /// Takes over the contents of the file.
    pub fn reload(&mut self) -> anyhow::Result<()> {
        let text = std::fs::read_to_string(&self.file)?.replace("\r\n", "\n");
        self.saved.clone_from(&text);
        self.type_text(text);
        Ok(())
    }

    pub fn is_changed(&self) -> bool {
        self.text != self.saved
    }

    /// Writes the file. An unfinished write never destroys the old version.
    pub fn save(&mut self) -> anyhow::Result<()> {
        let unfinished = self.file.with_extension("toml.unfinished");
        std::fs::write(&unfinished, &self.text)?;
        std::fs::rename(&unfinished, &self.file)?;
        self.saved = self.text.clone();
        Ok(())
    }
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
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "[app]\nname = \"B\"\n");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
