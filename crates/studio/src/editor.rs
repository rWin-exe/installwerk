//! The main window: areas at the left, the form in the middle and the live installer at the right.

use crate::{
    areas,
    catalog::Area,
    controls::{self, icon_button, nav, segmented},
    document::Document,
    form::{self, Form, FormState, message_row},
    lang::{self, fill, shortcut, t},
    picker::{Picker, relative},
    preview::Preview,
    search::{Found, Search},
    text_view::{TextView, color_of},
    work::{Build, Checker, Report, show_folder, workshop},
};
use installwerk_builder::{Diagnostic, Loaded, Severity, compile, edit, keys, project::Format, scaffold};
use installwerk_core::Platform;
use installwerk_ui::{
    egui::{
        self, Align, Context, CursorIcon, Label, Layout, Rect, ScrollArea, Sense, Stroke, Ui, WidgetInfo,
        pos2, vec2,
    },
    fonts::{bold, regular},
    icons::{self, Icon},
    theme::palette,
    widgets::{self, Kind, area, rich},
};
use std::path::Path;

const TOP: f32 = 58.0;
const SIDE: f32 = 204.0;
const STATUS: f32 = 34.0;

/// What the window has to do because the editor cannot do it by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Home,
    Save,
    /// Opens the menu for look and language.
    Preferences,
}

pub struct Editor {
    pub document: Document,
    report: Report,
    checker: Checker,
    /// The state that was checked last.
    asked: Option<(u64, Platform)>,
    /// The system that the preview shows.
    target: Platform,
    area: Area,
    as_text: bool,
    form: FormState,
    text: TextView,
    preview: Preview,
    show_problems: bool,
    pub build: Build,
    /// Something new has appeared above everything else in this area.
    to_the_top: bool,
    /// Something that the window should tell.
    pub trouble: Option<String>,
    search: Option<Search>,
    followed: u64,
}

impl Editor {
    pub fn new(ctx: &Context, document: Document) -> Self {
        let mut editor = Editor {
            report: Report::default(),
            checker: Checker::new(ctx),
            asked: None,
            target: Platform::current(),
            area: Area::App,
            as_text: false,
            form: FormState::default(),
            text: TextView::default(),
            preview: Preview::new(ctx.theme() == egui::Theme::Dark),
            show_problems: false,
            build: Build::default(),
            to_the_top: false,
            trouble: None,
            search: None,
            followed: document.revision,
            document,
        };
        // A project for one system is best shown as that system.
        if let Ok(loaded) = Loaded::from_text(&editor.document.file, editor.document.text.clone()) {
            let targets = compile::targets(&loaded);
            if !targets.iter().any(|t| t.os == editor.target.os) {
                editor.target = targets[0];
            }
        }
        editor
    }

    pub fn name(&self) -> String {
        edit::text(&self.document.toml, "app.name")
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| t("New project").into())
    }

    /// Chooses the system that the preview shows.
    pub fn show_system(&mut self, target: Platform) {
        self.target = target;
    }

    /// Files may have changed while somebody was working in another program.
    pub fn check_again(&mut self) {
        self.asked = None;
    }

    pub fn open_search(&mut self) {
        self.search = Some(Search::default());
    }

    pub fn show_area(&mut self, area: Area) {
        self.area = area;
        self.as_text = false;
    }

    /// Shows the project as text, beginning with this line.
    pub fn show_line(&mut self, line: usize) {
        self.as_text = true;
        self.text.jump = Some(line);
    }

    /// Adds files or folders that were chosen or dropped onto the window.
    pub fn add_files(&mut self, paths: &[&Path]) {
        let folder = self.document.folder().to_owned();
        let first = edit::count(&self.document.toml, "files");
        self.document.edit("files", |d| {
            for path in paths {
                let text = |i: usize, name: &str| edit::text(d, &format!("files[{i}].{name}"));
                let known: Vec<(String, String)> = (0..edit::count(d, "files"))
                    .map(|i| (text(i, "from").unwrap_or_default(), text(i, "to").unwrap_or("{app}".into())))
                    .collect();
                let from = relative(&folder, path);
                let target = scaffold::target_for(&known, &from, path.is_dir());
                let index = edit::add(d, "files");
                edit::set(d, &format!("files[{index}].from"), from);
                if let Some(target) = target {
                    edit::set(d, &format!("files[{index}].to"), target);
                }
            }
        });
        self.show_area(Area::Files);
        self.form.jump_to(&format!("files[{first}]"));
    }

    /// The answer to "Browse…" next to a setting.
    pub fn choose_path(&mut self, setting: &str, path: &Path) {
        let text = relative(self.document.folder(), path);
        self.document.edit(setting, |d| edit::set(d, setting, text));
    }

    /// Puts a copy of the key for updates into a folder.
    pub fn save_key(&mut self, folder: &Path) {
        let text = |path: &str| edit::text(&self.document.toml, path).unwrap_or_default();
        let (name, public) = (text("app.name"), text("publish.key"));
        let file = folder.join(format!("{} key.txt", name.replace(['/', '\\', ':'], "-")));
        let result = keys::find(&public).and_then(|key| keys::export(&key, &name, &file));
        self.form.key_result = Some(match result {
            Ok(()) => Ok(fill(t("The copy is in {0}"), &[&file.display().to_string()])),
            Err(e) => Err(lang::failure(&e)),
        });
    }

    /// Takes over the key from a copy.
    pub fn load_key(&mut self, file: &Path) {
        let public = edit::text(&self.document.toml, "publish.key");
        let load = || -> Result<(), String> {
            let text = std::fs::read_to_string(file).map_err(|e| lang::failure(&e.into()))?;
            let key = keys::Key::parse(&text).map_err(|e| lang::failure(&e))?;
            if public.is_some_and(|p| p != key.public) {
                return Err(t("This key belongs to another project").to_owned());
            }
            keys::store(&key, "").map(|_| ()).map_err(|e| lang::failure(&e))
        };
        self.form.key_result = Some(load().map(|()| t("The key is on this computer now").to_owned()));
        self.form.forget_key();
    }

    pub fn jump(&mut self, message: &Diagnostic) {
        if self.as_text || message.field.is_empty() {
            self.as_text = true;
            self.text.jump = message.place.map(|p| p.line);
        } else {
            self.jump_to(&message.field);
        }
    }

    fn jump_to(&mut self, path: &str) {
        self.show_area(Area::of(path));
        self.form.jump_to(path);
    }

    /// Builds for all chosen systems, or with `test` quickly for this computer and starts the result.
    pub fn start_build(&mut self, test: bool, ctx: &Context) {
        if self.build.is_running() {
            return;
        }
        let loaded = Loaded::from_text(&self.document.file, self.document.text.clone());
        let failed = |messages: &[Diagnostic]| messages.iter().any(|m| m.severity == Severity::Error);
        match loaded {
            Ok(mut loaded) => {
                if test {
                    let (targets, here) = (compile::targets(&loaded), Platform::current());
                    let exact = targets.iter().find(|t| **t == here);
                    let Some(target) = exact.or_else(|| targets.iter().find(|t| t.runs_on(here))) else {
                        self.trouble = Some(t("This project is not meant for this computer. The preview shows its installer; to try it out, build it and start it on the other system.").to_owned());
                        return;
                    };
                    loaded.project.build.targets = vec![*target];
                    loaded.project.build.formats = vec![Format::Installer];
                    // Nobody wants to look for the certificate just to try something out.
                    loaded.project.signing = Default::default();
                    loaded.other_output = Some(workshop().join("test"));
                }
                self.show_area(Area::Build);
                if failed(&compile::check(&loaded)) {
                    self.show_problems = true;
                    return;
                }
                // Whatever gets published has to be in the project, above all the key for updates.
                if !test
                    && self.document.is_changed()
                    && let Err(e) = self.document.save()
                {
                    self.trouble = Some(fill(t("The project cannot be saved: {0}"), &[&lang::failure(&e)]));
                    return;
                }
                self.build.run(loaded, test, ctx);
                self.to_the_top = true;
            }
            Err(_) => self.show_problems = true,
        }
    }

    /// Waits for the check that is going on; only for tests.
    pub fn wait(&mut self) {
        while self.report.revision != self.document.revision
            || self.report.messages.is_empty() && self.report.manifest.is_none()
        {
            let Some(report) = self.checker.wait() else { return };
            self.take(report);
        }
    }

    fn take(&mut self, mut report: Report) {
        // The preview keeps the last state that made sense.
        if report.manifest.is_none() {
            let old = &self.report;
            report = Report { revision: report.revision, messages: report.messages, ..old.clone() };
        }
        self.report = report;
    }

    pub fn show(&mut self, ui: &mut Ui, picker: &Picker) -> Option<Action> {
        let state = (self.document.revision, self.target);
        if self.asked != Some(state) {
            self.asked = Some(state);
            let (file, text) = (self.document.file.clone(), self.document.text.clone());
            self.checker.request(self.document.revision, file, text, self.target);
        }
        if let Some(report) = self.checker.latest() {
            self.take(report);
        }
        if self.followed != self.document.revision {
            self.followed = self.document.revision;
            if let Some(place) = self.document.last_place().map(str::to_owned) {
                self.preview.follow(&place);
            }
        }

        let p = palette(ui.ctx());
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, p.background);
        let top = Rect::from_min_size(full.min, vec2(full.width(), TOP));
        let status = Rect::from_min_max(pos2(full.left(), full.bottom() - STATUS), full.max);
        let middle = Rect::from_min_max(pos2(full.left(), top.bottom()), pos2(full.right(), status.top()));
        let side = Rect::from_min_size(middle.min, vec2(SIDE, middle.height()));
        let mut main = Rect::from_min_max(pos2(side.right(), middle.top()), middle.max);
        let mut action = area(ui, top.shrink2(vec2(14.0, 0.0)), Layout::left_to_right(Align::Center), |ui| {
            self.top_bar(ui)
        });
        ui.painter().rect_filled(side, 0.0, p.side);
        let inner = side.shrink2(vec2(10.0, 14.0));
        let chosen = area(ui, inner, Layout::top_down(Align::LEFT), |ui| self.side_bar(ui, inner));
        action = action.or(chosen);
        if self.show_problems {
            let height = (main.height() * 0.4).min(230.0);
            let problems = Rect::from_min_max(pos2(main.left(), main.bottom() - height), main.max);
            main.max.y = problems.top();
            self.problems(ui, problems);
        }
        let width = if main.width() > 860.0 { (main.width() * 0.47).clamp(400.0, 760.0) } else { 0.0 };
        let form = Rect::from_min_max(main.min, pos2(main.right() - width, main.bottom()));
        if width > 0.0 {
            let preview = Rect::from_min_max(pos2(form.right(), main.top()), main.max);
            ui.painter().rect_filled(preview, 0.0, p.side);
            ui.painter().vline(preview.left(), preview.y_range(), Stroke::new(1.0, p.line));
            let inner = Rect::from_min_max(preview.min + vec2(18.0, 14.0), preview.max - vec2(18.0, 8.0));
            let new = area(ui, inner, Layout::top_down(Align::LEFT), |ui| {
                self.preview.show(ui, &self.report, self.target)
            });
            self.target = new.unwrap_or(self.target);
        }
        if self.as_text {
            area(ui, form, Layout::top_down(Align::LEFT), |ui| {
                self.text.show(ui, &mut self.document, &self.report);
            });
        } else {
            area(ui, form, Layout::top_down(Align::LEFT), |ui| self.form(ui, picker));
        }
        self.status_bar(ui, status);
        for y in [top.bottom(), status.top()] {
            ui.painter().hline(full.x_range(), y, Stroke::new(1.0, p.line));
        }
        ui.painter().vline(side.right(), side.y_range(), Stroke::new(1.0, p.line));

        if let Some(search) = &mut self.search {
            match search.show(ui.ctx(), &self.document.toml) {
                Some(Found::Setting(path)) => {
                    self.search = None;
                    self.jump_to(&path);
                }
                Some(Found::Nothing) => self.search = None,
                None => {}
            }
        }
        action
    }

    fn top_bar(&mut self, ui: &mut Ui) -> Option<Action> {
        let p = palette(ui.ctx());
        let mut action = None;
        ui.spacing_mut().item_spacing.x = 8.0;
        if icon_button(ui, Icon::Home, t("Start page"), true).clicked() {
            action = Some(Action::Home);
        }
        let name = self.name();
        let rest = ui.available_rect_before_wrap();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let running = self.build.is_running();
            ui.add_enabled_ui(!running, |ui| {
                if widgets::button(ui, Kind::Primary, t("Build")).clicked() {
                    self.start_build(false, ui.ctx());
                }
                if controls::small_button(ui, Some(Icon::Play), t("Test"))
                    .on_hover_text(t("Builds the installer for this computer and starts it (F5)"))
                    .clicked()
                {
                    self.start_build(true, ui.ctx());
                }
            });
            ui.add_space(8.0);
            let views = [("form", t("Form")), ("text", t("Text"))];
            match segmented(ui, "", &views, if self.as_text { "text" } else { "form" }) {
                Some("text") => self.as_text = true,
                Some(_) => self.as_text = false,
                None => {}
            }
            ui.add_space(8.0);
            if icon_button(ui, Icon::Search, &shortcut(t("Search (Ctrl+F)")), true).clicked() {
                self.open_search();
            }
            if icon_button(ui, Icon::Redo, &shortcut(t("Redo (Ctrl+Y)")), self.document.can_redo()).clicked()
            {
                self.document.redo();
            }
            if icon_button(ui, Icon::Undo, &shortcut(t("Undo (Ctrl+Z)")), self.document.can_undo()).clicked()
            {
                self.document.undo();
            }
            if icon_button(ui, Icon::Save, &shortcut(t("Save (Ctrl+S)")), self.document.is_changed())
                .clicked()
            {
                action = Some(Action::Save);
            }
            // The name gets whatever space is left.
            let left = Rect::from_min_max(rest.min, pos2(ui.cursor().right() - 12.0, rest.bottom()));
            area(ui, left, Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(rich(&name, bold(15.5), p.text)).truncate());
                if self.document.is_changed() {
                    ui.add(Label::new(rich(t("not saved"), regular(12.5), p.muted)).truncate());
                }
            });
        });
        action
    }

    fn side_bar(&mut self, ui: &mut Ui, rect: Rect) -> Option<Action> {
        let p = palette(ui.ctx());
        ui.spacing_mut().item_spacing.y = 4.0;
        for area in Area::ALL {
            let here = |d: &&Diagnostic| Area::of(&d.field) == area && !d.field.is_empty();
            let serious = |d: &&Diagnostic| d.severity != Severity::Hint;
            let found: Vec<&Diagnostic> = self.report.messages.iter().filter(here).filter(serious).collect();
            let worst = found.iter().map(|d| d.severity).min();
            let badge = worst.map(|s| (found.len(), color_of(s, &p)));
            let entry = nav(ui, area.icon(), area.name(), self.area == area && !self.as_text, badge);
            widgets::describe(&entry, &summary(&found));
            if entry.clicked() {
                self.show_area(area);
            }
        }
        let bottom = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 34.0), rect.max);
        let mut action = None;
        area(ui, bottom, Layout::left_to_right(Align::Center), |ui| {
            if nav(ui, Icon::Settings, t("Preferences"), false, None).clicked() {
                action = Some(Action::Preferences);
            }
        });
        action
    }

    fn form(&mut self, ui: &mut Ui, picker: &Picker) {
        let mut build = false;
        let mut scroll = ScrollArea::vertical().id_salt(self.area).auto_shrink(false);
        if std::mem::take(&mut self.to_the_top) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show(ui, |ui| {
            let width = (ui.available_width() - 56.0).min(760.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(28.0);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                    ui.add_space(22.0);
                    if let Some(broken) = self.document.broken.clone() {
                        self.broken(ui, &broken);
                    }
                    widgets::title(ui, self.area.name(), 23.0);
                    controls::explanation(ui, self.area.explanation());
                    ui.add_space(18.0);
                    if self.document.broken.is_some() {
                        ui.disable();
                    }
                    let mut form = Form::new(&mut self.document, &self.report, &mut self.form, picker);
                    match self.area {
                        Area::App => areas::app::show(&mut form, ui),
                        Area::Files => areas::files::show(&mut form, ui),
                        Area::Installation => areas::installation::show(&mut form, ui),
                        Area::Integration => areas::integration::show(&mut form, ui),
                        Area::Appearance => areas::appearance::show(&mut form, ui),
                        Area::Build => build = areas::build::show(&mut form, ui, &self.build),
                    }
                    ui.add_space(40.0);
                });
            });
        });
        self.form.end_of_frame();
        if build {
            self.start_build(false, ui.ctx());
        }
    }

    /// The form cannot show a file with mistakes in the notation, only the last good state.
    fn broken(&mut self, ui: &mut Ui, problem: &Diagnostic) {
        let p = palette(ui.ctx());
        let frame = egui::Frame::new()
            .fill(p.danger.gamma_multiply(0.08))
            .stroke(Stroke::new(1.0, p.danger))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(16, 12));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let line = problem.place.map_or(0, |p| p.line).to_string();
            ui.add(Label::new(rich(
                &fill(t("The text has a mistake in line {0}"), &[&line]),
                bold(14.0),
                p.text,
            )));
            message_row(ui, problem, true, false);
            if widgets::link(ui, t("Show in the text")).clicked() {
                self.as_text = true;
                self.text.jump = problem.place.map(|p| p.line);
            }
        });
        ui.add_space(16.0);
    }

    fn problems(&mut self, ui: &mut Ui, rect: Rect) {
        let p = palette(ui.ctx());
        ui.painter().rect_filled(rect, 0.0, p.background);
        ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, p.line));
        let mut jump = None;
        let mut fix = None;
        area(ui, rect.shrink2(vec2(20.0, 4.0)), Layout::top_down(Align::LEFT), |ui| {
            ScrollArea::vertical().id_salt("problems").auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space(8.0);
                if self.report.messages.is_empty() {
                    widgets::small(ui, t("There is nothing to complain about."), p.muted);
                }
                for (i, message) in self.report.messages.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal_top(|ui| {
                            let width = ui.available_width() - 110.0;
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                if let Some(wanted) = message_row(ui, message, self.as_text, false) {
                                    fix = Some(wanted);
                                }
                            });
                            if widgets::link(ui, t("Show")).clicked() {
                                jump = Some(message.clone());
                            }
                        });
                        ui.add_space(8.0);
                    });
                }
            });
        });
        if let Some(message) = jump {
            self.jump(&message);
        }
        if let Some(fix) = fix {
            form::apply(&mut self.document, &fix);
        }
    }

    /// One line that always says whether everything is fine.
    fn status_bar(&mut self, ui: &mut Ui, rect: Rect) {
        let p = palette(ui.ctx());
        ui.painter().rect_filled(rect, 0.0, p.background);
        let messages: Vec<&Diagnostic> = self.report.messages.iter().collect();
        let worst = messages.iter().map(|m| m.severity).min();
        let (icon, color, text) = match worst {
            _ if self.report.manifest.is_none() && worst.is_none() => {
                (Icon::Search, p.muted, t("Checking…").to_owned())
            }
            None => (Icon::Check, p.success, t("Everything is fine").to_owned()),
            Some(Severity::Hint) => (Icon::Info, p.accent_text, summary(&messages)),
            Some(s) => (Icon::Warning, color_of(s, &p), summary(&messages)),
        };
        let galley = ui.painter().layout_no_wrap(text.clone(), regular(13.0), p.text);
        let button = Rect::from_min_size(
            rect.min + vec2(10.0, 4.0),
            vec2(galley.size().x + 58.0, rect.height() - 8.0),
        );
        let response = ui.interact(button, ui.scope_id().with("problems"), Sense::click());
        let open = self.show_problems;
        response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, open, &text));
        if response.hovered() {
            ui.painter().rect_filled(button, 6.0, p.button_hover);
        }
        let square = |x: f32, size: f32| Rect::from_center_size(pos2(x, button.center().y), vec2(size, size));
        icons::paint(ui.painter(), icon, square(button.left() + 16.0, 16.0), color);
        let origin = pos2(button.left() + 30.0, button.center().y - galley.size().y / 2.0);
        ui.painter().galley(origin, galley, p.text);
        icons::paint(ui.painter(), Icon::Down, square(button.right() - 14.0, 13.0), p.muted);
        widgets::focus_frame(ui, &response, button, 6);
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.show_problems = !open;
        }
        let file = &self.document.file;
        let short: Vec<_> = [file.parent().and_then(Path::file_name), file.file_name()]
            .into_iter()
            .flatten()
            .map(|p| p.to_string_lossy())
            .collect();
        let short = short.join(" / ");
        let left = Rect::from_min_max(pos2(button.right() + 20.0, rect.top()), rect.max - vec2(16.0, 0.0));
        area(ui, left, Layout::right_to_left(Align::Center), |ui| {
            let label = Label::new(rich(&short, regular(12.5), p.muted)).truncate().sense(Sense::click());
            let label = ui.add(label).on_hover_text(file.display().to_string());
            label.widget_info(|| {
                WidgetInfo::labeled(egui::Role::Button, true, t("Open the folder of the project"))
            });
            if label.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                show_folder(self.document.folder());
            }
        });
    }
}

/// How many messages there are of each kind, for example "3 errors, 1 hint".
fn summary(messages: &[&Diagnostic]) -> String {
    let kinds = [
        (Severity::Error, t("1 error"), t("{0} errors")),
        (Severity::Warning, t("1 warning"), t("{0} warnings")),
        (Severity::Hint, t("1 hint"), t("{0} hints")),
    ];
    let parts = kinds.into_iter().filter_map(|(severity, one, many)| {
        match messages.iter().filter(|m| m.severity == severity).count() {
            0 => None,
            1 => Some(one.to_owned()),
            n => Some(fill(many, &[&n.to_string()])),
        }
    });
    parts.collect::<Vec<_>>().join(", ")
}
