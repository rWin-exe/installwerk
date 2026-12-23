use crate::{
    form::{Form, IMAGES, TEXTS},
    lang::t,
};
use installwerk_ui::egui::Ui;

pub fn show(form: &mut Form, ui: &mut Ui) {
    form.group(ui, t("About the program"), "", |form, ui| {
        form.text(ui, "app.name");
        form.text(ui, "app.version");
        form.text(ui, "app.publisher");
        form.translated(ui, "app.description", None);
        form.file(ui, "app.icon", IMAGES);
        form.per_system(ui, "app.main", true);
    });
    form.group(ui, t("Legal"), "", |form, ui| {
        form.translated(ui, "app.license", Some(TEXTS));
        form.text(ui, "app.copyright");
    });
    form.group(ui, t("Contact"), "", |form, ui| {
        form.text(ui, "app.website");
        form.text(ui, "app.support");
    });
    form.group(ui, t("Updates"), "", |form, ui| form.text(ui, "app.id"));
}
