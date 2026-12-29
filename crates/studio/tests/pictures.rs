//! Draws the Studio without a window and compares it with the pictures in `tests/images`.
//!
//! After an intended change, look at the pictures that `UPDATE_IMAGES=1 cargo test -p installwerk-studio
//! --test pictures` creates.

use installwerk_builder::{build::Built, project::Format, say};
use installwerk_studio::{
    Job, Studio,
    catalog::Area,
    preferences::{Look, Preferences},
};
use installwerk_testing::{Person, compare};
use installwerk_ui::{
    egui::{Key, Modifiers, Theme, vec2},
    offscreen::Offscreen,
    picture::Picture,
    shell::View,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// A copy of the example, so that nothing in the source folder changes.
fn example(dir: &Path) -> PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/notes");
    let to = dir.join("notes");
    let mut folders = vec![from.clone()];
    while let Some(folder) = folders.pop() {
        let target = to.join(folder.strip_prefix(&from).unwrap());
        fs::create_dir_all(&target).unwrap();
        for entry in fs::read_dir(folder).unwrap().map(|e| e.unwrap()) {
            if entry.path().is_dir() {
                folders.push(entry.path());
            } else {
                fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
            }
        }
    }
    to.join("installwerk.toml")
}

fn studio(theme: Theme, language: &str, project: Option<&Path>) -> Person<Studio> {
    sharp_studio(theme, language, project, 1.0)
}

fn sharp_studio(theme: Theme, language: &str, project: Option<&Path>, scale: f32) -> Person<Studio> {
    let screen = Offscreen::new(vec2(1320.0, 840.0), scale, theme);
    let look = if theme == Theme::Dark { Look::Dark } else { Look::Light };
    let mut preferences = Preferences::default();
    (preferences.language, preferences.look) = (Some(language.into()), look);
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).unwrap().into_rgba8();
    let logo = Picture::new("logo", icon.width(), icon.height(), icon.as_raw());
    let studio = Studio::new(&screen.ctx, preferences, logo, project);
    let mut person = Person::new(screen, studio);
    if let Some(editor) = person.view.editor() {
        // The pictures must not depend on the computer that draws them.
        editor.show_system("linux-x64".parse().unwrap());
        person.look();
    }
    if let Some(editor) = person.view.editor() {
        editor.wait();
    }
    settle(&mut person);
    person
}

fn settle(person: &mut Person<Studio>) {
    for _ in 0..20 {
        person.frame(Vec::new());
    }
}

fn check(person: &mut Person<Studio>, name: &str) {
    person.look();
    if let Some(editor) = person.view.editor() {
        editor.wait();
    }
    settle(person);
    compare(&person.screen, &Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/images/{name}.png")));
}

/// The pictures in the readme are made here too, so they always show the current state.
#[test]
fn pictures_for_the_documentation() {
    let dir = tempfile::tempdir().unwrap();
    let project = example(dir.path());
    for (theme, look) in [(Theme::Light, "light"), (Theme::Dark, "dark")] {
        for (language, names) in [
            ("en", ["Files", "Page of the preview", "Components"]),
            ("de", ["Dateien", "Seite der Vorschau", "Komponenten"]),
        ] {
            let mut person = sharp_studio(theme, language, Some(&project), 1.5);
            for name in names {
                person.click(name);
            }
            check(&mut person, &format!("../../../../docs/images/studio-{look}-{language}"));
        }
    }
}

#[test]
fn the_start_page() {
    check(&mut studio(Theme::Light, "en", None), "start-light-en");
    check(&mut studio(Theme::Dark, "de", None), "start-dark-de");
    check(&mut studio(Theme::Light, "es", None), "start-light-es");
    // The smallest possible window with the longest possible list.
    let screen = Offscreen::new(vec2(820.0, 560.0), 1.0, Theme::Light);
    let mut preferences = Preferences::default();
    (preferences.language, preferences.look) = (Some("en".into()), Look::Light);
    let names = ["Notes", "Paint", "Ledger", "Radio", "Atlas", "Recipes", "Chess", "Weather"];
    preferences.recent = names.map(|n| format!("/home/anna/projects/{n}/installwerk.toml").into()).into();
    let studio = Studio::new(&screen.ctx, preferences, None, None);
    check(&mut Person::new(screen, studio), "start-small-light-en");
}

/// The example with some typical mistakes.
fn with_mistakes(dir: &Path) -> PathBuf {
    let project = example(dir);
    let text = fs::read_to_string(&project).unwrap();
    let text = text
        .replace("main = \"notes\"", "main = \"note\"")
        .replace("id = \"example.acme-notes\"\n", "")
        .replace("\"https://acme.example\"", "\"acme.example\"")
        .replace("from = \"shared/templates\"", "from = \"shared/templats\"");
    fs::write(&project, text).unwrap();
    project
}

#[test]
fn mistakes_are_shown_where_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let project = with_mistakes(dir.path());
    let mut person = studio(Theme::Light, "de", Some(&project));
    person.click("Dateien");
    person.click("3 Fehler, 1 Hinweis");
    check(&mut person, "problems-light-de");
    person.click("Text");
    check(&mut person, "text-light-de");
    person.click("Formular");
    person.click("Programm");
    person.view.close_requested();
    check(&mut person, "app-problems-light-de");
    let mut person = studio(Theme::Dark, "en", Some(&project));
    person.click("Text");
    check(&mut person, "text-dark-en");
}

#[test]
fn forms_and_publishing() {
    let dir = tempfile::tempdir().unwrap();
    let project = example(dir.path());
    let text = fs::read_to_string(&project).unwrap();
    let text = text.replace("[build]\n", "[build]\nformats = [\"installer\", \"dmg\", \"deb\"]\n")
        + "\n[publish]\nurl = \"https://acme.example/downloads\"\nmanagers = [\"winget\", \"scoop\"]\n\
           updates = \"daily\"\nkey = \"d759793bbc13a2819a827c76adb6fba8a49aee007f49f2d0992d99b825ad2c48\"\n";
    fs::write(&project, text).unwrap();
    let mut person = studio(Theme::Light, "de", Some(&project));
    person.screen.resize(vec2(1320.0, 2000.0), 1.0);
    // A click on "Bauen" could also mean the button that starts building.
    person.view.editor().unwrap().show_area(Area::Build);
    check(&mut person, "publish-light-de");
}

#[test]
fn progress_and_results_of_building() {
    let dir = tempfile::tempdir().unwrap();
    let project = example(dir.path());
    let job = |target: &str, format, fraction, result| Job {
        target: target.parse().unwrap(),
        format,
        fraction,
        result,
    };
    let built = |target: &str, format, name: &str, size| {
        let path = Path::new("/home/anna/notes/out").join(name);
        let target = target.parse().unwrap();
        Some(Ok(Built { target, format, path, size, unpacked: 38_400_000 }))
    };
    let (setup, image) = (Format::Installer, Format::Dmg);
    let windows = built("windows-x64", setup, "Acme-Notes-Setup-1.4.0-windows-x64.exe", 12_300_000);
    let error = say!(
        "\"{}\" could not sign {}:\n{}",
        "signtool",
        "Acme-Notes-Setup-1.4.0-windows-x64.exe",
        "No certificates were found."
    );
    for (name, theme, jobs) in [
        (
            "build-running-light-en",
            Theme::Light,
            vec![
                job("windows-x64", setup, 1.0, windows),
                job("macos", image, 0.42, None),
                job("linux-x64", setup, 0.0, None),
            ],
        ),
        (
            "build-failed-dark-de",
            Theme::Dark,
            vec![
                job("windows-x64", setup, 1.0, Some(Err(vec![error]))),
                job("macos", image, 1.0, built("macos", image, "Acme-Notes-1.4.0-macos.dmg", 14_100_000)),
            ],
        ),
    ] {
        let mut person = studio(theme, &name[name.len() - 2..], Some(&project));
        let editor = person.view.editor().unwrap();
        editor.show_area(Area::Build);
        editor.build.pretend(jobs);
        check(&mut person, name);
    }
}

#[test]
fn requirements_and_own_pages() {
    let dir = tempfile::tempdir().unwrap();
    let project = example(dir.path());
    let mut text = fs::read_to_string(&project).unwrap();
    text.push_str(
        "\n[requirements]\nwindows = \"10 22H2\"\nmemory = 4\nsoftware = [\"vcredist\", \"dotnet-desktop-10\"]\n\n\
         [[pages]]\ntitle = { en = \"Your server\", de = \"Dein Server\" }\n\n\
         [[pages.fields]]\nid = \"port\"\nlabel = \"Port\"\ntype = \"number\"\ndefault = 8080\nmax = 65535\n",
    );
    fs::write(&project, text).unwrap();
    let mut person = studio(Theme::Light, "de", Some(&project));
    person.screen.resize(vec2(1320.0, 1900.0), 1.0);
    person.click("Installation");
    person.click("Seite der Vorschau");
    person.click("Dein Server");
    check(&mut person, "needs-light-de");
}

#[test]
fn questions_in_between() {
    let dir = tempfile::tempdir().unwrap();
    let project = example(dir.path());
    let mut person = studio(Theme::Light, "en", Some(&project));
    person.press_with(Modifiers::COMMAND, Key::F);
    person.type_text("start");
    check(&mut person, "search-light-en");
    person.press(Key::Escape);
    person.click("Preferences");
    check(&mut person, "preferences-light-en");
    person.click("Done");
    person.fill("Name", "Other Notes");
    assert!(!person.view.close_requested());
    check(&mut person, "unsaved-light-en");
}

#[test]
fn all_areas() {
    let dir = tempfile::tempdir().unwrap();
    let project = example(dir.path());
    for (theme, language) in [(Theme::Light, "en"), (Theme::Dark, "de")] {
        let mut person = studio(theme, language, Some(&project));
        for (area, name) in [
            (Area::App, "app"),
            (Area::Files, "files"),
            (Area::Installation, "installation"),
            (Area::Integration, "integration"),
            (Area::Appearance, "appearance"),
            (Area::Build, "build"),
        ] {
            person.view.editor().unwrap().show_area(area);
            let theme = if theme == Theme::Dark { "dark" } else { "light" };
            check(&mut person, &format!("{name}-{theme}-{language}"));
        }
    }
}
