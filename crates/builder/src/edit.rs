//! Changing single settings of a project file. Comments, order and spacing of everything else stay as the
//! author wrote them.
//!
//! Settings are named by paths such as `files[0].from` or `app.name.de`.

use std::ops::Range;
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Key, Table, TableLike, Value};

pub use toml_edit;

/// One step of a path.
#[derive(Clone, Debug, PartialEq)]
pub enum Part<'a> {
    Key(&'a str),
    Index(usize),
}

pub fn parts(path: &str) -> Vec<Part<'_>> {
    let mut out = Vec::new();
    for piece in path.split('.').filter(|p| !p.is_empty()) {
        let (name, rest) = piece.split_once('[').unwrap_or((piece, ""));
        out.push(Part::Key(name));
        out.extend(rest.split(['[', ']']).filter_map(|i| i.parse().ok()).map(Part::Index));
    }
    out
}

/// Either a table or a value, wherever it is.
#[derive(Clone, Copy)]
pub enum Node<'a> {
    Item(&'a Item),
    Table(&'a Table),
    Value(&'a Value),
}

impl<'a> Node<'a> {
    fn table(self) -> Option<&'a dyn TableLike> {
        match self {
            Node::Item(item) => item.as_table_like(),
            Node::Table(table) => Some(table),
            Node::Value(value) => value.as_inline_table().map(|t| t as &dyn TableLike),
        }
    }

    fn at(self, index: usize) -> Option<Node<'a>> {
        let array = match self {
            Node::Item(Item::ArrayOfTables(tables)) => return tables.get(index).map(Node::Table),
            Node::Item(Item::Value(Value::Array(array))) | Node::Value(Value::Array(array)) => array,
            _ => return None,
        };
        array.get(index).map(Node::Value)
    }

    /// What is one step further.
    pub fn child(self, part: &Part) -> Option<Node<'a>> {
        match part {
            Part::Key(key) => Some(Node::Item(self.table()?.get(key)?)),
            Part::Index(index) => self.at(*index),
        }
    }

    /// Where it is in the file. Only documents that nobody has changed know that.
    pub fn span(self) -> Option<Range<usize>> {
        match self {
            Node::Item(item) => item.span(),
            Node::Table(table) => table.span(),
            Node::Value(value) => value.span(),
        }
    }

    pub fn value(self) -> Option<&'a Value> {
        match self {
            Node::Item(item) => item.as_value(),
            Node::Value(value) => Some(value),
            Node::Table(_) => None,
        }
    }

    pub fn len(self) -> usize {
        match self {
            Node::Item(Item::ArrayOfTables(tables)) => tables.len(),
            Node::Item(Item::Value(Value::Array(array))) | Node::Value(Value::Array(array)) => array.len(),
            other => other.table().map_or(0, |t| t.len()),
        }
    }

    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// Names of all entries of a table.
    pub fn keys(self) -> Vec<String> {
        self.table().map(|t| t.iter().map(|(k, _)| k.to_owned()).collect()).unwrap_or_default()
    }
}

/// Looks up a setting.
pub fn get<'a>(document: &'a DocumentMut, path: &str) -> Option<Node<'a>> {
    parts(path).iter().try_fold(Node::Item(document.as_item()), |node, part| node.child(part))
}

/// A text the way it is written in a project file.
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out + "\""
}

pub fn text(document: &DocumentMut, path: &str) -> Option<String> {
    get(document, path)?.value()?.as_str().map(str::to_owned)
}

pub fn flag(document: &DocumentMut, path: &str) -> Option<bool> {
    get(document, path)?.value()?.as_bool()
}

/// A list of texts. A single text counts as a list with one entry.
pub fn texts(document: &DocumentMut, path: &str) -> Vec<String> {
    match get(document, path).and_then(Node::value) {
        Some(Value::Array(array)) => array.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect(),
        Some(Value::String(s)) => vec![s.value().clone()],
        _ => Vec::new(),
    }
}

/// Number of entries in a list such as `files`.
pub fn count(document: &DocumentMut, path: &str) -> usize {
    get(document, path).map_or(0, Node::len)
}

/// Sets a value. Missing sections are created.
pub fn set(document: &mut DocumentMut, path: &str, value: impl Into<Value>) {
    let parts = parts(path);
    match parts.split_last() {
        Some((Part::Key(key), parents)) => {
            if let Some(table) = parent(document, parents, true) {
                replace(table, key, value.into());
            }
        }
        Some((Part::Index(index), list)) => {
            if let Some(old) = array(document, list, false).and_then(|a| a.get_mut(*index)) {
                let mut value = value.into();
                *value.decor_mut() = old.decor().clone();
                *old = value;
            }
        }
        None => {}
    }
}

/// Appends a value to a list such as `environment.commands`.
pub fn push(document: &mut DocumentMut, path: &str, value: impl Into<Value>) {
    if let Some(array) = array(document, &parts(path), true) {
        array.push(value.into());
    }
}

fn array<'a>(document: &'a mut DocumentMut, path: &[Part], create: bool) -> Option<&'a mut Array> {
    let (Part::Key(key), parents) = path.split_last()? else { return None };
    let table = parent(document, parents, create)?;
    if create && table.get(key).is_none() {
        table.insert(key, Item::Value(Value::Array(Array::new())));
    }
    table.get_mut(key)?.as_array_mut()
}

/// Makes room for several variants of a value: `name = "x"` becomes `name = { en = "x" }`.
pub fn split(document: &mut DocumentMut, path: &str, key: &str) {
    if get(document, path).is_some_and(|n| n.table().is_some()) {
        return;
    }
    let mut table = InlineTable::new();
    table.insert(key, text(document, path).unwrap_or_default().into());
    set(document, path, table);
}

/// The opposite of [`split`]: only the variant with this key stays.
pub fn join(document: &mut DocumentMut, path: &str, key: &str) {
    match text(document, &format!("{path}.{key}")) {
        Some(value) if !value.is_empty() => {
            // The whole table goes, or its remains would get in the way of the new value.
            if get(document, path).is_some_and(|n| n.value().is_none()) {
                remove(document, path);
            }
            set(document, path, value);
        }
        _ => remove(document, path),
    }
}

/// Gives an entry of a table a new name; its place in the file stays the same.
pub fn rename(document: &mut DocumentMut, path: &str, old: &str, new: &str) {
    let parts = parts(path);
    let Some(table) = table(document, &parts) else { return };
    if table.get(new).is_some() || table.get(old).is_none() {
        return;
    }
    let names: Vec<String> = table.iter().map(|(name, _)| name.to_owned()).collect();
    let mut entries = Vec::new();
    for name in &names {
        // Comments above a setting belong to its name.
        let mut key = table.key(name).cloned().unwrap_or_else(|| Key::new(name));
        if name == old {
            key = Key::new(new).with_leaf_decor(key.leaf_decor().clone());
        }
        entries.extend(table.remove(name).map(|item| (key, item)));
    }
    for (key, item) in entries {
        table.entry_format(&key).or_insert(item);
    }
}

fn replace(table: &mut dyn TableLike, key: &str, mut value: Value) {
    match table.get_mut(key) {
        // Spaces and comments around the old value belong to the new one.
        Some(Item::Value(old)) => {
            *value.decor_mut() = old.decor().clone();
            *old = value;
        }
        Some(other) => *other = Item::Value(value),
        None => {
            table.insert(key, Item::Value(value));
        }
    }
}

/// Removes a setting, or an entry of a list such as `files[1]`.
pub fn remove(document: &mut DocumentMut, path: &str) {
    let parts = parts(path);
    match parts.split_last() {
        Some((Part::Key(key), parents)) => {
            if let Some(table) = parent(document, parents, false) {
                table.remove(key);
            }
        }
        Some((Part::Index(index), list)) => {
            let Some((Part::Key(key), parents)) = list.split_last() else { return };
            let Some(table) = parent(document, parents, false) else { return };
            let empty = match table.get_mut(key) {
                Some(Item::ArrayOfTables(tables)) if *index < tables.len() => {
                    tables.remove(*index);
                    tables.is_empty()
                }
                Some(Item::Value(Value::Array(array))) if *index < array.len() => {
                    array.remove(*index);
                    array.is_empty()
                }
                _ => false,
            };
            if empty {
                table.remove(key);
            }
        }
        None => {}
    }
}

/// Appends a section to a list such as `files` and returns its number.
pub fn add(document: &mut DocumentMut, path: &str) -> usize {
    let parts = parts(path);
    let Some((Part::Key(key), parents)) = parts.split_last() else { return 0 };
    let Some(table) = parent(document, parents, true) else { return 0 };
    if table.get(key).is_none() {
        table.insert(key, Item::ArrayOfTables(ArrayOfTables::new()));
    }
    match table.get_mut(key) {
        Some(Item::ArrayOfTables(tables)) => {
            let mut table = Table::new();
            table.decor_mut().set_prefix("\n");
            tables.push(table);
            tables.len() - 1
        }
        Some(Item::Value(Value::Array(array))) => {
            array.push(InlineTable::new());
            array.len() - 1
        }
        _ => 0,
    }
}

/// An existing table.
fn table<'a>(document: &'a mut DocumentMut, path: &[Part]) -> Option<&'a mut dyn TableLike> {
    parent(document, path, false)
}

/// The table that contains a setting.
fn parent<'a>(document: &'a mut DocumentMut, path: &[Part], create: bool) -> Option<&'a mut dyn TableLike> {
    let mut table: &mut dyn TableLike = document.as_table_mut();
    let mut position = 0;
    while position < path.len() {
        let Part::Key(key) = path[position] else { return None };
        position += 1;
        if table.get(key).is_none() {
            if !create {
                return None;
            }
            // Its heading is only written if it contains something itself.
            let mut new = Table::new();
            new.set_implicit(true);
            table.insert(key, Item::Table(new));
        }
        let index = match path.get(position) {
            Some(Part::Index(index)) => {
                position += 1;
                Some(*index)
            }
            _ => None,
        };
        let item = table.get_mut(key)?;
        table = match (index, item) {
            (Some(index), Item::ArrayOfTables(tables)) => tables.get_mut(index)?,
            (Some(index), Item::Value(Value::Array(array))) => array.get_mut(index)?.as_inline_table_mut()?,
            (Some(_), _) => return None,
            // A plain text becomes a table when a translation is added.
            (None, item @ Item::Value(Value::String(_))) if create => {
                let old = item.as_str().unwrap_or_default().to_owned();
                let mut translations = InlineTable::new();
                translations.insert("en", old.into());
                *item = Item::Value(Value::InlineTable(translations));
                item.as_table_like_mut()?
            }
            (None, item) => item.as_table_like_mut()?,
        };
    }
    Some(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROJECT: &str = "\
# My project
[app]
name = \"Notes\"   # shown everywhere
version = \"1.0\"

# The program
[[files]]
from = \"dist\"
exclude = [\"*.pdb\", \"logs\"]

[[files]]
from = \"docs\"

[shortcuts]
desktop = \"optional\"
";

    fn edit(change: impl FnOnce(&mut DocumentMut)) -> String {
        let mut document: DocumentMut = PROJECT.parse().unwrap();
        change(&mut document);
        document.to_string()
    }

    #[test]
    fn reads_settings_of_all_kinds() {
        let d: DocumentMut = PROJECT.parse().unwrap();
        assert_eq!(text(&d, "app.name").as_deref(), Some("Notes"));
        assert_eq!(text(&d, "files[1].from").as_deref(), Some("docs"));
        assert_eq!(texts(&d, "files[0].exclude"), ["*.pdb", "logs"]);
        assert_eq!((count(&d, "files"), count(&d, "options")), (2, 0));
        assert_eq!(text(&d, "files[7].from"), None);
        assert_eq!(get(&d, "app").unwrap().keys(), ["name", "version"]);
    }

    #[test]
    fn only_the_changed_value_changes() {
        let new = edit(|d| set(d, "app.name", "Acme Notes"));
        assert_eq!(new, PROJECT.replace("\"Notes\" ", "\"Acme Notes\" "));
        let new = edit(|d| set(d, "files[1].from", "manual"));
        assert_eq!(new, PROJECT.replace("\"docs\"", "\"manual\""));
        let new = edit(|d| remove(d, "app.version"));
        assert_eq!(new, PROJECT.replace("version = \"1.0\"\n", ""));
    }

    #[test]
    fn new_settings_and_sections_appear_where_they_belong() {
        let new = edit(|d| set(d, "app.publisher", "Acme"));
        assert!(new.contains("version = \"1.0\"\npublisher = \"Acme\"\n\n# The program"), "{new}");
        let new = edit(|d| set(d, "design.accent", "#112233"));
        assert!(
            new.ends_with("[shortcuts]\ndesktop = \"optional\"\n\n[design]\naccent = \"#112233\"\n"),
            "{new}"
        );
        let new = edit(|d| {
            let i = add(d, "files");
            assert_eq!(i, 2);
            set(d, "files[2].from", "data");
        });
        assert!(new.contains("from = \"docs\"\n\n[[files]]\nfrom = \"data\"\n\n[shortcuts]"), "{new}");
        let new = edit(|d| {
            add(d, "options");
            set(d, "options[0].id", "x");
        });
        assert!(new.ends_with("\n[[options]]\nid = \"x\"\n"), "{new}");
    }

    #[test]
    fn entries_can_be_removed() {
        let new = edit(|d| remove(d, "files[0]"));
        assert!(!new.contains("dist") && new.contains("from = \"docs\""), "{new}");
        let new = edit(|d| {
            remove(d, "files[1]");
            remove(d, "files[0]");
        });
        assert!(!new.contains("files"), "{new}");
        assert!(edit(|d| remove(d, "files[0].exclude[1]")).contains("exclude = [\"*.pdb\"]"));
    }

    #[test]
    fn variants_come_and_go() {
        let new = edit(|d| {
            split(d, "app.name", "de");
            set(d, "app.name.en", "Notes for all");
        });
        assert!(
            new.contains("name = { de = \"Notes\", en = \"Notes for all\" }   # shown everywhere"),
            "{new}"
        );
        let back = edit(|d| {
            split(d, "app.name", "de");
            set(d, "app.name.en", "x");
            join(d, "app.name", "de");
        });
        assert_eq!(back, PROJECT);
        assert!(!edit(|d| join(d, "shortcuts.desktop", "de")).contains("desktop"));
    }

    #[test]
    fn plain_lists_and_names_can_be_changed() {
        let new = edit(|d| {
            push(d, "environment.commands", "notes");
            push(d, "environment.commands", "other");
            set(d, "environment.commands[0]", "acme");
        });
        assert!(new.ends_with("[environment]\ncommands = [\"acme\", \"other\"]\n"), "{new}");
        let new = edit(|d| {
            for name in ["A", "B", "C"] {
                set(d, &format!("environment.variables.{name}"), name);
            }
            rename(d, "environment.variables", "B", "MIDDLE");
            rename(d, "environment.variables", "A", "C");
        });
        assert!(new.ends_with("A = \"A\"\nMIDDLE = \"B\"\nC = \"C\"\n"), "{new}");
    }

    #[test]
    fn comments_stay_when_something_gets_another_name() {
        let old =
            "[environment.variables]\n# Where Acme is\nACME = \"{app}\" # yes\n\n# Its port\nPORT = \"80\"\n";
        let mut document: DocumentMut = old.parse().unwrap();
        rename(&mut document, "environment.variables", "PORT", "ACME_PORT");
        assert_eq!(document.to_string(), old.replace("PORT =", "ACME_PORT ="));
        rename(&mut document, "environment.variables", "ACME", "ACME_HOME");
        assert_eq!(
            document.to_string(),
            old.replace("PORT =", "ACME_PORT =").replace("ACME =", "ACME_HOME =")
        );
    }

    /// Letters that consist of several signs are special in the notation of Rust, but not in that of project files.
    #[test]
    fn quoted_texts_are_valid() {
        for text in [
            "Notes",
            "a \"b\" \\ c",
            "gru\u{308}\u{df}e",
            "\u{928}\u{94b}\u{91f}\u{94d}\u{938}",
            "a\nb\t\u{7}",
            "",
        ] {
            let document: DocumentMut = format!("x = {}", quoted(text)).parse().unwrap();
            assert_eq!(super::text(&document, "x").as_deref(), Some(text));
        }
        assert_eq!(quoted("gru\u{308}n"), "\"gru\u{308}n\"");
    }

    #[test]
    fn a_text_becomes_translatable() {
        let new = edit(|d| set(d, "app.name.de", "Notizen"));
        let d: DocumentMut = new.parse().unwrap();
        assert_eq!(text(&d, "app.name.en").as_deref(), Some("Notes"));
        assert_eq!(text(&d, "app.name.de").as_deref(), Some("Notizen"));
        assert_eq!(new.lines().count(), PROJECT.lines().count(), "{new}");
    }
}
