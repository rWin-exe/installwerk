//! The individual pages.

use super::{Browse, Host, Outcome, Page, Wizard, hint};
use crate::{
    fonts::{bold, regular},
    icons::{self, Icon},
    theme::palette,
    widgets::{self, Check, Field, Kind as ButtonKind},
};
use egui::{Align, Key, Label, Layout, Margin, ScrollArea, Sense, Stroke, Ui, Vec2, vec2};
use installwerk_core::{
    lang::Msg,
    manifest::{Kind, Question, Scope},
    record::Stage,
};
use std::path::Path;

impl<H: Host> Wizard<H> {
    pub(super) fn body(&mut self, ui: &mut Ui) {
        match self.page {
            Page::Welcome => self.welcome(ui),
            Page::Installed => self.installed(ui),
            Page::License => self.license(ui),
            Page::Folder => self.folder(ui),
            Page::Components => self.components(ui),
            Page::Options => self.options(ui),
            Page::Form(i) => self.form(ui, i),
            Page::Progress => {
                let removing = self.is_removing();
                let title = self.fill(if removing { Msg::UninstallWork } else { Msg::InstallTitle });
                widgets::heading(ui, &title, if removing { "" } else { self.text(Msg::InstallText) });
                ui.add_space(12.0);
                self.progress(ui);
            }
            Page::Result => {
                let space = (ui.available_height() - 250.0).max(0.0) / 2.0;
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.add_space(space);
                    self.result(ui);
                });
            }
            Page::Remove => {
                let title = self.fill(Msg::UninstallQuestion);
                widgets::heading(ui, &title, self.text(Msg::UninstallText));
                if self.host.has_settings() {
                    let label = self.text(Msg::UninstallData).to_owned();
                    self.row(ui, |ui, wizard| widgets::checkbox(ui, &mut wizard.delete_settings, &label));
                }
            }
        }
    }

    /// Buttons, from right to left.
    pub(super) fn footer(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        match self.page {
            Page::Progress => {
                let possible = !self.is_removing() && self.host.work().stage != Stage::Undo;
                ui.add_enabled_ui(possible, |ui| {
                    if widgets::button(ui, ButtonKind::Secondary, self.text(Msg::Cancel)).clicked() {
                        self.asking = true;
                    }
                });
            }
            Page::Result => {
                let failed = matches!(self.outcome, Some(Outcome::Failed { .. }));
                let text = self.text(if failed { Msg::Close } else { Msg::Finish });
                if self.primary(ui, text.to_owned(), true) {
                    self.finish();
                }
                if self.can_try_again()
                    && widgets::button(ui, ButtonKind::Secondary, self.text(Msg::Retry)).clicked()
                {
                    self.try_again(&ctx);
                } else if failed {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if widgets::link(ui, self.text(Msg::ShowLog)).clicked() {
                            self.host.show_log();
                        }
                    });
                }
            }
            // Nobody should delete something by accident, so Enter does nothing here.
            Page::Remove => {
                if widgets::button(ui, ButtonKind::Danger, self.text(Msg::Remove)).clicked() {
                    self.go_on(&ctx);
                } else if widgets::button(ui, ButtonKind::Secondary, self.text(Msg::Back)).clicked() {
                    self.go_back();
                }
            }
            // The cards on this page are the buttons.
            Page::Installed => {
                if widgets::button(ui, ButtonKind::Secondary, self.text(Msg::Close)).clicked() {
                    self.finished = true;
                }
            }
            _ if self.is_blocked() => {
                if self.primary(ui, self.text(Msg::Close).to_owned(), true) {
                    self.finished = true;
                }
            }
            _ => {
                let last = self.is_last_question();
                let msg = match (last, self.is_update()) {
                    (true, true) => Msg::Update,
                    (true, false) => Msg::Install,
                    (false, _) => Msg::Next,
                };
                let ready = self.is_ready();
                if self.primary(ui, self.text(msg).to_owned(), ready) {
                    self.go_on(&ctx);
                    return;
                }
                if self.position() > 0 {
                    if widgets::button(ui, ButtonKind::Secondary, self.text(Msg::Back)).clicked() {
                        self.go_back();
                    }
                } else if self.banner.is_some() && !self.is_update() {
                    // The banner covers the place where the languages usually are.
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.language_menu(ui));
                } else if self.is_update() && self.has_details() {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if widgets::link(ui, self.text(Msg::Customize)).clicked() {
                            self.customize = true;
                            self.go_on(&ctx);
                        }
                    });
                }
            }
        }
    }

    /// The main button; Enter works from everywhere on the page.
    fn primary(&mut self, ui: &mut Ui, text: String, enabled: bool) -> bool {
        let response = ui.add_enabled_ui(enabled, |ui| widgets::button(ui, ButtonKind::Primary, &text)).inner;
        let other_focus = ui.memory(|m| m.focused()).is_some_and(|id| id != response.id);
        let in_text = ui.ctx().text_edit_focused();
        let free = enabled && !self.is_covered() && (!other_focus || in_text);
        response.clicked() || (free && ui.input(|i| i.key_pressed(Key::Enter)))
    }

    /// After a failure that was undone, for example because a file was in use.
    fn can_try_again(&self) -> bool {
        matches!(self.outcome, Some(Outcome::Failed { undone: true, .. }))
    }

    fn has_details(&self) -> bool {
        !self.manifest.components.is_empty() || !self.manifest.options.is_empty()
    }

    fn is_ready(&self) -> bool {
        match self.page {
            Page::License => self.accepted,
            Page::Folder => self.folder_problem().is_none(),
            Page::Form(i) => self.is_answered(i),
            _ => true,
        }
    }

    fn welcome(&mut self, ui: &mut Ui) {
        if let Some(text) = self.blocked() {
            let title = self.fill(if self.is_update() { Msg::UpdateTitle } else { Msg::WelcomeTitle });
            widgets::heading(ui, &title, "");
            self.notice(ui, Icon::Warning, &text);
            return;
        }
        if self.is_update() {
            let (title, text) = (self.fill(Msg::UpdateTitle), self.fill(Msg::UpdateText));
            widgets::heading(ui, &title, &text);
            self.hints(ui);
            return;
        }
        let (title, text) = (self.fill(Msg::WelcomeTitle), self.fill(Msg::WelcomeText));
        widgets::heading(ui, &title, &text);
        let description = self.manifest.app.description.get(&self.language.code);
        if !description.trim().is_empty() {
            widgets::paragraph(ui, description);
            ui.add_space(12.0);
        }
        self.hints(ui);
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            widgets::paragraph(ui, self.text(Msg::WelcomeHint));
            let website = self.manifest.app.website.clone();
            if !website.is_empty() {
                ui.add_space(4.0);
                let short = website.split_once("://").map_or(website.as_str(), |(_, rest)| rest);
                if widgets::link(ui, short.trim_end_matches('/')).clicked() {
                    self.host.open_website(&website);
                }
            }
        });
    }

    /// What people should know before they begin: too little memory, more software.
    fn hints(&self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 10.0;
        for (text, _) in self.lacks.iter().filter(|(_, fatal)| !fatal) {
            self.notice(ui, Icon::Warning, text);
        }
        if !self.software.is_empty() {
            let list: Vec<String> = self.software.iter().map(|s| format!("•  {s}")).collect();
            let text = format!("{}\n{}", self.fill(Msg::SoftwareNeeded), list.join("\n"));
            self.notice(ui, Icon::Info, &text);
        }
    }

    /// Important information in a coloured box.
    fn notice(&self, ui: &mut Ui, icon: Icon, text: &str) {
        let p = palette(ui.ctx());
        let color = if icon == Icon::Warning { p.danger } else { p.accent_text };
        egui::Frame::new()
            .fill(p.side)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(10.0)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    icons::paint(ui.painter(), icon, rect, color);
                    ui.add_space(4.0);
                    ui.vertical(|ui| widgets::paragraph(ui, text));
                });
            });
    }

    fn installed(&mut self, ui: &mut Ui) {
        let (title, text) = (self.fill(Msg::InstalledTitle), self.fill(Msg::InstalledText));
        if !self.is_express() {
            widgets::heading(ui, &title, &text);
        }
        let ctx = ui.ctx().clone();
        ui.spacing_mut().item_spacing.y = 10.0;
        if widgets::card(ui, None, Icon::Repair, self.text(Msg::Repair), self.text(Msg::RepairText)).clicked()
        {
            self.customize = false;
            self.go_on(&ctx);
            return;
        }
        if self.has_details()
            && widgets::card(
                ui,
                None,
                Icon::Settings,
                self.text(Msg::Customize),
                self.text(Msg::CustomizeText),
            )
            .clicked()
        {
            self.customize = true;
            self.go_on(&ctx);
            return;
        }
        if widgets::card(ui, None, Icon::Trash, self.text(Msg::Remove), self.text(Msg::RemoveText)).clicked()
        {
            self.removing = true;
            self.go_on(&ctx);
        }
    }

    fn license(&mut self, ui: &mut Ui) {
        let title = self.text(Msg::LicenseTitle).to_owned();
        widgets::heading(ui, &title, self.text(Msg::LicenseText));
        let p = palette(ui.ctx());
        let height = ui.available_height() - 48.0;
        egui::Frame::new()
            .fill(p.field)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(10.0)
            .inner_margin(Margin { left: 16, right: 6, top: 12, bottom: 12 })
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).max_height(height - 26.0).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 14.0);
                    let text = self.manifest.license.as_ref().map_or("", |l| l.get(&self.language.code));
                    let text = egui::RichText::new(text).font(regular(13.0)).line_height(Some(19.0));
                    ui.add(Label::new(text).wrap().selectable(true));
                });
            });
        ui.add_space(2.0);
        let label = self.text(Msg::LicenseAccept).to_owned();
        self.row(ui, |ui, wizard| widgets::checkbox(ui, &mut wizard.accepted, &label));
    }

    /// Rows have a margin for the highlight; this moves them so that their contents line up.
    fn row<R>(&mut self, ui: &mut Ui, add: impl FnOnce(&mut Ui, &mut Self) -> R) -> R {
        let mut rect = ui.available_rect_before_wrap();
        rect.min.x -= 10.0;
        rect.max.x += 10.0;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        let result = add(&mut child, self);
        ui.advance_cursor_after_rect(child.min_rect().shrink2(vec2(10.0, 0.0)));
        result
    }

    fn folder_problem(&self) -> Option<String> {
        self.host.problem_with(Path::new(self.folder.trim()), self.choices.scope, &self.language)
    }

    fn folder(&mut self, ui: &mut Ui) {
        let title = self.fill(Msg::FolderTitle);
        widgets::heading(ui, &title, self.text(Msg::FolderText));
        let scopes = self.manifest.install.scopes.clone();
        if scopes.len() > 1 {
            ui.spacing_mut().item_spacing.y = 10.0;
            for scope in [Scope::User, Scope::Machine] {
                let (icon, title, text) = match scope {
                    Scope::User => (Icon::Person, Msg::ScopeUser, Msg::ScopeUserText),
                    Scope::Machine => (Icon::People, Msg::ScopeMachine, Msg::ScopeMachineText),
                };
                let selected = self.choices.scope == scope;
                let clicked =
                    widgets::card(ui, Some(selected), icon, self.text(title), self.text(text)).clicked();
                if clicked && !selected {
                    // Keep a folder that was chosen by hand.
                    let suggested = self.host.default_folder(self.choices.scope);
                    if Path::new(self.folder.trim()) == suggested {
                        self.folder = self.host.default_folder(scope).display().to_string();
                    }
                    self.choices.scope = scope;
                }
            }
            ui.add_space(10.0);
        }
        let p = palette(ui.ctx());
        let problem = self.folder_problem();
        if self.manifest.install.ask_folder {
            let label = self.text(Msg::FolderLabel).to_owned();
            ui.add(Label::new(widgets::rich(&label, bold(13.0), p.text)));
            let browse = self.host.can_browse();
            ui.horizontal(|ui| {
                let button = self.text(Msg::Browse).to_owned();
                let room = if browse {
                    widgets::button_width(ui, ButtonKind::Secondary, &button) + 10.0
                } else {
                    0.0
                };
                let width = ui.available_width() - room;
                let field = Field { label: &label, width, wrong: problem.is_some(), ..Default::default() };
                widgets::text_field(ui, &mut self.folder, field);
                if browse && widgets::button(ui, ButtonKind::Secondary, &button).clicked() {
                    self.browsing = None;
                    self.host.browse(Browse::Installation, Path::new(self.folder.trim()), ui.ctx());
                }
            });
        }
        match problem {
            Some(problem) => drop(widgets::small(ui, &problem, p.danger)),
            None => self.space(ui, true),
        }
    }

    /// How much space is needed. What is available only matters for choosing the folder, unless it is not enough.
    fn space(&self, ui: &mut Ui, both: bool) {
        let p = palette(ui.ctx());
        let needed = self.needed_space();
        let free = self.host.free_space(Path::new(self.folder.trim()));
        let size = |bytes| self.language.size(bytes);
        if let Some(free) = free.filter(|free| *free < needed) {
            let values = [("needed", size(needed)), ("free", size(free))];
            let values = values.each_ref().map(|(name, size)| (*name, size.as_str()));
            widgets::small(ui, &self.language.fill(Msg::ErrorSpace, &values), p.danger);
            return;
        }
        let needed = self.language.fill(Msg::SpaceNeeded, &[("size", &size(needed))]);
        let free =
            free.filter(|_| both).map(|free| self.language.fill(Msg::SpaceFree, &[("size", &size(free))]));
        widgets::small(
            ui,
            &[Some(needed), free].into_iter().flatten().collect::<Vec<_>>().join("  ·  "),
            hint(&p),
        );
    }

    fn components(&mut self, ui: &mut Ui) {
        let title = self.text(Msg::ComponentsTitle).to_owned();
        widgets::heading(ui, &title, self.text(Msg::ComponentsText));
        let p = palette(ui.ctx());
        let software = (!self.software.is_empty())
            .then(|| format!("{} {}", self.fill(Msg::SoftwareNeeded), self.software.join(", ")));
        let layout = |text: String| ui.painter().layout(text, regular(12.5), p.muted, ui.available_width());
        let more = software.clone().map_or(0.0, |text| layout(text).size().y + 6.0);
        let height = ui.available_height() - 28.0 - more;
        self.row(ui, |ui, wizard| {
            ScrollArea::vertical().max_height(height).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let manifest = wizard.manifest.clone();
                for component in &manifest.components {
                    let mut on = component.required || wizard.choices.components.contains(&component.id);
                    let mut note =
                        wizard.language.size(wizard.sizes.get(&component.id).copied().unwrap_or(0));
                    if component.required {
                        note = format!("{} · {note}", wizard.text(Msg::Required));
                    }
                    let row = Check {
                        label: component.name.get(&wizard.language.code),
                        description: component.description.get(&wizard.language.code),
                        note: &note,
                        enabled: !component.required,
                    };
                    if widgets::check(ui, &mut on, row).changed() {
                        if on {
                            wizard.choices.components.insert(component.id.clone());
                        } else {
                            wizard.choices.components.remove(&component.id);
                        }
                        wizard.choices_changed();
                    }
                }
            });
        });
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            self.space(ui, false);
            if let Some(software) = software {
                widgets::small(ui, &software, hint(&p));
            }
        });
    }

    fn options(&mut self, ui: &mut Ui) {
        let title = self.text(Msg::OptionsTitle).to_owned();
        widgets::heading(ui, &title, self.text(Msg::OptionsText));
        self.row(ui, |ui, wizard| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let manifest = wizard.manifest.clone();
                for option in &manifest.options {
                    let mut on = wizard.choices.options.contains(&option.id);
                    if widgets::checkbox(ui, &mut on, option.label.get(&wizard.language.code)).changed() {
                        if on {
                            wizard.choices.options.insert(option.id.clone());
                        } else {
                            wizard.choices.options.remove(&option.id);
                        }
                    }
                }
            });
        });
    }

    /// A page with questions of the project.
    fn form(&mut self, ui: &mut Ui, index: usize) {
        let manifest = self.manifest.clone();
        let Some(form) = manifest.forms.get(index) else { return };
        let code = self.language.code.clone();
        widgets::heading(ui, form.title.get(&code), form.text.get(&code));
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // The frame around the focus needs some space inside of the visible area.
            ui.set_max_width(ui.available_width() - 14.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            for question in &form.questions {
                ui.push_id(&question.id, |ui| self.question(ui, question, &code));
                ui.add_space(10.0);
            }
        });
    }

    fn question(&mut self, ui: &mut Ui, question: &Question, code: &str) {
        let p = palette(ui.ctx());
        let label = question.label.get(code);
        let old = self.choices.answers.get(&question.id).cloned().unwrap_or_default();
        let mut answer = old.clone();
        if question.kind == Kind::Checkbox {
            let mut on = answer == "true";
            self.row(ui, |ui, _| {
                let row = Check { label, description: question.help.get(code), note: "", enabled: true };
                widgets::check(ui, &mut on, row)
            });
            self.choices.answers.insert(question.id.clone(), on.to_string());
            return;
        }
        ui.add(Label::new(widgets::rich(label, bold(13.0), p.text)).wrap());
        let problem = question.problem(&answer).filter(|_| self.touched.contains(&question.id));
        if question.kind == Kind::Choice {
            for choice in &question.choices {
                let selected = choice.value == answer;
                if widgets::radio(ui, selected, choice.label.get(code)).clicked() {
                    answer.clone_from(&choice.value);
                }
            }
        } else {
            let path = matches!(question.kind, Kind::Folder | Kind::File) && self.host.can_browse();
            ui.horizontal(|ui| {
                let button = self.text(Msg::Browse).to_owned();
                let room =
                    if path { widgets::button_width(ui, ButtonKind::Secondary, &button) + 10.0 } else { 0.0 };
                let width = ui.available_width() - room;
                let field = Field {
                    label,
                    width: if question.kind == Kind::Number { width.min(180.0) } else { width },
                    wrong: problem.is_some(),
                    secret: question.kind == Kind::Password,
                    ..Default::default()
                };
                let response = widgets::text_field(ui, &mut answer, field);
                if response.changed() || response.lost_focus() {
                    self.touched.insert(question.id.clone());
                }
                if path && widgets::button(ui, ButtonKind::Secondary, &button).clicked() {
                    self.browsing = Some(question.id.clone());
                    let what = if question.kind == Kind::File { Browse::File } else { Browse::Folder };
                    self.host.browse(what, Path::new(answer.trim()), ui.ctx());
                }
            });
        }
        if answer != old {
            self.choices.answers.insert(question.id.clone(), answer);
        }
        match problem {
            Some((msg, value)) => {
                widgets::small(ui, &self.language.fill(msg, &[("value", &value)]), p.danger);
            }
            None if !question.help.is_empty() => {
                widgets::small(ui, question.help.get(code), hint(&p));
            }
            None => {}
        }
    }

    fn progress(&mut self, ui: &mut Ui) {
        let work = self.host.work();
        let msg = match work.stage {
            Stage::Prepare => Msg::WorkPrepare,
            Stage::Download => Msg::WorkDownload,
            Stage::Software => Msg::WorkSoftware,
            Stage::Files => Msg::WorkFiles,
            Stage::System => Msg::WorkSystem,
            Stage::Cleanup => Msg::WorkCleanup,
            Stage::Undo => Msg::WorkUndo,
        };
        let label = self.language.fill(msg, &[("name", &work.about)]);
        let label = if self.is_removing() { String::new() } else { label };
        // How much there is to load may be unknown.
        let busy = matches!(work.stage, Stage::Prepare | Stage::Software | Stage::Undo)
            || (work.stage == Stage::Download && work.fraction == 0.0);
        widgets::progress(ui, (!busy).then_some(work.fraction), &label);
        ui.add_space(4.0);
        let p = palette(ui.ctx());
        ui.horizontal(|ui| {
            ui.set_width(ui.available_width());
            widgets::small(ui, &label, hint(&p));
            if !busy {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::small(ui, &format!("{:.0} %", work.fraction * 100.0), hint(&p));
                });
            }
        });
    }

    fn result(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let removed = self.is_removing();
        let outcome = self.outcome.clone().unwrap_or(Outcome::Done { restart: false });
        let (icon, color, title, text) = match &outcome {
            Outcome::Done { .. } if removed => {
                (Icon::Check, p.success, self.fill(Msg::UninstallDone), self.fill(Msg::UninstallDoneText))
            }
            Outcome::Done { restart } => {
                let msg = match (restart, self.is_update()) {
                    (true, _) => Msg::DoneRestart,
                    (_, true) => Msg::DoneUpdate,
                    _ => Msg::DoneText,
                };
                (Icon::Check, p.success, self.fill(Msg::DoneTitle), self.fill(msg))
            }
            Outcome::Left(paths) => {
                let mut list: Vec<&str> = paths.iter().take(4).map(String::as_str).collect();
                list.extend((paths.len() > 4).then_some("…"));
                let text = format!("{}\n{}", self.text(Msg::UninstallLeft), list.join("\n"));
                (Icon::Info, p.accent, self.fill(Msg::UninstallDone), text)
            }
            Outcome::Cancelled => {
                (Icon::Info, p.muted, self.fill(Msg::CancelledTitle), self.fill(Msg::CancelledText))
            }
            Outcome::Failed { message, undone } => {
                let state = self.text(if *undone { Msg::FailedText } else { Msg::FailedPartly });
                let title = self.fill(if removed { Msg::UninstallFailed } else { Msg::FailedTitle });
                (Icon::Cross, p.danger, title, format!("{message}\n\n{state}"))
            }
        };
        let on_badge = if p.dark { p.background } else { egui::Color32::WHITE };
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
        let grown = ui.ctx().animate_bool_with_time(response.id.with("badge"), true, 0.25);
        icons::paint_badge(ui.painter(), icon, rect.center(), 34.0 * grown, color, on_badge);
        ui.add_space(16.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        widgets::title(ui, &title, 24.0);
        ui.scope(|ui| {
            ui.set_max_width(420.0);
            widgets::paragraph(ui, &text);
        });
        if matches!(outcome, Outcome::Done { restart: false }) && self.can_launch() {
            ui.add_space(14.0);
            let label = self.fill(Msg::StartNow);
            let width = ui.painter().layout_no_wrap(label.clone(), regular(14.0), p.text).size().x + 52.0;
            ui.scope(|ui| {
                ui.set_max_width(width.min(ui.available_width()));
                widgets::checkbox(ui, &mut self.start_now, &label);
            });
        }
    }

    /// Everything on one page, in the middle of the window.
    pub(super) fn express(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let p = palette(&ctx);
        if self.page == Page::Result {
            let space = (ui.available_height() - 290.0).max(0.0) / 2.0;
            ui.add_space(space);
            self.result(ui);
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                let failed = matches!(self.outcome, Some(Outcome::Failed { .. }));
                let close = self.text(if failed { Msg::Close } else { Msg::Finish }).to_owned();
                if self.can_try_again() {
                    let retry = self.text(Msg::Retry).to_owned();
                    let buttons = [(ButtonKind::Primary, close.as_str()), (ButtonKind::Secondary, &retry)];
                    centered(ui, &buttons, |ui| {
                        if self.primary(ui, close.clone(), true) {
                            self.finish();
                        } else if widgets::button(ui, ButtonKind::Secondary, &retry).clicked() {
                            self.try_again(&ctx);
                        }
                    });
                } else if self.primary(ui, close, true) {
                    self.finish();
                }
                if failed && widgets::link(ui, self.text(Msg::ShowLog)).clicked() {
                    self.host.show_log();
                }
            });
            return;
        }

        let removing = self.is_removing();
        ui.add_space(if removing { 4.0 } else { 18.0 });
        let edge = if removing { 72.0 } else { 96.0 };
        if let Some(icon) = &self.icon {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(edge), Sense::hover());
            icon.paint(ui, rect);
            ui.add_space(10.0);
        }
        ui.spacing_mut().item_spacing.y = 6.0;
        let app = self.manifest.app.clone();
        let (title, text) = match self.page {
            Page::Remove => (self.fill(Msg::UninstallQuestion), self.text(Msg::UninstallText).to_owned()),
            Page::Installed => (self.fill(Msg::InstalledTitle), self.fill(Msg::InstalledText)),
            Page::Progress if removing => (self.fill(Msg::UninstallWork), String::new()),
            Page::Progress => (self.fill(Msg::InstallTitle), self.text(Msg::InstallText).to_owned()),
            _ if self.is_blocked() => (app.name.clone(), self.blocked().unwrap_or_default()),
            _ if self.is_update() => (self.fill(Msg::UpdateTitle), self.fill(Msg::UpdateText)),
            _ => {
                let about = app.description.get(&self.language.code);
                let line = [app.version.as_str(), app.publisher.as_str()];
                let line = line.iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("  ·  ");
                // There is not enough space for everything, and hints are more important.
                let short = about.is_empty() || !self.lacks.is_empty() || !self.software.is_empty();
                (app.name.clone(), if short { line } else { format!("{line}\n{about}") })
            }
        };
        widgets::title(ui, &title, 24.0);
        ui.scope(|ui| {
            ui.set_max_width(400.0);
            if !text.is_empty() {
                widgets::paragraph(ui, &text);
            }
        });
        ui.add_space(20.0);
        match self.page {
            Page::Progress => {
                ui.scope(|ui| {
                    ui.set_max_width(380.0);
                    ui.with_layout(Layout::top_down(Align::LEFT), |ui| self.progress(ui));
                });
                if !removing && self.host.work().stage != Stage::Undo {
                    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                        if widgets::button(ui, ButtonKind::Secondary, self.text(Msg::Cancel)).clicked() {
                            self.asking = true;
                        }
                    });
                }
            }
            Page::Installed => {
                ui.scope(|ui| {
                    ui.set_max_width(440.0);
                    ui.with_layout(Layout::top_down(Align::LEFT), |ui| self.installed(ui));
                });
            }
            Page::Remove => {
                if self.host.has_settings() {
                    let label = self.text(Msg::UninstallData).to_owned();
                    let line = ui.painter().layout_no_wrap(label.clone(), regular(14.0), p.text);
                    ui.scope(|ui| {
                        ui.set_max_width(line.size().x + 52.0);
                        widgets::checkbox(ui, &mut self.delete_settings, &label);
                    });
                }
                let remove = self.text(Msg::Remove).to_owned();
                let leave = self.text(if self.removing { Msg::Back } else { Msg::Cancel }).to_owned();
                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    let buttons = [(ButtonKind::Danger, remove.as_str()), (ButtonKind::Secondary, &leave)];
                    let (remove, leave) = centered(ui, &buttons, |ui| {
                        let click = |(kind, text)| widgets::button(ui, kind, text).clicked();
                        buttons.map(click).into()
                    });
                    if remove {
                        self.go_on(&ctx);
                    } else if leave && self.removing {
                        self.go_back();
                    } else if leave {
                        self.finished = true;
                    }
                });
            }
            _ if self.is_blocked() => {
                if self.primary(ui, self.text(Msg::Close).to_owned(), true) {
                    self.finished = true;
                }
            }
            _ => {
                self.customize = false;
                let msg = match (self.is_last_question(), self.is_update()) {
                    (false, _) => Msg::Next,
                    (true, true) => Msg::Update,
                    (true, false) => Msg::Install,
                };
                if self.primary(ui, self.text(msg).to_owned(), true) {
                    self.go_on(&ctx);
                    return;
                }
                let known = self.is_update();
                let folder =
                    !known && (self.manifest.install.ask_folder || self.manifest.install.scopes.len() > 1);
                if folder || self.has_details() {
                    ui.add_space(6.0);
                    if widgets::link(ui, self.text(Msg::Customize)).clicked() {
                        self.customize = true;
                        self.go_on(&ctx);
                        return;
                    }
                }
                ui.add_space(8.0);
                ui.scope(|ui| {
                    ui.set_max_width(460.0);
                    for (text, _) in &self.lacks {
                        widgets::small(ui, text, p.danger);
                    }
                    if !self.software.is_empty() {
                        let text = format!("{} {}", self.fill(Msg::SoftwareNeeded), self.software.join(", "));
                        widgets::small(ui, &text, hint(&p));
                    }
                });
                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    self.language_menu(ui);
                    if self.manifest.license.is_some() && !known {
                        widgets::small(ui, self.text(Msg::LicenseImplied), hint(&p));
                        if widgets::link(ui, self.text(Msg::LicenseTitle)).clicked() {
                            self.reading = true;
                        }
                    }
                });
            }
        }
        self.license_window(&ctx);
    }

    /// Shows the licence of an express installation.
    fn license_window(&mut self, ctx: &egui::Context) {
        if !self.reading {
            return;
        }
        let close = widgets::modal(ctx, "license", |ui| {
            ui.set_width(460.0);
            ui.spacing_mut().item_spacing.y = 14.0;
            widgets::title(ui, self.text(Msg::LicenseTitle), 18.0);
            ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                let text = self.manifest.license.as_ref().map_or("", |l| l.get(&self.language.code));
                widgets::paragraph(ui, text);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                widgets::button(ui, ButtonKind::Primary, self.text(Msg::Close)).clicked()
            })
            .inner
        });
        if close || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.reading = false;
        }
    }
}

/// Puts buttons next to each other in the middle, the first one at the right.
fn centered<R>(ui: &mut Ui, buttons: &[(ButtonKind, &str)], add: impl FnOnce(&mut Ui) -> R) -> R {
    let gaps = ui.spacing().item_spacing.x * (buttons.len() - 1) as f32;
    let width: f32 = buttons.iter().map(|(kind, text)| widgets::button_width(ui, *kind, text)).sum();
    let row = vec2(width + gaps, widgets::BUTTON_HEIGHT + 4.0);
    ui.allocate_ui(row, |ui| ui.with_layout(Layout::right_to_left(Align::Center), add).inner).inner
}
