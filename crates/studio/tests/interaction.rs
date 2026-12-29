//! Uses the Studio like a person: from a program folder to a finished project file.

use installwerk_studio::{
    Studio, Wish,
    catalog::Area,
    preferences::{Look, Preferences},
};
use installwerk_testing::Person;
use installwerk_ui::{
    egui::{
        Key, Modifiers, Theme,
        accesskit::{Live, Node, Rect, Role},
        vec2,
    },
    offscreen::Offscreen,
    shell::View,
};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

struct Desk {
    dir: TempDir,
    person: Person<Studio>,
}

impl Desk {
    /// Starts the Studio with a project or, without any text, on its start page.
    fn new(text: Option<&str>) -> Desk {
        Desk::speaking("en", text)
    }

    fn speaking(language: &str, text: Option<&str>) -> Desk {
        let dir = tempfile::tempdir().unwrap();
        for (name, contents) in [
            ("dist/notes", "#!/bin/sh\n"),
            ("dist/helper", "#!/bin/sh\n"),
            ("dist/readme.txt", "Hello"),
            ("manual/index.html", "<p>"),
        ] {
            let path = dir.path().join("notes").join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
        let file = dir.path().join("notes/installwerk.toml");
        if let Some(text) = text {
            fs::write(&file, text).unwrap();
        }
        let screen = Offscreen::new(vec2(1320.0, 2600.0), 1.0, Theme::Light);
        let mut preferences = Preferences::default();
        (preferences.language, preferences.look) = (Some(language.into()), Look::Light);
        let studio = Studio::new(&screen.ctx, preferences, None, text.map(|_| file.as_path()));
        let mut desk = Desk { dir, person: Person::new(screen, studio) };
        desk.think();
        desk
    }

    fn folder(&self) -> PathBuf {
        self.dir.path().join("notes")
    }

    /// Waits until the Studio has checked the project.
    fn think(&mut self) {
        self.person.look();
        if let Some(editor) = self.person.view.editor() {
            editor.wait();
        }
        for _ in 0..8 {
            self.person.frame(Vec::new());
        }
    }

    fn click(&mut self, text: &str) {
        self.person.click(text);
        self.think();
    }

    fn text(&mut self) -> String {
        self.person.view.editor().unwrap().document.text.clone()
    }

    fn command(&mut self, key: Key) {
        self.person.press_with(Modifiers::COMMAND, key);
        self.think();
    }
}

const PROJECT: &str = "\
[app]
id = \"acme.notes\"
name = \"Notes\"   # stays
version = \"1.0\"
publisher = \"Acme\"
main = \"notes\"

[[files]]
from = \"dist\"

[build]
targets = [\"linux-x64\"]
";

#[test]
fn from_a_program_folder_to_a_project() {
    let mut desk = Desk::new(None);
    assert!(desk.person.sees("New installer"));
    let folder = desk.folder();
    desk.person.view.picker.answer(Wish::New, folder.clone());
    desk.think();
    assert!(desk.person.sees("not saved"));
    desk.person.fill("Name", "Acme Notes");
    desk.person.fill("Publisher", "Acme");
    desk.think();
    let text = desk.text();
    assert!(text.contains("name = \"Acme Notes\"") && text.contains("publisher = \"Acme\""), "{text}");
    assert!(text.contains("from = \"dist\""), "{text}");
    assert!(!folder.join("installwerk.toml").exists(), "nothing is written without asking");
    desk.command(Key::S);
    assert_eq!(fs::read_to_string(folder.join("installwerk.toml")).unwrap(), text);
    assert!(!desk.person.sees("not saved"));
}

/// The text shows what is left to do, because only the author knows that.
#[test]
fn scripts_of_other_installers_become_projects() {
    let script = "[Setup]\nAppName=Acme Notes\nAppVersion=1.0\nPrivilegesRequired=lowest\n\
                  [Files]\nSource: dist\\*; DestDir: {app}\n\
                  [Code]\nprocedure InitializeWizard;\nbegin\nend;\n";
    let mut desk = Desk::new(None);
    let folder = desk.folder();
    fs::write(folder.join("setup.iss"), script).unwrap();
    desk.person.view.picker.answer(Wish::Open, folder.join("setup.iss"));
    desk.think();
    assert!(desk.person.sees("not saved") && desk.person.sees("Project file as text"));
    let text = desk.text();
    assert!(text.contains("name = \"Acme Notes\"") && text.contains("from = \"dist/*\""), "{text}");
    assert!(text.contains("What InitializeWizard does may be possible with [[pages]]."), "{text}");
    assert!(!folder.join("installwerk.toml").exists(), "nothing is written without asking");
    desk.command(Key::S);
    assert_eq!(fs::read_to_string(folder.join("installwerk.toml")).unwrap(), text);

    // The second time, the work of the first time is not lost.
    desk.person.view.picker.answer(Wish::Open, folder.join("setup.iss"));
    desk.think();
    assert!(desk.person.sees("This folder already has a project."));
    assert_eq!(desk.text(), text);
}

/// Nobody should need a mouse to tidy up the start page.
#[test]
fn projects_can_be_removed_from_the_start_page() {
    let screen = Offscreen::new(vec2(820.0, 560.0), 1.0, Theme::Light);
    let mut preferences = Preferences::default();
    (preferences.language, preferences.look) = (Some("en".into()), Look::Light);
    preferences.recent = (1..=8).map(|i| format!("/projects/notes {i}/installwerk.toml").into()).collect();
    let studio = Studio::new(&screen.ctx, preferences, None, None);
    let mut person = Person::new(screen, studio);
    person.assert_is_accessible();
    for _ in 0..30 {
        if person.focused() == "Remove notes 1 from the list" {
            break;
        }
        person.press(Key::Tab);
    }
    person.press(Key::Space);
    assert!(!person.sees("notes 1") && person.sees("notes 2"), "{:?}", person.names());
}

/// Not every Linux desktop has dialogs for files.
#[test]
fn paths_can_be_typed() {
    let mut desk = Desk::new(None);
    let folder = desk.folder().join("dis");
    desk.person.view.picker.set_typing(Some((Wish::New, folder.display().to_string())));
    desk.think();
    desk.click("OK");
    assert!(desk.person.view.editor().is_none(), "there is no such folder");
    desk.person.type_text("t");
    desk.click("OK");
    assert!(desk.text().contains("from = \"dist\""));
}

/// An installer for another system cannot be tried out here, and an empty one would only be confusing.
#[test]
fn testing_needs_a_project_for_this_computer() {
    let other = if cfg!(windows) { "linux-x64" } else { "windows-x64" };
    let mut desk = Desk::new(Some(&PROJECT.replace("linux-x64", other)));
    desk.click("Test");
    let explanation =
        desk.person.find("This project is not meant for this computer.").expect("an explanation");
    assert_eq!(explanation.live(), Some(Live::Assertive), "nobody has to look for it");
    assert!(desk.person.view.editor().unwrap().build.jobs().is_empty());
}

/// Whoever clicks on "Build" in an ordinary window sees what comes of it, without scrolling.
#[test]
fn results_of_building_are_visible_at_once() {
    let project = PROJECT.replace("[build]\n", "[build]\nformats = [\"portable\", \"deb\"]\n");
    let mut desk = Desk::new(Some(&project));
    desk.person.fill("Publisher", "Other");
    desk.person.screen.resize(vec2(1320.0, 840.0), 1.0);
    let ctx = desk.person.screen.ctx.clone();
    desk.person.view.editor().unwrap().start_build(false, &ctx);
    let start = std::time::Instant::now();
    while !desk.person.sees("Finished") {
        assert!(start.elapsed().as_secs() < 30, "still not finished: {:?}", desk.person.names());
        std::thread::sleep(std::time::Duration::from_millis(20));
        desk.think();
    }
    assert!(desk.folder().join("out/notes_1.0_amd64.deb").is_file());
    let saved = fs::read_to_string(desk.folder().join("installwerk.toml")).unwrap();
    assert!(saved.contains("publisher = \"Other\""), "what was built is what the project says");
    for text in ["Finished", "notes_1.0_amd64.deb", "Notes-Portable-1.0-linux-x64.tar.gz", "Open the folder"]
    {
        let node = desk.person.find(text).unwrap_or_else(|| panic!("nobody can see {text:?}"));
        let bounds = node.bounds().unwrap();
        assert!(bounds.y0 > 60.0 && bounds.y1 < 800.0, "{text:?} is outside of the window: {bounds:?}");
    }
}

#[test]
fn problems_are_explained_and_fixed_with_one_click() {
    let mut desk =
        Desk::new(Some(&PROJECT.replace("id = \"acme.notes\"\n", "").replace("\"notes\"", "\"note\"")));
    assert!(desk.person.sees("1 error, 1 hint"));
    assert!(desk.person.sees("\"note\" is not among the files for Linux"));
    desk.click("Use \"notes\"");
    desk.click("Add an ID");
    assert!(desk.person.sees("Everything is fine"));
    let expected = PROJECT.replace("id = \"acme.notes\"\n", "");
    let text = desk.text();
    assert_eq!(text, expected.replace("main = \"notes\"\n", "main = \"notes\"\nid = \"acme.notes\"\n"));
}

#[test]
fn one_history_for_everything() {
    let mut desk = Desk::new(Some(PROJECT));
    desk.person.fill("Version", "2.0");
    desk.click("Installation");
    desk.click("Everyone");
    assert!(desk.text().contains("scope = \"machine\""));
    desk.command(Key::Z);
    assert!(!desk.text().contains("scope"));
    desk.command(Key::Z);
    assert_eq!(desk.text(), PROJECT);
    desk.command(Key::Y);
    desk.command(Key::Y);
    assert!(desk.text().contains("version = \"2.0\"") && desk.text().contains("machine"));
}

#[test]
fn entries_are_added_and_removed() {
    let mut desk = Desk::new(Some(PROJECT));
    desk.click("Files");
    let manual = desk.folder().join("manual");
    desk.person.view.picker.answer(Wish::AddFiles, manual);
    desk.think();
    let entry = "[[files]]\nfrom = \"manual\"\nto = \"{app}/manual\"\n";
    assert!(desk.text().contains(entry), "{}", desk.text());
    desk.click("Add component");
    desk.person.type_text("User manual");
    desk.think();
    let text = desk.text();
    assert!(text.contains("[[components]]\nid = \"user-manual\"\nname = \"User manual\""), "{text}");
    desk.click("Remove User manual");
    desk.click("Remove manual");
    assert_eq!(desk.text(), PROJECT, "everything is as before");
}

#[test]
fn integration_shows_only_what_is_in_use() {
    let mut desk = Desk::new(Some(PROJECT));
    desk.click("Integration");
    assert!(!desk.person.sees("File ending"));
    desk.click("File type");
    desk.person.type_text("note");
    desk.think();
    assert!(desk.text().contains("[[file_types]]\nextension = \"note\"\nname = \"\"\n"), "{}", desk.text());
    desk.click("Environment variable");
    assert!(desk.text().contains("[environment.variables]\nNOTES_HOME = \"{app}\""), "{}", desk.text());
}

#[test]
fn pages_with_questions_are_built_step_by_step() {
    let mut desk = Desk::new(Some(PROJECT));
    desk.click("Installation");
    desk.click("Add page");
    desk.person.type_text("Server");
    desk.think();
    desk.click("Add question");
    desk.person.type_text("Port");
    desk.think();
    desk.click("Kind of answer");
    desk.click("Number");
    desk.person.fill("Suggested answer", "8080");
    desk.think();
    let text = desk.text();
    let expected = "[[pages]]\ntitle = \"Server\"\n\n[[pages.fields]]\nid = \"answer-1\"\nlabel = \"Port\"\ntype = \"number\"\ndefault = 8080\n";
    assert!(text.contains(expected), "{text}");
    let page =
        desk.person.find_control("Page of the preview").unwrap().value().unwrap_or_default().to_owned();
    assert_eq!(page, "Server", "the preview shows what is being edited");
}

#[test]
fn search_finds_and_shows_settings() {
    let mut desk = Desk::new(Some(PROJECT));
    desk.command(Key::F);
    desk.person.type_text("older");
    desk.person.press(Key::Enter);
    desk.think();
    assert!(desk.person.sees("Allow older versions"));
    desk.command(Key::F);
    desk.person.type_text("banner");
    desk.person.press(Key::Enter);
    desk.think();
    assert_eq!(desk.person.focused(), "Picture at the side");
    desk.command(Key::F);
    desk.person.press(Key::Escape);
    assert!(!desk.person.sees("Search all settings"));
}

#[test]
fn text_and_form_show_the_same_file() {
    let mut desk = Desk::new(Some(PROJECT));
    desk.click("Text");
    desk.click("Project file as text");
    desk.person.press_with(Modifiers::COMMAND, Key::Home);
    desk.person.type_text("oops ");
    desk.think();
    desk.click("Form");
    assert!(desk.person.sees("The text has a mistake in line 1"));
    desk.command(Key::Z);
    assert!(!desk.person.sees("The text has a mistake"));
    assert_eq!(desk.text(), PROJECT);
}

#[test]
fn changes_are_not_lost() {
    let mut desk = Desk::new(Some(PROJECT));
    assert!(desk.person.view.close_requested(), "without changes there is nothing to ask");
    desk.person.fill("Name", "Other");
    assert!(!desk.person.view.close_requested());
    desk.person.look();
    assert!(desk.person.sees("Save the changes to Other?"));
    desk.click("Cancel");
    assert!(!desk.person.view.finished());
    desk.click("Start page");
    desk.click("Save");
    assert!(desk.person.sees("New installer"), "back on the start page");
    let saved = fs::read_to_string(desk.folder().join("installwerk.toml")).unwrap();
    assert_eq!(saved, PROJECT.replace("\"Notes\"", "\"Other\""), "only the name has changed");
}

#[test]
fn the_preview_can_be_operated() {
    let mut desk = Desk::new(Some(PROJECT));
    let place = desk.person.find("Preview of the installer").unwrap().bounds().unwrap();
    // The button "Next" is at the bottom right of the wizard.
    let next = |x: f64, y: f64| {
        let at = |a: f64, b: f64, part: f64| (a + (b - a) * part) as f32;
        installwerk_ui::egui::pos2(at(place.x0, place.x1, x), at(place.y0, place.y1, y))
    };
    let scene = |desk: &Desk| {
        desk.person.find_control("Page of the preview").unwrap().value().unwrap_or_default().to_owned()
    };
    assert_eq!(scene(&desk), "First page");
    desk.person.click_at(next(0.9, 0.94));
    desk.think();
    assert_eq!(scene(&desk), "Folder");
    assert_eq!(desk.text(), PROJECT, "using the preview changes nothing");
}

#[test]
fn everything_that_can_be_operated_has_a_name() {
    let extra = "\
[[components]]\nid = \"a\"\nname = { en = \"A\", de = \"B\" }\n\
[[options]]\nid = \"b\"\nlabel = \"B\"\n\
[[shortcuts.extra]]\nname = \"C\"\ntarget = { windows = \"x\", linux = \"notes\" }\nargs = [\"-x\"]\n\
[[file_types]]\nextension = \"d\"\nname = \"D\"\nmime = \"a/b\"\n\
[[links]]\nscheme = \"e\"\nonly = \"windows\"\n\
[[registry]]\nkey = \"Software\\\\F\"\nvalue = 3\noption = \"b\"\n\
[[services]]\nname = \"g\"\nprogram = \"notes\"\nlabel = \"G\"\n\
[[commands]]\nrun = \"notes\"\nundo = { run = \"notes\" }\n\
[environment]\ncommands = [\"notes\"]\nvariables = { H = \"1\" }\n\
[texts.en]\nnext = \"Go\"\n\
[requirements]\nwindows = \"11\"\nsoftware = [\"vcredist\"]\n\
[[software]]\nname = \"I\"\nfound = { command = \"i\" }\nurl = \"https://i.example/i.exe\"\n\
[[pages]]\ntitle = \"J\"\n\
[[pages.fields]]\nid = \"j\"\nlabel = \"J\"\ntype = \"choice\"\nchoices = [{ value = \"a\", label = \"A\" }, \"b\"]\n\
[[pages.fields]]\nid = \"k\"\nlabel = \"K\"\ntype = \"number\"\nmin = 1\n";
    let mut desk = Desk::new(Some(&format!("{PROJECT}{extra}")));
    desk.person.screen.resize(vec2(1320.0, 6000.0), 1.0);
    for area in Area::ALL {
        desk.person.view.editor().unwrap().show_area(area);
        desk.think();
        desk.person.assert_is_accessible_page();
    }
    desk.click("Text");
    desk.click("1 error, 2 warnings");
    desk.person.assert_is_accessible();
}

#[test]
fn a_missing_file_is_reported_on_the_start_page() {
    let screen = Offscreen::new(vec2(1320.0, 840.0), 1.0, Theme::Light);
    let studio = Studio::new(&screen.ctx, Preferences::default(), None, Some(Path::new("/nowhere/x.toml")));
    let mut person = Person::new(screen, studio);
    person.look();
    assert!(person.view.editor().is_none());
}

/// One entry of every kind, and every setting with several alternatives next to each other.
const EVERYTHING: &str = "\
[app]
id = \"acme.notes\"
name = \"Notes\"
version = \"1.0\"
publisher = \"Acme\"
main = \"notes\"

[install]
scope = \"machine\"

[[files]]
from = \"dist\"

[[components]]
id = \"program\"
name = \"Program\"

[[options]]
id = \"extra\"
label = \"Extra\"

[[shortcuts.extra]]
name = \"Help\"
target = \"readme.txt\"

[[file_types]]
extension = \"note\"
name = \"Note\"

[[links]]
scheme = \"acme\"

[environment]
commands = [\"notes\"]
variables = { ACME = \"x\" }

[[registry]]
key = \"Software\\\\Acme\"
value = 1

[[services]]
name = \"acme-sync\"
program = \"notes\"

[[commands]]
run = \"notes\"
on = \"install\"
undo = { run = \"notes\" }

[requirements]
memory = 4

[[software]]
name = \"Driver\"
found = { command = \"driver\" }
url = \"https://acme.example/driver\"
sha256 = \"0000000000000000000000000000000000000000000000000000000000000000\"

[[pages]]
title = \"Server\"

[[pages.fields]]
id = \"port\"
label = \"Port\"
type = \"number\"

[build]
targets = [\"windows-x64\", \"linux-x64\"]

[publish]
url = \"https://acme.example\"
updates = \"manual\"
";

/// Texts have different lengths in every language, and the preview begins right next to the form.
#[test]
fn nothing_is_wider_than_the_form() {
    // Each language takes a while, so they are spread over the processors.
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let languages = installwerk_studio::lang::LANGUAGES;
    let wide: Vec<String> = std::thread::scope(|scope| {
        let parts = languages.chunks(languages.len().div_ceil(threads));
        let running: Vec<_> = parts.map(|part| scope.spawn(|| part.iter().flat_map(too_wide))).collect();
        running.into_iter().flat_map(|thread| thread.join().unwrap().collect::<Vec<_>>()).collect()
    });
    assert!(wide.is_empty(), "{wide:#?}");
}

/// Everything in this language that reaches beyond the form.
fn too_wide(&(language, _): &(&str, &str)) -> Vec<String> {
    let areas =
        [Area::App, Area::Files, Area::Installation, Area::Integration, Area::Appearance, Area::Build];
    let mut wide = Vec::new();
    let mut desk = Desk::speaking(language, Some(EVERYTHING));
    let preview = installwerk_studio::lang::t("Page of the preview").to_owned();
    // Only the places matter, and the tall windows would take long to draw.
    desk.person.screen.paint = false;
    // Right-to-left languages show a mirrored window; measure it as if it were not.
    let mirrored = installwerk_core::lang::is_right_to_left(language);
    // The usual width, and one that only just leaves room for the preview.
    for (width, area) in [1320.0, 1080.0].into_iter().flat_map(|w| areas.map(|a| (w, a))) {
        desk.person.screen.resize(vec2(width, 5000.0), 1.0);
        desk.person.view.editor().unwrap().show_area(area);
        desk.think();
        let laid_out = |b: Rect| match mirrored {
            true => Rect { x0: f64::from(width) - b.x1, x1: f64::from(width) - b.x0, ..b },
            false => b,
        };
        // The margins on both sides of the line between the form and the preview.
        let field = desk.person.find_control(&preview).unwrap().bounds().unwrap();
        let edge = laid_out(field).x0 - 18.0 - 28.0;
        for node in &desk.person.nodes {
            // A long text scrolls inside its field.
            if node.role() == Role::TextRun {
                continue;
            }
            let name = node.label().or(node.value()).unwrap_or_default();
            // The bar at the top belongs to both sides.
            let across = |b: &Rect| b.y0 > 60.0 && b.x0 < edge && b.x1 > edge + 0.5;
            if let Some(place) = node.bounds().map(laid_out).filter(|b| !name.is_empty() && across(b)) {
                let end = place.x1;
                wide.push(format!("{language} {width} {area:?}: \"{name}\" to {end:.0}, not {edge:.0}"));
            }
        }
    }
    wide
}

/// What others see next to a control belongs to it, or people with a screen reader never learn about it.
#[test]
fn explanations_and_problems_belong_to_their_controls() {
    let text = PROJECT
        .replace("main = \"notes\"", "main = { windows = \"notes.exe\", linux = \"nots\" }")
        .replace("publisher = \"Acme\"", "publisher = \"Acme\"\nwebsite = \"acme.example\"");
    let mut desk = Desk::new(Some(&text));
    let about = |desk: &Desk, name: &str| {
        let node =
            desk.person.find_control(name).unwrap_or_else(|| panic!("{name}: {:?}", desk.person.names()));
        (node.description().unwrap_or_default().to_owned(), node.invalid().is_some())
    };
    let (help, wrong) = about(&desk, "Publisher");
    assert!(!help.is_empty() && !wrong, "{help}");
    let (problem, wrong) = about(&desk, "Website");
    assert!(problem.contains("https://") && wrong, "{problem}");
    // The three fields for one setting are told apart.
    assert!(!about(&desk, "Main program · Windows").1);
    let (problem, _) = about(&desk, "Main program · Linux");
    assert!(problem.contains("nots"), "{problem}");
    // Somebody who is typing hears at once what is wrong.
    desk.person.fill("Website", "https://acme.example");
    desk.think();
    assert!(!about(&desk, "Website").1);
    desk.person.fill("Website", "acme");
    desk.think();
    let news = desk.person.nodes.iter().filter(|n| n.live() == Some(Live::Polite));
    assert!(news.filter_map(|n| n.value()).any(|text| text.contains("https://")));
    let entry = |n: &&Node| n.role() == Role::Button && n.label() == Some("App");
    assert_eq!(desk.person.nodes.iter().find(entry).unwrap().description(), Some("2 errors"));
    desk.click("Appearance");
    let group = |name: &str| {
        let named = |n: &&Node| n.label() == Some(name) && matches!(n.role(), Role::Group | Role::RadioGroup);
        desk.person.nodes.iter().find(named).is_some()
    };
    assert!(group("Procedure") && group("Languages"), "{:?}", desk.person.names());
}

/// Dialogs take the focus to a harmless button and give it back afterwards.
#[test]
fn dialogs_can_be_used_without_a_mouse() {
    let mut desk = Desk::new(Some(PROJECT));
    desk.person.fill("Publisher", "Acme Inc.");
    desk.think();
    assert!(!desk.person.view.close_requested(), "there are unsaved changes");
    desk.think();
    assert_eq!(desk.person.focused(), "Save");
    let title = "Save the changes to Notes?";
    let is_dialog = |n: &Node| n.role() == Role::Dialog && n.label() == Some(title);
    assert!(desk.person.nodes.iter().any(is_dialog), "{:?}", desk.person.names());
    desk.person.press(Key::Escape);
    desk.think();
    assert!(!desk.person.sees(title));
    assert_eq!(desk.person.focused(), "Publisher");

    // The field for a path keeps the focus as long as nobody wants to go somewhere else.
    let file = desk.folder().join("installwerk.toml").display().to_string();
    desk.person.view.picker.set_typing(Some((Wish::Open, file)));
    desk.think();
    assert_eq!(desk.person.focused(), "Project file");
    desk.person.press(Key::Tab);
    assert_eq!(desk.person.focused(), "OK");
    desk.person.press(Key::Tab);
    assert_eq!(desk.person.focused(), "Cancel");
    desk.person.press(Key::Space);
    assert!(!desk.person.sees("Project file"));
}
