//! Draws the window for updates and clicks through it. After an intended change, look at the pictures that
//! `UPDATE_IMAGES=1 cargo test -p installwerk-ui --test update` creates.

use installwerk_core::{Manifest, Text};
use installwerk_testing::{Person, compare};
use installwerk_ui::{
    egui::{Context, Theme},
    offscreen::Offscreen,
    shell::View,
    update::{Host, News, SIZE, State, Updater},
    wizard::Pictures,
};
use std::{fs::File, io::BufReader, path::Path, sync::Arc};

/// Imitates the program behind the window and notes what it was asked to do.
#[derive(Default)]
struct Fake {
    state: State,
    asked: Vec<&'static str>,
}

impl Host for Fake {
    fn state(&self) -> State {
        self.state.clone()
    }
    fn search(&mut self, _: &Context) {
        self.asked.push("search");
        self.state = State::Searching;
    }
    fn load(&mut self, _: &Context) {
        self.asked.push("load");
        self.state = State::Loading(0.0);
    }
    fn cancel(&mut self) {
        self.asked.push("cancel");
    }
    fn skip(&mut self) {
        self.asked.push("skip");
    }
}

fn icon() -> (u32, u32, Vec<u8>) {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/notes/assets/icon.png");
    let mut reader = png::Decoder::new(BufReader::new(File::open(file).unwrap())).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    (info.width, info.height, pixels)
}

fn person(theme: Theme, language: &str, state: State) -> Person<Updater<Fake>> {
    let mut manifest = Manifest::default();
    (manifest.app.name, manifest.languages) = ("Acme Notes".into(), vec!["en".into(), "de".into()]);
    let screen = Offscreen::new(SIZE, 1.0, theme);
    let pictures = Pictures { icon: Some(icon()), banner: None };
    let host = Fake { state, ..Fake::default() };
    let view = Updater::new(&screen.ctx, Arc::new(manifest), pictures, language, "1.4.0", host);
    screen.ctx.set_theme(theme);
    Person::new(screen, view)
}

fn found() -> State {
    let en = "• Notes can be pinned\n• Searching is ten times as fast\n• Lists no longer lose their order when \
              they are moved";
    let de = "• Notizen lassen sich anheften\n• Die Suche ist zehnmal so schnell\n• Listen behalten ihre \
              Reihenfolge, wenn man sie verschiebt";
    let text = Text::PerLanguage([("en".into(), en.into()), ("de".into(), de.into())].into());
    State::Found(News { version: "1.5.0".into(), text })
}

#[test]
fn every_state() {
    for (name, theme, language, state) in [
        ("update-found-light-de", Theme::Light, "de", found()),
        ("update-found-dark-en", Theme::Dark, "en", found()),
        ("update-latest-light-en", Theme::Light, "en", State::Latest),
        (
            "update-failed-dark-de",
            Theme::Dark,
            "de",
            State::Failed("Der Download hat nicht geklappt.".into()),
        ),
    ] {
        let mut person = person(theme, language, state);
        person.look();
        person.assert_everything_has_a_name();
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/images/{name}.png"));
        compare(&person.screen, &file);
    }
}

#[test]
fn people_decide_about_the_new_version() {
    let mut anna = person(Theme::Light, "en", found());
    assert!(anna.sees("Acme Notes 1.5.0 is available"));
    anna.click("Update");
    assert_eq!(anna.view.host.asked, ["load"]);
    assert!(anna.sees("Loading the update…") && !anna.view.finished());
    anna.view.host.state = State::Started;
    anna.look();
    assert!(anna.view.finished(), "the new installer has taken over");

    let mut ben = person(Theme::Light, "en", found());
    ben.click("Skip this version");
    assert!(ben.view.finished() && ben.view.host.asked == ["skip"]);

    let mut carla = person(Theme::Light, "en", State::Searching);
    assert_eq!(carla.view.host.asked, ["search"]);
    carla.view.host.state = State::Failed("The download did not work.".into());
    carla.look();
    carla.click("Try again");
    assert_eq!(carla.view.host.asked, ["search", "search"]);
    carla.view.host.state = State::Latest;
    carla.look();
    assert!(carla.sees("1.4.0 is the latest version of Acme Notes."));
    carla.click("Close");
    assert!(carla.view.finished());
}
