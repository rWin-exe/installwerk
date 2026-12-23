//! Keys for updates. The public half is a part of the project and of every installer; the secret half stays
//! on the computer of the author, outside of the project, so that it never gets published by accident.

use crate::diagnostic::{Explain, say};
use anyhow::{Result, bail, ensure};
use installwerk_core::update::{public_key, unhex};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// For computers that build automatically: the secret half as text.
pub const VARIABLE: &str = "INSTALLWERK_KEY";

/// The folder for everything that belongs to one person: preferences and keys.
pub fn personal_folder() -> Option<PathBuf> {
    let variable = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let folder = if cfg!(windows) {
        variable("APPDATA")?
    } else if cfg!(target_os = "macos") {
        variable("HOME")?.join("Library/Application Support")
    } else {
        variable("XDG_CONFIG_HOME").or_else(|| Some(variable("HOME")?.join(".config")))?
    };
    Some(folder.join("Installwerk"))
}

fn key_folder() -> Result<PathBuf> {
    Ok(personal_folder().ok_or_else(|| say!("your personal folder cannot be found"))?.join("keys"))
}

/// Both halves of a key.
#[derive(Clone)]
pub struct Key {
    seed: [u8; 32],
    pub public: String,
}

impl Key {
    fn from_seed(seed: [u8; 32]) -> Key {
        Key { public: public_key(&seed), seed }
    }

    pub fn seed(&self) -> &[u8; 32] {
        &self.seed
    }

    /// Reads the contents of a key file, or just the secret number.
    pub fn parse(text: &str) -> Result<Key> {
        let line = text.lines().find_map(|l| l.trim().strip_prefix("secret:")).unwrap_or(text);
        let seed = unhex(line).ok().and_then(|bytes| bytes.try_into().ok());
        Ok(Key::from_seed(seed.ok_or_else(|| say!("this is not a key for updates"))?))
    }

    fn to_text(&self, name: &str) -> String {
        format!(
            "Key for updates of {name}\n\n\
             Keep this file secret, and keep a copy in a safe place. Without it, nobody can publish updates\n\
             for programs that are installed already.\n\n\
             public: {}\nsecret: {}\n",
            self.public,
            self.seed.iter().map(|b| format!("{b:02x}")).collect::<String>()
        )
    }
}

/// Where the secret half of a key is on this computer.
pub fn place(public: &str) -> Result<PathBuf> {
    ensure!(unhex(public).is_ok_and(|k| k.len() == 32), say!("\"{}\" is not a key for updates", public));
    Ok(key_folder()?.join(format!("{}.txt", &public[..16])))
}

/// Finds the secret half: in the environment or on this computer.
pub fn find(public: &str) -> Result<Key> {
    let key = if let Ok(text) = std::env::var(VARIABLE) {
        Key::parse(&text).explain(|| say!("the variable {}", VARIABLE))?
    } else {
        let path = place(public)?;
        let text = fs::read_to_string(&path).explain(|| {
            say!(
                "the secret half of the key for updates is not on this computer; copy it with \"installwerk key --import\" or set {}",
                VARIABLE
            )
        })?;
        Key::parse(&text).explain(|| say!("{}", path.display()))?
    };
    ensure!(key.public == public, say!("the secret key does not belong to the key in the project"));
    Ok(key)
}

/// Creates a new key and stores its secret half. Returns the public one.
pub fn create(name: &str) -> Result<Key> {
    let mut seed = [0; 32];
    getrandom::fill(&mut seed).map_err(|e| anyhow::anyhow!("the system provides no random numbers: {e}"))?;
    let key = Key::from_seed(seed);
    store(&key, name)?;
    Ok(key)
}

/// Stores a key on this computer.
pub fn store(key: &Key, name: &str) -> Result<PathBuf> {
    let path = place(&key.public)?;
    let folder = key_folder()?;
    fs::create_dir_all(&folder).explain(|| say!("cannot create {}", folder.display()))?;
    write(&path, &key.to_text(name))?;
    Ok(path)
}

/// Writes a copy that people can put into a safe place.
pub fn export(key: &Key, name: &str, path: &Path) -> Result<()> {
    if path.exists() {
        bail!(say!("{} exists already", path.display()));
    }
    write(path, &key.to_text(name))
}

/// Only the owner may read it.
fn write(path: &Path, text: &str) -> Result<()> {
    let message = || say!("cannot write {}", path.display());
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path).explain(message)?;
    std::io::Write::write_all(&mut file, text.as_bytes()).explain(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_survive_a_copy() {
        let dir = tempfile::tempdir().unwrap();
        let key = Key::from_seed([42; 32]);
        let file = dir.path().join("copy.txt");
        export(&key, "Acme Notes", &file).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(Key::parse(&text).unwrap().public, key.public);
        assert_eq!(Key::parse(&"2a".repeat(32)).unwrap().public, key.public, "the number is enough");
        assert!(export(&key, "Acme Notes", &file).is_err(), "never overwrite a key");
        assert!(Key::parse("hello").is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
}
