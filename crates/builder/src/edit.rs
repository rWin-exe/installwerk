//! Changing single settings of a project file. Comments, order and spacing of everything else stay as the
//! author wrote them.
//!
//! Settings are named by paths such as `files[0].from` or `app.name.de`.

use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, Value};

#[derive(Clone, Debug, PartialEq)]
enum Part<'a> {
    Key(&'a str),
    Index(usize),
}

fn parts(path: &str) -> Vec<Part<'_>> {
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
    let mut node = Node::Item(document.as_item());
    for part in parts(path) {
        node = match part {
            Part::Key(key) => Node::Item(node.table()?.get(key)?),
            Part::Index(index) => node.at(index)?,
        };
    }
    Some(node)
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
    let Some((Part::Key(key), parents)) = parts.split_last() else { return };
    if let Some(table) = parent(document, parents, true) {
        replace(table, key, value.into());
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
            table.insert(key, Item::Table(Table::new()));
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
    fn a_text_becomes_translatable() {
        let new = edit(|d| set(d, "app.name.de", "Notizen"));
        let d: DocumentMut = new.parse().unwrap();
        assert_eq!(text(&d, "app.name.en").as_deref(), Some("Notes"));
        assert_eq!(text(&d, "app.name.de").as_deref(), Some("Notizen"));
        assert_eq!(new.lines().count(), PROJECT.lines().count(), "{new}");
    }
}
