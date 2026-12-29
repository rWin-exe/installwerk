//! The window of the Studio: start page or editor, and the questions in between.

use crate::{
    document::Document,
    editor::{Action, Editor},
    lang::{self, LANGUAGES, fill, t},
    picker::{Picker, Wish},
    preferences::{Look, Preferences},
    start::{self, Choice},
};
use installwerk_builder::{import::import, load::FILE_NAME};
use installwerk_ui::{
    dialogs::Pick,
    egui::{
        self, Align, Align2, Context, Id, Key, Label, Layout, Modifiers, Order, ThemePreference, Ui,
        accesskit::Live, vec2,
    },
    fonts::{self, SystemFonts, bold, regular},
    languages, mirror,
    picture::Picture,
    shell::View,
    theme::{self, palette},
    widgets::{self, Field, Kind, rich},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

const MONO: &[u8] = include_bytes!("../assets/JetBrainsMono-Regular.ttf");

/// What was meant to happen when a project with changes was in the way.
#[derive(Clone, Debug, PartialEq)]
enum After {
    Close,
    Home,
    Open(PathBuf),
    New(PathBuf),
}

pub struct Studio {
    preferences: Preferences,
    pub picker: Picker,
    editor: Option<Box<Editor>>,
    question: Option<After>,
    show_preferences: bool,
    /// A short message at the bottom, with its time and whether something went wrong.
    notice: Option<(String, Instant, bool)>,
    finished: bool,
    title: String,
    focused: bool,
    logo: Option<Picture>,
    fonts: Arc<SystemFonts>,
}

impl Studio {
    /// `start` is a project file or a folder from the command line.
    pub fn new(ctx: &Context, preferences: Preferences, logo: Option<Picture>, start: Option<&Path>) -> Self {
        let fonts = fonts::install_with(ctx, Some(MONO));
        theme::apply(ctx, None);
        let mut studio = Studio {
            preferences,
            picker: Picker::default(),
            editor: None,
            question: None,
            show_preferences: false,
            notice: None,
            finished: false,
            title: String::new(),
            focused: true,
            logo,
            fonts,
        };
        studio.apply_preferences(ctx);
        if let Some(path) = start {
            if path.is_dir() && !path.join(FILE_NAME).is_file() {
                studio.new_project(ctx, path);
            } else {
                studio.open(ctx, path);
            }
        }
        studio
    }

    fn apply_preferences(&mut self, ctx: &Context) {
        match &self.preferences.language {
            Some(language) => lang::set(std::slice::from_ref(language)),
            None => lang::set(&languages::preferred()),
        }
        ctx.set_theme(match self.preferences.look {
            Look::System => ThemePreference::System,
            Look::Light => ThemePreference::Light,
            Look::Dark => ThemePreference::Dark,
        });
    }

    pub fn editor(&mut self) -> Option<&mut Editor> {
        self.editor.as_deref_mut()
    }

    fn tell(&mut self, text: String, wrong: bool) {
        self.notice = Some((text, Instant::now(), wrong));
    }

    fn open(&mut self, ctx: &Context, path: &Path) {
        let file = if path.is_dir() { path.join(FILE_NAME) } else { path.to_owned() };
        let file = std::path::absolute(&file).unwrap_or(file);
        if is_script(&file) {
            return self.take_over(ctx, &file);
        }
        match Document::open(&file) {
            Ok(document) => {
                self.editor = Some(Box::new(Editor::new(ctx, document)));
                self.preferences.remember(&file);
            }
            Err(e) => {
                self.preferences.forget(&file);
                self.tell(
                    fill(t("{0} cannot be opened: {1}"), &[&file.display().to_string(), &lang::failure(&e)]),
                    true,
                );
            }
        }
    }

    /// Turns the script of another installer into a project. Like a new one, it is only written when somebody saves it.
    fn take_over(&mut self, ctx: &Context, script: &Path) {
        let file = script.with_file_name(FILE_NAME);
        if file.is_file() {
            self.open(ctx, &file);
            return self.tell(t("This folder already has a project.").to_owned(), false);
        }
        match import(script, &BTreeMap::new()) {
            Ok(imported) => {
                let remarks = imported.remarks();
                let document = Document::new(&file, imported.text, String::new());
                let mut editor = Editor::new(ctx, document);
                // What needs attention can only be read in the text.
                if let Some(line) = remarks {
                    editor.show_line(line);
                }
                self.editor = Some(Box::new(editor));
            }
            Err(e) => {
                let text = fill(
                    t("{0} cannot be opened: {1}"),
                    &[&script.display().to_string(), &lang::failure(&e)],
                );
                self.tell(text, true);
            }
        }
    }

    fn new_project(&mut self, ctx: &Context, folder: &Path) {
        let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned());
        let found = start::project_for(&folder);
        match found.text {
            Some(text) => {
                let document = Document::new(&found.file, text, String::new());
                self.editor = Some(Box::new(Editor::new(ctx, document)));
            }
            None => {
                self.open(ctx, &found.file);
                self.tell(t("This folder already has a project.").to_owned(), false);
            }
        }
    }

    /// Does something that ends the work on the current project, but asks about changes first.
    fn leave(&mut self, ctx: &Context, after: After) {
        if self.editor.as_ref().is_some_and(|e| e.document.is_changed()) {
            self.question = Some(after);
        } else {
            self.go(ctx, after);
        }
    }

    fn go(&mut self, ctx: &Context, after: After) {
        match after {
            After::Close => self.finished = true,
            After::Home => self.editor = None,
            After::Open(path) => self.open(ctx, &path),
            After::New(path) => self.new_project(ctx, &path),
        }
    }

    fn save(&mut self) -> bool {
        let Some(editor) = &mut self.editor else { return true };
        let file = editor.document.file.clone();
        match editor.document.save() {
            Ok(()) => {
                self.preferences.remember(&file);
                self.tell(t("Saved").to_owned(), false);
                true
            }
            Err(e) => {
                self.tell(fill(t("The project cannot be saved: {0}"), &[&lang::failure(&e)]), true);
                false
            }
        }
    }

    fn keys(&mut self, ctx: &Context) {
        let command = Modifiers::COMMAND;
        let pressed = |modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        if pressed(command, Key::O) {
            self.ask_open(ctx);
        }
        if pressed(command, Key::N) {
            self.picker.ask(Wish::New, Pick::Folder, &self.usual_folder(), ctx);
        }
        let Some(editor) = &mut self.editor else { return };
        // These come before the text fields get them; there is only one history for everything.
        if pressed(command | Modifiers::SHIFT, Key::Z) || pressed(command, Key::Y) {
            editor.document.redo();
        }
        if pressed(command, Key::Z) {
            editor.document.undo();
        }
        if pressed(command, Key::F) || pressed(command, Key::K) {
            editor.open_search();
        }
        if pressed(command, Key::B) {
            editor.start_build(false, ctx);
        }
        if pressed(Modifiers::NONE, Key::F5) {
            editor.start_build(true, ctx);
        }
        if pressed(command, Key::S) {
            self.save();
        }
    }

    fn usual_folder(&self) -> PathBuf {
        let recent = self.preferences.recent.first().and_then(|p| Some(p.parent()?.parent()?.to_owned()));
        recent.or_else(home).unwrap_or_else(|| PathBuf::from("."))
    }

    fn ask_open(&mut self, ctx: &Context) {
        self.picker.ask(Wish::Open, Pick::File(&["toml", "iss", "nsi"]), &self.usual_folder(), ctx);
    }

    fn answers(&mut self, ctx: &Context) {
        for (wish, path) in self.picker.answers() {
            match (wish, &mut self.editor) {
                (Wish::New, _) => self.leave(ctx, After::New(path)),
                (Wish::Open, _) => self.leave(ctx, After::Open(path)),
                (Wish::AddFiles, Some(editor)) => editor.add_files(&[&path]),
                (Wish::Setting(setting), Some(editor)) => editor.choose_path(&setting, &path),
                (Wish::SaveKey, Some(editor)) => editor.save_key(&path),
                (Wish::LoadKey, Some(editor)) => editor.load_key(&path),
                (_, None) => {}
            }
        }
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_owned()).collect());
        let Some(first) = dropped.first() else { return };
        let is_project = is_script(first) || first.extension().is_some_and(|e| e == "toml");
        match &mut self.editor {
            _ if is_project => self.leave(ctx, After::Open(first.clone())),
            Some(editor) => editor.add_files(&dropped.iter().map(PathBuf::as_path).collect::<Vec<_>>()),
            None if first.is_dir() => self.new_project(ctx, first),
            None => self.tell(t("Please drop a folder or a project file here.").to_owned(), true),
        }
    }

    /// Somebody comes back from another program: files may have changed there.
    fn refresh(&mut self, ctx: &Context) {
        let focused = ctx.input(|i| i.focused);
        let back = focused && !std::mem::replace(&mut self.focused, focused);
        let Some(editor) = self.editor.as_mut().filter(|_| back) else { return };
        editor.check_again();
        if editor.document.changed_outside() {
            if editor.document.is_changed() {
                let text = t("The file was changed by another program. Saving replaces those changes.");
                self.tell(text.to_owned(), true);
            } else if editor.document.reload().is_ok() {
                self.tell(t("The file was changed by another program and loaded again.").to_owned(), false);
            }
        }
    }

    fn unsaved_question(&mut self, ctx: &Context) {
        let Some(after) = self.question.clone() else { return };
        let name = self.editor.as_ref().map(|e| e.name()).unwrap_or_default();
        let title = fill(t("Save the changes to {0}?"), &[&name]);
        let (save, discard, cancel) = widgets::modal(ctx, "unsaved", &title, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            widgets::title(ui, &title, 18.0);
            widgets::paragraph(ui, t("Otherwise they are lost."));
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let save = widgets::button(ui, Kind::Primary, t("Save")).clicked();
                let discard = widgets::button(ui, Kind::Secondary, t("Do not save")).clicked();
                let cancel = ui
                    .with_layout(Layout::left_to_right(Align::Center), |ui| {
                        widgets::link(ui, t("Cancel")).clicked()
                    })
                    .inner;
                (save, discard, cancel)
            })
            .inner
        });
        if cancel || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.question = None;
        } else if discard || (save && self.save()) {
            self.question = None;
            self.go(ctx, after);
        } else if save {
            self.question = None;
        }
    }

    /// Without dialogs of the system, paths are typed.
    fn typing(&mut self, ctx: &Context) {
        let Some((wish, mut text)) = self.picker.typing() else { return };
        let title = match wish {
            Wish::New => t("Folder with your finished program"),
            Wish::Open => t("Project file"),
            Wish::AddFiles | Wish::Setting(_) => t("Folder or file"),
            Wish::SaveKey => t("Folder for the copy"),
            Wish::LoadKey => t("File with the key"),
        };
        let exists = Path::new(text.trim()).exists();
        let (ok, cancel) = widgets::modal(ctx, "typing", title, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            widgets::title(ui, title, 18.0);
            let field = Field { label: title, width: 380.0, wrong: !exists, ..Default::default() };
            let field = widgets::text_field(ui, &mut text, field);
            // Whoever clicks somewhere else can go on typing.
            widgets::focus_in_dialog(ui, &field);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ok = ui
                    .add_enabled_ui(exists, |ui| widgets::button(ui, Kind::Primary, t("OK")).clicked())
                    .inner;
                (ok, widgets::button(ui, Kind::Secondary, t("Cancel")).clicked())
            })
            .inner
        });
        let enter = exists && ctx.input(|i| i.key_pressed(Key::Enter));
        if ok || enter {
            self.picker.answer(wish, PathBuf::from(text.trim()));
            self.picker.set_typing(None);
            ctx.request_repaint();
        } else if cancel || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.picker.set_typing(None);
        } else {
            self.picker.set_typing(Some((wish, text)));
        }
    }

    fn preferences(&mut self, ctx: &Context) {
        if !self.show_preferences {
            return;
        }
        let p = palette(ctx);
        let before = self.preferences.clone();
        let close = widgets::modal(ctx, "preferences", t("Preferences"), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            widgets::title(ui, t("Preferences"), 18.0);
            ui.add_space(4.0);
            ui.add(Label::new(rich(t("Language"), bold(14.0), p.text)));
            if let Some(code) = crate::controls::alternatives(ui, t("Language"), LANGUAGES, lang::code()) {
                self.preferences.language = Some(code.to_owned());
            }
            ui.add_space(6.0);
            ui.add(Label::new(rich(t("Look of the Studio"), bold(14.0), p.text)));
            let looks = [("system", t("Automatic")), ("light", t("Light")), ("dark", t("Dark"))];
            let current = match self.preferences.look {
                Look::System => "system",
                Look::Light => "light",
                Look::Dark => "dark",
            };
            match crate::controls::segmented(ui, t("Look of the Studio"), &looks, current) {
                Some("light") => self.preferences.look = Look::Light,
                Some("dark") => self.preferences.look = Look::Dark,
                Some(_) => self.preferences.look = Look::System,
                None => {}
            }
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                widgets::button(ui, Kind::Primary, t("Done")).clicked()
            })
            .inner
        });
        if self.preferences != before {
            self.apply_preferences(ctx);
            self.preferences.save();
        }
        if close || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.show_preferences = false;
        }
    }

    /// The short message at the bottom.
    fn show_notice(&mut self, ctx: &Context) {
        const DURATION: Duration = Duration::from_secs(4);
        let Some((text, start, wrong)) = &self.notice else { return };
        let age = start.elapsed();
        let duration = if *wrong { DURATION * 2 } else { DURATION };
        if age > duration {
            self.notice = None;
            return;
        }
        let p = palette(ctx);
        let color = if p.dark { p.background } else { egui::Color32::WHITE };
        let fill = if *wrong { p.danger } else { p.text.lerp_to_gamma(p.background, 0.1) };
        let area = egui::Area::new(Id::unique("notice")).order(Order::Tooltip).interactable(false);
        area.anchor(Align2::CENTER_BOTTOM, vec2(0.0, -54.0)).show(ctx, |ui| {
            ui.set_max_width((ctx.content_rect().width() - 120.0).min(620.0));
            let frame = egui::Frame::new().fill(fill).corner_radius(10.0);
            frame.inner_margin(egui::Margin::symmetric(18, 11)).show(ui, |ui| {
                let label = ui.add(Label::new(rich(text, regular(14.0), color)).selectable(false).wrap());
                // Screen readers say it at once, no matter where people are.
                let live = if *wrong { Live::Assertive } else { Live::Polite };
                ctx.accesskit_node_builder(label.id, |node| node.set_live(live));
            });
        });
        ctx.request_repaint_after(duration - age);
    }
}

impl View for Studio {
    fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        mirror::set(&ctx, installwerk_core::lang::is_right_to_left(lang::code()));
        self.fonts.set_language(lang::code());
        self.fonts.prepare(&ctx);
        let quiet = self.question.is_none() && self.picker.typing().is_none() && !self.show_preferences;
        if quiet {
            self.keys(&ctx);
        }
        self.answers(&ctx);
        self.refresh(&ctx);
        if let Some(editor) = &mut self.editor {
            match editor.show(ui, &self.picker) {
                Some(Action::Home) => self.leave(&ctx, After::Home),
                Some(Action::Save) => {
                    self.save();
                }
                Some(Action::Preferences) => self.show_preferences = true,
                None => {}
            }
            if let Some(text) = self.editor.as_mut().and_then(|e| e.trouble.take()) {
                self.tell(text, true);
            }
        } else {
            match start::show(ui, &self.preferences, self.logo.as_ref()) {
                Some(Choice::New) => self.picker.ask(Wish::New, Pick::Folder, &self.usual_folder(), &ctx),
                Some(Choice::Open) => self.ask_open(&ctx),
                Some(Choice::Example) => match start::unpack_example() {
                    Ok(file) => self.open(&ctx, &file),
                    Err(e) => self.tell(
                        fill(t("The example cannot be written: {0}"), &[&lang::failure(&e.into())]),
                        true,
                    ),
                },
                Some(Choice::Recent(path)) => self.open(&ctx, &path),
                Some(Choice::Forget(path)) => self.preferences.forget(&path),
                Some(Choice::Preferences) => self.show_preferences = true,
                None => {}
            }
        }
        self.unsaved_question(&ctx);
        self.typing(&ctx);
        self.preferences(&ctx);
        widgets::end_of_dialogs(&ctx);
        self.show_notice(&ctx);
    }

    fn close_requested(&mut self) -> bool {
        if self.editor.as_ref().is_some_and(|e| e.document.is_changed()) {
            self.question = Some(After::Close);
            return false;
        }
        true
    }

    fn finished(&self) -> bool {
        self.finished
    }

    fn title(&mut self) -> Option<String> {
        let title = match &self.editor {
            Some(editor) => {
                let mark = if editor.document.is_changed() { "• " } else { "" };
                format!("{mark}{} – Installwerk Studio", editor.name())
            }
            None => "Installwerk Studio".to_owned(),
        };
        (title != self.title).then(|| {
            self.title.clone_from(&title);
            title
        })
    }
}

fn home() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_dir())
}

/// Whether this is a script of Inno Setup or NSIS.
fn is_script(file: &Path) -> bool {
    file.extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("iss") || ending.eq_ignore_ascii_case("nsi"))
}
