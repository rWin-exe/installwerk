use super::{ShortName, files::add_part, remove_part};
use crate::{
    catalog,
    controls::{self, Entry, small_button},
    form::{ANY_FILE, Form},
    lang::{fill, t},
};
use installwerk_builder::{
    edit::{
        self,
        toml_edit::{Array, InlineTable, Value},
    },
    software::known,
};
use installwerk_core::{Arch, Os, Platform};
use installwerk_ui::{egui::Ui, icons::Icon, widgets};

pub fn show(form: &mut Form, ui: &mut Ui) {
    form.group(ui, t("Who and where"), "", |form, ui| {
        let scopes = [("user", t("Only me")), ("machine", t("Everyone")), ("ask", t("Ask"))];
        form.choice(ui, "install.scope", &scopes, "user");
        form.per_system(ui, "install.folder", false);
        form.flag(ui, "install.ask_folder", true);
        form.flag(ui, "install.allow_downgrade", false);
    });
    options(form, ui);
    ui.add_space(28.0);
    pages(form, ui);
    ui.add_space(28.0);
    requirements(form, ui);
    software(form, ui);
}

fn options(form: &mut Form, ui: &mut Ui) {
    let help = t(
        "Yes/no questions that decide whether files, shortcuts or commands are used. Choose the option at the entries that depend on it.",
    );
    controls::title(ui, t("Options"), help);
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

fn pages(form: &mut Form, ui: &mut Ui) {
    let help = t(
        "Ask for whatever your program needs, for example a server or a folder for data. The answers can be used in files, arguments and values.",
    );
    controls::title(ui, t("Pages of your own"), help);
    ui.add_space(6.0);
    let mut remove = None;
    for i in 0..form.count("pages") {
        let path = format!("pages[{i}]");
        let title = form.shown_text(&format!("{path}.title"));
        let title = if title.is_empty() { t("New page").to_owned() } else { title };
        let gone = form.card(ui, &path, Icon::Form, &title, "", |form, ui| {
            form.translated(ui, &format!("{path}.title"), None);
            form.translated(ui, &format!("{path}.text"), None);
            form.more(ui, &path, &["only", "component", "option"], |form, ui| {
                form.systems(ui, &format!("{path}.only"));
                form.part(ui, &format!("{path}.component"));
                form.part(ui, &format!("{path}.option"));
            });
            ui.add_space(10.0);
            questions(form, ui, &format!("{path}.fields"));
        });
        if gone {
            remove = Some(path);
        }
    }
    if let Some(path) = remove {
        form.document.edit(&path, |d| edit::remove(d, &path));
    }
    if small_button(ui, Some(Icon::Plus), t("Add page")).clicked() {
        let mut index = 0;
        form.document.edit("pages", |d| {
            index = edit::add(d, "pages");
            edit::set(d, &format!("pages[{index}].title"), "");
        });
        form.state.jump_to(&format!("pages[{index}].title"));
    }
}

fn questions(form: &mut Form, ui: &mut Ui, list: &str) {
    let mut remove = None;
    for i in 0..form.count(list) {
        let path = format!("{list}[{i}]");
        let setting = |name: &str| format!("{path}.{name}");
        let label = form.shown_text(&setting("label"));
        let title = if label.is_empty() { t("New question").to_owned() } else { label };
        let id = form.text_of(&setting("id")).unwrap_or_default();
        let note = if id.is_empty() { String::new() } else { format!("{{answer:{id}}}") };
        let gone = form.card(ui, &path, Icon::Info, &title, &note, |form, ui| {
            form.translated(ui, &setting("label"), None);
            form.text(ui, &setting("id"));
            form.translated(ui, &setting("help"), None);
            let kinds = [
                ("text", t("Text")),
                ("number", t("Number")),
                ("password", t("Password")),
                ("choice", t("Choice")),
                ("checkbox", t("Yes or no")),
                ("folder", t("Folder")),
                ("file", t("File")),
            ]
            .map(|(value, name)| {
                Entry::new(value, name).help(catalog::help_for_value("pages.fields.type", value))
            });
            let kind = form.text_of(&setting("type")).unwrap_or_else(|| "text".into());
            form.row(ui, &setting("type"), |form, ui| {
                let width = ui.available_width().min(260.0);
                let name = catalog::label("pages.fields.type");
                if let Some(new) = controls::select(ui, name, form.about(), &kinds, &kind, width) {
                    form.choose(&setting("type"), new.as_str(), new == "text");
                    // The old suggestion would most likely not fit.
                    form.document.edit(&setting("type"), |d| edit::remove(d, &setting("default")));
                }
            });
            if kind == "choice" {
                alternatives(form, ui, &setting("choices"));
            }
            match kind.as_str() {
                "number" => form.number(ui, &setting("default")),
                "checkbox" => form.flag(ui, &setting("default"), false),
                "password" => {}
                _ => form.text(ui, &setting("default")),
            }
            if !["choice", "checkbox"].contains(&kind.as_str()) {
                form.flag(ui, &setting("required"), false);
            }
            if ["text", "number", "password"].contains(&kind.as_str()) {
                form.more(ui, &path, &["min", "max"], |form, ui| {
                    form.number(ui, &setting("min"));
                    form.number(ui, &setting("max"));
                });
            }
        });
        if gone {
            remove = Some(path);
        }
    }
    if let Some(path) = remove {
        form.document.edit(&path, |d| edit::remove(d, &path));
    }
    if small_button(ui, Some(Icon::Plus), t("Add question")).clicked() {
        let mut index = 0;
        form.document.edit(list, |d| {
            index = edit::add(d, list);
            edit::set(d, &format!("{list}[{index}].id"), format!("answer-{}", index + 1));
            edit::set(d, &format!("{list}[{index}].label"), "");
        });
        form.state.jump_to(&format!("{list}[{index}].label"));
    }
}

/// Words that people can choose from, or values with texts of their own.
fn alternatives(form: &mut Form, ui: &mut Ui, path: &str) {
    let count = form.count(path);
    let words = edit::texts(&form.document.toml, path);
    if words.len() == count {
        form.words(ui, path);
        ui.push_id("own texts", |ui| {
            if count > 0 && widgets::link(ui, t("Different texts for people")).clicked() {
                let tables = words.iter().map(|word| {
                    let mut table = InlineTable::new();
                    table.insert("value", word.as_str().into());
                    table.insert("label", word.as_str().into());
                    Value::InlineTable(table)
                });
                let list: Array = tables.collect();
                form.document.edit(path, |d| edit::set(d, path, list));
            }
        });
        return;
    }
    let mut remove = None;
    for i in 0..count {
        let entry = format!("{path}[{i}]");
        let name = fill(t("Alternative {0}"), &[&(i + 1).to_string()]);
        form.named_row(ui, &entry, &name, "", |form, ui| {
            let value = format!("{entry}.value");
            let shown = form.text_of(&value).or_else(|| form.text_of(&entry)).unwrap_or_default();
            let width = ui.available_width() - 36.0;
            controls::line(ui, |ui| {
                form.type_into(ui, &value, shown, width, |form, new| {
                    form.document.edit(&value, |d| edit::set(d, &value, new));
                });
                if controls::icon_button(ui, Icon::Trash, &fill(t("Remove {0}"), &[&name]), true).clicked() {
                    remove = Some(entry.clone());
                }
            });
            form.variants_of_language(ui, &format!("{entry}.label"), None);
        });
    }
    if let Some(entry) = remove {
        form.document.edit(&entry, |d| edit::remove(d, &entry));
    }
    if small_button(ui, Some(Icon::Plus), t("Add alternative")).clicked() {
        let mut table = InlineTable::new();
        table.insert("value", "".into());
        table.insert("label", "".into());
        form.document.edit(path, |d| edit::push(d, path, table));
    }
}

fn requirements(form: &mut Form, ui: &mut Ui) {
    let help = t("Whoever does not meet them learns that before anything is changed.");
    form.group(ui, t("Requirements"), help, |form, ui| {
        let windows = [
            Entry::new("", t("Any")),
            Entry::new("10", "Windows 10"),
            Entry::new("10 22H2", "Windows 10 22H2"),
            Entry::new("11", "Windows 11"),
            Entry::new("11 24H2", "Windows 11 24H2"),
        ];
        form.select(ui, "requirements.windows", &windows);
        form.text(ui, "requirements.macos");
        form.text(ui, "requirements.glibc");
        if form.builds_for(Os::Freebsd) || form.exists("requirements.freebsd") {
            form.text(ui, "requirements.freebsd");
        }
        memory(form, ui);
        common_software(form, ui);
        // Only interesting for people who build such packages.
        let formats = edit::texts(&form.document.toml, "build.formats");
        for format in ["deb", "rpm", "pacman", "xbps", "eopkg", "pisi", "gpkg", "slackware", "apk", "pkg"] {
            let path = format!("requirements.{format}");
            if formats.iter().any(|f| f == format) || form.exists(&path) {
                form.words(ui, &path);
            }
        }
    });
}

fn memory(form: &mut Form, ui: &mut Ui) {
    let path = "requirements.memory";
    form.row(ui, path, |form, ui| {
        let current = edit::get(&form.document.toml, path).and_then(|n| n.value()?.as_integer());
        let current = current.map(|n| n.to_string()).unwrap_or_default();
        let sizes = ["2", "4", "8", "16", "32"].map(|gb| Entry::new(gb, format!("{gb} GB")));
        let entries: Vec<Entry> = [Entry::new("", t("Any"))].into_iter().chain(sizes).collect();
        let width = ui.available_width().min(260.0);
        let name = catalog::label(path);
        if let Some(new) = controls::select(ui, name, form.about(), &entries, &current, width) {
            let number = new.parse::<i64>();
            form.choose(path, number.clone().unwrap_or_default(), number.is_err());
        }
    });
}

/// Software that Installwerk knows how to find and to install.
fn common_software(form: &mut Form, ui: &mut Ui) {
    let path = "requirements.software";
    form.row(ui, path, |form, ui| {
        let windows = Platform::new(Os::Windows, Some(Arch::X64));
        let name = |id: &str| known(id, windows, None).map_or_else(|| id.to_owned(), |s| s.name);
        let mut chosen = edit::texts(&form.document.toml, path);
        let mut change = None;
        controls::chips(ui, catalog::label(path), |ui| {
            for id in &chosen {
                if controls::chip(ui, &name(id), true).clicked() {
                    change = Some(id.clone());
                }
            }
            let offers = ["vcredist", "webview2"].map(str::to_owned).into_iter().chain(
                ["dotnet-desktop", "dotnet", "aspnetcore"]
                    .iter()
                    .flat_map(|kind| [10, 9, 8].map(|version| format!("{kind}-{version}"))),
            );
            let entries: Vec<Entry> = offers
                .filter(|id| !chosen.contains(id))
                .map(|id| Entry::new(id.clone(), name(&id)))
                .collect();
            let button = small_button(ui, Some(Icon::Plus), t("Add software"));
            change = controls::list(&button, &entries, "", 320.0).or(change.take());
        });
        if let Some(id) = change {
            if chosen.contains(&id) {
                chosen.retain(|c| *c != id)
            } else {
                chosen.push(id)
            }
            let list: Array = chosen.iter().map(String::as_str).collect();
            form.choose(path, list, chosen.is_empty());
        }
    });
}

fn software(form: &mut Form, ui: &mut Ui) {
    controls::title(ui, t("Other software"), catalog::help("software"));
    ui.add_space(6.0);
    let mut remove = None;
    for i in 0..form.count("software") {
        let path = format!("software[{i}]");
        let setting = |name: &str| format!("{path}.{name}");
        let name = form.text_of(&setting("name")).unwrap_or_default();
        let title = if name.is_empty() { t("New software").to_owned() } else { name };
        let gone = form.card(ui, &path, Icon::Install, &title, "", |form, ui| {
            form.text(ui, &setting("name"));
            form.file(ui, &setting("from"), ANY_FILE);
            if form.exists(&setting("url")) || !form.exists(&setting("from")) {
                form.text(ui, &setting("url"));
                form.text(ui, &setting("sha256"));
            }
            form.arguments(ui, &setting("args"));
            form.text(ui, &setting("found.path"));
            let rare = ["found.command", "found.registry", "found.version", "only", "component", "option"];
            form.more(ui, &path, &rare, |form, ui| {
                form.text(ui, &setting("found.command"));
                form.text(ui, &setting("found.registry"));
                form.text(ui, &setting("found.version"));
                form.systems(ui, &setting("only"));
                form.part(ui, &setting("component"));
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
    if small_button(ui, Some(Icon::Plus), t("Describe software")).clicked() {
        let mut index = 0;
        form.document.edit("software", |d| {
            index = edit::add(d, "software");
            edit::set(d, &format!("software[{index}].name"), "");
            let mut found = InlineTable::new();
            found.insert("path", "".into());
            edit::set(d, &format!("software[{index}].found"), found);
        });
        form.state.jump_to(&format!("software[{index}].name"));
    }
}
