//! Operates the wizard like a person: with the mouse, with the keyboard only, and through the information
//! that screen readers get.

use installwerk_core::{
    Manifest, Text,
    lang::{self, Language, Msg},
    manifest::{Choice, Component, Data, Entry, Form, Kind, Question, Scope, Style},
    record::Choices,
};
use installwerk_testing::Person;
use installwerk_ui::{
    egui::{
        Context, Key, Theme,
        accesskit::{Invalid, Live, Node, Role, Toggled},
    },
    offscreen::Offscreen,
    shell::View,
    wizard::{Browse, Host, Installed, Job, Outcome, Page, Pictures, Purpose, Wizard, Work, window_size},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Default)]
struct Fake {
    jobs: Vec<Job>,
    work: Work,
    launched: bool,
    open: Vec<String>,
    lacks: Vec<(String, bool)>,
    software: Vec<String>,
    /// The manual needs a program that shows it.
    reader: bool,
    settings: bool,
    free: Option<u64>,
    /// Whether programs were closed by force, for each attempt.
    closed: Vec<bool>,
    /// They only close by force.
    stubborn: bool,
    cancelled: bool,
}

impl Host for Fake {
    fn default_folder(&self, scope: Scope) -> PathBuf {
        if scope == Scope::User { "/home/notes".into() } else { "/opt/notes".into() }
    }
    fn free_space(&self, _: &Path) -> Option<u64> {
        self.free
    }
    fn lacks(&self, _: &Language) -> Vec<(String, bool)> {
        self.lacks.clone()
    }
    fn missing_software(&self, choices: &Choices) -> Vec<String> {
        let manual = choices.components.contains("docs").then(|| "Reader".to_owned());
        self.software.iter().cloned().chain(manual.filter(|_| self.reader)).collect()
    }
    fn problem_with(&self, folder: &Path, _: Scope, _: &Language) -> Option<String> {
        folder.as_os_str().is_empty().then(|| "empty".into())
    }
    fn can_browse(&self) -> bool {
        false
    }
    fn browse(&mut self, _: Browse, _: &Path, _: &Context) {}
    fn browsed(&mut self) -> Option<PathBuf> {
        None
    }
    fn start(&mut self, job: Job, _: &Context) {
        self.jobs.push(job);
    }
    fn cancel(&mut self) {
        self.cancelled = true;
    }
    fn work(&self) -> Work {
        self.work.clone()
    }
    fn has_settings(&self) -> bool {
        self.settings
    }
    fn open_programs(&mut self) -> Vec<String> {
        match self.closed.last() {
            Some(true) => Vec::new(),
            _ if self.stubborn => self.open.clone(),
            _ => std::mem::take(&mut self.open),
        }
    }
    fn close_programs(&mut self, _: &Context, force: bool) {
        self.closed.push(force);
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

fn manifest() -> Manifest {
    let mut m = Manifest::default();
    m.app.name = "Notes".into();
    m.app.version = "2.0".into();
    m.app.main = Some("{app}/notes".into());
    m.install.scopes = vec![Scope::User, Scope::Machine];
    m.license = Some(Text::from("Be nice."));
    m.languages = vec!["en".into(), "de".into()];
    for (id, name, required) in [("core", "Program", true), ("docs", "Manual", false)] {
        let (id, name) = (id.into(), name.into());
        m.components.push(Component { id, name, required, selected: true, ..Default::default() });
    }
    m.options.push(Choice { id: "desktop".into(), label: "Desktop icon".into(), selected: false });
    m
}

fn person(manifest: Manifest, purpose: Purpose) -> Person<Wizard<Fake>> {
    person_with(manifest, purpose, "en")
}

fn person_with(manifest: Manifest, purpose: Purpose, language: &str) -> Person<Wizard<Fake>> {
    let screen = Offscreen::new(window_size(&manifest, &purpose), 1.0, Theme::Light);
    let mut choices = Choices::suggested(&manifest, None);
    choices.folder = "/home/notes".into();
    choices.language = language.into();
    let (manifest, pictures) = (Arc::new(manifest), Pictures::default());
    let wizard = Wizard::new(&screen.ctx, manifest, pictures, purpose, choices, Fake::default());
    Person::new(screen, wizard)
}

#[test]
fn a_person_with_a_mouse() {
    let mut p = person(manifest(), Purpose::Install(None));
    assert!(p.sees("Welcome to Notes"));
    p.click("Next");
    p.click("Next");
    assert_eq!(p.view.page(), Page::License, "the terms have to be accepted first");
    p.click("I accept the terms");
    p.click("Next");
    p.click("For everyone");
    p.click("Next");
    p.click("Manual");
    p.click("Program");
    p.click("Next");
    p.click("Desktop icon");
    assert_eq!(p.view.host.jobs, [], "nothing happens before the last click");
    p.click("Install");
    let Job::Install(choices) = p.view.host.jobs[0].clone() else { panic!("not an installation") };
    assert_eq!(choices.scope, Scope::Machine);
    assert_eq!(choices.folder, Path::new("/opt/notes"), "the suggestion follows the scope");
    assert_eq!(choices.components.into_iter().collect::<Vec<_>>(), ["core"]);
    assert_eq!(choices.options.into_iter().collect::<Vec<_>>(), ["desktop"]);

    p.view.host.work.result = Some(Outcome::Done { restart: false });
    p.look();
    assert!(p.sees("Notes is ready"));
    p.click("Finish");
    assert!(p.view.host.launched && p.view.finished());
}

#[test]
fn a_person_without_a_mouse() {
    let mut p = person(manifest(), Purpose::Install(None));
    p.press(Key::Enter);
    assert_eq!(p.view.page(), Page::License);
    for _ in 0..20 {
        if p.focused() == "I accept the terms" {
            break;
        }
        p.press(Key::Tab);
    }
    p.press(Key::Space);
    let node = p.find("I accept the terms").unwrap();
    assert_eq!((node.role(), node.toggled()), (Role::CheckBox, Some(Toggled::True)));
    for _ in 0..20 {
        if p.focused() == "Next" {
            break;
        }
        p.press(Key::Tab);
    }
    p.press(Key::Enter);
    for page in [Page::Folder, Page::Components, Page::Options] {
        assert_eq!(p.view.page(), page);
        p.press(Key::Enter);
    }
    assert_eq!(p.view.page(), Page::Progress);
    assert_eq!(p.view.host.jobs.len(), 1);
}

#[test]
fn going_back_keeps_decisions() {
    let mut p = person(manifest(), Purpose::Install(None));
    p.click("Next");
    p.click("I accept the terms");
    p.click("Next");
    p.click("For everyone");
    p.click("Back");
    p.click("Back");
    p.click("Next");
    p.click("Next");
    assert_eq!(p.find("For everyone").unwrap().toggled(), Some(Toggled::True));
}

#[test]
fn stopping_needs_a_confirmation() {
    let mut p = person(manifest(), Purpose::Install(None));
    p.view.show(Page::Progress);
    p.look();
    assert!(!p.view.close_requested(), "the window stays open while something is being done");
    p.look();
    p.click("No");
    assert!(!p.view.host.cancelled);
    p.click("Cancel");
    p.click("Yes");
    assert!(p.view.host.cancelled);
}

#[test]
fn open_programs_are_closed_only_after_asking() {
    let installed =
        || Purpose::Install(Some(Installed { version: "1.0".into(), choices: Choices::default() }));
    let mut p = person(manifest(), installed());
    p.view.host.open = vec!["notes".into()];
    p.click("Update");
    assert!(p.sees("Notes is still open"));
    assert!(p.view.host.jobs.is_empty() && p.view.host.closed.is_empty());
    p.click("Close it for me");
    assert_eq!(p.view.host.closed, [false]);
    assert_eq!(p.view.host.jobs.len(), 1, "continues by itself afterwards");

    let mut p = person(manifest(), installed());
    p.view.host.open = vec!["notes".into()];
    p.click("Update");
    p.click("Cancel");
    assert!(p.sees("Update Notes") && p.view.host.jobs.is_empty());
}

/// Nobody loses unsaved work without a warning.
#[test]
fn programs_are_ended_by_force_only_after_a_warning() {
    let installed = Installed { version: "1.0".into(), choices: Choices::default() };
    let mut p = person(manifest(), Purpose::Install(Some(installed)));
    (p.view.host.open, p.view.host.stubborn) = (vec!["notes".into()], true);
    p.click("Update");
    assert!(!p.sees("The program did not close."));
    assert_eq!(p.focused(), "Try again");
    p.click("Close it for me");
    assert!(p.sees("The program did not close.") && p.view.host.jobs.is_empty());
    p.click("Close it for me");
    assert_eq!((&p.view.host.closed[..], p.view.host.jobs.len()), (&[false, true][..], 1));

    // Whoever goes back and starts again is asked politely again.
    let mut p = person(manifest(), Purpose::Remove);
    (p.view.host.open, p.view.host.stubborn) = (vec!["notes".into()], true);
    p.click("Remove");
    p.click("Close it for me");
    p.click("Cancel");
    p.click("Remove");
    assert!(!p.sees("The program did not close."));
    p.click("Close it for me");
    assert_eq!(p.view.host.closed, [false, false]);
}

/// The window of the uninstaller is small, and some languages need many letters.
#[test]
fn the_choices_about_open_programs_fit_in_every_language() {
    for (code, _) in lang::LANGUAGES {
        let mut manifest = manifest();
        manifest.languages = vec![code.to_string()];
        let language = Language::new(code, &manifest.texts);
        let mut p = person_with(manifest, Purpose::Remove, code);
        (p.view.host.open, p.view.host.stubborn) = (vec!["notes".into()], true);
        p.click(language.get(Msg::Remove));
        // The warning is the longer one of both texts.
        p.click(language.get(Msg::RunningClose));
        assert!(p.sees(language.get(Msg::RunningLost)), "{code}");
        // Mistakes in the layout let a dialog grow from frame to frame.
        for _ in 0..20 {
            p.look();
        }
        let title = language.fill(Msg::RunningTitle, &[("name", "Notes")]);
        let mut places = Vec::new();
        for (text, role) in [
            (title.as_str(), Role::Heading),
            (language.get(Msg::Retry), Role::Button),
            (language.get(Msg::RunningClose), Role::Button),
            (language.get(Msg::Cancel), Role::Link),
        ] {
            let node = p.nodes.iter().find(|n| n.role() == role && n.label() == Some(text));
            let bounds = node.and_then(|n| n.bounds()).unwrap_or_else(|| panic!("{code}: no {text}"));
            let inside = bounds.x0 >= 0.0 && bounds.x1 <= 540.0 && bounds.y0 >= 0.0 && bounds.y1 <= 400.0;
            assert!(inside, "{code}: {text} is cut off");
            places.push((text, bounds));
        }
        for (i, (one, a)) in places.iter().enumerate() {
            for (other, b) in &places[i + 1..] {
                let apart = a.x1 <= b.x0 || b.x1 <= a.x0 || a.y1 <= b.y0 || b.y1 <= a.y0;
                assert!(apart, "{code}: {one} and {other} overlap");
            }
        }
    }
}

#[test]
fn the_language_can_be_changed_at_any_time() {
    let mut p = person(manifest(), Purpose::Install(None));
    let menu = p.find("Language").unwrap();
    assert_eq!((menu.role(), menu.value()), (Role::ComboBox, Some("English")));
    p.click("Language");
    p.click("Deutsch");
    assert!(p.sees("Willkommen bei Notes"));
    assert_eq!(p.view.title().as_deref(), Some("Notes – Setup"));
}

#[test]
fn updating_takes_one_click() {
    let installed = Installed { version: "1.0".into(), choices: Choices::default() };
    let mut p = person(manifest(), Purpose::Install(Some(installed)));
    p.click("Update");
    assert_eq!(p.view.host.jobs.len(), 1);
}

#[test]
fn an_express_installation_takes_one_click_too() {
    let mut m = manifest();
    m.design.style = Style::Express;
    let mut p = person(m.clone(), Purpose::Install(None));
    assert!(p.sees("By installing you accept the licence terms."));
    p.click("Install");
    assert_eq!(p.view.host.jobs.len(), 1);

    let mut p = person(m, Purpose::Install(None));
    p.click("Customize");
    assert_eq!(p.view.page(), Page::Folder);
}

fn with_question(kind: Kind) -> Manifest {
    let mut m = manifest();
    let question = Question {
        id: "port".into(),
        label: "Port".into(),
        kind,
        required: true,
        max: Some(65535),
        ..Default::default()
    };
    m.forms.push(Form { title: "Server".into(), questions: vec![question], ..Default::default() });
    m
}

#[test]
fn questions_of_the_project_have_to_be_answered() {
    let mut p = person(with_question(Kind::Number), Purpose::Install(None));
    p.view.show(Page::Form(0));
    p.look();
    assert!(!p.sees("Please fill in this field."), "nobody is blamed for an untouched field");
    p.click("Install");
    assert!(p.view.host.jobs.is_empty());
    p.fill("Port", "99999");
    assert!(p.sees("The largest possible value is 65535."));
    p.fill("Port", "8080");
    p.click("Install");
    let Job::Install(choices) = &p.view.host.jobs[0] else { panic!("not an installation") };
    assert_eq!(choices.answers["port"], "8080");
}

#[test]
fn an_update_only_asks_what_it_does_not_know() {
    let installed =
        || Purpose::Install(Some(Installed { version: "1.0".into(), choices: Choices::default() }));
    let mut p = person(with_question(Kind::Number), installed());
    assert_eq!(p.view.pages(), [Page::Welcome, Page::Form(0), Page::Progress, Page::Result]);
    p.click("Next");
    p.fill("Port", "80");
    p.click("Back");
    p.click("Next");
    assert_eq!(p.view.page(), Page::Form(0), "the answer can still be changed");
    p.click("Update");
    assert_eq!(p.view.host.jobs.len(), 1);

    let known = Choices { answers: [("port".into(), "80".into())].into(), ..Default::default() };
    let mut p = person(with_question(Kind::Number), installed());
    let (m, pictures) = (Arc::new(with_question(Kind::Number)), Pictures::default());
    p.view.replace(&p.screen.ctx, m, pictures, known);
    assert_eq!(p.view.pages(), [Page::Welcome, Page::Progress, Page::Result]);
}

#[test]
fn a_computer_that_is_too_old_is_left_alone() {
    let screen = Offscreen::new(window_size(&manifest(), &Purpose::Install(None)), 1.0, Theme::Light);
    let host = Fake { lacks: vec![("Too old.".into(), true)], ..Default::default() };
    let (m, pictures) = (Arc::new(manifest()), Pictures::default());
    let choices = Choices { language: "en".into(), ..Choices::suggested(&m, None) };
    let wizard = Wizard::new(&screen.ctx, m, pictures, Purpose::Install(None), choices, host);
    let mut p = Person::new(screen, wizard);
    assert!(p.sees("Too old.") && !p.sees("Next"));
    p.click("Close");
    assert!(p.view.finished() && p.view.host.jobs.is_empty());
}

#[test]
fn an_installed_program_can_be_repaired_or_removed() {
    let same = || Purpose::Install(Some(Installed { version: "2.0".into(), choices: Choices::default() }));
    let mut p = person(manifest(), same());
    p.click("Repair");
    assert!(matches!(p.view.host.jobs[..], [Job::Install(_)]));
    for style in [Style::Guided, Style::Express] {
        let mut m = manifest();
        m.design.style = style;
        let mut p = person(m, same());
        p.view.host.settings = true;
        p.click("Remove");
        assert!(p.sees("Remove Notes?") && p.view.host.jobs.is_empty(), "a single click deletes nothing");
        p.assert_is_accessible_page();
        p.press(Key::Enter);
        p.click("Back");
        assert!(p.sees("Notes is already installed") && p.view.host.jobs.is_empty());
        p.click("Remove");
        p.click("Also delete my settings");
        p.click("Remove");
        assert_eq!(p.view.host.jobs, [Job::Remove { delete_settings: true }]);
        p.view.host.work.result = Some(Outcome::Done { restart: false });
        p.look();
        assert!(p.sees("Notes has been removed"));
    }
}

/// It is not the installation that has failed.
#[test]
fn a_failed_removal_is_called_that() {
    let mut p = person(manifest(), Purpose::Remove);
    p.click("Remove");
    let message = "Administrator rights are needed for this.".to_owned();
    p.view.host.work.result = Some(Outcome::Failed { message, undone: true });
    p.look();
    assert!(p.sees("Notes could not be removed") && !p.sees("Notes could not be installed"));
}

#[test]
fn a_failed_installation_can_be_repeated() {
    for style in [Style::Guided, Style::Express] {
        let mut m = manifest();
        m.design.style = style;
        let installed = Installed { version: "1.0".into(), choices: Choices::default() };
        let mut p = person(m, Purpose::Install(Some(installed)));
        p.click("Update");
        let message = "A file is being used by another program.".to_owned();
        p.view.host.work.result = Some(Outcome::Failed { message: message.clone(), undone: false });
        p.look();
        assert!(!p.sees("Try again"), "nobody knows in which state the program is");
        p.view.host.work.result = Some(Outcome::Failed { message, undone: true });
        p.view.show(Page::Progress);
        p.look();
        p.view.host.work = Work::default();
        p.click("Try again");
        assert_eq!((p.view.page(), p.view.host.jobs.len()), (Page::Progress, 2));
        assert_eq!(p.view.outcome(), None);
    }
}

#[test]
fn texts_in_front_of_the_page_catch_the_keyboard() {
    let mut m = manifest();
    m.design.style = Style::Express;
    let mut p = person(m, Purpose::Install(None));
    p.click("Licence agreement");
    assert!(p.sees("Be nice."));
    p.press(Key::Enter);
    assert!(p.view.host.jobs.is_empty(), "nobody has agreed to anything yet");
}

/// Leaving out parts may help, so this is only a warning.
#[test]
fn people_learn_early_that_the_space_is_not_enough() {
    let mut m = manifest();
    for (component, size) in [("core", 1_000_000), ("docs", 5_000_000)] {
        let mut entry = Entry { data: Some(Data { size, ..Default::default() }), ..Default::default() };
        entry.when.component = Some(component.into());
        m.entries.push(entry);
    }
    let mut p = person(m, Purpose::Install(None));
    p.view.host.free = Some(3_000_000);
    p.view.show(Page::Folder);
    p.look();
    let warning = "There is not enough free space. 6.0 MB are needed, 3.0 MB are available.";
    assert!(p.sees(warning), "{:?}", p.names());
    p.click("Next");
    assert!(p.sees(warning));
    p.click("Manual");
    assert!(p.sees("1.0 MB needed") && !p.sees("There is not enough free space."));
}

#[test]
fn software_follows_the_chosen_parts() {
    let mut p = person(manifest(), Purpose::Install(None));
    p.view.host.reader = true;
    p.view.show(Page::Folder);
    p.look();
    p.click("Next");
    assert!(p.names().iter().any(|n| n.ends_with("Reader")), "{:?}", p.names());
    p.click("Manual");
    assert!(!p.names().iter().any(|n| n.ends_with("Reader")), "{:?}", p.names());
}

#[test]
fn uninstalling_asks_about_settings() {
    let mut p = person(manifest(), Purpose::Remove);
    assert!(!p.sees("Also delete my settings"), "this program has none");
    p.view.host.settings = true;
    p.look();
    p.click("Also delete my settings");
    p.click("Remove");
    assert_eq!(p.view.host.jobs, [Job::Remove { delete_settings: true }]);
}

#[test]
fn a_newer_version_is_not_replaced() {
    let installed = Installed { version: "3.0".into(), choices: Choices::default() };
    let mut p = person(manifest(), Purpose::Install(Some(installed)));
    assert!(!p.sees("Update") || !p.sees("Next"));
    p.click("Close");
    assert!(p.view.finished() && p.view.host.jobs.is_empty());
}

#[test]
fn every_page_can_be_heard() {
    for page in [Page::Welcome, Page::License, Page::Folder, Page::Components, Page::Options] {
        let mut p = person(manifest(), Purpose::Install(None));
        p.view.show(page);
        p.look();
        p.assert_is_accessible_page();
    }
    for version in ["1.0", "2.0", "3.0"] {
        let installed = Installed { version: version.into(), choices: Choices::default() };
        person(manifest(), Purpose::Install(Some(installed))).assert_is_accessible_page();
    }
    let mut p = person(manifest(), Purpose::Remove);
    p.assert_is_accessible_page();
    p.click("Remove");
    p.assert_is_accessible_page();
    let failed = Outcome::Failed { message: "The disk is full.".into(), undone: true };
    for outcome in
        [Outcome::Done { restart: true }, Outcome::Left(vec!["/x".into()]), Outcome::Cancelled, failed]
    {
        let mut p = person(manifest(), Purpose::Remove);
        p.click("Remove");
        p.view.host.work.result = Some(outcome);
        p.look();
        p.assert_is_accessible_page();
    }
}

/// Whoever cannot see that something is in front of the page has to land there.
#[test]
fn dialogs_take_the_focus_and_give_it_back() {
    let mut p = person(manifest(), Purpose::Install(None));
    p.view.show(Page::Progress);
    p.look();
    let question = "Do you want to stop? All changes made so far are undone.";
    for (key, stops) in [(Key::Escape, false), (Key::Space, false), (Key::Tab, true)] {
        while p.focused() != "Cancel" {
            p.press(Key::Tab);
        }
        p.press(Key::Space);
        assert!(p.nodes.iter().any(|n| n.role() == Role::Dialog && n.label() == Some(question)));
        assert_eq!(p.focused(), "No", "the harmless answer");
        p.press(key);
        if stops {
            assert_eq!(p.focused(), "Yes");
            p.press(Key::Space);
        }
        assert!(!p.sees(question));
        assert_eq!((p.focused(), p.view.host.cancelled), ("Cancel", stops));
    }
}

/// Screen readers get the same explanations that others see, and say by themselves what changes.
#[test]
fn explanations_and_news_can_be_heard() {
    let spoken = |p: &Person<Wizard<Fake>>, text: &str| p.find(text).unwrap().live() == Some(Live::Polite);
    let mut m = with_question(Kind::Number);
    m.components[1].description = "How everything works".into();
    m.entries
        .push(Entry { data: Some(Data { size: 3_000_000, ..Default::default() }), ..Default::default() });
    m.entries[0].when.component = Some("docs".into());
    let mut p = person(m, Purpose::Install(None));
    assert!(spoken(&p, "Welcome to Notes"));
    p.view.show(Page::Folder);
    p.look();
    let group = |n: &Node| n.role() == Role::RadioGroup && n.label().is_some_and(|l| l.contains("Notes"));
    assert!(p.nodes.iter().any(group), "the choices need a question");
    let about = "Available to all users of this computer, needs administrator rights";
    assert_eq!(p.find("For everyone").unwrap().description(), Some(about));
    p.view.show(Page::Components);
    p.look();
    assert_eq!(p.find("Manual").unwrap().description(), Some("How everything works · 3.0 MB"));
    p.view.show(Page::Form(0));
    p.look();
    p.fill("Port", "99999");
    let (field, problem) = (p.find_control("Port").unwrap(), "The largest possible value is 65535.");
    assert_eq!((field.description(), field.invalid()), (Some(problem), Some(Invalid::True)));
    assert!(spoken(&p, problem));
    p.view.show(Page::Progress);
    p.look();
    assert!(p.nodes.iter().any(|n| n.live().is_some() && n.value() == Some("Preparing…")));
    p.view.host.work.result = Some(Outcome::Cancelled);
    p.look();
    assert!(spoken(&p, "Installation cancelled"));
}
