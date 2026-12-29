use crate::{
    catalog, controls,
    form::{Form, TEXTS},
    lang::{self, fill, t},
    picker::Wish,
    work::{Build, Job, show_folder},
};
use installwerk_builder::{
    compile::{TARGETS, complete},
    edit::{self, toml_edit::Array},
    keys,
    project::{Format, Manager},
};
use installwerk_core::{Arch, Os, Platform};
use installwerk_ui::{
    dialogs::Pick,
    egui::{Align, Label, Layout, Ui, vec2},
    fonts::bold,
    icons::Icon,
    theme::palette,
    widgets::{self, Kind, rich},
};

/// Name of a system for people.
pub fn system_name(target: Platform) -> String {
    let arch = match (target.os, target.arch) {
        (Os::Macos, None) => return "macOS".into(),
        (Os::Macos, Some(Arch::Arm64)) => "Apple",
        (Os::Macos, Some(Arch::X64)) => "Intel",
        (_, Some(Arch::Arm64)) => "ARM",
        (_, _) => "Intel/AMD",
    };
    format!("{} ({arch})", target.os.label())
}

/// Returns `true` if somebody wants to build.
pub fn show(form: &mut Form, ui: &mut Ui, build: &Build) -> bool {
    let mut start = false;
    let jobs = build.jobs();
    if !jobs.is_empty() {
        results(form, ui, build, &jobs);
    }
    form.group(ui, t("What to build"), "", |form, ui| {
        targets(form, ui);
        // There are many of them, so only those that are possible for the chosen systems appear.
        let (targets, chosen) = (chosen_targets(form), edit::texts(&form.document.toml, "build.formats"));
        let possible =
            |f: &Format| targets.iter().any(|t| f.fits(*t)) || chosen.iter().any(|name| name == f.key());
        let formats: Vec<_> =
            Format::ALL.into_iter().filter(possible).map(|f| (f.key(), format_name(f))).collect();
        chips(form, ui, "build.formats", &formats, Format::Installer.key());
        let levels = [("small", t("Small")), ("fast", t("Fast"))];
        form.choice(ui, "build.compression", &levels, "small");
        form.text(ui, "build.output");
        form.text(ui, "build.name");
    });
    let help = t("Only needed if people load your program from the web.");
    form.group(ui, t("Publish"), help, |form, ui| {
        form.text(ui, "publish.url");
        let managers = Manager::ALL.map(|m| (m.key(), m.label()));
        chips(form, ui, "publish.managers", &managers, "");
        let ways = [("off", t("Off")), ("manual", t("When asked")), ("daily", t("Every day"))];
        form.choice(ui, "publish.updates", &ways, "off");
        if form.text_of("publish.updates").is_some_and(|u| u != "off") {
            key(form, ui);
            form.translated(ui, "publish.news", Some(TEXTS));
            let changing = form.text_of("publish.url").is_some_and(|u| u.contains("{version}"));
            if changing || form.exists("publish.feed") {
                form.text(ui, "publish.feed");
            }
        }
    });
    let help = t(
        "Shows that a file really comes from you. Without a signature, the systems warn about unknown software.",
    );
    form.group(ui, t("Signatures"), help, |form, ui| {
        let targets = chosen_targets(form);
        for os in Os::ALL {
            let path = format!("signing.{}", os.key());
            if targets.iter().any(|t| t.os == os) || form.exists(&path) {
                form.text(ui, &path);
            }
        }
    });
    ui.add_enabled_ui(!build.is_running(), |ui| {
        start = widgets::button(ui, Kind::Primary, t("Build the installers")).clicked();
    });
    ui.add_space(16.0);
    start
}

/// Progress and results of the last build. They come first, because whoever builds waits for them.
fn results(form: &mut Form, ui: &mut Ui, build: &Build, jobs: &[Job]) {
    let folder = jobs.iter().find_map(|j| Some(j.result.as_ref()?.as_ref().ok()?.path.parent()?.to_owned()));
    let failed = jobs.iter().any(|j| matches!(j.result, Some(Err(_)))) || build.described().is_err();
    let title = match () {
        () if build.is_running() => t("Building…"),
        () if failed => t("Not everything could be built"),
        () => t("Finished"),
    };
    form.group(ui, title, "", |_, ui| {
        for (i, job) in jobs.iter().enumerate() {
            if i > 0 {
                ui.add_space(8.0);
            }
            show_job(ui, job);
        }
        match build.described() {
            Ok(managers) if managers.is_empty() => {}
            Ok(managers) => {
                ui.add_space(8.0);
                let text = t("The descriptions for {0} are in the same folder.");
                widgets::small(ui, &fill(text, &[&managers.join(", ")]), palette(ui.ctx()).muted);
            }
            Err(e) => {
                ui.add_space(8.0);
                widgets::small(ui, &lang::causes(&e), palette(ui.ctx()).danger);
            }
        }
        if let Some(folder) = folder.filter(|_| !build.is_running()) {
            ui.add_space(10.0);
            if widgets::button(ui, Kind::Secondary, t("Open the folder")).clicked() {
                show_folder(&folder);
            }
        }
    });
}

fn parsed(target: &str) -> Option<Platform> {
    target.parse::<Platform>().map(complete).ok()
}

/// Without a choice, it is the system in use.
fn chosen_targets(form: &Form) -> Vec<Platform> {
    let list = edit::texts(&form.document.toml, "build.targets");
    if list.is_empty() { vec![Platform::current()] } else { list.iter().filter_map(|t| parsed(t)).collect() }
}

fn targets(form: &mut Form, ui: &mut Ui) {
    let path = "build.targets";
    form.row(ui, path, |form, ui| {
        let mut list = edit::texts(&form.document.toml, path);
        let chosen = chosen_targets(form);
        controls::chips(ui, catalog::label(path), |ui| {
            for target in TARGETS {
                let on = chosen.contains(&target);
                // One file for all Macs is what nearly everybody wants.
                if target.os == Os::Macos && target.arch.is_some() && !on {
                    continue;
                }
                if !controls::chip(ui, &system_name(target), on).clicked() {
                    continue;
                }
                if list.is_empty() {
                    list = chosen.iter().map(ToString::to_string).collect();
                }
                if on {
                    list.retain(|t| parsed(t) != Some(target));
                } else {
                    list.push(target.to_string());
                }
                let value: Array = list.iter().map(String::as_str).collect();
                form.document.edit(path, |d| {
                    if list.is_empty() { edit::remove(d, path) } else { edit::set(d, path, value) }
                });
            }
        });
    });
}

/// Name of a form for people.
fn format_name(format: Format) -> &'static str {
    match format {
        Format::Installer => t("Installer"),
        Format::Portable => t("Portable archive"),
        Format::Dmg => t("Disk image"),
        Format::Msi => t("MSI package"),
        Format::Deb => t("Debian package"),
        Format::Rpm => t("RPM package"),
        Format::Pacman => t("Arch package"),
        Format::Xbps => t("Void package"),
        Format::Eopkg => t("Solus package"),
        Format::Pisi => t("PisiLinux package"),
        Format::Gpkg => t("Gentoo package"),
        Format::Slackware => t("Slackware package"),
        Format::Apk => t("Alpine package"),
        Format::Pkg => t("FreeBSD package"),
    }
}

/// The key for updates: create it, keep a copy, or take it over from another computer.
fn key(form: &mut Form, ui: &mut Ui) {
    let path = "publish.key";
    form.row(ui, path, |form, ui| {
        let home = form.document.folder().to_owned();
        if let Some(public) = form.text_of(path) {
            let known = form.state.knows_key(&public);
            let (text, button, wish, pick) = if known {
                let text = t("Your computer has the secret half. Keep a copy in a safe place: without it, installed programs cannot be updated any more.");
                (text, t("Save a copy…"), Wish::SaveKey, Pick::Folder)
            } else {
                let text = t("The secret half is not on this computer, so nothing can be published from here.");
                (text, t("Load the key…"), Wish::LoadKey, Pick::File(&["txt"]))
            };
            controls::explanation(ui, text);
            if controls::small_button(ui, Some(if known { Icon::Save } else { Icon::Folder }), button).clicked() {
                form.picker.ask(wish, pick, &home, ui.ctx());
            }
        } else if controls::small_button(ui, Some(Icon::Plus), t("Create a key")).clicked() {
            let name = form.text_of("app.name").unwrap_or_default();
            match keys::create(&name) {
                Ok(key) => form.choose(path, key.public, false),
                Err(e) => form.state.key_result = Some(Err(lang::failure(&e))),
            }
        }
        let p = palette(ui.ctx());
        match &form.state.key_result {
            Some(Ok(text)) => drop(widgets::small(ui, text, p.muted)),
            Some(Err(text)) => drop(widgets::small(ui, text, p.danger)),
            None => {}
        }
    });
}

/// Several choices in a list. Without any, `usual` applies.
fn chips(form: &mut Form, ui: &mut Ui, path: &str, choices: &[(&str, &str)], usual: &str) {
    form.row(ui, path, |form, ui| {
        let mut chosen = edit::texts(&form.document.toml, path);
        if chosen.is_empty() && !usual.is_empty() {
            chosen.push(usual.to_owned());
        }
        controls::chips(ui, catalog::label(path), |ui| {
            for (key, name) in choices {
                let on = chosen.iter().any(|c| c == key);
                let help = catalog::help_for_value(path, key);
                let chip = controls::chip(ui, name, on).on_hover_text(help);
                widgets::describe(&chip, help);
                if !chip.clicked() {
                    continue;
                }
                if on {
                    chosen.retain(|c| c != key)
                } else {
                    chosen.push((*key).to_owned())
                }
                let list: Array = chosen.iter().map(String::as_str).collect();
                form.choose(path, list, chosen.is_empty() || chosen == [usual]);
            }
        });
    });
}

fn show_job(ui: &mut Ui, job: &Job) {
    let p = palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.allocate_ui_with_layout(vec2(170.0, 32.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_width(170.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(Label::new(rich(&system_name(job.target), bold(13.5), p.text)).truncate());
                widgets::small(ui, format_name(job.format), p.muted);
            });
        });
        match &job.result {
            None => {
                let width = ui.available_width();
                ui.allocate_ui_with_layout(vec2(width, 32.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.scope(|ui| {
                        ui.set_width(width - 56.0);
                        widgets::progress(ui, Some(job.fraction), &system_name(job.target));
                    });
                    widgets::small(ui, &format!("{:.0} %", job.fraction * 100.0), p.muted);
                });
            }
            Some(Ok(built)) => {
                let name = built.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let size = lang::size(built.size);
                let text = fill(t("{0}, unpacked {1}"), &[&size, &lang::size(built.unpacked)]);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.set_width(ui.available_width() - 40.0);
                    ui.add(Label::new(rich(&name, installwerk_ui::fonts::regular(13.5), p.text)).truncate());
                    widgets::small(ui, &text, p.muted);
                });
                if controls::icon_button(ui, Icon::Folder, t("Show in folder"), true).clicked()
                    && let Some(folder) = built.path.parent()
                {
                    show_folder(folder);
                }
            }
            Some(Err(causes)) => {
                widgets::small(ui, &lang::causes(causes), p.danger);
            }
        }
    });
}
