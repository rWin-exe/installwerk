//! Updates: a small file on the web tells which version is the latest and where to get it. Its signature
//! shows that it comes from the author of the program, no matter who runs the web server.

use crate::{Arch, Platform, Text, container::hex};
use anyhow::{Context, Result, ensure};
use ed25519_compact::{KeyPair, PublicKey, Seed, Signature};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Keeps signatures of this kind apart from all others that could be made with the same key.
const PURPOSE: &str = "installwerk update\n";

/// What an installed program has to know to find updates.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Updates {
    /// Address of the file that describes the latest version.
    pub feed: String,
    /// The public half of the key.
    pub key: String,
}

/// The latest version of a program.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Release {
    pub id: String,
    pub version: String,
    /// What is new, for people.
    #[serde(skip_serializing_if = "Text::is_empty")]
    pub notes: Text,
    /// The installers for each system.
    pub files: BTreeMap<String, Download>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Download {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// The contents are a text of their own, so that the signature belongs to exactly these letters.
#[derive(Serialize, Deserialize)]
struct Signed {
    content: String,
    signature: String,
}

impl Release {
    /// Reads the file from the web. Whatever is not signed with the other half of the key is refused.
    pub fn verified(file: &[u8], key: &str) -> Result<Release> {
        let signed: Signed =
            serde_json::from_slice(file).context("the description of the update is damaged")?;
        let key = PublicKey::from_slice(&unhex(key)?).ok().context("the key for updates is damaged")?;
        let signature =
            Signature::from_slice(&unhex(&signed.signature)?).ok().context("the signature is damaged")?;
        let valid = key.verify(format!("{PURPOSE}{}", signed.content), &signature).is_ok();
        ensure!(valid, "the description of the update does not come from the author of the program");
        serde_json::from_str(&signed.content).context("the description of the update cannot be read")
    }

    /// The contents of the file for the web. `seed` is the secret half of the key.
    pub fn signed(&self, seed: &[u8; 32]) -> Result<String> {
        let content = serde_json::to_string(self)?;
        let secret = KeyPair::from_seed(Seed::new(*seed)).sk;
        let signature = hex(&secret.sign(format!("{PURPOSE}{content}"), None)[..]);
        Ok(serde_json::to_string_pretty(&Signed { content, signature })? + "\n")
    }

    /// The installer for a system: its own one, one for all processors, or one that the system can translate.
    pub fn installer(&self, computer: Platform) -> Option<&Download> {
        let general = Platform::new(computer.os, None);
        let translated = Platform::new(computer.os, Some(Arch::X64));
        let fitting = [computer, general, translated].into_iter().filter(|p| p.runs_on(computer));
        fitting.into_iter().find_map(|p| self.files.get(&p.to_string()))
    }
}

/// Only encrypted addresses are allowed. Tests offer their files on the same computer, where nothing needs
/// to be encrypted; finished programs know no exception.
pub fn is_protected(url: &str) -> bool {
    url.starts_with("https://") || is_local(url)
}

pub fn is_local(url: &str) -> bool {
    cfg!(debug_assertions) && url.starts_with("http://127.0.0.1:")
}

/// The public half that belongs to a secret one.
pub fn public_key(seed: &[u8; 32]) -> String {
    hex(&KeyPair::from_seed(Seed::new(*seed)).pk[..])
}

pub fn unhex(text: &str) -> Result<Vec<u8>> {
    let digit = |c: u8| char::from(c).to_digit(16).map(|d| d as u8);
    let (pairs, rest) = text.trim().as_bytes().as_chunks::<2>();
    let bytes: Option<Vec<u8>> = pairs.iter().map(|[a, b]| Some(digit(*a)? << 4 | digit(*b)?)).collect();
    bytes.filter(|_| rest.is_empty()).context("only digits from 0 to 9 and a to f are possible")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release() -> Release {
        let file =
            |name: &str| Download { url: format!("https://a.example/{name}"), size: 3, sha256: "00".into() };
        Release {
            id: "acme.notes".into(),
            version: "2.0".into(),
            notes: "Now with ünicode".into(),
            files: ["windows-x64", "macos", "linux-x64"].map(|p| (p.to_owned(), file(p))).into(),
        }
    }

    #[test]
    fn only_the_right_key_is_accepted() {
        let (mine, other) = ([7; 32], [8; 32]);
        let file = release().signed(&mine).unwrap();
        assert_eq!(Release::verified(file.as_bytes(), &public_key(&mine)).unwrap(), release());
        assert!(Release::verified(file.as_bytes(), &public_key(&other)).is_err());
        let changed = file.replace("2.0", "3.0");
        assert!(Release::verified(changed.as_bytes(), &public_key(&mine)).is_err());
        assert!(Release::verified(b"<html>404</html>", &public_key(&mine)).is_err());
    }

    #[test]
    fn every_system_finds_its_installer() {
        let find = |platform: &str| {
            let release = release();
            release.installer(platform.parse().unwrap()).map(|d| d.url.clone())
        };
        assert_eq!(find("windows-x64").unwrap(), "https://a.example/windows-x64");
        assert_eq!(find("windows-arm64").unwrap(), "https://a.example/windows-x64", "it runs there as well");
        assert_eq!(find("macos-arm64").unwrap(), "https://a.example/macos");
        assert_eq!(find("linux-x64").unwrap(), "https://a.example/linux-x64");
        assert_eq!(find("linux-arm64"), None, "nothing translates programs there");
        assert_eq!(find("freebsd-x64"), None);
    }

    #[test]
    fn hexadecimal_numbers() {
        assert_eq!(unhex("00ff1A").unwrap(), [0, 255, 26]);
        assert!(unhex("0").is_err() && unhex("zz").is_err() && unhex("+1").is_err());
    }
}
