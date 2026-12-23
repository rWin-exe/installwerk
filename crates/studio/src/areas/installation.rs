use super::{ShortName, files::add_part, remove_part};
use crate::{
    controls::{self, small_button},
    form::Form,
    lang::t,
};
use installwerk_ui::{egui::Ui, icons::Icon};

pub fn show(form: &mut Form, ui: &mut Ui) {
    form.group(ui, t("Who and where"), "", |form, ui| {
        let scopes = [("user", t("Only me")), ("machine", t("Everyone")), ("ask", t("Ask"))];
        form.choice(ui, "install.scope", &scopes, "user");
        form.per_system(ui, "install.folder", false);
        form.flag(ui, "install.ask_folder", true);
        form.flag(ui, "install.allow_downgrade", false);
    });

    controls::title(
        ui,
        t("Options"),
        t(
            "Yes/no questions that decide whether files, shortcuts or commands are used. Choose the option at the entries that depend on it.",
        ),
    );
    ui.add_space(6.0);
    let mut remove = None;
    for i in 0..form.count("options") {
        let path = format!("options[{i}]");
        let before = ShortName::before(form, "options", i);
        let title = if before.name.is_empty() { t("New option").to_owned() } else { before.name.clone() };
        let gone = form.card(ui, &path, Icon::Check, &title, "", |form, ui| {
            form.translated(ui, &format!("{path}.label"), None);
            form.flag(ui, &format!("{path}.selected"), false);
            form.more(ui, &path, &[], |form, ui| form.text(ui, &format!("{path}.id")));
        });
        before.after(form);
        if gone {
            remove = Some(i);
        }
    }
    if let Some(i) = remove {
        remove_part(form, "options", i);
    }
    if small_button(ui, Some(Icon::Plus), t("Add option")).clicked() {
        add_part(form, "options", "label");
    }
}
