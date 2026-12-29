//! Everything on one page, in the middle of the window.

use super::{Host, Outcome, Page, Wizard, hint};
use crate::{
    fonts::regular,
    theme::palette,
    widgets::{self, Kind as ButtonKind},
};
use egui::{Align, Key, Layout, ScrollArea, Sense, Ui, Vec2, vec2};
use installwerk_core::{lang::Msg, record::Stage};

impl<H: Host> Wizard<H> {
    pub(super) fn express(&mut self, ui: &mut Ui) {
        if self.page == Page::Result {
            return self.express_result(ui);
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
        let (title, text) = self.express_heading();
        widgets::announce(&widgets::title(ui, &title, 24.0));
        ui.scope(|ui| {
            ui.set_max_width(400.0);
            if !text.is_empty() {
                widgets::announce(&widgets::paragraph(ui, &text));
            }
        });
        ui.add_space(20.0);
        match self.page {
            Page::Progress => self.express_progress(ui),
            Page::Installed => {
                ui.scope(|ui| {
                    ui.set_max_width(440.0);
                    ui.with_layout(Layout::top_down(Align::LEFT), |ui| self.installed(ui));
                });
            }
            Page::Remove => self.express_removal(ui),
            _ if self.is_blocked() => {
                if self.primary(ui, self.text(Msg::Close).to_owned(), true) {
                    self.finished = true;
                }
            }
            _ => self.express_start(ui),
        }
        self.license_window(ui);
    }

    fn express_heading(&self) -> (String, String) {
        let app = &self.manifest.app;
        match self.page {
            Page::Remove => (self.fill(Msg::UninstallQuestion), self.text(Msg::UninstallText).to_owned()),
            Page::Installed => (self.fill(Msg::InstalledTitle), self.fill(Msg::InstalledText)),
            Page::Progress if self.is_removing() => (self.fill(Msg::UninstallWork), String::new()),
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
        }
    }

    /// The button that starts everything, and what is good to know before.
    fn express_start(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let p = palette(&ctx);
        self.customize = false;
        let known = self.is_update();
        let msg = match (self.is_last_question(), known) {
            (false, _) => Msg::Next,
            (true, true) => Msg::Update,
            (true, false) => Msg::Install,
        };
        if self.primary(ui, self.text(msg).to_owned(), true) {
            return self.go_on(&ctx);
        }
        let folder = !known && (self.manifest.install.ask_folder || self.manifest.install.scopes.len() > 1);
        if folder || self.has_details() {
            ui.add_space(6.0);
            if widgets::link(ui, self.text(Msg::Customize)).clicked() {
                self.customize = true;
                return self.go_on(&ctx);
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

    fn express_progress(&mut self, ui: &mut Ui) {
        ui.scope(|ui| {
            ui.set_max_width(380.0);
            ui.with_layout(Layout::top_down(Align::LEFT), |ui| self.progress(ui));
        });
        if !self.is_removing() && self.host.work().stage != Stage::Undo {
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                if widgets::button(ui, ButtonKind::Secondary, self.text(Msg::Cancel)).clicked() {
                    self.asking = true;
                }
            });
        }
    }

    fn express_removal(&mut self, ui: &mut Ui) {
        if self.host.has_settings() {
            let label = self.text(Msg::UninstallData).to_owned();
            let line = ui.painter().layout_no_wrap(label.clone(), regular(14.0), palette(ui.ctx()).text);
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
                self.go_on(&ui.ctx().clone());
            } else if leave && self.removing {
                self.go_back();
            } else if leave {
                self.finished = true;
            }
        });
    }

    fn express_result(&mut self, ui: &mut Ui) {
        ui.add_space((ui.available_height() - 290.0).max(0.0) / 2.0);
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
                        self.try_again(&ui.ctx().clone());
                    }
                });
            } else if self.primary(ui, close, true) {
                self.finish();
            }
            if failed && widgets::link(ui, self.text(Msg::ShowLog)).clicked() {
                self.host.show_log();
            }
        });
    }

    fn license_window(&mut self, ui: &Ui) {
        if !self.reading {
            return;
        }
        let title = self.text(Msg::LicenseTitle);
        let close = widgets::modal(ui.ctx(), "license", title, |ui| {
            ui.set_width(460.0);
            ui.spacing_mut().item_spacing.y = 14.0;
            widgets::title(ui, title, 18.0);
            ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                let text = self.manifest.license.as_ref().map_or("", |l| l.get(&self.language.code));
                widgets::paragraph(ui, text);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                widgets::button(ui, ButtonKind::Primary, self.text(Msg::Close)).clicked()
            })
            .inner
        });
        if close || ui.input(|i| i.key_pressed(Key::Escape)) {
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
