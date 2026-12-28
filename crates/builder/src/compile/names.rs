//! Short names, made from the names that people see.

use installwerk_core::container::hex;
use sha2::{Digest, Sha256};

/// A short name for files and folders. Names in other alphabets have none, but every project has an ID.
pub fn short_name(name: &str, id: &str) -> String {
    [slug(name), slug(id)].into_iter().find(|short| !short.is_empty()).unwrap_or_else(|| "app".into())
}

/// The ID for a new project. A name in another alphabet becomes a number, which stays the same for the same name.
pub fn suggested_id(publisher: &str, name: &str) -> String {
    let short = match slug(name) {
        short if short.is_empty() && !name.trim().is_empty() => {
            format!("app-{}", &hex(&Sha256::digest(name.trim()))[..8])
        }
        short => short,
    };
    match slug(publisher) {
        publisher if publisher.is_empty() || publisher == short || short.is_empty() => short,
        publisher => format!("{publisher}.{short}"),
    }
}

/// Lower-case letters, digits and hyphens: `Ä & B Notes` becomes `ae-b-notes`.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        match c {
            'a'..='z' | '0'..='9' => out.push(c),
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            'à' | 'á' | 'â' | 'ã' | 'å' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ø' => out.push('o'),
            'ù' | 'ú' | 'û' => out.push('u'),
            'ñ' => out.push('n'),
            'ç' => out.push('c'),
            _ if !out.is_empty() && !out.ends_with('-') => out.push('-'),
            _ => {}
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// A name that is allowed as folder on every system.
pub(super) fn folder_name(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c)).collect();
    clean.trim().trim_end_matches('.').to_owned()
}

pub(super) fn some(text: String, otherwise: &str) -> String {
    if text.is_empty() { otherwise.into() } else { text }
}
