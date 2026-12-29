//! Names of rows, short names of files, and numbers that nobody else uses.

use installwerk_core::container::hex;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

/// The names of rows that are taken. Windows allows letters, digits, dots and underscores.
#[derive(Default)]
pub struct Ids(BTreeSet<String>);

impl Ids {
    /// A name that somebody who looks into the package can recognise. `longest` is what its column allows.
    pub fn make(&mut self, kind: &str, name: &str, longest: usize) -> String {
        let valid = |c: char| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' };
        let mut plain: String = kind.chars().chain(name.chars().map(valid)).collect();
        if !plain.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            plain.insert(0, '_');
        }
        let mut id = plain.clone();
        let mut number = 0;
        while id.len() > longest || self.0.contains(&id.to_lowercase()) {
            let sum = hex(&Sha256::digest(format!("{name}\n{number}")));
            plain.truncate(longest - 9);
            id = format!("{plain}_{}", &sum[..8]);
            number += 1;
        }
        self.0.insert(id.to_lowercase());
        id
    }
}

/// Programs from the last century need names with up to eight letters and an ending with three. Where the real name is
/// longer, both are written down: `k3jd82ma.txt|My notes.txt`.
pub fn both(name: &str, folder: &str) -> String {
    let simple = |text: &str| text.chars().all(|c| c.is_ascii_alphanumeric() || "_-~$#@!".contains(c));
    let (start, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    let fits = (1..=8).contains(&start.len()) && ending.len() <= 3 && !name.ends_with('.');
    if fits && simple(start) && simple(ending) {
        return name.to_owned();
    }
    let sum = Sha256::digest(format!("{}\n{}", folder.to_lowercase(), name.to_lowercase()));
    let mut short: String = sum
        .iter()
        .take(8)
        .map(|b| char::from(b"abcdefghijklmnopqrstuvwxyz234567"[usize::from(b % 32)]))
        .collect();
    let ending: String = ending.chars().filter(char::is_ascii_alphanumeric).take(3).collect();
    if !ending.is_empty() && name.contains('.') {
        short = format!("{short}.{ending}");
    }
    format!("{short}|{name}")
}

/// A number in the notation of Windows that is always the same for the same parts, and never for others.
pub fn guid(parts: &[&str]) -> String {
    // Belongs to Installwerk alone.
    const OURS: [u8; 16] =
        [0x6f, 0x1c, 0x3d, 0x52, 0x9a, 0x0b, 0x4e, 0x77, 0x8d, 0x24, 0x5b, 0xe1, 0x70, 0xc8, 0x3a, 0x96];
    let sum = Sha1::new().chain_update(OURS).chain_update(parts.join("\n")).finalize();
    let mut bytes: [u8; 16] = std::array::from_fn(|i| sum[i]);
    // Says that it was made from a name.
    bytes[6] = bytes[6] & 0x0f | 0x50;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let text = hex(&bytes).to_uppercase();
    format!("{{{}-{}-{}-{}-{}}}", &text[..8], &text[8..12], &text[12..16], &text[16..20], &text[20..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_get_names_that_can_be_recognised() {
        let mut ids = Ids::default();
        assert_eq!(ids.make("file_", "notes.exe", 72), "file_notes.exe");
        assert_eq!(ids.make("", "shortcut-desktop", 38), "shortcut_desktop");
        let same = ids.make("file_", "Notes.EXE", 72);
        assert!(same.starts_with("file_Notes.EXE_") && same.len() == 23, "{same}");
        assert_eq!(ids.make("", "7zip", 38), "_7zip");
        let long = ids.make("file_", &"ä".repeat(100), 72);
        assert!(long.len() == 72 && long.is_ascii(), "{long}");
        assert_ne!(ids.make("file_", &"ö".repeat(100), 72), long);
    }

    #[test]
    fn old_programs_get_short_names() {
        for name in ["notes.exe", "README", "a_b-c.txt"] {
            assert_eq!(both(name, ""), name);
        }
        for (name, ending) in [
            ("My notes.txt", ".txt"),
            ("archive.tar.gz", ".gz"),
            ("page.html", ".htm"),
            ("übersicht", ""),
            (".hidden", ".hid"),
            ("a b", ""),
        ] {
            let both = both(name, "x");
            let (short, long) = both.split_once('|').unwrap();
            assert!(long == name && short.len() == 8 + ending.len() && short.ends_with(ending), "{both}");
        }
        assert_ne!(both("My notes.txt", "a"), both("My notes.txt", "b"));
    }

    #[test]
    fn numbers_depend_on_all_parts() {
        let number = guid(&["a", "b"]);
        assert_eq!(number, guid(&["a", "b"]));
        assert_ne!(number, guid(&["a", "c"]));
        assert!(number.len() == 38 && number.starts_with('{') && &number[15..16] == "5", "{number}");
    }
}
