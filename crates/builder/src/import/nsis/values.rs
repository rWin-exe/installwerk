//! Texts, paths and values: variables such as `$INSTDIR`, texts such as `$(Name)` and what takes their place here.

use super::{Reader, flow::Mode, source::NSIS};
use crate::import::{NO_TEXT, OUTSIDE};
use installwerk_core::{Text, placeholder};
use std::collections::BTreeMap;

/// Variables that NSIS brings along.
const VARIABLES: [&str; 47] = [
    "admintools",
    "appdata",
    "cdburn_area",
    "cmdline",
    "commonfiles",
    "commonfiles32",
    "commonfiles64",
    "commonprogramdata",
    "cookies",
    "desktop",
    "documents",
    "exedir",
    "exefile",
    "exepath",
    "favorites",
    "fonts",
    "history",
    "hwndparent",
    "instdir",
    "internet_cache",
    "language",
    "localappdata",
    "music",
    "nethood",
    "outdir",
    "pictures",
    "pluginsdir",
    "printhood",
    "profile",
    "programfiles",
    "programfiles32",
    "programfiles64",
    "quicklaunch",
    "recent",
    "resources",
    "resources_localized",
    "sendto",
    "smprograms",
    "smstartup",
    "startmenu",
    "sysdir",
    "temp",
    "templates",
    "userprofile",
    "userappdata",
    "videos",
    "windir",
];

/// Folders that both know.
fn place(variable: &str) -> Option<&'static str> {
    Some(match variable {
        "instdir" => "{app}",
        "programfiles" | "programfiles32" | "programfiles64" => "{programs}",
        "appdata" | "userappdata" => "{config}",
        "localappdata" | "commonprogramdata" => "{data}",
        "desktop" => "{desktop}",
        "documents" => "{documents}",
        "profile" | "userprofile" => "{home}",
        "temp" | "pluginsdir" => "{temp}",
        _ => return None,
    })
}

#[derive(Debug, PartialEq)]
enum Piece<'a> {
    Text(String),
    /// The name of a variable in lower case.
    Variable(String),
    /// `$(Name)`
    Message(&'a str),
    /// `${NAME}` and `$%NAME%`, which only the compiler of the script knows.
    Outside(&'a str),
}

/// `own` are the variables of the script in lower case.
fn pieces<'a>(text: &'a str, own: &[String]) -> Vec<Piece<'a>> {
    let mut out: Vec<Piece> = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (piece, len) = match rest.strip_prefix('$') {
            None => {
                let end = rest.find('$').unwrap_or(rest.len());
                (Piece::Text(rest[..end].to_owned()), end)
            }
            Some(after) => dollar(after, own),
        };
        match (&piece, out.last_mut()) {
            (Piece::Text(new), Some(Piece::Text(last))) => last.push_str(new),
            _ => out.push(piece),
        }
        rest = &rest[len..];
    }
    out
}

/// What a dollar sign means, and how long it is together with that.
fn dollar<'a>(after: &'a str, own: &[String]) -> (Piece<'a>, usize) {
    let enclosed = |open: &str, close: char| {
        let inner = after.strip_prefix(open)?;
        let end = inner.find(close)?;
        Some((&inner[..end], 1 + open.len() + end + close.len_utf8()))
    };
    if after.starts_with('$') {
        return (Piece::Text("$".into()), 2);
    }
    if let Some(c) = after.strip_prefix('\\').and_then(|rest| rest.chars().next()) {
        let c_is = match c {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            c => c,
        };
        return (Piece::Text(c_is.to_string()), 2 + c.len_utf8());
    }
    if let Some((name, len)) = enclosed("(", ')') {
        return (Piece::Message(name), len);
    }
    if let Some((name, len)) = enclosed("{", '}').or_else(|| enclosed("%", '%')) {
        return (Piece::Outside(name), len);
    }
    // `$R0x` is the variable `$R0`, so the longest name that exists counts.
    let word =
        after.find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.').unwrap_or(after.len());
    let lower = after[..word].to_ascii_lowercase();
    let registers = lower.strip_prefix('r').unwrap_or(&lower).starts_with(|c: char| c.is_ascii_digit());
    let register = if registers { usize::from(lower.starts_with('r')) + 1 } else { 0 };
    let names = VARIABLES.iter().copied().chain(own.iter().map(String::as_str));
    let known = names.filter(|name| lower.starts_with(name)).map(str::len).max().unwrap_or(0);
    match known.max(register) {
        0 => (Piece::Text("$".into()), 1),
        len => (Piece::Variable(lower[..len].to_owned()), 1 + len),
    }
}

impl Reader<'_> {
    /// Replaces every variable. The error is the first one that `variable` does not know. With `escape`, braces are written
    /// the way that texts with placeholders need them.
    fn fill(
        &self,
        text: &str,
        escape: bool,
        variable: &mut dyn FnMut(&str) -> Option<String>,
        depth: usize,
    ) -> Result<String, String> {
        let mut out = String::new();
        for piece in pieces(text, &self.declared) {
            let value = match piece {
                Piece::Text(text) if escape => placeholder::escape(&text),
                Piece::Text(text) => text,
                Piece::Outside(name) if escape => format!("{{env:{name}}}"),
                Piece::Outside(name) => return Err(format!("${{{name}}}")),
                Piece::Message(name) => {
                    let text = self.message(name, self.languages.first().copied().unwrap_or("en"));
                    match text.filter(|_| depth < 10) {
                        Some(text) => self.fill(&text, escape, variable, depth + 1)?,
                        None => return Err(format!("$({name})")),
                    }
                }
                Piece::Variable(name) => match self.variables.get(&name) {
                    Some(Some(value)) if depth < 10 => {
                        self.fill(&value.clone(), escape, variable, depth + 1)?
                    }
                    _ => variable(&name).ok_or_else(|| format!("${}", name.to_uppercase()))?,
                },
            };
            out.push_str(&value);
        }
        Ok(out)
    }

    /// `LangString`, and the few texts that NSIS makes itself.
    fn message(&self, name: &str, language: &str) -> Option<String> {
        let lower = name.to_lowercase();
        if ["^name", "^nameda"].contains(&lower.as_str()) {
            return Some(self.title.clone());
        }
        let texts = self.strings.get(&lower)?;
        texts.get(language).or_else(|| texts.get("en")).or_else(|| texts.values().next()).cloned()
    }

    /// A text for people. Whatever is only known while installing is left out.
    pub(super) fn word(&self, text: &str, language: &str) -> String {
        let mut out = String::new();
        for piece in pieces(text, &self.declared) {
            match piece {
                Piece::Text(text) => out.push_str(&text),
                Piece::Outside(name) => out.push_str(name),
                Piece::Message(name) => {
                    let text = self.message(name, language).unwrap_or_else(|| name.to_owned());
                    // Texts rarely contain others, and never themselves.
                    out.push_str(&if text.contains("$(") {
                        String::new()
                    } else {
                        self.word(&text, language)
                    });
                }
                Piece::Variable(name) => {
                    if let Some(Some(value)) = self.variables.get(&name)
                        && !value.contains('$')
                    {
                        out.push_str(value);
                    }
                }
            }
        }
        out.trim().to_owned()
    }

    /// A text for people in all languages of the script.
    pub(super) fn words(&mut self, text: &str, line: &str) -> Text {
        for piece in pieces(text, &self.declared) {
            if let Piece::Message(name) = piece
                && self.message(name, "en").is_none()
            {
                self.sketch.note_about(line, NO_TEXT, name);
            }
        }
        let all = self.languages.iter().map(|code| ((*code).to_owned(), self.word(text, code)));
        let all: BTreeMap<String, String> = all.collect();
        let mut different: Vec<&String> = all.values().collect();
        different.dedup();
        match different.as_slice() {
            [] => Text::Same(self.word(text, "en")),
            [same] => Text::Same((*same).clone()),
            _ => Text::PerLanguage(all),
        }
    }

    /// The value of a text at this moment. The variables of the script are replaced, and those of NSIS stay.
    pub(super) fn current(&self, text: &str) -> Option<String> {
        let mut out = String::new();
        for piece in pieces(text, &self.declared) {
            match piece {
                Piece::Text(text) => out.push_str(&text.replace('$', "$$")),
                Piece::Message(name) => out += &format!("$({name})"),
                Piece::Outside(name) => out += &format!("${{{name}}}"),
                Piece::Variable(name) if VARIABLES.contains(&name.as_str()) => {
                    out += &format!("${}", name.to_uppercase());
                }
                Piece::Variable(name) => out.push_str(self.variables.get(&name)?.as_ref()?),
            }
        }
        Some(out)
    }

    /// A text without placeholders, for example a key of the registry.
    pub(super) fn plain(&self, text: &str) -> Result<String, String> {
        self.fill(text, false, &mut |_| None, 0)
    }

    /// A text that can contain placeholders, for example an argument. The error is something without a counterpart.
    pub(super) fn value(&mut self, text: &str, line: &str) -> Result<String, String> {
        let mut places = Vec::new();
        let outdir = self.out.clone().ok();
        let filled = self.fill(
            text,
            true,
            &mut |name| {
                if name == "outdir" {
                    return outdir.clone();
                }
                let known = place(name)?;
                places.push((name.to_owned(), known));
                Some(known.to_owned())
            },
            0,
        )?;
        self.outside(&filled, line);
        for (name, known) in places {
            // The other way round, everybody shares what belongs to a single person.
            if self.mode == Mode::Install
                && self.sketch.scope == Some("machine")
                && !self.is_for_all
                && ["appdata", "localappdata"].contains(&name.as_str())
            {
                let text = format!(
                    "${} belongs to the person who runs the installer. As the program is for everybody, {known} is the folder \
                     that all share.",
                    name.to_uppercase()
                );
                self.sketch.note(line, text);
            }
        }
        Ok(filled)
    }

    /// Everything that is not in the script itself.
    fn outside(&mut self, filled: &str, line: &str) {
        for name in filled.split("{env:").skip(1).filter_map(|rest| rest.split('}').next()) {
            // Those that are in a missing file get a remark of their own.
            if !self.missing.contains_key(&name.to_lowercase()) {
                self.sketch.note_about(line, OUTSIDE, name);
            }
        }
    }

    /// Where something is installed, such as `{app}/docs`.
    pub(super) fn target(&mut self, text: &str, line: &str) -> Result<String, String> {
        let path = self.value(text, line)?.replace('\\', "/").replace("{data}/Programs", "{programs}");
        Ok(path.trim_end_matches('/').to_owned())
    }

    /// Where something is while building, relative to the folder of the script.
    pub(super) fn source(&mut self, text: &str, base: &str, line: &str) -> Option<String> {
        // Pictures and texts that come with NSIS.
        if text.contains(NSIS) {
            return None;
        }
        match self.fill(text, true, &mut |_| None, 0) {
            Ok(path) => {
                self.outside(&path, line);
                Some(self.sketch.source(self.folder, base, &path, line))
            }
            Err(what) => {
                self.sketch.note(line, format!("Not taken over, because it depends on {what}"));
                None
            }
        }
    }

    /// The same for settings that cannot contain placeholders.
    pub(super) fn fixed_source(&mut self, text: &str, base: &str, line: &str) -> Option<String> {
        let path = self.source(text, base, line)?;
        if path.contains("{env:") {
            self.sketch.note_about(line, "Not taken over, because its folder is not in the script", text);
            return None;
        }
        Some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_are_found() {
        use Piece::{Message, Outside, Text, Variable};
        let own = ["folder".to_owned(), "folder.more".to_owned()];
        let read = |text| pieces(text, &own);
        let (text, variable) = (|text: &str| Text(text.into()), |name: &str| Variable(name.into()));
        assert_eq!(read(r"$INSTDIR\x"), [variable("instdir"), text(r"\x")]);
        assert_eq!(
            read("$PROGRAMFILES64 $R0x$1"),
            [variable("programfiles64"), text(" "), variable("r0"), text("x"), variable("1")]
        );
        assert_eq!(
            read(r#"$\"$Folder.More$\" $$5 $"#),
            [text("\""), variable("folder.more"), text("\" $5 $")]
        );
        assert_eq!(read("$(Name)${X}$%Y%"), [Message("Name"), Outside("X"), Outside("Y")]);
    }
}
