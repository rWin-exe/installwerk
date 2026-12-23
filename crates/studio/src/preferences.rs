//! What the Studio remembers between two starts.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub language: Option<String>,
    pub look: Look,
    /// The latest project comes first.
    pub recent: Vec<PathBuf>,
    #[serde(skip)]
    file: Option<PathBuf>,
}

impl Preferences {
    /// Unreadable preferences are no reason to complain; the defaults are fine.
    pub fn load() -> Preferences {
        let Some(file) = Self::place() else { return Preferences::default() };
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let mut preferences: Preferences = serde_json::from_str(&text).unwrap_or_default();
        preferences.recent.retain(|p| p.is_file());
        preferences.file = Some(file);
        preferences
    }

    fn place() -> Option<PathBuf> {
        let variable = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let folder = if cfg!(windows) {
            variable("APPDATA")?
        } else if cfg!(target_os = "macos") {
            variable("HOME")?.join("Library/Application Support")
        } else {
            variable("XDG_CONFIG_HOME").or_else(|| Some(variable("HOME")?.join(".config")))?
        };
        Some(folder.join("Installwerk").join("studio.json"))
    }

    pub fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(file, serde_json::to_vec_pretty(self).expect("plain data"));
    }

    pub fn remember(&mut self, project: &Path) {
        self.recent.retain(|p| p != project);
        self.recent.insert(0, project.to_owned());
        self.recent.truncate(8);
        self.save();
    }

    pub fn forget(&mut self, project: &Path) {
        self.recent.retain(|p| p != project);
        self.save();
    }
}
