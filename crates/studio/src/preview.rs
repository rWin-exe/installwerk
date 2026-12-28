//! The installer, live: the real wizard with an imitated computer behind it. It can be operated like the
//! finished installer, but nothing ever gets installed.

use crate::{
    controls::{self, Entry, select},
    lang::t,
    work::Report,
};
use installwerk_builder::compile::complete;
use installwerk_core::{
    Manifest, Os, Platform,
    lang::{LANGUAGES, Language},
    manifest::{Run, Scope, Style, Theme as Fixed},
    placeholder,
    record::{Choices, Stage},
};
use installwerk_ui::{
    egui::{
        self, Align2, Color32, Context, CornerRadius, Event, Rect, Sense, Stroke, StrokeKind, TextureHandle,
        TextureOptions, Theme, Ui, Vec2, pos2, vec2,
    },
    fonts::regular,
    icons::{self, Icon},
    mirror,
    offscreen::Offscreen,
    shell::View,
    theme::palette,
    widgets,
    wizard::{Browse, Host, Installed, Job, Outcome, Page, Pictures, Purpose, Wizard, Work, window_size},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

/// Imitates a computer.
struct Fake {
    user_folder: PathBuf,
    machine_folder: PathBuf,
    /// Shown as if nothing of it was there yet.
    software: Vec<String>,
    settings: bool,
    start: Option<Instant>,
    done: bool,
    cancelled: bool,
}

/// How long an imitated installation takes.
const DURATION: f32 = 4.0;

impl Fake {
    fn new(manifest: &Manifest) -> Self {
        let os = manifest.platform.map_or(Os::current(), |p| p.os);
        let folder = |template: &str, scope: Scope| {
            let user = scope == Scope::User;
            let (home, programs) = match os {
                Os::Windows if user => ("C:/Users/Anna", "C:/Users/Anna/AppData/Local/Programs"),
                Os::Windows => ("C:/Users/Anna", "C:/Program Files"),
                Os::Macos if user => ("/Users/anna", "/Users/anna/Applications"),
                Os::Macos => ("/Users/anna", "/Applications"),
                Os::Linux if user => ("/home/anna", "/home/anna/.local/opt"),
                Os::Linux => ("/home/anna", "/opt"),
                Os::Freebsd if user => ("/home/anna", "/home/anna/.local/opt"),
                Os::Freebsd => ("/home/anna", "/usr/local/lib"),
            };
            let path = placeholder::expand(template, |name| {
                Some(match name {
                    "programs" => programs.to_owned(),
                    "home" => home.to_owned(),
                    other => format!("{home}/{other}"),
                })
            });
            let path = path.unwrap_or_else(|_| programs.to_owned());
            PathBuf::from(if os == Os::Windows { path.replace('/', "\\") } else { path })
        };
        let mut undone = manifest.commands.iter().filter_map(|c| c.undo.as_ref());
        Fake {
            settings: manifest.entries.iter().any(|e| e.keep) || undone.any(Run::asks_about_settings),
            user_folder: folder(&manifest.install.user_folder, Scope::User),
            machine_folder: folder(&manifest.install.machine_folder, Scope::Machine),
            software: manifest.requirements.software.iter().map(|s| s.name.clone()).collect(),
            start: None,
            done: false,
            cancelled: false,
        }
    }
}

impl Host for Fake {
    fn default_folder(&self, scope: Scope) -> PathBuf {
        if scope == Scope::User { self.user_folder.clone() } else { self.machine_folder.clone() }
    }
    fn free_space(&self, _: &Path) -> Option<u64> {
        Some(182_400_000_000)
    }
    fn lacks(&self, _: &Language) -> Vec<(String, bool)> {
        Vec::new()
    }
    fn missing_software(&self, _: &Choices) -> Vec<String> {
        self.software.clone()
    }
    fn problem_with(&self, _: &Path, _: Scope, _: &Language) -> Option<String> {
        None
    }
    fn can_browse(&self) -> bool {
        true
    }
    fn browse(&mut self, _: Browse, _: &Path, _: &Context) {}
    fn browsed(&mut self) -> Option<PathBuf> {
        None
    }
    fn start(&mut self, _: Job, _: &Context) {
        self.start = Some(Instant::now());
        (self.done, self.cancelled) = (false, false);
    }
    fn cancel(&mut self) {
        self.cancelled = true;
    }
    fn work(&self) -> Work {
        let fraction = self.start.map_or(0.62, |s| s.elapsed().as_secs_f32() / DURATION);
        let result = if self.cancelled {
            Some(Outcome::Cancelled)
        } else {
            (self.done || fraction >= 1.0).then_some(Outcome::Done { restart: false })
        };
        let stage = if fraction < 0.9 { Stage::Files } else { Stage::System };
        Work { stage, fraction: fraction.min(1.0), result, ..Default::default() }
    }
    fn has_settings(&self) -> bool {
        self.settings
    }
    fn open_programs(&mut self) -> Vec<String> {
        Vec::new()
    }
    fn close_programs(&mut self, _: &Context, _: bool) {}
    fn is_closing(&self) -> bool {
        false
    }
    fn launch(&mut self) {}
    fn show_log(&mut self) {}
    fn open_website(&mut self, _: &str) {}
}

/// Situations that can be looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scene {
    Page(Page),
    Update,
    Installed,
    Remove,
}

/// Keys for the pages of the project itself.
const FORMS: [&str; 6] = ["form 1", "form 2", "form 3", "form 4", "form 5", "form 6"];

const PAGES: [(Page, &str); 7] = [
    (Page::Welcome, "welcome"),
    (Page::License, "license"),
    (Page::Folder, "folder"),
    (Page::Components, "components"),
    (Page::Options, "options"),
    (Page::Progress, "progress"),
    (Page::Result, "result"),
];

impl Scene {
    fn key(self) -> &'static str {
        match self {
            Scene::Update => "update",
            Scene::Installed => "installed",
            Scene::Remove => "remove",
            Scene::Page(Page::Form(i)) => FORMS.get(i).copied().unwrap_or("form"),
            Scene::Page(page) => PAGES.iter().find(|(p, _)| *p == page).map_or("welcome", |(_, k)| k),
        }
    }

    fn name(self, manifest: &Manifest) -> &str {
        match self {
            Scene::Update => t("Update"),
            Scene::Installed => t("Already installed"),
            Scene::Remove => t("Uninstalling"),
            Scene::Page(page) => match page {
                Page::Form(i) => {
                    let title = manifest.forms.get(i).map_or("", |f| f.title.get(crate::lang::code()));
                    if title.is_empty() { t("New page") } else { title }
                }
                Page::License => t("Licence"),
                Page::Folder => t("Folder"),
                Page::Components => t("Components"),
                Page::Options => t("Options"),
                Page::Progress => t("Installing"),
                Page::Result => t("Finished"),
                _ => t("First page"),
            },
        }
    }

    /// Everything that exists in this project.
    fn all(m: &Manifest) -> Vec<Scene> {
        let guided = m.design.style == Style::Guided;
        let exists = |page: Page| match page {
            Page::License => m.license.is_some() && guided,
            Page::Folder => m.install.ask_folder || m.install.scopes.len() > 1,
            Page::Components => !m.components.is_empty(),
            Page::Options => !m.options.is_empty(),
            _ => true,
        };
        let forms = (0..m.forms.len().min(FORMS.len())).map(Page::Form);
        let (questions, end) = PAGES.split_at(5);
        let pages = questions.iter().map(|(p, _)| *p).chain(forms).chain(end.iter().map(|(p, _)| *p));
        let pages = pages.filter(|p| exists(*p)).map(Scene::Page);
        pages.chain([Scene::Update, Scene::Installed, Scene::Remove]).collect()
    }
}

pub struct Preview {
    screen: Offscreen,
    wizard: Option<Wizard<Fake>>,
    manifest: Option<Arc<Manifest>>,
    texture: Option<TextureHandle>,
    scene: Scene,
    dark: bool,
    language: String,
    /// The picture no longer shows the current state.
    stale: bool,
    inside: bool,
    title: String,
}

impl Preview {
    pub fn new(dark: bool) -> Self {
        Preview {
            screen: Offscreen::new(vec2(820.0, 560.0), 1.0, Theme::Light),
            wizard: None,
            manifest: None,
            texture: None,
            scene: Scene::Page(Page::Welcome),
            dark,
            language: crate::lang::code().to_owned(),
            stale: true,
            inside: false,
            title: String::new(),
        }
    }

    /// Shows the page that a changed setting has an influence on.
    pub fn follow(&mut self, path: &str) {
        let page = match path.split(['.', '[']).next().unwrap_or_default() {
            "components" => Page::Components,
            "options" | "shortcuts" => Page::Options,
            "install" => Page::Folder,
            "pages" => {
                let index = path.split(['[', ']']).nth(1).and_then(|i| i.parse().ok());
                Page::Form(index.unwrap_or(0))
            }
            "app" if path.starts_with("app.license") => Page::License,
            "app" | "design" | "requirements" | "software" => Page::Welcome,
            _ => return,
        };
        let Some(manifest) = &self.manifest else { return };
        // Colours and languages are visible everywhere, so there is no need to leave the page.
        let everywhere = path.starts_with("design") && !path.starts_with("design.banner");
        let scene = Scene::Page(page);
        if self.scene != scene && !everywhere && Scene::all(manifest).contains(&scene) {
            self.go(scene);
        }
    }

    fn go(&mut self, scene: Scene) {
        self.scene = scene;
        self.wizard = None;
        self.stale = true;
    }

    /// Takes over a new state of the project.
    pub fn update(&mut self, report: &Report) {
        let Some(manifest) = &report.manifest else { return };
        if self.manifest.as_ref().is_some_and(|m| Arc::ptr_eq(m, manifest)) && self.wizard.is_some() {
            return;
        }
        let manifest = Arc::clone(manifest);
        self.stale = true;
        if !manifest.languages.contains(&self.language)
            && let Some(first) = manifest.languages.first()
        {
            self.language.clone_from(first);
        }
        let host = Fake::new(&manifest);
        let mut choices = Choices::suggested(&manifest, None);
        choices.language.clone_from(&self.language);
        choices.folder = host.default_folder(choices.scope);
        let pictures = Pictures { icon: report.icon.clone(), banner: report.banner.clone() };
        let ctx = self.screen.ctx.clone();
        match &mut self.wizard {
            Some(wizard) => {
                wizard.host.user_folder = host.user_folder;
                wizard.host.machine_folder = host.machine_folder;
                wizard.host.software = host.software;
                wizard.host.settings = host.settings;
                wizard.replace(&ctx, Arc::clone(&manifest), pictures, choices);
            }
            None => {
                let older = |version: String| Some(Installed { version, choices: Choices::default() });
                let purpose = match self.scene {
                    Scene::Page(_) => Purpose::Install(None),
                    Scene::Update => Purpose::Install(older(before(&manifest.app.version))),
                    Scene::Installed => Purpose::Install(older(manifest.app.version.clone())),
                    Scene::Remove => Purpose::Remove,
                };
                // A new screen, because fonts and input of the old one would pile up.
                self.screen = Offscreen::new(window_size(&manifest, &purpose), 1.0, Theme::Light);
                let ctx = self.screen.ctx.clone();
                let mut wizard = Wizard::new(&ctx, Arc::clone(&manifest), pictures, purpose, choices, host);
                match self.scene {
                    Scene::Page(Page::Result) => {
                        wizard.host.done = true;
                        wizard.show(Page::Progress);
                    }
                    Scene::Page(page) if page != Page::Welcome => wizard.show(page),
                    _ => {}
                }
                self.wizard = Some(wizard);
            }
        }
        let theme = if self.dark { Theme::Dark } else { Theme::Light };
        self.screen.ctx.options_mut(|o| o.fallback_theme = theme);
        self.manifest = Some(manifest);
    }

    /// The choices above the picture. Returns the system if somebody has chosen another one.
    fn header(&mut self, ui: &mut Ui, target: Platform) -> Option<Platform> {
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let scenes = self.manifest.as_ref().map(|m| Scene::all(m)).unwrap_or_default();
            let named = |m: &Arc<Manifest>| scenes.iter().map(|s| Entry::new(s.key(), s.name(m))).collect();
            let entries: Vec<Entry> = self.manifest.as_ref().map(named).unwrap_or_default();
            let room = ui.available_width();
            let current = match (&self.wizard, self.scene) {
                (Some(wizard), Scene::Page(_)) => Scene::Page(wizard.page()),
                (_, scene) => scene,
            };
            let width = (room - 272.0).clamp(110.0, 200.0);
            if let Some(new) = select(ui, t("Page of the preview"), "", &entries, current.key(), width)
                && let Some(scene) = scenes.iter().find(|s| s.key() == new)
            {
                self.go(*scene);
            }
            ui.add_space((room - width - 272.0).max(0.0));
            let systems = Os::ALL.map(|os| Entry::new(os.key(), os.label()));
            if let Some(new) = select(ui, t("System of the preview"), "", &systems, target.os.key(), 106.0) {
                chosen = new.parse().ok().map(complete);
            }
            let languages = self.manifest.as_ref().map(|m| m.languages.clone()).unwrap_or_default();
            let entries: Vec<Entry> = LANGUAGES
                .iter()
                .filter(|(code, _)| languages.iter().any(|l| l == code))
                .map(|(code, name)| Entry::new(*code, *name))
                .collect();
            if let Some(new) = select(ui, t("Language of the preview"), "", &entries, &self.language, 110.0) {
                self.language = new;
                if let Some(wizard) = &mut self.wizard {
                    wizard.set_language(&self.language);
                }
                self.stale = true;
            }
            let fixed = self.manifest.as_ref().is_some_and(|m| m.design.theme != Fixed::Auto);
            let icon = if self.dark { Icon::Sun } else { Icon::Moon };
            let name = if self.dark { t("Show light") } else { t("Show dark") };
            if controls::icon_button(ui, icon, name, !fixed).clicked() {
                self.dark = !self.dark;
                let theme = if self.dark { Theme::Dark } else { Theme::Light };
                self.screen.ctx.options_mut(|o| o.fallback_theme = theme);
                self.stale = true;
            }
        });
        chosen
    }

    pub fn show(&mut self, ui: &mut Ui, report: &Report, target: Platform) -> Option<Platform> {
        let chosen = self.header(ui, target);
        self.update(report);
        ui.add_space(8.0);
        let room = ui.available_rect_before_wrap();
        if self.wizard.is_none() {
            return chosen;
        }
        self.picture(ui, room);
        chosen
    }

    /// Draws the wizard, as large as possible and always sharp.
    fn picture(&mut self, ui: &mut Ui, room: Rect) {
        const BAR: f32 = 30.0;
        const HINT: f32 = 44.0;
        let p = palette(ui.ctx());
        let pixels = ui.ctx().pixels_per_point();
        let size = self.screen.size();
        let zoom = (room.width() / size.x).min((room.height() - BAR - HINT) / size.y).clamp(0.2, 1.0);
        // Exactly on whole pixels, or the picture would become blurry.
        let snap = |v: f32| (v * pixels).round() / pixels;
        let shown = vec2(snap(size.x * zoom), snap(size.y * zoom));
        let left = snap(room.left() + (room.width() - shown.x) / 2.0);
        let bar = Rect::from_min_size(pos2(left, snap(room.top())), vec2(shown.x, BAR));
        let area = Rect::from_min_size(bar.left_bottom(), shown);

        let scale = shown.x * pixels / size.x;
        if (self.screen.scale() - scale).abs() > 0.0005 {
            self.screen.resize(size, scale);
            self.stale = true;
        }
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Image, true, t("Preview of the installer"))
        });
        let events = self.events(ui, area, zoom);
        if self.stale || !events.is_empty() {
            self.draw(ui, events);
        }

        let outline = area.union(bar);
        let shadow = egui::Shadow {
            offset: [0, 6],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(if p.dark { 120 } else { 40 }),
        };
        ui.painter().add(shadow.as_shape(outline, 8.0));
        let round = CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 };
        ui.painter().rect_filled(bar, round, if p.dark { p.button } else { p.button_hover });
        ui.painter().text(
            bar.left_center() + vec2(12.0, 0.0),
            Align2::LEFT_CENTER,
            &self.title,
            regular(12.5),
            p.muted,
        );
        let cross = Rect::from_center_size(bar.right_center() - vec2(18.0, 0.0), Vec2::splat(14.0));
        icons::paint(ui.painter(), Icon::Cross, cross, p.muted);
        let mark = mirror::mark(ui);
        if let Some(texture) = &self.texture {
            let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().image(texture.id(), area, full, Color32::WHITE);
        }
        mark.keep(ui, area);
        ui.painter().rect_stroke(outline, round, Stroke::new(1.0, p.line), StrokeKind::Outside);
        let hint =
            Rect::from_min_max(area.left_bottom() + vec2(0.0, 12.0), pos2(area.right(), room.bottom()));
        widgets::area(ui, hint, egui::Layout::top_down(egui::Align::Center), |ui| {
            let text = t("This is the real installer. Click through it, nothing gets installed.");
            widgets::small(ui, text, p.muted);
        });
    }

    /// Mouse events above the picture, as the wizard would see them.
    fn events(&mut self, ui: &Ui, area: Rect, zoom: f32) -> Vec<Event> {
        let place = |pos: egui::Pos2| ((pos - area.min) / zoom).to_pos2();
        let modal = egui::Popup::is_any_open(ui.ctx()) || ui.ctx().memory(|m| m.top_modal_layer().is_some());
        let mut events: Vec<Event> = ui.input(|i| {
            let over = i.pointer.latest_pos().is_some_and(|pos| area.contains(pos)) && !modal;
            let was_inside = std::mem::replace(&mut self.inside, over);
            if !over {
                return if was_inside { vec![Event::PointerGone] } else { Vec::new() };
            }
            i.events
                .iter()
                .filter_map(|event| match event {
                    Event::PointerMoved(pos) => Some(Event::PointerMoved(place(*pos))),
                    Event::PointerButton { pos, button, pressed, modifiers } => Some(Event::PointerButton {
                        pos: place(*pos),
                        button: *button,
                        pressed: *pressed,
                        modifiers: *modifiers,
                    }),
                    Event::MouseWheel { .. } => Some(event.clone()),
                    _ => None,
                })
                .collect()
        });
        // The first event has to say where the pointer is.
        if let Some(Event::PointerButton { pos, .. }) = events.first().cloned() {
            events.insert(0, Event::PointerMoved(pos));
        }
        events
    }

    fn draw(&mut self, ui: &Ui, events: Vec<Event>) {
        let Some(wizard) = &mut self.wizard else { return };
        let output = self.screen.frame(events, &mut |ui| wizard.ui(ui));
        if let Some(title) = wizard.title() {
            self.title = title;
        }
        if self.inside {
            ui.ctx().set_cursor_icon(output.cursor_icon);
        }
        let image = self.screen.color_image();
        match &mut self.texture {
            Some(texture) => texture.set(image, TextureOptions::LINEAR),
            None => self.texture = Some(ui.ctx().load_texture("preview", image, TextureOptions::LINEAR)),
        }
        // Whoever reaches the end starts again.
        if wizard.finished() {
            self.go(Scene::Page(Page::Welcome));
            ui.ctx().request_repaint();
            return;
        }
        let working = wizard.page() == Page::Progress && wizard.host.start.is_some();
        self.stale = working || self.screen.repaint_after < Duration::from_secs(1);
        if self.stale {
            ui.ctx().request_repaint_after(Duration::from_millis(30));
        }
    }
}

/// A version that is a little older.
fn before(version: &str) -> String {
    let mut parts: Vec<String> = version.split('.').map(str::to_owned).collect();
    let last = parts.iter().rposition(|p| p.parse::<u64>().is_ok_and(|n| n > 0));
    let Some(last) = last else { return "0".into() };
    let number: u64 = parts[last].parse().unwrap_or(1);
    parts[last] = (number - 1).to_string();
    if last == 0 && parts.len() > 1 {
        parts[1] = "9".into();
    }
    parts.join(".")
}

#[cfg(test)]
mod tests {
    use super::*;
    use installwerk_core::version::compare;

    #[test]
    fn the_installed_version_is_older() {
        for version in ["1.4.0", "1.0.0", "2.0", "7", "0.1.3", "1.2.3-beta"] {
            assert!(compare(&before(version), version).is_lt(), "{} < {version}", before(version));
        }
    }
}
