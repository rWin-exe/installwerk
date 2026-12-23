//! Text from the project that may exist in several languages.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Either one text for everybody or one per language:
/// `"Notes"` or `{ en = "Notes", de = "Notizen" }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Text {
    Same(String),
    PerLanguage(BTreeMap<String, String>),
}

impl Text {
    /// Best match for a language: exact, then without region, then English, then whatever exists.
    pub fn get(&self, lang: &str) -> &str {
        match self {
            Text::Same(s) => s,
            Text::PerLanguage(map) => {
                let base = lang.split('-').next().unwrap_or(lang);
                map.get(lang)
                    .or_else(|| map.get(base))
                    .or_else(|| map.get("en"))
                    .or_else(|| map.values().next())
                    .map_or("", String::as_str)
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Text::Same(s) => s.trim().is_empty(),
            Text::PerLanguage(map) => map.values().all(|s| s.trim().is_empty()),
        }
    }

    /// All variants, for checks that have to look at each of them.
    pub fn variants(&self) -> Vec<&str> {
        match self {
            Text::Same(s) => vec![s],
            Text::PerLanguage(map) => map.values().map(String::as_str).collect(),
        }
    }

    pub fn map(&self, f: impl Fn(&str) -> String) -> Text {
        match self {
            Text::Same(s) => Text::Same(f(s)),
            Text::PerLanguage(m) => Text::PerLanguage(m.iter().map(|(k, v)| (k.clone(), f(v))).collect()),
        }
    }
}

impl Default for Text {
    fn default() -> Self {
        Text::Same(String::new())
    }
}

impl From<&str> for Text {
    fn from(s: &str) -> Self {
        Text::Same(s.to_owned())
    }
}

impl From<String> for Text {
    fn from(s: String) -> Self {
        Text::Same(s)
    }
}

/// Protects the letters that have a meaning in XML.
pub fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_from_region_to_language_to_english() {
        let t: Text = serde_json::from_str(r#"{"en":"Notes","de":"Notizen","pt-BR":"Notas"}"#).unwrap();
        assert_eq!(t.get("de"), "Notizen");
        assert_eq!(t.get("de-AT"), "Notizen");
        assert_eq!(t.get("pt-BR"), "Notas");
        assert_eq!(t.get("fr"), "Notes");
        assert_eq!(Text::from("Same").get("fr"), "Same");
    }
}
