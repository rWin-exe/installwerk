use crate::{
    controls::{self, small_button},
    form::Form,
    lang::t,
};
use installwerk_builder::{compile::short_name, edit, edit::toml_edit::Value};
use installwerk_ui::{egui::Ui, icons::Icon};

pub fn show(form: &mut Form, ui: &mut Ui) {
    form.group(ui, t("Shortcuts"), "", |form, ui| {
        form.offer(ui, "shortcuts.menu", "true");
        form.offer(ui, "shortcuts.desktop", "optional");
        form.offer(ui, "shortcuts.autostart", "false");
    });
    shortcuts(form, ui);
    file_types(form, ui);
    links(form, ui);
    terminal(form, ui);
    variables(form, ui);
    services(form, ui);
    commands(form, ui);
    registry(form, ui);
    add(form, ui);
}

/// The settings that decide when an entry applies.
fn conditions(form: &mut Form, ui: &mut Ui, path: &str, systems: bool) {
    if systems {
        form.systems(ui, &format!("{path}.only"));
    }
    form.part(ui, &format!("{path}.component"));
    form.part(ui, &format!("{path}.option"));
}

/// Shows all entries of a list. `name` is the setting that serves as heading.
fn entries(
    form: &mut Form,
    ui: &mut Ui,
    list: &str,
    icon: Icon,
    name: &str,
    add: impl Fn(&mut Form, &mut Ui, &str),
) {
    let count = form.count(list);
    if count == 0 {
        return;
    }
    controls::title(ui, crate::catalog::label(list), crate::catalog::help(list));
    ui.add_space(6.0);
    let mut remove = None;
    for i in 0..count {
        let path = format!("{list}[{i}]");
        let title = form.shown_text(&format!("{path}.{name}"));
        let title = if title.is_empty() { t("New entry").to_owned() } else { title };
        if form.card(ui, &path, icon, &title, "", |form, ui| add(form, ui, &path)) {
            remove = Some(path);
        }
    }
    if let Some(path) = remove {
        form.document.edit(&path, |d| edit::remove(d, &path));
    }
    ui.add_space(16.0);
}

fn shortcuts(form: &mut Form, ui: &mut Ui) {
    entries(form, ui, "shortcuts.extra", Icon::Link, "name", |form, ui, path| {
        form.translated(ui, &format!("{path}.name"), None);
        form.per_system(ui, &format!("{path}.target"), true);
        form.offer(ui, &format!("{path}.menu"), "true");
        form.offer(ui, &format!("{path}.desktop"), "false");
        form.more(ui, path, &["args", "autostart", "only", "component", "option"], |form, ui| {
            form.offer(ui, &format!("{path}.autostart"), "false");
            form.arguments(ui, &format!("{path}.args"));
            conditions(form, ui, path, true);
        });
    });
}

fn file_types(form: &mut Form, ui: &mut Ui) {
    entries(form, ui, "file_types", Icon::Files, "name", |form, ui, path| {
        form.text(ui, &format!("{path}.extension"));
        form.translated(ui, &format!("{path}.name"), None);
        form.more(ui, path, &["open_with", "mime", "only", "component", "option"], |form, ui| {
            form.per_system(ui, &format!("{path}.open_with"), true);
            form.text(ui, &format!("{path}.mime"));
            conditions(form, ui, path, true);
        });
    });
}

fn links(form: &mut Form, ui: &mut Ui) {
    entries(form, ui, "links", Icon::Globe, "scheme", |form, ui, path| {
        form.text(ui, &format!("{path}.scheme"));
        form.more(ui, path, &["open_with", "only", "component", "option"], |form, ui| {
            form.per_system(ui, &format!("{path}.open_with"), true);
            conditions(form, ui, path, true);
        });
    });
}

fn terminal(form: &mut Form, ui: &mut Ui) {
    let list = "environment.commands";
    let count = form.count(list);
    if count == 0 {
        return;
    }
    let mut remove = None;
    form.group(ui, crate::catalog::label(list), crate::catalog::help(list), |form, ui| {
        for i in 0..count {
            let path = format!("{list}[{i}]");
            form.named_row(ui, &path, t("Program"), "", |form, ui| {
                form.variants_of_system(ui, &path, true);
                if installwerk_ui::widgets::link(ui, t("Remove")).clicked() {
                    remove = Some(path.clone());
                }
            });
        }
    });
    if let Some(path) = remove {
        form.document.edit(&path, |d| edit::remove(d, &path));
    }
}

fn variables(form: &mut Form, ui: &mut Ui) {
    let list = "environment.variables";
    let names = edit::get(&form.document.toml, list).map(|n| n.keys()).unwrap_or_default();
    if names.is_empty() {
        return;
    }
    form.group(ui, crate::catalog::label(list), crate::catalog::help(list), |form, ui| {
        for (i, name) in names.iter().enumerate() {
            let path = format!("{list}.{name}");
            form.named_row(ui, &path, name, "", |form, ui| {
                // The place in the list stays the same while the name changes.
                ui.push_id(i, |ui| {
                    controls::line(ui, |ui| {
                        let half = (ui.available_width() - 44.0) / 2.0;
                        let place = format!("{list} {i}");
                        form.type_into(ui, &place, name.clone(), half, |form, new| {
                            let valid = |c: &char| c.is_ascii_alphanumeric() || *c == '_';
                            let new: String = new.chars().filter(valid).collect();
                            if !new.is_empty() {
                                form.document.edit(&place, |d| edit::rename(d, list, name, &new));
                            }
                        });
                        let value = form.text_of(&path).unwrap_or_default();
                        form.type_into(ui, &path, value, half, |form, new| {
                            form.document.edit(&path, |d| edit::set(d, &path, new));
                        });
                        let text = crate::lang::fill(t("Remove {0}"), &[name]);
                        if controls::icon_button(ui, Icon::Trash, &text, true).clicked() {
                            form.document.edit(&path, |d| edit::remove(d, &path));
                        }
                    });
                });
            });
        }
    });
}

fn services(form: &mut Form, ui: &mut Ui) {
    entries(form, ui, "services", Icon::Repair, "name", |form, ui, path| {
        form.text(ui, &format!("{path}.name"));
        form.per_system(ui, &format!("{path}.program"), true);
        form.arguments(ui, &format!("{path}.args"));
        let starts = [("automatic", t("Automatically")), ("manual", t("By hand"))];
        form.choice(ui, &format!("{path}.start"), &starts, "automatic");
        form.more(ui, path, &["label", "description", "only", "component", "option"], |form, ui| {
            form.text(ui, &format!("{path}.label"));
            form.text(ui, &format!("{path}.description"));
            conditions(form, ui, path, true);
        });
    });
}

fn commands(form: &mut Form, ui: &mut Ui) {
    entries(form, ui, "commands", Icon::Code, "run", |form, ui, path| {
        form.per_system(ui, &format!("{path}.run"), true);
        form.arguments(ui, &format!("{path}.args"));
        let occasions = [
            ("both", t("Always")),
            ("install", t("Only for a new installation")),
            ("upgrade", t("Only when replacing a version")),
        ];
        form.choice(ui, &format!("{path}.on"), &occasions, "both");
        let moments = [("before", t("Before")), ("after", t("After"))];
        form.choice(ui, &format!("{path}.moment"), &moments, "after");
        form.flag(ui, &format!("{path}.optional"), false);
        form.more(ui, path, &["undo", "only", "component", "option"], |form, ui| {
            form.per_system(ui, &format!("{path}.undo.run"), true);
            if form.exists(&format!("{path}.undo.run")) {
                form.arguments(ui, &format!("{path}.undo.args"));
            }
            conditions(form, ui, path, true);
        });
    });
}

fn registry(form: &mut Form, ui: &mut Ui) {
    entries(form, ui, "registry", Icon::Settings, "key", |form, ui, path| {
        form.text(ui, &format!("{path}.key"));
        form.text(ui, &format!("{path}.name"));
        let value = format!("{path}.value");
        form.row(ui, &value, |form, ui| {
            let number = edit::get(&form.document.toml, &value).and_then(|n| n.value()?.as_integer());
            let kinds = [("text", t("Text")), ("number", t("Number"))];
            let current = if number.is_some() { "number" } else { "text" };
            let shown = number.map_or_else(|| form.text_of(&value).unwrap_or_default(), |n| n.to_string());
            if let Some(kind) = controls::segmented(ui, &kinds, current) {
                let new = match kind {
                    "number" => Value::from(shown.trim().parse::<i64>().unwrap_or(0)),
                    _ => Value::from(shown.as_str()),
                };
                form.document.edit(&value, |d| edit::set(d, &value, new));
            }
            form.type_into(ui, &value, shown, ui.available_width(), |form, new| {
                let new = match number {
                    Some(_) => Value::from(new.trim().parse::<u32>().map_or(0, i64::from)),
                    None => Value::from(new),
                };
                form.document.edit(&value, |d| edit::set(d, &value, new));
            });
        });
        form.more(ui, path, &["component", "option"], |form, ui| conditions(form, ui, path, false));
    });
}

/// A new entry with the settings that it needs at least.
struct New<'a> {
    list: &'static str,
    icon: Icon,
    name: &'a str,
    values: Vec<(&'static str, String)>,
}

/// Everything that can be added, in one place, so that the page only shows what is in use.
fn add(form: &mut Form, ui: &mut Ui) {
    controls::title(ui, t("Add"), "");
    ui.add_space(6.0);
    let name = form.text_of("app.name").unwrap_or_default();
    let short = short_name(&name, &form.text_of("app.id").unwrap_or_default());
    let program = form.report.programs.first().cloned().unwrap_or_default();
    let program = program.trim_end_matches(".exe").trim_end_matches(".app").to_owned();
    let key = [form.text_of("app.publisher").unwrap_or_default(), name.clone()];
    let key = key.iter().filter(|p| !p.is_empty()).fold("Software".to_owned(), |k, p| k + "\\" + p);
    let empty = String::new;
    let kinds = [
        New {
            list: "shortcuts.extra",
            icon: Icon::Link,
            name: t("Shortcut"),
            values: vec![("name", empty()), ("target", program.clone())],
        },
        New {
            list: "file_types",
            icon: Icon::Files,
            name: t("File type"),
            values: vec![("extension", empty()), ("name", empty())],
        },
        New { list: "links", icon: Icon::Globe, name: t("Link"), values: vec![("scheme", short.clone())] },
        New {
            list: "services",
            icon: Icon::Repair,
            name: t("Background service"),
            values: vec![("name", short.clone()), ("program", program.clone())],
        },
        New {
            list: "commands",
            icon: Icon::Code,
            name: t("Command"),
            values: vec![("run", program.clone())],
        },
        New {
            list: "registry",
            icon: Icon::Settings,
            name: t("Registry value"),
            values: vec![("key", key), ("value", empty())],
        },
    ];
    let mut new = None;
    controls::flow(ui, |ui| {
        for kind in &kinds {
            if small_button(ui, Some(kind.icon), kind.name).clicked() {
                new = Some(kind);
            }
        }
        if small_button(ui, Some(Icon::Code), t("Terminal command")).clicked() {
            form.document
                .edit("environment.commands", |d| edit::push(d, "environment.commands", program.as_str()));
            let last = form.count("environment.commands").saturating_sub(1);
            form.state.jump_to(&format!("environment.commands[{last}]"));
        }
        if small_button(ui, Some(Icon::Settings), t("Environment variable")).clicked() {
            let base = short.replace('-', "_").to_uppercase() + "_HOME";
            let free = |n: &String| !form.exists(&format!("environment.variables.{n}"));
            let names = std::iter::once(base.clone()).chain((2..).map(|i| format!("{base}_{i}")));
            let path = names.into_iter().find(free).map(|n| format!("environment.variables.{n}"));
            if let Some(path) = path {
                form.document.edit("environment.variables", |d| edit::set(d, &path, "{app}"));
                form.state.jump_to(&path);
            }
        }
    });
    if let Some(New { list, values, .. }) = new {
        let mut index = 0;
        form.document.edit(list, |d| {
            index = edit::add(d, list);
            for (setting, value) in values {
                edit::set(d, &format!("{list}[{index}].{setting}"), value.as_str());
            }
        });
        form.state.jump_to(&format!("{list}[{index}].{}", values[0].0));
    }
}
