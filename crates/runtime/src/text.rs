//! The wizard in the terminal, for servers and everybody who prefers it.

use crate::{
    app::default_folder,
    engine::{Observer, action::Setting},
    gui::Session,
    requirements,
};
use anyhow::{Result, bail};
use installwerk_core::{
    lang::{Language, Msg},
    manifest::{Kind, Question, Scope},
    record::{Choices, Record, Stage},
};
use std::{
    collections::BTreeSet,
    io::{BufRead, Write},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicI32, Ordering},
    },
};

/// Asks all questions. `None` means that the user does not want to continue.
pub fn ask(session: &Session) -> Result<Option<Choices>> {
    let manifest = &session.package.manifest;
    let mut choices = session.choices.clone();
    let language = Language::new(&choices.language, &manifest.texts);
    let app = &manifest.app;
    let old = session.previous.as_ref().map(|r| r.app.version.as_str());
    let values = [("name", app.name.as_str()), ("version", app.version.as_str()), ("old", old.unwrap_or(""))];
    let (title, text) = match old {
        Some(old) if old == app.version => (Msg::Repair, Msg::RepairText),
        Some(_) => (Msg::UpdateTitle, Msg::UpdateText),
        None => (Msg::WelcomeTitle, Msg::WelcomeText),
    };
    heading(&language.fill(title, &values));
    println!("{}", language.fill(text, &values));

    let new = session.previous.is_none();
    if let Some(license) = manifest.license.as_ref().filter(|_| new) {
        heading(language.get(Msg::LicenseTitle));
        page(license.get(&language.code))?;
        if !yes_no(&language, language.get(Msg::LicenseAccept), false)? {
            return Ok(None);
        }
    }
    if new && manifest.install.scopes.len() > 1 {
        heading(&language.fill(Msg::FolderTitle, &values));
        let choice = |n, msg, text| println!("  {n}) {} – {}", language.get(msg), language.get(text));
        choice(1, Msg::ScopeUser, Msg::ScopeUserText);
        choice(2, Msg::ScopeMachine, Msg::ScopeMachineText);
        let current = if choices.scope == Scope::User { "1" } else { "2" };
        let scope = loop {
            match prompt("", current)?.as_str() {
                "1" => break Scope::User,
                "2" => break Scope::Machine,
                _ => {}
            }
        };
        if scope != choices.scope {
            choices.scope = scope;
            choices.folder = default_folder(manifest, scope)?;
        }
    }
    if new && manifest.install.ask_folder {
        println!();
        loop {
            let folder =
                PathBuf::from(prompt(language.get(Msg::FolderLabel), &choices.folder.to_string_lossy())?);
            if folder.is_absolute() {
                choices.folder = folder;
                break;
            }
            println!("{}", language.get(Msg::ErrorFolder));
        }
    }
    if !manifest.components.is_empty() {
        heading(language.get(Msg::ComponentsTitle));
        let list: Vec<_> = manifest
            .components
            .iter()
            .map(|c| (c.id.as_str(), c.name.get(&language.code), c.required))
            .collect();
        tick(&language, &list, &mut choices.components)?;
    }
    if !manifest.options.is_empty() {
        heading(language.get(Msg::OptionsTitle));
        let list: Vec<_> =
            manifest.options.iter().map(|o| (o.id.as_str(), o.label.get(&language.code), false)).collect();
        tick(&language, &list, &mut choices.options)?;
    }
    let chosen = choices.clone();
    let setting = Setting::new(manifest, &chosen, PathBuf::new());
    let forms = manifest.forms.iter().filter(|f| setting.allows(&f.when));
    let forms: Vec<_> =
        forms.filter(|f| new || !f.questions.iter().all(|q| is_answered(q, &choices))).collect();
    let software: Vec<&str> = requirements::missing(&setting).iter().map(|s| s.name.as_str()).collect();
    for form in forms {
        heading(form.title.get(&language.code));
        if !form.text.is_empty() {
            println!("{}\n", form.text.get(&language.code));
        }
        for question in &form.questions {
            let old = choices.answers.get(&question.id).cloned().unwrap_or_default();
            let answer = answer(&language, question, &old)?;
            choices.answers.insert(question.id.clone(), answer);
        }
    }
    if !software.is_empty() {
        println!("\n{}", language.fill(Msg::SoftwareNeeded, &values));
        software.iter().for_each(|name| println!("  • {name}"));
    }
    let msg = match title {
        Msg::Repair => Msg::Repair,
        Msg::UpdateTitle => Msg::Update,
        _ => Msg::Install,
    };
    println!();
    Ok(yes_no(&language, language.get(msg), true)?.then_some(choices))
}

fn is_answered(question: &Question, choices: &Choices) -> bool {
    question.problem(choices.answers.get(&question.id).map_or("", String::as_str)).is_none()
}

/// Asks until the answer is acceptable.
fn answer(language: &Language, question: &Question, old: &str) -> Result<String> {
    let label = question.label.get(&language.code);
    if question.kind == Kind::Checkbox {
        return Ok(yes_no(language, label.trim_end_matches('?'), old == "true")?.to_string());
    }
    let label = format!("{}:", label.trim_end_matches(':'));
    for (i, choice) in question.choices.iter().enumerate() {
        println!("  {}) {}", i + 1, choice.label.get(&language.code));
    }
    let position = question.choices.iter().position(|c| c.value == old);
    let suggested = position.map_or_else(|| old.to_owned(), |i| (i + 1).to_string());
    loop {
        let given = match question.kind {
            Kind::Password => prompt_secret(&label)?,
            _ => prompt(&label, &suggested)?,
        };
        let number = given.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
        let given = match number.and_then(|n| question.choices.get(n)) {
            Some(choice) => choice.value.clone(),
            None => given,
        };
        match question.problem(&given) {
            None => return Ok(given),
            Some((msg, value)) => println!("{}", language.fill(msg, &[("value", &value)])),
        }
    }
}

/// Like [`prompt`], but nobody can read along.
fn prompt_secret(text: &str) -> Result<String> {
    let hidden = crate::sys::hide_typing();
    let answer = prompt(text, "");
    drop(hidden);
    println!();
    answer
}

/// The question before uninstalling: whether at all, and whether settings go as well.
pub fn ask_to_remove(session: &Session) -> Result<Option<bool>> {
    let manifest = &session.package.manifest;
    let language = Language::new(&session.choices.language, &manifest.texts);
    heading(&language.fill(Msg::UninstallQuestion, &[("name", &manifest.app.name)]));
    println!("{}", language.get(Msg::UninstallText));
    let has_settings = session.previous.as_ref().is_some_and(Record::has_settings);
    let settings = has_settings && yes_no(&language, language.get(Msg::UninstallData), false)?;
    Ok(yes_no(&language, language.get(Msg::Remove), true)?.then_some(settings))
}

/// The question before an update, after everything has been explained.
pub fn confirm(language: &Language) -> Result<bool> {
    yes_no(language, language.get(Msg::Update), true)
}

fn heading(text: &str) {
    println!("\n{text}\n{}", "─".repeat(text.chars().count()));
}

/// Shows long texts in portions.
fn page(text: &str) -> Result<()> {
    for (i, line) in text.lines().flat_map(|l| wrap(l, 78)).enumerate() {
        if i > 0 && i % 22 == 0 {
            prompt("…", "")?;
        }
        println!("{line}");
    }
    println!();
    Ok(())
}

fn wrap(line: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in line.split(' ') {
        let current = lines.last_mut().expect("never empty");
        if !current.is_empty() && current.chars().count() + word.chars().count() >= width {
            lines.push(word.to_owned());
        } else {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
    }
    lines
}

fn prompt(text: &str, default: &str) -> Result<String> {
    if !text.is_empty() {
        print!("{text} ");
    }
    if !default.is_empty() {
        print!("[{default}] ");
    }
    print!("> ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line)? == 0 {
        bail!("there is nobody to answer; use --silent to install without questions");
    }
    let line = line.trim();
    Ok(if line.is_empty() { default.to_owned() } else { line.to_owned() })
}

fn yes_no(language: &Language, text: &str, default: bool) -> Result<bool> {
    let first = |msg| language.get(msg).chars().next().unwrap_or('?').to_lowercase().to_string();
    let (yes, no) = (first(Msg::Yes), first(Msg::No));
    let hint =
        if default { format!("{}/{no}", yes.to_uppercase()) } else { format!("{yes}/{}", no.to_uppercase()) };
    loop {
        let answer = prompt(&format!("{text}? ({hint})"), "")?.to_lowercase();
        match answer.as_str() {
            "" => return Ok(default),
            // English works in every language.
            a if a.starts_with(&yes) || a == "y" || a == "yes" => return Ok(true),
            a if a.starts_with(&no) || a == "n" || a == "no" => return Ok(false),
            _ => {}
        }
    }
}

/// A list in which numbers switch entries on and off.
fn tick(language: &Language, items: &[(&str, &str, bool)], chosen: &mut BTreeSet<String>) -> Result<()> {
    loop {
        for (i, (id, name, required)) in items.iter().enumerate() {
            let mark = if *required || chosen.contains(*id) { "x" } else { " " };
            let note = if *required { format!(" ({})", language.get(Msg::Required)) } else { String::new() };
            println!("  {}) [{mark}] {name}{note}", i + 1);
        }
        let answer = prompt(&format!("1–{} / Enter", items.len()), "")?;
        if answer.is_empty() {
            return Ok(());
        }
        for number in answer.split([' ', ',']).filter_map(|n| n.parse::<usize>().ok()) {
            if let Some((id, _, false)) = number.checked_sub(1).and_then(|i| items.get(i))
                && !chosen.remove(*id)
            {
                chosen.insert((*id).to_owned());
            }
        }
        println!();
    }
}

/// A progress line that is rewritten in place.
pub struct Line {
    percent: AtomicI32,
    language: Language,
    about: Mutex<String>,
}

impl Line {
    pub fn new(language: Language) -> Self {
        Line { percent: AtomicI32::new(-1), language, about: Mutex::default() }
    }

    pub fn end(&self) {
        if self.percent.load(Ordering::Relaxed) >= 0 {
            println!();
        }
    }
}

impl Observer for Line {
    fn stage(&self, stage: Stage) {
        let msg = match stage {
            Stage::Download => Msg::WorkDownload,
            Stage::Software => Msg::WorkSoftware,
            _ => return,
        };
        let name = self.about.lock().unwrap_or_else(|e| e.into_inner()).clone();
        println!("{}", self.language.fill(msg, &[("name", &name)]));
    }

    fn about(&self, name: &str) {
        name.clone_into(&mut self.about.lock().unwrap_or_else(|e| e.into_inner()));
    }

    fn progress(&self, done: u64, total: u64) {
        // How much there is to download may be unknown.
        if total == 0 && done > 0 {
            return;
        }
        let percent = (done * 100).checked_div(total).unwrap_or(100).min(100) as i32;
        if self.percent.swap(percent, Ordering::Relaxed) != percent {
            let filled = percent as usize * 40 / 100;
            let (full, empty) = ("█".repeat(filled), "░".repeat(40 - filled));
            print!("\r[{full}{empty}] {percent:3} %  {} ", self.language.size(done));
            let _ = std::io::stdout().flush();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_lines_are_wrapped_at_words() {
        assert_eq!(super::wrap("aa bb cc", 6), ["aa bb", "cc"]);
        assert_eq!(super::wrap("", 6), [""]);
        assert_eq!(super::wrap("averylongword x", 6), ["averylongword", "x"]);
    }
}
