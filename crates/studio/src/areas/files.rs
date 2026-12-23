use super::{ShortName, remove_part};
use crate::{
    controls::{self, small_button},
    form::{ANY_FILE, Form},
    lang::{self, fill, t},
    picker::Wish,
};
use installwerk_builder::edit;
use installwerk_ui::{dialogs::Pick, egui::Ui, icons::Icon};

pub fn show(form: &mut Form, ui: &mut Ui) {
    form.problems_of_section(ui, "files");
    let mut remove = None;
    for i in 0..form.count("files") {
        let path = format!("files[{i}]");
        let from = form.text_of(&format!("{path}.from")).unwrap_or_default();
        let note = match form.report.sections.get(i) {
            Some(Some((1, bytes))) => fill(t("1 file, {0}"), &[&lang::size(*bytes)]),
            Some(Some((count, bytes))) => {
                fill(t("{0} files, {1}"), &[&count.to_string(), &lang::size(*bytes)])
            }
            _ => String::new(),
        };
        let title = if from.is_empty() { t("New entry") } else { &from };
        let single = form.document.folder().join(&from).is_file();
        let icon = if single { Icon::Files } else { Icon::Folder };
        let gone = form.card(ui, &path, icon, title, &note, |form, ui| {
            let setting = |name: &str| format!("{path}.{name}");
            form.source(ui, &setting("from"));
            form.target_folder(ui, &setting("to"));
            form.part(ui, &setting("component"));
            let rare = ["exclude", "rename", "keep", "fill", "executable", "only", "option"];
            form.more(ui, &path, &rare, |form, ui| {
                form.words(ui, &setting("exclude"));
                if single || form.exists(&setting("rename")) {
                    form.text(ui, &setting("rename"));
                }
                form.flag(ui, &setting("keep"), false);
                form.flag(ui, &setting("fill"), false);
                form.maybe(ui, &setting("executable"));
                form.systems(ui, &setting("only"));
                form.part(ui, &setting("option"));
            });
        });
        if gone {
            remove = Some(path);
        }
    }
    if let Some(path) = remove {
        form.document.edit(&path, |d| edit::remove(d, &path));
    }
    controls::flow(ui, |ui| {
        let folder = form.document.folder().to_owned();
        if small_button(ui, Some(Icon::Folder), t("Add folder…")).clicked() {
            form.picker.ask(Wish::AddFiles, Pick::Folder, &folder, ui.ctx());
        }
        if small_button(ui, Some(Icon::Files), t("Add file…")).clicked() {
            form.picker.ask(Wish::AddFiles, ANY_FILE, &folder, ui.ctx());
        }
    });
    ui.add_space(28.0);

    controls::title(
        ui,
        t("Components"),
        t(
            "Parts that people can leave out, such as a manual or examples. Choose the component above at the files that belong to it.",
        ),
    );
    ui.add_space(6.0);
    let mut remove = None;
    for i in 0..form.count("components") {
        let path = format!("components[{i}]");
        let before = ShortName::before(form, "components", i);
        let title = if before.name.is_empty() { t("New component").to_owned() } else { before.name.clone() };
        let gone = form.card(ui, &path, Icon::Box, &title, "", |form, ui| {
            form.translated(ui, &format!("{path}.name"), None);
            form.translated(ui, &format!("{path}.description"), None);
            form.flag(ui, &format!("{path}.required"), false);
            form.more(ui, &path, &["selected"], |form, ui| {
                form.flag(ui, &format!("{path}.selected"), true);
                form.text(ui, &format!("{path}.id"));
            });
        });
        before.after(form);
        if gone {
            remove = Some(i);
        }
    }
    if let Some(i) = remove {
        remove_part(form, "components", i);
    }
    if small_button(ui, Some(Icon::Plus), t("Add component")).clicked() {
        add_part(form, "components", "name");
    }
}

/// A new component or option, ready for its name.
pub fn add_part(form: &mut Form, list: &'static str, name: &str) {
    let mut index = 0;
    form.document.edit(list, |d| {
        index = edit::add(d, list);
        edit::set(d, &format!("{list}[{index}].id"), "");
        edit::set(d, &format!("{list}[{index}].{name}"), "");
    });
    form.state.jump_to(&format!("{list}[{index}].{name}"));
}
