//! The pages of the form, one for each area.

pub mod app;
pub mod appearance;
pub mod build;
pub mod files;
pub mod installation;
pub mod integration;

use crate::{document::Document, form::Form};
use installwerk_builder::{compile::slug, edit};

/// Sections whose entries can depend on a component or an option.
const DEPENDING: [&str; 9] = [
    "files",
    "software",
    "pages",
    "shortcuts.extra",
    "file_types",
    "links",
    "registry",
    "services",
    "commands",
];

/// Components and options have a short name that others refer to. This keeps everything together: the short
/// name follows the name until somebody writes their own, and all references follow the short name.
struct ShortName {
    list: &'static str,
    index: usize,
    id: String,
    name: String,
}

impl ShortName {
    fn before(form: &Form, list: &'static str, index: usize) -> Self {
        let id = form.text_of(&format!("{list}[{index}].id")).unwrap_or_default();
        ShortName { list, index, id, name: form.shown_text(&Self::name_path(list, index)) }
    }

    fn name_path(list: &str, index: usize) -> String {
        format!("{list}[{index}].{}", if list == "options" { "label" } else { "name" })
    }

    fn after(self, form: &mut Form) {
        let (list, index) = (self.list, self.index);
        let place = Self::name_path(list, index);
        let name = form.shown_text(&place);
        let follows = self.id.is_empty() || self.id == slug(&self.name) || self.name.is_empty();
        let new = slug(&name);
        if name != self.name && follows && !new.is_empty() && !is_taken(form, &new) {
            form.document.edit(&place, |d| edit::set(d, &format!("{list}[{index}].id"), new.as_str()));
        }
        let id = form.text_of(&format!("{list}[{index}].id")).unwrap_or_default();
        if id != self.id && !self.id.is_empty() {
            let place = if name == self.name { format!("{list}[{index}].id") } else { place };
            refer(form.document, &place, list, &self.id, &id);
        }
    }
}

fn is_taken(form: &Form, id: &str) -> bool {
    ["components", "options"].iter().any(|list| {
        (0..form.count(list)).any(|i| form.text_of(&format!("{list}[{i}].id")).as_deref() == Some(id))
    })
}

/// Everything that referred to `old` refers to `new`, or to nothing if that is empty.
fn refer(document: &mut Document, place: &str, list: &str, old: &str, new: &str) {
    let kind = if list == "options" { "option" } else { "component" };
    document.edit(place, |d| {
        for section in DEPENDING {
            for i in 0..edit::count(d, section) {
                let path = format!("{section}[{i}].{kind}");
                if edit::text(d, &path).as_deref() != Some(old) {
                    continue;
                }
                if new.is_empty() { edit::remove(d, &path) } else { edit::set(d, &path, new) }
            }
        }
    });
}

/// Removes a component or an option together with all references.
fn remove_part(form: &mut Form, list: &'static str, index: usize) {
    let path = format!("{list}[{index}]");
    let id = form.text_of(&format!("{path}.id")).unwrap_or_default();
    refer(form.document, &path, list, &id, "");
    form.document.edit(&path, |d| edit::remove(d, &path));
}
