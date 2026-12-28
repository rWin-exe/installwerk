//! The controls of the form. Each one shows and changes exactly one setting of the project file.

use crate::{
    catalog,
    controls::{self, Entry},
    document::Document,
    lang::{self, phrase, t},
    picker::{Picker, Wish},
    work::Report,
};
use installwerk_builder::{
    Diagnostic, Severity,
    diagnostic::Fix,
    edit::{
        self,
        toml_edit::{Array, Value},
    },
    keys,
};
use installwerk_core::{Os, lang::LANGUAGES, placeholder::FOLDERS};
use installwerk_ui::{
    dialogs::Pick,
    egui::{self, Align, Frame, Label, Layout, Margin, Rect, Shape, Stroke, Ui, vec2},
    fonts::bold,
    icons::{self, Icon},
    theme::{palette, parse_color},
    widgets::{self, Field, rich},
};
use std::collections::BTreeSet;

pub const IMAGES: Pick = Pick::File(&["png"]);
pub const ICONS: Pick = Pick::File(&["png", "ico"]);
pub const TEXTS: Pick = Pick::File(&["txt", "md"]);
pub const ANY_FILE: Pick = Pick::File(&[]);

/// Below this width, controls move under their explanation.
const WIDE: f32 = 500.0;
/// Space for one of the small buttons behind a field.
const BUTTON: f32 = 36.0;

/// What the form remembers from frame to frame.
#[derive(Default)]
pub struct FormState {
    /// The setting to show next, for example after a click on a problem.
    jump: Option<String>,
    waiting: u8,
    /// The setting that lights up for a moment, and since when.
    flash: Option<(String, f64)>,
    /// Entries whose rarely needed settings are visible.
    expanded: BTreeSet<String>,
    /// Whether the secret half of a key is on this computer; the disk is not asked for every frame.
    known_key: Option<(String, bool)>,
    /// What came of the last action with the key.
    pub key_result: Option<Result<String, String>>,
}

impl FormState {
    pub fn knows_key(&mut self, public: &str) -> bool {
        if self.known_key.as_ref().is_none_or(|(key, _)| key != public) {
            self.known_key = Some((public.to_owned(), keys::find(public).is_ok()));
        }
        self.known_key.as_ref().is_some_and(|(_, known)| *known)
    }

    /// The key may have arrived just now.
    pub fn forget_key(&mut self) {
        self.known_key = None;
    }

    pub fn jump_to(&mut self, path: &str) {
        self.jump = Some(path.to_owned());
        self.waiting = 0;
    }

    /// Gives up on settings that are not visible, or the form would jump much later.
    pub fn end_of_frame(&mut self) {
        self.waiting += 1;
        if self.waiting > 3 {
            self.jump = None;
        }
    }

    fn wants(&self, path: &str) -> bool {
        self.jump.as_deref().is_some_and(|j| belongs_to(j, path))
    }
}

/// `app.name.de` belongs to `app.name`, but `app.names` does not.
fn belongs_to(path: &str, whole: &str) -> bool {
    path.strip_prefix(whole).is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
}

pub struct Form<'a> {
    pub document: &'a mut Document,
    pub report: &'a Report,
    pub state: &'a mut FormState,
    pub picker: &'a Picker,
    /// The next row starts a group and needs no line above.
    first: bool,
    /// The next field gets the focus.
    focus: bool,
    /// Inside of an entry: names and controls in two narrow columns, explanations on demand.
    compact: bool,
}

impl<'a> Form<'a> {
    pub fn new(
        document: &'a mut Document,
        report: &'a Report,
        state: &'a mut FormState,
        picker: &'a Picker,
    ) -> Self {
        Form { document, report, state, picker, first: true, focus: false, compact: false }
    }

    pub fn text_of(&self, path: &str) -> Option<String> {
        edit::text(&self.document.toml, path)
    }

    pub fn exists(&self, path: &str) -> bool {
        edit::get(&self.document.toml, path).is_some()
    }

    pub fn count(&self, path: &str) -> usize {
        edit::count(&self.document.toml, path)
    }

    /// Languages that the installer offers.
    pub fn languages(&self) -> Vec<String> {
        let chosen = edit::texts(&self.document.toml, "design.languages");
        if chosen.is_empty() { LANGUAGES.iter().map(|(c, _)| (*c).to_owned()).collect() } else { chosen }
    }

    /// A heading with a frame around the settings that belong together.
    pub fn group(&mut self, ui: &mut Ui, title: &str, text: &str, add: impl FnOnce(&mut Self, &mut Ui)) {
        controls::title(ui, title, text);
        ui.add_space(4.0);
        self.frame(ui, add);
        ui.add_space(24.0);
    }

    pub fn frame(&mut self, ui: &mut Ui, add: impl FnOnce(&mut Self, &mut Ui)) {
        let p = palette(ui.ctx());
        let frame = Frame::new()
            .fill(p.background)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(18, 14));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let before = std::mem::replace(&mut self.first, true);
            add(self, ui);
            self.first = before;
        });
    }

    /// One setting: name and explanation at the left, control and problems at the right.
    pub fn row(&mut self, ui: &mut Ui, path: &str, add: impl FnOnce(&mut Self, &mut Ui)) {
        self.named_row(ui, path, catalog::label(path), catalog::help(path), add);
    }

    pub fn named_row(
        &mut self,
        ui: &mut Ui,
        path: &str,
        name: &str,
        help: &str,
        add: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let p = palette(ui.ctx());
        if self.compact {
            ui.add_space(4.0);
        } else if !std::mem::take(&mut self.first) {
            ui.add_space(6.0);
            let line = ui.available_rect_before_wrap();
            ui.painter().hline(line.x_range(), line.top(), Stroke::new(1.0, p.line));
            ui.add_space(8.0);
        }
        let arrives = self.state.wants(path);
        self.focus = arrives;
        let light = ui.painter().add(Shape::Noop);
        let response = ui.push_id(path, |ui| {
            let width = ui.available_width();
            let describe = |ui: &mut Ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add_space(2.0);
                ui.add(Label::new(rich(name, bold(14.0), p.text)).wrap());
                controls::explanation(ui, help);
            };
            if self.compact {
                let left = (width * 0.36).clamp(110.0, 200.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(
                        vec2(left, 36.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(left);
                            let font = installwerk_ui::fonts::regular(14.0);
                            let galley = ui.painter().layout(name.to_owned(), font, p.text, left - 30.0);
                            let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                            ui.painter().galley(rect.min, galley, p.text);
                            if !help.is_empty() {
                                ui.add_space(6.0);
                                controls::info(ui, help);
                            }
                        },
                    );
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        add(self, ui);
                        self.problems(ui, path);
                    });
                });
            } else if width >= WIDE {
                let left = (width * 0.4).min(300.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(vec2(left, 0.0), Layout::top_down(Align::LEFT), |ui| {
                        ui.set_width(left);
                        describe(ui);
                    });
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        add(self, ui);
                        self.problems(ui, path);
                    });
                });
            } else {
                describe(ui);
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                add(self, ui);
                self.problems(ui, path);
            }
        });
        self.focus = false;
        self.light_up(ui, path, response.response.rect, arrives, light);
    }

    /// Scrolls to a setting that somebody has asked for and lets it light up for a moment.
    fn light_up(&mut self, ui: &Ui, path: &str, rect: Rect, arrives: bool, light: egui::layers::ShapeIdx) {
        const DURATION: f64 = 1.6;
        let now = ui.input(|i| i.time);
        if arrives {
            self.state.jump = None;
            self.state.flash = Some((path.to_owned(), now));
            ui.scroll_to_rect(rect.expand(24.0), Some(Align::Center));
        }
        let Some((_, start)) = self.state.flash.as_ref().filter(|(p, _)| p == path) else { return };
        let rest = 1.0 - (now - start) / DURATION;
        if rest <= 0.0 {
            self.state.flash = None;
            return;
        }
        let color = palette(ui.ctx()).accent.gamma_multiply(0.16 * (rest as f32 * 2.0).min(1.0));
        ui.painter().set(light, Shape::rect_filled(rect.expand2(vec2(10.0, 6.0)), 8.0, color));
        ui.ctx().request_repaint();
    }

    /// What applies as long as a field is empty.
    fn usual_value(&self, path: &str) -> String {
        let Some(manifest) = &self.report.manifest else { return String::new() };
        let found = match path {
            "install.folder" => Some(manifest.install.user_folder.clone()),
            "requirements.macos" => manifest.requirements.macos.clone(),
            "requirements.glibc" => manifest.requirements.glibc.clone(),
            _ => None,
        };
        found.unwrap_or_default()
    }

    fn has_error(&self, path: &str) -> bool {
        self.report.messages.iter().any(|d| d.severity == Severity::Error && belongs_to(&d.field, path))
    }

    /// Messages about a setting, directly below its control.
    fn problems(&mut self, ui: &mut Ui, path: &str) {
        let report = self.report;
        for message in report.messages.iter().filter(|d| belongs_to(&d.field, path)) {
            self.message(ui, message);
        }
    }

    /// Messages that are about a whole section and not about one of its settings.
    pub fn problems_of_section(&mut self, ui: &mut Ui, path: &str) {
        let report = self.report;
        for message in report.messages.iter().filter(|d| d.field == path) {
            self.message(ui, message);
        }
    }

    fn message(&mut self, ui: &mut Ui, message: &Diagnostic) {
        ui.push_id(("message", &message.field, message.message.text), |ui| {
            if let Some(fix) = message_row(ui, message, false) {
                self.apply(&fix);
            }
        });
    }

    pub fn apply(&mut self, fix: &Fix) {
        apply(self.document, fix);
    }

    fn write(&mut self, path: &str, value: &str) {
        let needed = catalog::setting(path).is_some_and(|s| s.required);
        self.document.edit(path, |d| {
            if (value.is_empty() || value == usual_text(path)) && !needed {
                edit::remove(d, path);
            } else {
                edit::set(d, path, value);
            }
        });
    }

    /// Settings with their usual value do not have to be in the file.
    pub fn choose(&mut self, path: &str, value: impl Into<Value>, usual: bool) {
        self.document.edit(path, |d| if usual { edit::remove(d, path) } else { edit::set(d, path, value) });
    }

    /// A field that keeps exactly what somebody types, even if the file contains it in a tidier form.
    pub fn type_into(
        &mut self,
        ui: &mut Ui,
        path: &str,
        shown: String,
        width: f32,
        take: impl FnOnce(&mut Self, &str),
    ) {
        let id = egui::Id::unique(("typing", path));
        let typed: Option<(u64, String)> = ui.data(|d| d.get_temp(id));
        // After "undo" the typed text is outdated.
        let typed = typed.filter(|(revision, _)| *revision == self.document.revision);
        let mut text = typed.map_or(shown, |(_, text)| text);
        let wrong = self.has_error(path);
        let label = catalog::label(path);
        let hint = self.usual_value(path);
        let own = Some(id.with("field"));
        let field = Field { label, width, wrong, hint: &hint, id: own, ..Default::default() };
        let response = widgets::text_field(ui, &mut text, field);
        if std::mem::take(&mut self.focus) {
            response.request_focus();
        }
        if response.changed() {
            take(self, &text);
            ui.data_mut(|d| d.insert_temp(id, (self.document.revision, text)));
        } else if !response.has_focus() {
            ui.data_mut(|d| d.remove::<(u64, String)>(id));
        }
    }

    /// A field with its buttons. `reserve` keeps space free for further ones behind it.
    fn line(&mut self, ui: &mut Ui, path: &str, pick: Option<Pick>, suggestions: &[Entry], reserve: f32) {
        controls::line(ui, |ui| {
            let buttons = usize::from(pick.is_some()) + usize::from(!suggestions.is_empty());
            let width = ui.available_width() - buttons as f32 * BUTTON - reserve;
            let old = self.text_of(path).unwrap_or_else(|| usual_text(path).to_owned());
            self.type_into(ui, path, old.clone(), width, |form, new| form.write(path, new));
            if !suggestions.is_empty() {
                let button = controls::icon_button(ui, Icon::Down, t("Suggestions"), true);
                if let Some(chosen) = controls::list(&button, suggestions, &old, width.min(340.0)) {
                    self.write(path, &chosen);
                }
            }
            if let Some(pick) = pick
                && controls::icon_button(ui, Icon::Folder, t("Browse…"), true).clicked()
            {
                self.picker.ask(Wish::Setting(path.to_owned()), pick, self.document.folder(), ui.ctx());
            }
        });
    }

    pub fn text(&mut self, ui: &mut Ui, path: &str) {
        self.row(ui, path, |form, ui| form.line(ui, path, None, &[], 0.0));
    }

    /// A folder or a file of the project.
    pub fn source(&mut self, ui: &mut Ui, path: &str) {
        self.row(ui, path, |form, ui| {
            controls::line(ui, |ui| {
                form.line(ui, path, Some(Pick::Folder), &[], BUTTON);
                if controls::icon_button(ui, Icon::Files, t("Choose a single file…"), true).clicked() {
                    let wish = Wish::Setting(path.to_owned());
                    form.picker.ask(wish, ANY_FILE, form.document.folder(), ui.ctx());
                }
            });
        });
    }

    pub fn file(&mut self, ui: &mut Ui, path: &str, pick: Pick) {
        self.row(ui, path, |form, ui| form.line(ui, path, Some(pick), &[], 0.0));
    }

    /// A folder on the computer where the program gets installed.
    pub fn target_folder(&mut self, ui: &mut Ui, path: &str) {
        let places: Vec<Entry> = FOLDERS
            .iter()
            .filter(|(name, _)| *name != "temp")
            .map(|(name, meaning)| Entry::new(format!("{{{name}}}"), format!("{{{name}}}")).help(t(meaning)))
            .collect();
        self.row(ui, path, |form, ui| form.line(ui, path, None, &places, 0.0));
    }

    /// A text that can differ between languages.
    pub fn translated(&mut self, ui: &mut Ui, path: &str, pick: Option<Pick>) {
        self.row(ui, path, |form, ui| form.variants_of_language(ui, path, pick));
    }

    pub fn variants_of_language(&mut self, ui: &mut Ui, path: &str, pick: Option<Pick>) {
        let used = edit::get(&self.document.toml, path).map(|n| n.keys()).unwrap_or_default();
        let known: Vec<Entry> = LANGUAGES.iter().map(|(code, name)| Entry::new(*code, *name)).collect();
        if used.is_empty() {
            let mut chosen = None;
            controls::line(ui, |ui| {
                self.line(ui, path, pick, &[], BUTTON);
                let button = controls::icon_button(ui, Icon::Globe, t("Translate"), true);
                chosen = controls::list(&button, &known, "", 200.0);
            });
            if let Some(new) = chosen {
                // The text so far was meant for the other language.
                let languages = self.languages();
                let other = languages.iter().find(|l| **l != new).map_or("en", String::as_str);
                let other = if other == new { "de" } else { other };
                self.document.edit(path, |d| {
                    edit::split(d, path, other);
                    edit::set(d, &format!("{path}.{new}"), "");
                });
            }
            return;
        }
        for code in &used {
            let part = format!("{path}.{code}");
            controls::line(ui, |ui| {
                self.tag(ui, &code.to_uppercase(), 26.0);
                self.line(ui, &part, pick, &[], BUTTON);
                let text = lang::fill(t("Remove {0}"), &[installwerk_core::lang::Language::name(code)]);
                if controls::icon_button(ui, Icon::Cross, &text, true).clicked() {
                    let last = used.iter().find(|c| *c != code).filter(|_| used.len() == 2);
                    self.document.edit(path, |d| match last {
                        Some(last) => edit::join(d, path, last),
                        None => edit::remove(d, &part),
                    });
                }
            });
        }
        let missing: Vec<Entry> = known.into_iter().filter(|e| !used.contains(&e.value)).collect();
        if !missing.is_empty() {
            let button = widgets::link(ui, t("Add a language"));
            if let Some(new) = controls::list(&button, &missing, "", 200.0) {
                self.document.edit(path, |d| edit::set(d, &format!("{path}.{new}"), ""));
            }
        }
    }

    /// Whether the project is built for a system. Without a choice, it is the one in use.
    pub fn builds_for(&self, os: Os) -> bool {
        let targets = edit::texts(&self.document.toml, "build.targets");
        if targets.is_empty() { os == Os::current() } else { targets.iter().any(|t| t.starts_with(os.key())) }
    }

    /// The systems to choose from. Most projects have nothing to do with FreeBSD, so it only appears if somebody
    /// builds for it, or if it is `used` already.
    fn systems_here(&self, used: bool) -> Vec<(&'static str, &'static str)> {
        let used = used || self.builds_for(Os::Freebsd);
        let all = Os::ALL.into_iter().filter(|os| *os != Os::Freebsd || used);
        all.map(|os| (os.key(), os.label())).collect()
    }

    fn tag(&self, ui: &mut Ui, text: &str, width: f32) {
        let p = palette(ui.ctx());
        let (rect, _) = ui.allocate_exact_size(vec2(width, 36.0), egui::Sense::hover());
        let place = rect.left_center();
        ui.painter().text(place, egui::Align2::LEFT_CENTER, text, bold(12.0), p.muted);
    }

    /// A value that can differ between systems. For programs, the ones among the files are suggested.
    pub fn per_system(&mut self, ui: &mut Ui, path: &str, programs: bool) {
        self.row(ui, path, |form, ui| form.variants_of_system(ui, path, programs));
    }

    pub fn variants_of_system(&mut self, ui: &mut Ui, path: &str, programs: bool) {
        let programs: Vec<Entry> = if programs {
            let short = |p: &String| Entry::new(p.trim_end_matches(".exe").trim_end_matches(".app"), p);
            self.report.programs.iter().map(short).collect()
        } else {
            Vec::new()
        };
        let table =
            edit::get(&self.document.toml, path).is_some_and(|n| n.value().is_none_or(|v| !v.is_str()));
        let systems = self.systems_here(self.exists(&format!("{path}.{}", Os::Freebsd.key())));
        if !table {
            self.line(ui, path, None, &programs, 0.0);
            if widgets::link(ui, t("Different for each system")).clicked() {
                let value = self.text_of(path).unwrap_or_default();
                self.document.edit(path, |d| {
                    edit::split(d, path, "windows");
                    for (system, _) in &systems[1..] {
                        edit::set(d, &format!("{path}.{system}"), value.as_str());
                    }
                });
            }
            return;
        }
        for (system, name) in &systems {
            controls::line(ui, |ui| {
                self.tag(ui, name, 62.0);
                self.line(ui, &format!("{path}.{system}"), None, &programs, 0.0);
            });
        }
        if widgets::link(ui, t("The same for all systems")).clicked() {
            let first = systems.iter().find(|(s, _)| self.text_of(&format!("{path}.{s}")).is_some());
            let first = first.map_or("windows", |(s, _)| s);
            self.document.edit(path, |d| edit::join(d, path, first));
        }
    }

    pub fn flag(&mut self, ui: &mut Ui, path: &str, usual: bool) {
        self.row(ui, path, |form, ui| {
            let mut on = edit::flag(&form.document.toml, path).unwrap_or(usual);
            let changed =
                controls::line(ui, |ui| controls::switch(ui, &mut on, catalog::label(path)).changed());
            if changed {
                form.choose(path, on, on == usual);
            }
        });
    }

    /// One of a few words; the explanation of the current one is shown below.
    pub fn choice(&mut self, ui: &mut Ui, path: &str, items: &[(&str, &str)], usual: &str) {
        self.row(ui, path, |form, ui| {
            let current = form.text_of(path).unwrap_or_else(|| usual.to_owned());
            let name = catalog::label(path);
            if let Some(new) = controls::line(ui, |ui| controls::alternatives(ui, name, items, &current)) {
                form.choose(path, new, new == usual);
            }
            let help = catalog::help_for_value(path, &current);
            if !help.is_empty() {
                controls::explanation(ui, help);
            }
        });
    }

    /// Automatic, yes or no.
    pub fn maybe(&mut self, ui: &mut Ui, path: &str) {
        self.row(ui, path, |form, ui| {
            let current = match edit::flag(&form.document.toml, path) {
                None => "auto",
                Some(true) => "yes",
                Some(false) => "no",
            };
            let items = [("auto", t("Automatic")), ("yes", t("Yes")), ("no", t("No"))];
            let name = catalog::label(path);
            if let Some(new) = controls::line(ui, |ui| controls::alternatives(ui, name, &items, current)) {
                form.choose(path, new == "yes", new == "auto");
            }
        });
    }

    /// A whole number, or nothing.
    pub fn number(&mut self, ui: &mut Ui, path: &str) {
        self.row(ui, path, |form, ui| {
            let node = edit::get(&form.document.toml, path);
            let shown = node.and_then(|n| n.value()?.as_integer()).map(|n| n.to_string()).unwrap_or_default();
            form.type_into(ui, path, shown, ui.available_width().min(140.0), |form, new| {
                let number = new.trim().parse::<i64>();
                form.choose(path, number.clone().unwrap_or_default(), number.is_err());
            });
        });
    }

    /// One of several values; an empty one removes the setting.
    pub fn select(&mut self, ui: &mut Ui, path: &str, entries: &[Entry]) {
        self.row(ui, path, |form, ui| {
            let current = form.text_of(path).unwrap_or_default();
            let width = ui.available_width().min(260.0);
            if let Some(new) = controls::select(ui, catalog::label(path), entries, &current, width) {
                form.write(path, &new);
            }
        });
    }

    /// Whether a shortcut is created or people are asked.
    pub fn offer(&mut self, ui: &mut Ui, path: &str, usual: &str) {
        self.row(ui, path, |form, ui| {
            let fixed = edit::flag(&form.document.toml, path).map(|on| on.to_string());
            let current = fixed.or_else(|| form.text_of(path)).unwrap_or_else(|| usual.to_owned());
            let entries = [
                Entry::new("true", t("Always")),
                Entry::new("suggested", t("Ask, already ticked")),
                Entry::new("optional", t("Ask, not ticked")),
                Entry::new("false", t("Never")),
            ];
            let width = ui.available_width().min(240.0);
            if let Some(new) = controls::select(ui, catalog::label(path), &entries, &current, width) {
                let value = match new.as_str() {
                    "true" => Value::from(true),
                    "false" => Value::from(false),
                    word => Value::from(word),
                };
                form.choose(path, value, new == usual);
            }
        });
    }

    /// Words in one line, separated by commas.
    pub fn words(&mut self, ui: &mut Ui, path: &str) {
        let read = |text: &str| -> Vec<String> {
            text.split(',').map(str::trim).filter(|w| !w.is_empty()).map(str::to_owned).collect()
        };
        self.list(ui, path, |words| words.join(", "), read);
    }

    /// Arguments of a program, written as in a terminal.
    pub fn arguments(&mut self, ui: &mut Ui, path: &str) {
        self.list(ui, path, join_arguments, split_arguments);
    }

    fn list(
        &mut self,
        ui: &mut Ui,
        path: &str,
        write: impl Fn(&[String]) -> String,
        read: impl Fn(&str) -> Vec<String>,
    ) {
        self.row(ui, path, |form, ui| {
            let shown = write(&edit::texts(&form.document.toml, path));
            form.type_into(ui, path, shown, ui.available_width(), |form, new| {
                let words = read(new);
                form.choose(path, words.iter().map(String::as_str).collect::<Array>(), words.is_empty());
            });
        });
    }

    /// Systems as buttons. Without a restriction, all of them are on.
    pub fn systems(&mut self, ui: &mut Ui, path: &str) {
        self.row(ui, path, |form, ui| {
            let mut chosen = edit::texts(&form.document.toml, path);
            let systems = form.systems_here(chosen.iter().any(|c| c == Os::Freebsd.key()));
            let known = |system: &String| systems.iter().any(|(s, _)| s == system);
            if chosen.is_empty() {
                chosen = systems.iter().map(|(s, _)| (*s).to_owned()).collect();
            }
            // Somebody may have written down an architecture as well.
            let special = chosen.iter().filter(|c| !known(c)).map(|c| (c.clone(), c.clone()));
            let all = systems.iter().map(|(s, name)| ((*s).to_owned(), (*name).to_owned()));
            let entries: Vec<(String, String)> = all.chain(special).collect();
            if form.compact {
                ui.add_space(3.0);
            }
            controls::flow(ui, |ui| {
                for (system, name) in &entries {
                    let on = chosen.contains(system);
                    if !controls::chip(ui, name, on).clicked() {
                        continue;
                    }
                    if on {
                        chosen.retain(|c| c != system)
                    } else {
                        chosen.push(system.clone())
                    }
                    let everywhere = systems.iter().all(|(s, _)| chosen.iter().any(|c| c == s));
                    let value = match chosen.as_slice() {
                        [one] => Value::from(one.as_str()),
                        several => Value::Array(several.iter().map(String::as_str).collect()),
                    };
                    // Nowhere at all would make no sense.
                    form.choose(path, value, everywhere || chosen.is_empty());
                }
            });
        });
    }

    /// A component or an option that decides about an entry.
    pub fn part(&mut self, ui: &mut Ui, path: &str) {
        let options = path.ends_with(".option");
        let (list, name) = if options { ("options", "label") } else { ("components", "name") };
        let mut entries = vec![Entry::new("", t("Always"))];
        for i in 0..self.count(list) {
            let id = self.text_of(&format!("{list}[{i}].id")).unwrap_or_default();
            let text = self.shown_text(&format!("{list}[{i}].{name}"));
            entries.push(Entry::new(id.clone(), if text.is_empty() { id } else { text }));
        }
        let current = self.text_of(path).unwrap_or_default();
        if entries.len() == 1 && current.is_empty() {
            return;
        }
        self.row(ui, path, |form, ui| {
            let width = ui.available_width().min(260.0);
            if let Some(new) = controls::select(ui, catalog::label(path), &entries, &current, width) {
                form.write(path, &new);
            }
        });
    }

    /// A text in the language of the Studio or in any other.
    pub fn shown_text(&self, path: &str) -> String {
        let own = self.text_of(path).or_else(|| self.text_of(&format!("{path}.{}", lang::code())));
        own.unwrap_or_else(|| {
            let codes = edit::get(&self.document.toml, path).map(|n| n.keys()).unwrap_or_default();
            codes.iter().find_map(|c| self.text_of(&format!("{path}.{c}"))).unwrap_or_default()
        })
    }

    pub fn color(&mut self, ui: &mut Ui, path: &str) {
        const SUGGESTED: [&str; 9] = [
            "#2563eb", "#0891b2", "#0d9488", "#16a34a", "#d97706", "#ea580c", "#dc2626", "#db2777", "#7c3aed",
        ];
        self.row(ui, path, |form, ui| {
            let p = palette(ui.ctx());
            let current = form.text_of(path).unwrap_or_default();
            controls::line(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (rect, _) = ui.allocate_exact_size(vec2(36.0, 36.0), egui::Sense::hover());
                let color = parse_color(&current).unwrap_or(p.accent);
                ui.painter().rect(rect, 8.0, color, Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
                form.line(ui, path, None, &[], (ui.available_width() - 130.0).max(0.0));
            });
            controls::flow(ui, |ui| {
                for name in SUGGESTED {
                    let color = parse_color(name).unwrap_or(p.accent);
                    let (rect, response) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::RadioButton, true, name == current, name)
                    });
                    ui.painter().circle_filled(rect.center(), 11.0, color);
                    if name == current || response.hovered() {
                        ui.painter().circle_stroke(rect.center(), 13.0, Stroke::new(1.5, color));
                    }
                    widgets::focus_frame(ui, &response, rect, 13);
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        form.write(path, name);
                    }
                }
            });
        });
    }

    /// One entry of a list with a heading. Returns `true` if somebody wants to remove it.
    pub fn card(
        &mut self,
        ui: &mut Ui,
        path: &str,
        icon: Icon,
        title: &str,
        note: &str,
        add: impl FnOnce(&mut Self, &mut Ui),
    ) -> bool {
        let p = palette(ui.ctx());
        let mut remove = false;
        ui.push_id(path, |ui| {
            // The whole entry is meant, not one of its settings.
            let arrives = self.state.jump.as_deref() == Some(path);
            let light = ui.painter().add(Shape::Noop);
            let before = ui.next_widget_position();
            self.frame(ui, |form, ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 32.0), egui::Sense::hover());
                    let square = Rect::from_center_size(rect.center(), vec2(18.0, 18.0));
                    icons::paint(ui.painter(), icon, square, p.accent_text);
                    let room = ui.available_width() - 42.0;
                    let note = ui.painter().layout_no_wrap(
                        note.to_owned(),
                        installwerk_ui::fonts::regular(12.5),
                        p.muted,
                    );
                    let space = (room - note.size().x - 20.0).max(40.0);
                    ui.allocate_ui_with_layout(
                        vec2(space, 32.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(space);
                            ui.add(Label::new(rich(title, bold(14.5), p.text)).truncate());
                        },
                    );
                    let (rect, _) = ui.allocate_exact_size(vec2(note.size().x, 32.0), egui::Sense::hover());
                    let origin = rect.left_center() - vec2(0.0, note.size().y / 2.0);
                    ui.painter().galley(origin, note, p.muted);
                    let name = lang::fill(t("Remove {0}"), &[title]);
                    remove = controls::icon_button(ui, Icon::Trash, &name, true).clicked();
                });
                form.problems_of_section(ui, path);
                let before = std::mem::replace(&mut form.compact, true);
                add(form, ui);
                form.compact = before;
            });
            if arrives {
                let rect =
                    Rect::from_min_max(before, egui::pos2(ui.max_rect().right(), ui.min_rect().bottom()));
                self.light_up(ui, path, rect, true, light);
            }
        });
        ui.add_space(12.0);
        remove
    }

    /// Settings of an entry that most people do not need. They are visible if one of them is in use.
    pub fn more(&mut self, ui: &mut Ui, path: &str, names: &[&str], add: impl FnOnce(&mut Self, &mut Ui)) {
        let used = names.iter().any(|n| self.exists(&format!("{path}.{n}")))
            || names.iter().any(|n| self.state.wants(&format!("{path}.{n}")));
        if used {
            self.state.expanded.insert(path.to_owned());
        }
        if self.state.expanded.contains(path) {
            add(self, ui);
            return;
        }
        ui.add_space(4.0);
        if widgets::link(ui, t("More settings")).clicked() {
            self.state.expanded.insert(path.to_owned());
        }
    }
}

/// What a setting means if it is not in the file.
fn usual_text(path: &str) -> &'static str {
    catalog::setting(path).and_then(|s| s.default.as_str()).unwrap_or_default()
}

/// A message with its remedy. `notation` adds what to write into the file. Returns the fix if somebody has
/// asked for it.
pub fn message_row(ui: &mut Ui, message: &Diagnostic, notation: bool) -> Option<Fix> {
    let p = palette(ui.ctx());
    let (icon, color) = match message.severity {
        Severity::Error => (Icon::Warning, p.danger),
        Severity::Warning => (
            Icon::Warning,
            if p.dark { parse_color("#f5b84c") } else { parse_color("#b45309") }.unwrap_or(p.danger),
        ),
        Severity::Hint => (Icon::Info, p.accent_text),
    };
    let mut chosen = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (rect, _) = ui.allocate_exact_size(vec2(16.0, 18.0), egui::Sense::hover());
        icons::paint(ui.painter(), icon, Rect::from_center_size(rect.center(), vec2(15.0, 15.0)), color);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 1.0;
            widgets::small(ui, &capital(&phrase(&message.message)), color);
            for help in message.help.iter().chain(message.notation.iter().filter(|_| notation)) {
                widgets::small(ui, &capital(&phrase(help)), p.muted);
            }
            if let Some(fix) = &message.fix
                && widgets::link(ui, &phrase(&fix.title)).clicked()
            {
                chosen = Some(fix.clone());
            }
        });
    });
    chosen
}

pub fn apply(document: &mut Document, fix: &Fix) {
    if let Ok(value) = fix.value.parse::<Value>() {
        document.edit(&fix.field, |d| edit::set(d, &fix.field, value));
    }
}

/// Messages start with a small letter in the terminal and with a capital one here.
pub fn capital(text: &str) -> String {
    if starts_with_code(text) {
        return text.to_owned();
    }
    // Turkish has an i with a dot and one without, and Dutch writes `ij` as one letter.
    match (crate::lang::code(), text.strip_prefix('i'), text.strip_prefix("ij")) {
        ("tr", Some(rest), _) => return format!("İ{rest}"),
        ("nl", _, Some(rest)) => return format!("IJ{rest}"),
        _ => {}
    }
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

/// Names and settings keep their spelling, which some languages put first: `macOS`, `name = …`, `https://…`.
fn starts_with_code(text: &str) -> bool {
    let part_of_a_name = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    let (word, rest) = text.split_at(text.find(|c| !part_of_a_name(c)).unwrap_or(text.len()));
    let word = word.trim_end_matches(['.', '-']);
    word.chars().skip(1).any(|c| c.is_ascii_uppercase() || c == '_' || c == '.')
        || rest.trim_start().starts_with('=')
        || rest.starts_with("://")
}

/// Writes arguments like in a terminal: spaces separate them, and quotation marks keep them together. Those that belong to
/// an argument get a backslash in front of them, and backslashes before quotation marks are doubled, as on Windows.
fn join_arguments(list: &[String]) -> String {
    let quote = |word: &String| {
        if !word.is_empty() && !word.contains([' ', '\t', '"']) {
            return word.clone();
        }
        let mut out = String::from("\"");
        let mut slashes = 0;
        for c in word.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => out.extend(std::iter::repeat_n('\\', slashes + 1)),
                _ => {}
            }
            if c != '\\' {
                slashes = 0;
            }
            out.push(c);
        }
        out.extend(std::iter::repeat_n('\\', slashes));
        out + "\""
    };
    list.iter().map(quote).collect::<Vec<_>>().join(" ")
}

/// The opposite of [`join_arguments`].
fn split_arguments(text: &str) -> Vec<String> {
    let mut list = Vec::new();
    let mut word: Option<String> = None;
    let (mut quoted, mut slashes) = (false, 0usize);
    for c in text.chars() {
        match c {
            '"' => {
                let word = word.get_or_insert_default();
                word.truncate(word.len() - slashes.div_ceil(2));
                if slashes % 2 == 1 { word.push('"') } else { quoted = !quoted }
            }
            c if c.is_whitespace() && !quoted => list.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
        slashes = if c == '\\' { slashes + 1 } else { 0 };
    }
    list.extend(word);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_start_with_the_capital_of_the_language() {
        for (language, text, expected) in
            [("en", "it is", "It is"), ("tr", "iyi", "İyi"), ("nl", "ijs", "IJs"), ("el", "ένα", "Ένα")]
        {
            crate::lang::set(&[language.to_owned()]);
            assert_eq!(capital(text), expected, "{language}");
        }
        crate::lang::set(&[]);
        for code in
            ["macOS is older", "name = \"x\" is missing", "https:// is needed", "environment.commands"]
        {
            assert_eq!(capital(code), code);
        }
    }

    #[test]
    fn arguments_are_written_as_in_a_terminal() {
        let list = split_arguments("--folder \"{app}/my files\" -v  \"\"");
        assert_eq!(list, ["--folder", "{app}/my files", "-v", ""]);
        let special = [
            r#"--title="Acme""#,
            r"C:\dir\",
            r"C:\my dir\",
            r#"say \"hi\""#,
            r#"\\""#,
            "O'Brien",
            r"\\server\x y",
            "",
        ];
        for list in [list, special.map(str::to_owned).to_vec()] {
            assert_eq!(split_arguments(&join_arguments(&list)), list);
        }
        assert_eq!(join_arguments(&[r"C:\dir\".into(), "a b".into()]), r#"C:\dir\ "a b""#);
    }

    #[test]
    fn parts_and_similar_names_are_told_apart() {
        assert!(belongs_to("app.name.de", "app.name") && belongs_to("files[1]", "files"));
        assert!(!belongs_to("app.names", "app.name"));
    }
}
