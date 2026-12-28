use crate::{
    catalog,
    controls::{self, Entry, small_button},
    form::{Form, IMAGES},
    lang::{fill, t},
};
use installwerk_builder::edit::{self, toml_edit::Array};
use installwerk_core::lang::{LANGUAGES, Language, Msg};
use installwerk_ui::{egui::Ui, icons::Icon};

pub fn show(form: &mut Form, ui: &mut Ui) {
    form.group(ui, t("Look"), "", |form, ui| {
        let themes = [("auto", t("Automatic")), ("light", t("Light")), ("dark", t("Dark"))];
        form.choice(ui, "design.theme", &themes, "auto");
        form.color(ui, "design.accent");
        form.file(ui, "design.banner", IMAGES);
        let disk_image = edit::texts(&form.document.toml, "build.formats").iter().any(|f| f == "dmg");
        if disk_image || form.exists("design.background") {
            form.file(ui, "design.background", IMAGES);
        }
        let styles = [("guided", t("Guided")), ("express", t("Express"))];
        form.choice(ui, "design.style", &styles, "guided");
    });
    form.group(ui, t("Languages"), "", |form, ui| languages(form, ui));
    texts(form, ui);
}

fn languages(form: &mut Form, ui: &mut Ui) {
    let path = "design.languages";
    form.row(ui, path, |form, ui| {
        let mut chosen = form.languages();
        controls::chips(ui, catalog::label(path), |ui| {
            for (code, name) in LANGUAGES {
                let on = chosen.iter().any(|c| c == code);
                if !controls::chip(ui, name, on).clicked() {
                    continue;
                }
                if on {
                    chosen.retain(|c| c != code);
                } else {
                    chosen.push((*code).to_owned());
                }
                // All of them is the default, and none at all would not work.
                let usual = chosen.is_empty() || LANGUAGES.iter().all(|(c, _)| chosen.iter().any(|x| x == c));
                let list: Array = chosen.iter().map(String::as_str).collect();
                form.document
                    .edit(path, |d| if usual { edit::remove(d, path) } else { edit::set(d, path, list) });
            }
        });
    });
}

/// Texts of the wizard that the project replaces.
fn texts(form: &mut Form, ui: &mut Ui) {
    let languages = form.languages();
    let changed: Vec<(String, String)> = languages
        .iter()
        .flat_map(|code| {
            let node = edit::get(&form.document.toml, &format!("texts.{code}"));
            node.map(|n| n.keys()).unwrap_or_default().into_iter().map(|key| (code.clone(), key))
        })
        .collect();
    let help = t("Everything the installer says can be changed. `{name}` and `{version}` are filled in.");
    controls::title(ui, t("Texts of the installer"), help);
    ui.add_space(6.0);
    if !changed.is_empty() {
        let mut remove = None;
        form.frame(ui, |form, ui| {
            for (code, key) in &changed {
                let path = format!("texts.{code}.{key}");
                let usual = Msg::ALL
                    .iter()
                    .find(|m| m.key() == key)
                    .map(|m| Language::new(code, &Default::default()).get(*m).to_owned());
                let name = format!("{key} ({})", Language::name(code));
                form.named_row(ui, &path, &name, usual.as_deref().unwrap_or_default(), |form, ui| {
                    let value = form.text_of(&path).unwrap_or_default();
                    let width = ui.available_width() - 36.0;
                    controls::line(ui, |ui| {
                        form.type_into(ui, &path, value, width, |form, new| {
                            form.document.edit(&path, |d| edit::set(d, &path, new));
                        });
                        if controls::icon_button(ui, Icon::Trash, &fill(t("Remove {0}"), &[&name]), true)
                            .clicked()
                        {
                            remove = Some(path.clone());
                        }
                    });
                });
            }
        });
        if let Some(path) = remove {
            form.document.edit(&path, |d| edit::remove(d, &path));
        }
        ui.add_space(12.0);
    }
    controls::flow(ui, |ui| {
        for code in &languages {
            let language = Language::new(code, &Default::default());
            let text = fill(t("Change a text ({0})"), &[Language::name(code)]);
            let button = small_button(ui, Some(Icon::Plus), &text);
            let entries: Vec<Entry> = Msg::ALL
                .iter()
                .filter(|m| !changed.iter().any(|(c, k)| c == code && k == m.key()))
                .map(|m| Entry::new(m.key(), language.get(*m)))
                .collect();
            if let Some(key) = controls::list(&button, &entries, "", 420.0) {
                let path = format!("texts.{code}.{key}");
                let usual = entries.iter().find(|e| e.value == key).map_or("", |e| e.name.as_str());
                form.document.edit(&path, |d| edit::set(d, &path, usual));
                form.state.jump_to(&path);
            }
        }
    });
}
