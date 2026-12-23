//! Operates the wizard like a person: with the mouse, with the keyboard only, and through the information
//! that screen readers get.

use installwerk_core::{
    Manifest, Text,
    lang::Language,
    manifest::{Choice, Component, Scope, Style},
    record::Choices,
};
use installwerk_ui::{
    egui::{
        self, Context, Event, Key, Modifiers, PointerButton, Pos2, Theme,
        accesskit::{Node, Role, Toggled},
    },
    offscreen::Offscreen,
    shell::View,
    wizard::{Host, Installed, Job, Outcome, Page, Pictures, Purpose, Wizard, Work, window_size},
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
    closed: bool,
    cancelled: bool,
}

impl Host for Fake {
    fn default_folder(&self, scope: Scope) -> PathBuf {
        if scope == Scope::User { "/home/notes".into() } else { "/opt/notes".into() }
    }
    fn free_space(&self, _: &Path) -> Option<u64> {
        None
    }
    fn problem_with(&self, folder: &Path, _: Scope, _: &Language) -> Option<String> {
        folder.as_os_str().is_empty().then(|| "empty".into())
    }
    fn can_browse(&self) -> bool {
        false
    }
    fn browse(&mut self, _: &Path, _: &Context) {}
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

struct Person {
    screen: Offscreen,
    wizard: Wizard<Fake>,
    nodes: Vec<Node>,
}

impl Person {
    fn new(manifest: Manifest, purpose: Purpose) -> Person {
        let screen = Offscreen::new(window_size(&manifest, &purpose), 1.0, Theme::Light);
        screen.ctx.enable_accesskit();
        let mut choices = Choices::suggested(&manifest, None);
        choices.folder = "/home/notes".into();
        choices.language = "en".into();
        let wizard = Wizard::new(
            &screen.ctx,
            Arc::new(manifest),
            Pictures::default(),
            purpose,
            choices,
            Fake::default(),
        );
        let mut person = Person { screen, wizard, nodes: Vec::new() };
        person.look();
        person
    }

    fn frame(&mut self, events: Vec<Event>) {
        let wizard = &mut self.wizard;
        let output = self.screen.frame(events, &mut |ui| wizard.ui(ui));
        if let Some(update) = output.accesskit_update {
            self.nodes = update.nodes.into_iter().map(|(_, node)| node).collect();
        }
    }

    fn look(&mut self) {
        for _ in 0..3 {
            self.frame(Vec::new());
        }
    }

    fn find(&self, text: &str) -> Option<&Node> {
        let label = |n: &Node| n.label().or(n.value()).map(str::to_owned).unwrap_or_default();
        self.nodes
            .iter()
            .find(|n| label(n) == text)
            .or_else(|| self.nodes.iter().find(|n| label(n).starts_with(text)))
    }

    fn sees(&self, text: &str) -> bool {
        self.find(text).is_some()
    }

    fn click(&mut self, text: &str) {
        let Some(node) = self.find(text) else {
            let all: Vec<_> = self.nodes.iter().filter_map(|n| n.label().or(n.value())).collect();
            panic!("nobody can see \"{text}\", only {all:?}");
        };
        let b = node.bounds().expect("visible things have a place");
        let pos = Pos2::new((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0);
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let modifiers = Modifiers::NONE;
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            }]);
        }
        self.look();
    }

    fn press(&mut self, key: Key) {
        for pressed in [true, false] {
            let modifiers = Modifiers::NONE;
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
        self.look();
    }

    fn focused(&self) -> String {
        let id = self.screen.ctx.memory(|m| m.focused());
        id.and_then(|id| self.screen.ctx.read_response(id)).map_or(String::new(), |r| {
            let center = r.rect.center();
            let inside = |n: &&Node| {
                n.bounds().is_some_and(|b| {
                    (b.x0..=b.x1).contains(&f64::from(center.x))
                        && (b.y0..=b.y1).contains(&f64::from(center.y))
                })
            };
            self.nodes
                .iter()
                .filter(inside)
                .filter_map(|n| n.label())
                .next_back()
                .unwrap_or_default()
                .to_owned()
        })
    }
}

#[test]
fn a_person_with_a_mouse() {
    let mut p = Person::new(manifest(), Purpose::Install(None));
    assert!(p.sees("Welcome to Notes"));
    p.click("Next");
    p.click("Next");
    assert_eq!(p.wizard.page(), Page::License, "the terms have to be accepted first");
    p.click("I accept the terms");
    p.click("Next");
    p.click("For everyone");
    p.click("Next");
    p.click("Manual");
    p.click("Program");
    p.click("Next");
    p.click("Desktop icon");
    assert_eq!(p.wizard.host.jobs, [], "nothing happens before the last click");
    p.click("Install");
    let Job::Install(choices) = p.wizard.host.jobs[0].clone() else { panic!("not an installation") };
    assert_eq!(choices.scope, Scope::Machine);
    assert_eq!(choices.folder, Path::new("/opt/notes"), "the suggestion follows the scope");
    assert_eq!(choices.components.into_iter().collect::<Vec<_>>(), ["core"]);
    assert_eq!(choices.options.into_iter().collect::<Vec<_>>(), ["desktop"]);

    p.wizard.host.work.result = Some(Outcome::Done { restart: false });
    p.look();
    assert!(p.sees("Notes is ready"));
    p.click("Finish");
    assert!(p.wizard.host.launched && p.wizard.finished());
}

#[test]
fn a_person_without_a_mouse() {
    let mut p = Person::new(manifest(), Purpose::Install(None));
    p.press(Key::Enter);
    assert_eq!(p.wizard.page(), Page::License);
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
        assert_eq!(p.wizard.page(), page);
        p.press(Key::Enter);
    }
    assert_eq!(p.wizard.page(), Page::Progress);
    assert_eq!(p.wizard.host.jobs.len(), 1);
}

#[test]
fn going_back_keeps_decisions() {
    let mut p = Person::new(manifest(), Purpose::Install(None));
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
    let mut p = Person::new(manifest(), Purpose::Install(None));
    p.wizard.show(Page::Progress);
    p.look();
    assert!(!p.wizard.close_requested(), "the window stays open while something is being done");
    p.look();
    p.click("No");
    assert!(!p.wizard.host.cancelled);
    p.click("Cancel");
    p.click("Yes");
    assert!(p.wizard.host.cancelled);
}

#[test]
fn open_programs_are_closed_only_after_asking() {
    let installed =
        || Purpose::Install(Some(Installed { version: "1.0".into(), choices: Choices::default() }));
    let mut p = Person::new(manifest(), installed());
    p.wizard.host.open = vec!["notes".into()];
    p.click("Update");
    assert!(p.sees("Notes is still open"));
    assert!(p.wizard.host.jobs.is_empty() && !p.wizard.host.closed);
    p.click("Close it for me");
    assert!(p.wizard.host.closed);
    assert_eq!(p.wizard.host.jobs.len(), 1, "continues by itself afterwards");

    let mut p = Person::new(manifest(), installed());
    p.wizard.host.open = vec!["notes".into()];
    p.click("Update");
    p.click("Cancel");
    assert!(p.sees("Update Notes") && p.wizard.host.jobs.is_empty());
}

#[test]
fn the_language_can_be_changed_at_any_time() {
    let mut p = Person::new(manifest(), Purpose::Install(None));
    p.click("English");
    p.click("Deutsch");
    assert!(p.sees("Willkommen bei Notes"));
    assert_eq!(p.wizard.title().as_deref(), Some("Notes – Setup"));
}

#[test]
fn updating_takes_one_click() {
    let installed = Installed { version: "1.0".into(), choices: Choices::default() };
    let mut p = Person::new(manifest(), Purpose::Install(Some(installed)));
    p.click("Update");
    assert_eq!(p.wizard.host.jobs.len(), 1);
}

#[test]
fn an_express_installation_takes_one_click_too() {
    let mut m = manifest();
    m.design.style = Style::Express;
    let mut p = Person::new(m.clone(), Purpose::Install(None));
    assert!(p.sees("By installing you accept the licence terms."));
    p.click("Install");
    assert_eq!(p.wizard.host.jobs.len(), 1);

    let mut p = Person::new(m, Purpose::Install(None));
    p.click("Customize");
    assert_eq!(p.wizard.page(), Page::Folder);
}

#[test]
fn an_installed_program_can_be_repaired_or_removed() {
    let same = || Purpose::Install(Some(Installed { version: "2.0".into(), choices: Choices::default() }));
    let mut p = Person::new(manifest(), same());
    p.click("Repair");
    assert!(matches!(p.wizard.host.jobs[..], [Job::Install(_)]));
    let mut p = Person::new(manifest(), same());
    p.click("Remove");
    assert_eq!(p.wizard.host.jobs, [Job::Remove { delete_settings: false }]);
}

#[test]
fn uninstalling_asks_about_settings() {
    let mut p = Person::new(manifest(), Purpose::Remove);
    p.click("Also delete my settings");
    p.click("Remove");
    assert_eq!(p.wizard.host.jobs, [Job::Remove { delete_settings: true }]);
}

#[test]
fn a_newer_version_is_not_replaced() {
    let installed = Installed { version: "3.0".into(), choices: Choices::default() };
    let mut p = Person::new(manifest(), Purpose::Install(Some(installed)));
    assert!(!p.sees("Update") || !p.sees("Next"));
    p.click("Close");
    assert!(p.wizard.finished() && p.wizard.host.jobs.is_empty());
}

#[test]
fn everything_that_can_be_operated_has_a_name() {
    for page in [Page::Welcome, Page::License, Page::Folder, Page::Components, Page::Options] {
        let mut p = Person::new(manifest(), Purpose::Install(None));
        p.wizard.show(page);
        p.look();
        for node in &p.nodes {
            let operable = matches!(
                node.role(),
                Role::Button
                    | Role::CheckBox
                    | Role::RadioButton
                    | Role::TextInput
                    | Role::Link
                    | Role::ComboBox
            );
            if operable {
                assert!(node.label().is_some_and(|l| !l.is_empty()), "{page:?}: {node:?}");
            }
        }
    }
    let _ = egui::Id::NULL;
}
