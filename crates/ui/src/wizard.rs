//! The setup wizard. The runtime shows it to users, the Studio shows the very same code as preview.

mod express;
mod pages;

use crate::{
    fonts::{self, SystemFonts, bold, regular},
    icons::Icon,
    mirror,
    picture::Picture,
    shell::View,
    theme::{self, palette},
    widgets::{self, Kind, StepState},
};
use egui::{Align, Color32, Context, Key, Layout, Rect, Stroke, ThemePreference, Ui, Vec2, pos2, vec2};
use installwerk_core::{
    Manifest, Platform,
    lang::{self, Language, Msg},
    manifest::{Scope, Style, Theme},
    record::{Choices, Stage},
    version,
};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};

/// The connection to the real world. The Studio replaces it with a harmless imitation.
pub trait Host {
    fn default_folder(&self, scope: Scope) -> PathBuf;
    /// Free space at this place in bytes, if it can be determined.
    fn free_space(&self, folder: &Path) -> Option<u64>;
    /// Why the program does not fit this computer, and whether that is final.
    fn lacks(&self, language: &Language) -> Vec<(String, bool)>;
    /// Names of other software that is installed along with the program.
    fn missing_software(&self, choices: &Choices) -> Vec<String>;
    /// Why this folder cannot be used.
    fn problem_with(&self, folder: &Path, scope: Scope, language: &Language) -> Option<String>;
    /// Whether [`browse`](Self::browse) works on this computer.
    fn can_browse(&self) -> bool;
    /// Lets people pick a folder or a file. The answer may come later through [`browsed`](Self::browsed).
    fn browse(&mut self, what: Browse, current: &Path, ctx: &Context);
    fn browsed(&mut self) -> Option<PathBuf>;
    /// Starts in the background. The host wakes the window whenever there is something new.
    fn start(&mut self, job: Job, ctx: &Context);
    fn cancel(&mut self);
    fn work(&self) -> Work;
    /// Whether uninstalling leaves something behind that people may want to get rid of.
    fn has_settings(&self) -> bool;
    /// Names of programs that have to be closed before anything can be changed.
    fn open_programs(&mut self) -> Vec<String>;
    /// Asks them to close, or ends them by force, and waits in the background until that has worked.
    fn close_programs(&mut self, ctx: &Context, force: bool);
    /// Whether that is still going on.
    fn is_closing(&self) -> bool;
    /// Opens the installed program.
    fn launch(&mut self);
    fn show_log(&mut self);
    fn open_website(&mut self, address: &str);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Browse {
    /// The folder for the program; the chosen one may get a folder of its own inside.
    Installation,
    Folder,
    File,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Install(Choices),
    Remove { delete_settings: bool },
}

/// State of a job.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    pub stage: Stage,
    /// Name of the software that the stage is about.
    pub about: String,
    /// From 0 to 1.
    pub fraction: f32,
    pub result: Option<Outcome>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Done {
        restart: bool,
    },
    /// Uninstalled, except for these paths.
    Left(Vec<String>),
    Cancelled,
    Failed {
        message: String,
        undone: bool,
    },
}

/// The version that is on the computer already.
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub version: String,
    pub choices: Choices,
}

/// Why the wizard was opened.
#[derive(Clone, Debug, PartialEq)]
pub enum Purpose {
    Install(Option<Installed>),
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Welcome,
    /// The same version is installed: repair, change or remove?
    Installed,
    License,
    Folder,
    Components,
    Options,
    /// Questions of the project itself, counted from zero.
    Form(usize),
    /// Really remove?
    Remove,
    Progress,
    Result,
}

pub struct Wizard<H> {
    pub host: H,
    manifest: Arc<Manifest>,
    purpose: Purpose,
    language: Language,
    system_fonts: Arc<SystemFonts>,
    choices: Choices,
    folder: String,
    page: Page,
    /// Show the pages with details although the suggestions would do.
    customize: bool,
    removing: bool,
    accepted: bool,
    start_now: bool,
    delete_settings: bool,
    asking: bool,
    /// Programs that are in the way, while asking what to do about them.
    open_programs: Vec<String>,
    closing: bool,
    /// They were asked to close and did not. The next attempt would lose unsaved work.
    refused: bool,
    reading: bool,
    finished: bool,
    /// Why the program does not fit this computer, and whether that is final.
    lacks: Vec<(String, bool)>,
    /// Other software that is installed along with the program.
    software: Vec<String>,
    /// The question that a dialog for files was opened for; otherwise it is about the installation folder.
    browsing: Option<String>,
    /// Questions that were answered at least once. Nobody wants to be blamed for an untouched field.
    touched: BTreeSet<String>,
    outcome: Option<Outcome>,
    title: Option<String>,
    icon: Option<Picture>,
    banner: Option<Picture>,
    /// Bytes per component; the empty name stands for everything that is always installed.
    sizes: BTreeMap<String, u64>,
}

/// Pictures of the project as RGBA pixels with width and height.
#[derive(Clone, Default)]
pub struct Pictures {
    pub icon: Option<(u32, u32, Vec<u8>)>,
    pub banner: Option<(u32, u32, Vec<u8>)>,
}

const SIDE: f32 = 236.0;
const FOOTER: f32 = 72.0;
const MARGIN: f32 = 36.0;

/// Size of the window for a project.
pub fn window_size(manifest: &Manifest, purpose: &Purpose) -> Vec2 {
    match (purpose, manifest.design.style) {
        (Purpose::Remove, _) => vec2(540.0, 400.0),
        (_, Style::Guided) => vec2(820.0, 560.0),
        (_, Style::Express) => vec2(620.0, 520.0),
    }
}

impl<H: Host> Wizard<H> {
    pub fn new(
        ctx: &Context,
        manifest: Arc<Manifest>,
        pictures: Pictures,
        purpose: Purpose,
        choices: Choices,
        host: H,
    ) -> Self {
        let system_fonts = fonts::install(ctx);
        let page = match &purpose {
            Purpose::Remove => Page::Remove,
            Purpose::Install(Some(i)) if i.version == manifest.app.version => Page::Installed,
            Purpose::Install(_) => Page::Welcome,
        };
        let mut wizard = Wizard {
            host,
            language: Language::new(&choices.language, &manifest.texts),
            system_fonts,
            folder: choices.folder.display().to_string(),
            choices,
            page,
            customize: false,
            removing: false,
            accepted: false,
            start_now: true,
            delete_settings: false,
            asking: false,
            open_programs: Vec::new(),
            closing: false,
            refused: false,
            reading: false,
            finished: false,
            lacks: Vec::new(),
            software: Vec::new(),
            browsing: None,
            touched: BTreeSet::new(),
            outcome: None,
            title: None,
            icon: None,
            banner: None,
            sizes: BTreeMap::new(),
            purpose,
            manifest,
        };
        wizard.prepare(ctx, pictures);
        wizard
    }

    /// Takes over a changed project without starting again; the preview in the Studio needs this.
    pub fn replace(&mut self, ctx: &Context, manifest: Arc<Manifest>, pictures: Pictures, choices: Choices) {
        self.manifest = manifest;
        self.folder = choices.folder.display().to_string();
        self.choices = choices;
        self.prepare(ctx, pictures);
        // The page may have lost its purpose, for example when the licence was removed.
        if !self.pages().contains(&self.page) {
            self.page = self.pages()[0];
        }
    }

    /// Everything that depends on the project.
    fn prepare(&mut self, ctx: &Context, pictures: Pictures) {
        let manifest = &self.manifest;
        theme::apply(ctx, theme::parse_color(&manifest.design.accent));
        ctx.set_theme(match manifest.design.theme {
            Theme::Auto => ThemePreference::System,
            Theme::Light => ThemePreference::Light,
            Theme::Dark => ThemePreference::Dark,
        });
        let picture = |name: &str, p: Option<(u32, u32, Vec<u8>)>| {
            p.and_then(|(width, height, rgba)| Picture::new(name, width, height, &rgba))
        };
        self.icon = picture("icon", pictures.icon);
        self.banner = picture("banner", pictures.banner);
        self.sizes.clear();
        for entry in &manifest.entries {
            let system = manifest.platform.unwrap_or(Platform::current());
            if entry.when.only.is_empty() || entry.when.only.iter().any(|p| p.applies_to(system)) {
                let name = entry.when.component.clone().unwrap_or_default();
                *self.sizes.entry(name).or_default() += entry.data.as_ref().map_or(0, |d| d.size);
            }
        }
        let code = self.choices.language.clone();
        self.set_language(&code);
        self.software = self.host.missing_software(&self.choices);
    }

    pub fn set_language(&mut self, code: &str) {
        self.language = Language::new(code, &self.manifest.texts);
        self.lacks = self.host.lacks(&self.language);
        self.system_fonts.set_language(code);
        self.choices.language = code.to_owned();
        let msg = if self.purpose == Purpose::Remove { Msg::UninstallTitle } else { Msg::SetupTitle };
        self.title = Some(self.fill(msg));
    }

    /// Starts right away if nothing has to be asked, because people have agreed to an update already.
    pub fn begin(&mut self, ctx: &Context) {
        if matches!(self.pages()[..], [_, Page::Progress, Page::Result]) && !self.is_blocked() {
            self.go_on(ctx);
        }
    }

    /// Jumps to a page; the preview in the Studio needs this.
    pub fn show(&mut self, page: Page) {
        self.page = page;
        self.customize = matches!(page, Page::Folder | Page::Components | Page::Options | Page::Form(_));
    }

    /// Answers a question of the project; for the preview and for tests.
    pub fn answer(&mut self, id: &str, answer: &str) {
        self.touched.insert(id.to_owned());
        self.choices.answers.insert(id.to_owned(), answer.to_owned());
    }

    /// Shows the question about open programs; for the preview and for tests.
    pub fn ask_about(&mut self, programs: Vec<String>) {
        self.open_programs = programs;
    }

    pub fn page(&self) -> Page {
        self.page
    }

    /// How it ended. `None` if the window was closed before anything was done.
    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }

    fn text(&self, msg: Msg) -> &str {
        self.language.get(msg)
    }

    /// Text with the usual placeholders filled in.
    fn fill(&self, msg: Msg) -> String {
        let old = match &self.purpose {
            Purpose::Install(Some(i)) => i.version.as_str(),
            _ => "",
        };
        let app = &self.manifest.app;
        self.language.fill(msg, &[("name", &app.name), ("version", &app.version), ("old", old)])
    }

    fn is_update(&self) -> bool {
        matches!(&self.purpose, Purpose::Install(Some(i)) if i.version != self.manifest.app.version)
    }

    /// Why nothing can be installed here: a newer version is installed, or the computer is too old.
    fn blocked(&self) -> Option<String> {
        let newer = matches!(&self.purpose, Purpose::Install(Some(i))
            if !self.manifest.install.allow_downgrade
                && version::compare(&self.manifest.app.version, &i.version) == Ordering::Less);
        if newer {
            return Some(self.fill(Msg::ErrorNewer));
        }
        let lack = self.lacks.iter().find(|(_, fatal)| *fatal && self.purpose != Purpose::Remove);
        lack.map(|(text, _)| text.clone())
    }

    fn is_blocked(&self) -> bool {
        self.blocked().is_some()
    }

    fn is_express(&self) -> bool {
        self.manifest.design.style == Style::Express || self.purpose == Purpose::Remove
    }

    /// All pages of this run in their order.
    pub fn pages(&self) -> Vec<Page> {
        let m = &self.manifest;
        let known = matches!(&self.purpose, Purpose::Install(Some(_)));
        let same = known && !self.is_update();
        let mut pages = vec![match self.purpose {
            Purpose::Remove => Page::Remove,
            _ if same => Page::Installed,
            _ => Page::Welcome,
        }];
        if self.purpose != Purpose::Remove && self.removing {
            pages.push(Page::Remove);
        } else if self.purpose != Purpose::Remove {
            // An express installation mentions the licence below the button.
            if m.license.is_some() && !known && !self.is_express() {
                pages.push(Page::License);
            }
            let details = self.customize || (!known && !self.is_express());
            if details && !known && (m.install.ask_folder || m.install.scopes.len() > 1) {
                pages.push(Page::Folder);
            }
            if details && !m.components.is_empty() {
                pages.push(Page::Components);
            }
            if details && !m.options.is_empty() {
                pages.push(Page::Options);
            }
            // Without details, only questions appear that cannot be answered with a suggestion. They stay
            // when somebody has answered them.
            let touched = |i: usize| m.forms[i].questions.iter().any(|q| self.touched.contains(&q.id));
            let needed = |i: usize| details || touched(i) || !self.is_answered(i);
            let forms = (0..m.forms.len()).filter(|i| self.is_asked(*i) && needed(*i));
            pages.extend(forms.map(Page::Form));
        }
        pages.extend([Page::Progress, Page::Result]);
        pages
    }

    /// Whether the questions of a page matter for the current choices.
    fn is_asked(&self, form: usize) -> bool {
        let system = self.manifest.platform.unwrap_or(Platform::current());
        let when = self.manifest.forms.get(form).map(|f| &f.when);
        when.is_some_and(|w| w.allows(system, &self.choices.components, &self.choices.options))
    }

    fn is_answered(&self, form: usize) -> bool {
        let answer = |id: &String| self.choices.answers.get(id).map_or("", String::as_str);
        let questions = self.manifest.forms.get(form).map(|f| f.questions.as_slice()).unwrap_or_default();
        questions.iter().all(|q| q.problem(answer(&q.id)).is_none())
    }

    fn step_name(&self, page: Page) -> &str {
        if let Page::Form(i) = page {
            return self.manifest.forms.get(i).map_or("", |f| f.title.get(&self.language.code));
        }
        self.text(match page {
            Page::Welcome | Page::Installed => Msg::StepWelcome,
            Page::Remove => Msg::Remove,
            Page::License => Msg::StepLicense,
            Page::Folder => Msg::StepFolder,
            Page::Components => Msg::StepComponents,
            Page::Options | Page::Form(_) => Msg::StepOptions,
            Page::Progress => Msg::StepInstall,
            Page::Result => Msg::StepFinish,
        })
    }

    fn position(&self) -> usize {
        self.pages().iter().position(|p| *p == self.page).unwrap_or(0)
    }

    fn go_back(&mut self) {
        let position = self.position();
        if let Some(page) = position.checked_sub(1).and_then(|i| self.pages().get(i).copied()) {
            self.page = page;
            if matches!(page, Page::Welcome | Page::Installed) {
                (self.customize, self.removing) = (false, false);
            }
            self.choices_changed();
        }
    }

    /// Other parts of the program may need other software.
    fn choices_changed(&mut self) {
        self.software = self.host.missing_software(&self.choices);
    }

    /// A failed job is undone, so nothing stands in the way of another attempt.
    fn try_again(&mut self, ctx: &Context) {
        let pages = self.pages();
        let last = pages.iter().rposition(|p| !matches!(p, Page::Progress | Page::Result)).unwrap_or(0);
        self.page = pages[last];
        self.outcome = None;
        self.go_on(ctx);
    }

    fn go_on(&mut self, ctx: &Context) {
        let next = self.pages().get(self.position() + 1).copied().unwrap_or(Page::Result);
        if next == Page::Progress {
            self.open_programs = self.host.open_programs();
            if !self.open_programs.is_empty() {
                return;
            }
            self.start(ctx);
        } else {
            self.choices_changed();
        }
        self.page = next;
    }

    fn start(&mut self, ctx: &Context) {
        self.refused = false;
        self.choices.folder = PathBuf::from(self.folder.trim());
        let job = if self.is_removing() {
            Job::Remove { delete_settings: self.delete_settings }
        } else {
            Job::Install(self.choices.clone())
        };
        self.host.start(job, ctx);
    }

    /// Whether this run removes the program, as uninstaller or because somebody has chosen that.
    fn is_removing(&self) -> bool {
        self.removing || self.purpose == Purpose::Remove
    }

    /// Whether a question or a text is in front of the page.
    fn is_covered(&self) -> bool {
        self.asking || self.reading || !self.open_programs.is_empty()
    }

    /// Whether the next click changes the computer.
    fn is_last_question(&self) -> bool {
        self.pages().get(self.position() + 1) == Some(&Page::Progress)
    }

    fn needed_space(&self) -> u64 {
        self.sizes
            .iter()
            .filter(|(c, _)| c.is_empty() || self.choices.components.contains(*c))
            .map(|(_, s)| s)
            .sum()
    }

    fn language_menu(&mut self, ui: &mut Ui) {
        if self.manifest.languages.len() < 2 {
            return;
        }
        let items: Vec<(&str, &str)> =
            self.manifest.languages.iter().map(|c| (c.as_str(), Language::name(c))).collect();
        let current = Language::name(&self.language.code).to_owned();
        let name = self.text(Msg::Language);
        let chosen = widgets::menu(ui, Icon::Globe, name, &current, &items).map(str::to_owned);
        if let Some(code) = chosen {
            self.set_language(&code);
        }
    }

    /// Program, version and an overview of all steps.
    fn side_bar(&mut self, ui: &mut Ui, rect: Rect) {
        let p = palette(ui.ctx());
        ui.painter().rect_filled(rect, 0.0, p.side);
        let decorative = matches!(self.page, Page::Welcome | Page::Installed | Page::Result);
        if let Some(banner) = self.banner.clone().filter(|_| decorative) {
            banner.cover(ui, rect);
            return;
        }
        ui.painter().vline(rect.right(), rect.y_range(), Stroke::new(1.0, p.line));
        let inner = rect.shrink2(vec2(24.0, 28.0));
        widgets::area(ui, inner, Layout::top_down(Align::LEFT), |ui| {
            if let Some(icon) = &self.icon {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(52.0), egui::Sense::hover());
                icon.paint(ui, rect);
                ui.add_space(8.0);
            }
            ui.spacing_mut().item_spacing.y = 2.0;
            let app = &self.manifest.app;
            ui.add(egui::Label::new(widgets::rich(&app.name, bold(17.0), p.text)).wrap());
            ui.add(egui::Label::new(widgets::rich(&app.version, regular(13.0), p.muted)).truncate());
            ui.add_space(26.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            // Removing is short enough for a single step.
            let is_step = |p: &Page| !(self.removing && *p == Page::Progress);
            let pages: Vec<Page> = self.pages().into_iter().filter(is_step).collect();
            let current = if is_step(&self.page) { self.page } else { Page::Remove };
            let current = pages.iter().position(|p| *p == current).unwrap_or(0);
            let all_done = matches!(self.outcome, Some(Outcome::Done { .. }));
            let failed = matches!(self.outcome, Some(Outcome::Failed { .. } | Outcome::Cancelled));
            for (i, page) in pages.iter().enumerate() {
                let state = match i.cmp(&current) {
                    // The last page tells how the step before it has ended.
                    Ordering::Less if failed && i + 1 == current => StepState::Failed,
                    Ordering::Less => StepState::Done,
                    Ordering::Equal if all_done => StepState::Done,
                    Ordering::Equal => StepState::Current,
                    Ordering::Greater => StepState::Later,
                };
                widgets::step(ui, self.step_name(*page), state, i + 1 == pages.len());
            }
        });
        if matches!(self.page, Page::Welcome | Page::Installed) {
            let bottom = Rect::from_min_max(
                pos2(rect.left() + 12.0, rect.bottom() - 46.0),
                rect.max - vec2(12.0, 14.0),
            );
            widgets::area(ui, bottom, Layout::left_to_right(Align::Center), |ui| self.language_menu(ui));
        }
    }

    fn contents(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, p.background);
        let simple = matches!(
            self.page,
            Page::Welcome | Page::Installed | Page::Remove | Page::Progress | Page::Result
        );
        if self.is_express() && simple {
            let inner = full.shrink2(vec2(48.0, 32.0));
            widgets::area(ui, inner, Layout::top_down(Align::Center), |ui| self.express(ui));
            return;
        }
        let side = if self.is_express() { 0.0 } else { SIDE };
        if side > 0.0 {
            self.side_bar(ui, Rect::from_min_size(full.min, vec2(side, full.height())));
        }
        let left = full.left() + side;
        let footer = Rect::from_min_max(pos2(left, full.bottom() - FOOTER), full.max);
        let body = Rect::from_min_max(
            pos2(left + MARGIN, full.top() + 34.0),
            pos2(full.right() - MARGIN, footer.top() - 14.0),
        );
        ui.painter().hline(footer.x_range(), footer.top(), Stroke::new(1.0, p.line));
        widgets::area(ui, body, Layout::top_down(Align::LEFT), |ui| self.body(ui));
        let buttons = footer.shrink2(vec2(MARGIN, 0.0));
        widgets::area(ui, buttons, Layout::right_to_left(Align::Center), |ui| self.footer(ui));
    }

    /// Asks before an installation is stopped.
    fn cancel_question(&mut self, ctx: &Context) {
        if !self.asking {
            return;
        }
        if self.outcome.is_some() {
            self.asking = false;
            return;
        }
        let question = self.text(Msg::CancelQuestion);
        let (yes, no) = widgets::modal(ctx, "cancel", question, |ui| {
            ui.spacing_mut().item_spacing.y = 16.0;
            ui.add(egui::Label::new(widgets::rich(question, regular(15.0), palette(ctx).text)).wrap());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let no = widgets::button(ui, Kind::Primary, self.text(Msg::No)).clicked();
                let yes = widgets::button(ui, Kind::Secondary, self.text(Msg::Yes)).clicked();
                (yes, no)
            })
            .inner
        });
        if yes {
            self.host.cancel();
        }
        if yes || no || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.asking = false;
        }
    }

    /// Asks to close programs that are in the way.
    fn running_question(&mut self, ctx: &Context) {
        if self.open_programs.is_empty() {
            return;
        }
        let p = palette(ctx);
        let closing = self.host.is_closing();
        let title = self.fill(Msg::RunningTitle);
        let (close, retry, cancel) = widgets::modal(ctx, "running", &title, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            widgets::title(ui, &title, 18.0);
            let text = if self.refused && !closing { Msg::RunningLost } else { Msg::RunningText };
            widgets::announce(&widgets::paragraph(ui, self.text(text)));
            widgets::small(ui, &self.open_programs.join(", "), p.muted);
            ui.add_space(6.0);
            if closing {
                widgets::progress(ui, None, self.text(Msg::RunningClose));
                return (false, false, false);
            }
            let texts = [Msg::Retry, Msg::RunningClose, Msg::Cancel].map(|m| self.text(m));
            let gap = ui.spacing().item_spacing.x;
            let needed = widgets::button_width(ui, Kind::Primary, texts[0])
                + widgets::button_width(ui, Kind::Secondary, texts[1])
                + widgets::link_width(ui, texts[2])
                + 3.0 * gap;
            // In some languages the words are so long that the third choice needs a row of its own.
            let one_row = needed <= ui.available_width();
            // The row takes no more height than its buttons. Otherwise the dialog would grow with every frame.
            let row = vec2(ui.available_width(), widgets::BUTTON_HEIGHT);
            let (close, retry, mut cancel) = ui
                .allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                    let retry = widgets::button(ui, Kind::Primary, texts[0]).clicked();
                    let close = widgets::button(ui, Kind::Secondary, texts[1]).clicked();
                    let mut cancel = false;
                    if one_row {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            cancel = widgets::link(ui, texts[2]).clicked();
                        });
                    }
                    (close, retry, cancel)
                })
                .inner;
            if !one_row {
                cancel = widgets::link(ui, texts[2]).clicked();
            }
            (close, retry, cancel)
        });
        if close {
            self.host.close_programs(ctx, self.refused);
            (self.closing, self.refused) = (true, true);
        } else if cancel || (!closing && ctx.input(|i| i.key_pressed(Key::Escape))) {
            self.open_programs.clear();
            self.refused = false;
        } else if retry || (self.closing && !self.host.is_closing()) {
            self.closing = false;
            self.open_programs.clear();
            self.go_on(ctx);
        }
    }

    /// Ends the wizard and does what was asked for on the last page.
    fn finish(&mut self) {
        if matches!(self.outcome, Some(Outcome::Done { restart: false }))
            && self.can_launch()
            && self.start_now
        {
            self.host.launch();
        }
        self.finished = true;
    }

    fn can_launch(&self) -> bool {
        self.manifest.app.main.is_some() && !self.is_removing()
    }
}

impl<H: Host> View for Wizard<H> {
    fn ui(&mut self, ui: &mut Ui) {
        mirror::set(ui.ctx(), lang::is_right_to_left(&self.language.code));
        self.system_fonts.prepare(ui.ctx());
        if self.page == Page::Progress
            && let Some(result) = self.host.work().result
        {
            self.outcome = Some(result);
            self.page = Page::Result;
        }
        if let Some(path) = self.host.browsed() {
            let path = path.display().to_string();
            match self.browsing.take() {
                Some(id) => {
                    self.touched.insert(id.clone());
                    self.choices.answers.insert(id, path);
                }
                None => self.folder = path,
            }
        }
        self.contents(ui);
        self.cancel_question(&ui.ctx().clone());
        self.running_question(&ui.ctx().clone());
        widgets::end_of_dialogs(ui.ctx());
    }

    fn close_requested(&mut self) -> bool {
        if self.page == Page::Progress && self.outcome.is_none() {
            // Uninstalling is short and cannot be stopped sensibly.
            self.asking = !self.is_removing();
            return false;
        }
        true
    }

    fn finished(&self) -> bool {
        self.finished
    }

    fn title(&mut self) -> Option<String> {
        self.title.take()
    }
}

/// Names of all languages, for menus outside of the wizard.
pub fn language_names() -> &'static [(&'static str, &'static str)] {
    lang::LANGUAGES
}

/// A colour with the brightness of a hint; used in several places.
fn hint(p: &theme::Palette) -> Color32 {
    p.muted
}
