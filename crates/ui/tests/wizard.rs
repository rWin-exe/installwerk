//! Draws every page without a window and compares it with the picture in `tests/images`.
//!
//! After an intended change, look at the pictures that `UPDATE_IMAGES=1 cargo test -p installwerk-ui --test
//! wizard` creates.

use installwerk_core::{
    Manifest, Text,
    lang::{self, Language, Msg},
    manifest::{Choice, Component, Data, Entry, Scope, Style, When},
    record::{Choices, Stage},
};
use installwerk_ui::{
    egui::{Context, Theme},
    offscreen::Offscreen,
    shell::View,
    wizard::{Host, Installed, Job, Outcome, Page, Pictures, Purpose, Wizard, Work, window_size},
};
use std::{
    fs::File,
    io::{BufReader, BufWriter},
    path::{Path, PathBuf},
    sync::Arc,
};

/// Imitates a computer; nothing is ever installed.
#[derive(Default)]
struct Fake {
    work: Work,
    jobs: Vec<Job>,
    launched: bool,
    open: Vec<String>,
    closed: bool,
}

impl Host for Fake {
    fn default_folder(&self, scope: Scope) -> PathBuf {
        match scope {
            Scope::User => "/home/anna/.local/opt/acme-notes".into(),
            Scope::Machine => "/opt/acme-notes".into(),
        }
    }
    fn free_space(&self, _: &Path) -> Option<u64> {
        Some(182_400_000_000)
    }
    fn problem_with(&self, folder: &Path, _: Scope, language: &Language) -> Option<String> {
        folder.starts_with("/forbidden").then(|| language.fill(Msg::ErrorAccess, &[("path", "/forbidden")]))
    }
    fn can_browse(&self) -> bool {
        true
    }
    fn browse(&mut self, _: &Path, _: &Context) {}
    fn browsed(&mut self) -> Option<PathBuf> {
        None
    }
    fn start(&mut self, job: Job, _: &Context) {
        self.jobs.push(job);
    }
    fn cancel(&mut self) {
        self.work.result = Some(Outcome::Cancelled);
    }
    fn work(&self) -> Work {
        self.work.clone()
    }
    fn open_programs(&mut self) -> Vec<String> {
        std::mem::take(&mut self.open)
    }
    fn close_programs(&mut self, _: &Context) {
        self.closed = true;
    }
    fn is_closing(&self) -> bool {
        false
    }
    fn launch(&mut self) {
        self.launched = true;
    }
    fn show_log(&mut self) {}
    fn open_website(&mut self, _: &str) {}
}

fn text(en: &str, de: &str) -> Text {
    Text::PerLanguage([("en".into(), en.into()), ("de".into(), de.into())].into())
}

fn manifest() -> Manifest {
    let mut m = Manifest::default();
    m.app.id = "acme.notes".into();
    m.app.name = "Acme Notes".into();
    m.app.version = "1.4.0".into();
    m.app.publisher = "Acme".into();
    m.app.website = "https://acme.example".into();
    m.app.main = Some("{app}/notes".into());
    m.app.description = text(
        "Notes that stay on your computer: fast, simple and without an account.",
        "Notizen, die auf deinem Computer bleiben: schnell, einfach und ohne Konto.",
    );
    m.languages = lang::LANGUAGES.iter().map(|(c, _)| c.to_string()).collect();
    m.install.scopes = vec![Scope::User, Scope::Machine];
    m.license = Some(Text::from(include_str!("../../../LICENSE")));
    let component = |id: &str, name: Text, description: Text, required| Component {
        id: id.into(),
        name,
        description,
        required,
        selected: true,
    };
    m.components = vec![
        component(
            "core",
            text("Acme Notes", "Acme Notes"),
            text("The program itself", "Das Programm selbst"),
            true,
        ),
        component(
            "docs",
            text("Manual", "Handbuch"),
            text("Read it without an internet connection", "Auch ohne Internetverbindung lesbar"),
            false,
        ),
        component(
            "templates",
            text("Templates", "Vorlagen"),
            text("Shopping list, meeting, diary", "Einkaufszettel, Besprechung, Tagebuch"),
            false,
        ),
    ];
    for (id, size) in [("core", 38_400_000), ("docs", 5_200_000), ("templates", 740_000)] {
        m.entries.push(Entry {
            path: format!("{{app}}/{id}"),
            data: Some(Data { size, ..Default::default() }),
            when: When { component: Some(id.into()), ..Default::default() },
            ..Default::default()
        });
    }
    for (id, msg, selected) in
        [("shortcut-desktop", Msg::OptionDesktop, true), ("shortcut-autostart", Msg::OptionAutostart, false)]
    {
        let label = lang::everywhere(msg, &m.languages);
        m.options.push(Choice { id: id.into(), label, selected });
    }
    m
}

fn picture(name: &str) -> Option<(u32, u32, Vec<u8>)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/notes/assets").join(name);
    let mut reader = png::Decoder::new(BufReader::new(File::open(path).unwrap())).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    pixels.truncate(info.buffer_size());
    if info.color_type == png::ColorType::Rgb {
        pixels = pixels.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    }
    Some((info.width, info.height, pixels))
}

struct Scene {
    screen: Offscreen,
    wizard: Wizard<Fake>,
}

impl Scene {
    fn new(manifest: Manifest, purpose: Purpose, theme: Theme, scale: f32, language: &str) -> Scene {
        let size = window_size(&manifest, &purpose);
        let screen = Offscreen::new(size, scale, theme);
        let mut choices = Choices::suggested(&manifest, None);
        choices.language = language.into();
        choices.folder = Fake::default().default_folder(Scope::User);
        let banner = manifest.app.copyright.contains("banner").then(|| picture("banner.png")).flatten();
        let pictures = Pictures { icon: picture("icon.png"), banner };
        let wizard =
            Wizard::new(&screen.ctx, Arc::new(manifest), pictures, purpose, choices, Fake::default());
        screen.ctx.set_theme(theme);
        Scene { screen, wizard }
    }

    fn settle(&mut self) {
        let wizard = &mut self.wizard;
        self.screen.settle(&mut |ui| wizard.ui(ui));
    }

    /// Compares with the stored picture. Tiny differences between processors do not matter.
    fn compare(&mut self, name: &str) {
        self.compare_file(&format!("tests/images/{name}.png"));
    }

    fn compare_file(&mut self, name: &str) {
        self.settle();
        let (width, height, pixels) = self.screen.image();
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
        if std::env::var_os("UPDATE_IMAGES").is_some() {
            let mut encoder = png::Encoder::new(BufWriter::new(File::create(&path).unwrap()), width, height);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_compression(png::Compression::High);
            encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
            return;
        }
        let mut reader = png::Decoder::new(BufReader::new(File::open(&path).unwrap())).read_info().unwrap();
        let mut expected = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut expected).unwrap();
        assert_eq!((info.width, info.height), (width, height), "{name}: size");
        let different = pixels.iter().zip(&expected).filter(|(a, b)| a.abs_diff(**b) > 24).count();
        assert!(different <= pixels.len() / 2000, "{name}: {different} colour values differ");
    }
}

fn fresh() -> Purpose {
    Purpose::Install(None)
}

fn installed(version: &str) -> Purpose {
    Purpose::Install(Some(Installed { version: version.into(), choices: Choices::default() }))
}

#[test]
fn guided_pages() {
    for (page, name) in [
        (Page::Welcome, "welcome"),
        (Page::License, "license"),
        (Page::Folder, "folder"),
        (Page::Components, "components"),
        (Page::Options, "options"),
    ] {
        for (theme, language) in [(Theme::Light, "en"), (Theme::Dark, "de")] {
            let mut scene = Scene::new(manifest(), fresh(), theme, 1.0, language);
            scene.wizard.show(page);
            scene.compare(&format!(
                "{name}-{}-{language}",
                if theme == Theme::Dark { "dark" } else { "light" }
            ));
        }
    }
}

#[test]
fn progress_and_results() {
    let mut scene = Scene::new(manifest(), fresh(), Theme::Light, 1.0, "en");
    scene.wizard.host.work = Work { stage: Stage::Files, fraction: 0.62, result: None };
    scene.wizard.show(Page::Progress);
    scene.compare("progress-light-en");
    scene.wizard.host.work.result = Some(Outcome::Done { restart: false });
    scene.compare("done-light-en");

    let mut scene = Scene::new(manifest(), fresh(), Theme::Dark, 1.0, "de");
    let message = "Auf /opt/acme-notes/notes kann nicht zugegriffen werden.".to_owned();
    scene.wizard.host.work.result = Some(Outcome::Failed { message, undone: true });
    scene.wizard.show(Page::Progress);
    scene.compare("failed-dark-de");
}

#[test]
fn updating_and_maintaining() {
    Scene::new(manifest(), installed("1.3.2"), Theme::Light, 1.0, "de").compare("update-light-de");
    Scene::new(manifest(), installed("1.4.0"), Theme::Light, 1.0, "en").compare("installed-light-en");
    Scene::new(manifest(), installed("2.0"), Theme::Dark, 1.0, "en").compare("newer-dark-en");
    Scene::new(manifest(), Purpose::Remove, Theme::Light, 1.0, "de").compare("remove-light-de");
}

#[test]
fn questions_in_between() {
    let mut scene = Scene::new(manifest(), installed("1.3.2"), Theme::Light, 1.0, "en");
    scene.wizard.ask_about(vec!["notes".into()]);
    scene.compare("running-light-en");
    let mut scene = Scene::new(manifest(), fresh(), Theme::Dark, 1.0, "de");
    scene.wizard.host.work = Work { stage: Stage::Files, fraction: 0.3, result: None };
    scene.wizard.show(Page::Progress);
    scene.settle();
    assert!(!scene.wizard.close_requested());
    scene.compare("cancel-dark-de");
}

#[test]
fn a_banner_covers_the_side() {
    let mut with_banner = manifest();
    with_banner.app.copyright = "banner".into();
    Scene::new(with_banner, fresh(), Theme::Light, 1.0, "en").compare("banner-light-en");
}

/// The pictures in the readme are made here too, so they always show the current state.
#[test]
fn pictures_for_the_documentation() {
    let picture = |theme, language, page, name: &str| {
        let mut scene = Scene::new(manifest(), fresh(), theme, 2.0, language);
        scene.wizard.show(page);
        scene.compare_file(&format!("../../docs/images/{name}.png"));
    };
    picture(Theme::Light, "en", Page::Folder, "wizard-light-en");
    picture(Theme::Dark, "en", Page::Components, "wizard-dark-en");
    picture(Theme::Light, "de", Page::Folder, "wizard-light-de");
    picture(Theme::Dark, "de", Page::Components, "wizard-dark-de");
}

#[test]
fn express_style() {
    let mut express = manifest();
    express.design.style = Style::Express;
    Scene::new(express.clone(), fresh(), Theme::Light, 1.0, "en").compare("express-light-en");
    let mut scene = Scene::new(express, fresh(), Theme::Dark, 2.0, "de");
    scene.compare("express-dark-de-200");
}
