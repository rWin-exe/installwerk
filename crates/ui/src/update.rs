//! The window that offers a new version of an installed program.

use crate::{
    fonts::{self, SystemFonts, regular},
    mirror,
    picture::Picture,
    shell::View,
    theme::{self, palette},
    widgets::{self, Kind},
    wizard::Pictures,
};
use egui::{
    Align, Context, Frame, Label, Layout, Margin, ScrollArea, Sense, Stroke, ThemePreference, Ui, Vec2, vec2,
};
use installwerk_core::{
    Manifest, Text,
    lang::{self, Language, Msg},
    manifest::Theme,
};
use std::sync::Arc;

pub const SIZE: Vec2 = vec2(500.0, 440.0);

/// What the window needs from the program behind it.
pub trait Host {
    fn state(&self) -> State;
    /// Looks for a new version in the background and wakes the window as soon as there is an answer.
    fn search(&mut self, ctx: &Context);
    /// Loads the new version and starts its installer.
    fn load(&mut self, ctx: &Context);
    fn cancel(&mut self);
    /// Never offer this version again.
    fn skip(&mut self);
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Searching,
    Latest,
    Found(News),
    /// From 0 to 1.
    Loading(f32),
    /// The installer of the new version has taken over.
    Started,
    Failed(String),
}

/// The new version and what has changed in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    pub version: String,
    pub text: Text,
}

pub struct Updater<H> {
    pub host: H,
    manifest: Arc<Manifest>,
    installed: String,
    news: News,
    language: Language,
    icon: Option<Picture>,
    finished: bool,
    system_fonts: Arc<SystemFonts>,
}

impl<H: Host> Updater<H> {
    /// `installed` is the version on this computer.
    pub fn new(
        ctx: &Context,
        manifest: Arc<Manifest>,
        pictures: Pictures,
        language: &str,
        installed: &str,
        mut host: H,
    ) -> Self {
        let system_fonts = fonts::install(ctx);
        system_fonts.set_language(language);
        theme::apply(ctx, theme::parse_color(&manifest.design.accent));
        ctx.set_theme(match manifest.design.theme {
            Theme::Auto => ThemePreference::System,
            Theme::Light => ThemePreference::Light,
            Theme::Dark => ThemePreference::Dark,
        });
        if host.state() == State::Searching {
            host.search(ctx);
        }
        let icon = pictures.icon.and_then(|(width, height, rgba)| Picture::new("icon", width, height, &rgba));
        Updater {
            host,
            language: Language::new(language, &manifest.texts),
            manifest,
            installed: installed.to_owned(),
            news: News::default(),
            icon,
            finished: false,
            system_fonts,
        }
    }

    fn fill(&self, msg: Msg) -> String {
        let values = [
            ("name", self.manifest.app.name.as_str()),
            ("version", self.news.version.as_str()),
            ("old", self.installed.as_str()),
        ];
        self.language.fill(msg, &values)
    }

    fn contents(&mut self, ui: &mut Ui, state: &State) {
        let p = palette(ui.ctx());
        ui.spacing_mut().item_spacing.y = 6.0;
        if !matches!(state, State::Found(news) if !news.text.is_empty()) {
            ui.add_space(64.0);
        }
        if let Some(icon) = &self.icon {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
            icon.paint(ui, rect);
            ui.add_space(10.0);
        }
        let (title, text) = match state {
            State::Searching => (self.manifest.app.name.clone(), self.fill(Msg::NewsSearch)),
            State::Latest => (self.fill(Msg::NewsLatest), self.fill(Msg::NewsLatestText)),
            State::Found(_) => (self.fill(Msg::NewsTitle), self.fill(Msg::NewsText)),
            State::Loading(_) | State::Started => (self.fill(Msg::NewsTitle), self.fill(Msg::NewsLoad)),
            State::Failed(message) => (self.fill(Msg::NewsFailed), message.clone()),
        };
        widgets::announce(&widgets::title(ui, &title, 20.0));
        widgets::announce(&ui.add(Label::new(widgets::rich(&text, regular(14.0), p.muted)).wrap()));
        ui.add_space(12.0);
        match state {
            State::Searching => drop(widgets::progress(ui, None, &text)),
            State::Loading(fraction) => {
                // How much there is to load may be unknown.
                widgets::progress(ui, (*fraction > 0.0).then_some(*fraction), &text);
            }
            State::Found(_) if !self.news.text.is_empty() => {
                let height = ui.available_height() - 14.0;
                Frame::new()
                    .fill(p.field)
                    .stroke(Stroke::new(1.0, p.line))
                    .corner_radius(10.0)
                    .inner_margin(Margin { left: 16, right: 6, top: 12, bottom: 12 })
                    .show(ui, |ui| {
                        ScrollArea::vertical().auto_shrink(false).max_height(height - 26.0).show(ui, |ui| {
                            ui.set_max_width(ui.available_width() - 14.0);
                            ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                                let text = self.news.text.get(&self.language.code);
                                let text = egui::RichText::new(text).font(regular(13.0));
                                ui.add(Label::new(text.line_height(Some(19.0))).wrap().selectable(true));
                            });
                        });
                    });
            }
            _ => {}
        }
    }

    fn buttons(&mut self, ui: &mut Ui, state: &State) {
        match state {
            State::Found(_) => {
                if widgets::button(ui, Kind::Primary, self.language.get(Msg::Update)).clicked() {
                    self.host.load(ui.ctx());
                }
                if widgets::button(ui, Kind::Secondary, self.language.get(Msg::NewsLater)).clicked() {
                    self.finished = true;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if widgets::link(ui, self.language.get(Msg::NewsSkip)).clicked() {
                        self.host.skip();
                        self.finished = true;
                    }
                });
            }
            State::Failed(_) => {
                if widgets::button(ui, Kind::Primary, self.language.get(Msg::Retry)).clicked() {
                    self.host.search(ui.ctx());
                }
                if widgets::button(ui, Kind::Secondary, self.language.get(Msg::Close)).clicked() {
                    self.finished = true;
                }
            }
            State::Latest => {
                if widgets::button(ui, Kind::Primary, self.language.get(Msg::Close)).clicked() {
                    self.finished = true;
                }
            }
            State::Searching | State::Loading(_) => {
                if widgets::button(ui, Kind::Secondary, self.language.get(Msg::Cancel)).clicked() {
                    self.host.cancel();
                    self.finished = true;
                }
            }
            State::Started => {}
        }
    }
}

impl<H: Host> View for Updater<H> {
    fn ui(&mut self, ui: &mut Ui) {
        mirror::set(ui.ctx(), lang::is_right_to_left(&self.language.code));
        self.system_fonts.prepare(ui.ctx());
        let state = self.host.state();
        if let State::Found(news) = &state {
            self.news = news.clone();
        }
        self.finished |= state == State::Started;
        let p = palette(ui.ctx());
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, p.background);
        let mut footer = full;
        footer.min.y = full.bottom() - 68.0;
        let mut body = full.shrink2(vec2(36.0, 30.0));
        body.max.y = footer.top() - 8.0;
        widgets::area(ui, body, Layout::top_down(Align::Center), |ui| self.contents(ui, &state));
        ui.painter().hline(footer.x_range(), footer.top(), Stroke::new(1.0, p.line));
        let footer = footer.shrink2(vec2(36.0, 0.0));
        widgets::area(ui, footer, Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            self.buttons(ui, &state);
        });
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.host.cancel();
            self.finished = true;
        }
    }

    fn close_requested(&mut self) -> bool {
        self.host.cancel();
        true
    }

    fn finished(&self) -> bool {
        self.finished
    }

    fn title(&mut self) -> Option<String> {
        None
    }
}
