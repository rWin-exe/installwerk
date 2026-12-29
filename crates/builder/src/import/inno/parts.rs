//! Components, tasks and all the conditions that decide about an entry.

use super::{Reader, script::Entry, windows_build};
use crate::import::{
    condition::{Truth, condition},
    sketch::{Part, When, short_id},
};
use installwerk_core::Text;

/// Under which conditions an entry applies.
pub struct Condition {
    pub when: When,
    /// Something that can only be decided while installing, in the words of the script.
    pub unclear: Option<String>,
}

impl Reader<'_> {
    pub(super) fn parts(&mut self) {
        const EXCLUSIVE: &str =
            "Only one of these can be chosen in the script. In Installwerk, people can tick all of them";
        let types = self.entries("types");
        let first = types.first().map_or("full", |entry| entry.get("name")).to_lowercase();
        if types.iter().filter(|entry| !entry.flag("iscustom")).count() > 1 {
            let text = "There are no kinds of installation such as \"compact\". People choose the parts themselves, and the first \
                        kind decides what is ticked";
            types.iter().for_each(|entry| self.sketch.note_about(&entry.line, text, entry.get("name")));
        }
        let mut names: Vec<(String, Text)> = Vec::new();
        for entry in self.entries("components") {
            let name = entry.get("name").to_lowercase();
            let Some(condition) = self.condition(&entry) else {
                self.components.insert(name, Truth::Never);
                continue;
            };
            self.explain(&entry.line, &condition, "and always offers this part", &name);
            if entry.flag("exclusive") {
                self.sketch.note_about(&entry.line, EXCLUSIVE, &name);
            }
            let label = self.words(entry.get("description"));
            let parent =
                name.rsplit_once('\\').and_then(|(parent, _)| names.iter().find(|(n, _)| n == parent));
            let mut types = entry.get("types").split_whitespace();
            let part = Part {
                id: short_id(&name, &self.sketch.components),
                description: parent.map(|(_, label)| label.clone()),
                name: label.clone(),
                required: entry.flag("fixed"),
                selected: types.any(|kind| kind.eq_ignore_ascii_case(&first)),
            };
            self.components.insert(name.clone(), Truth::If(part.id.clone()));
            names.push((name, label));
            self.sketch.components.push(part);
        }
        for entry in self.entries("tasks") {
            let name = entry.get("name").to_lowercase();
            let Some(condition) = self.condition(&entry) else {
                self.tasks.insert(name, (Truth::Never, None));
                continue;
            };
            self.explain(&entry.line, &condition, "and always asks this question", &name);
            if entry.flag("exclusive") {
                self.sketch.note_about(&entry.line, EXCLUSIVE, &name);
            }
            let part = Part {
                id: short_id(&name, &self.sketch.options),
                name: self.words(entry.get("description")),
                description: None,
                required: false,
                selected: !entry.flag("unchecked"),
            };
            self.tasks.insert(name, (Truth::If(part.id.clone()), condition.when.component));
            self.sketch.options.push(part);
        }
    }

    /// Finds out when an entry applies. `None`: never.
    pub(super) fn condition(&mut self, entry: &Entry) -> Option<Condition> {
        let mut when = When::default();
        let mut unclear = Vec::new();

        let text = entry.get("components");
        match self.chosen_components(text) {
            Truth::Always => {}
            Truth::Never => return None,
            Truth::If(id) => when.component = Some(id),
            Truth::Unclear => unclear.push(format!("the parts \"{text}\" are chosen")),
        }

        let text = entry.get("tasks");
        let mut needed = None;
        let truth = condition(text, &mut |name| {
            let (truth, component) =
                self.tasks.get(&name.to_lowercase()).cloned().unwrap_or((Truth::Unclear, None));
            needed = component;
            truth
        });
        match truth {
            Truth::Always => {}
            Truth::Never => return None,
            Truth::If(id) => {
                when.option = Some(id);
                // A question about a part is only asked if that part is chosen.
                when.component = when.component.or(needed);
            }
            Truth::Unclear => unclear.push(format!("the tasks \"{text}\" are chosen")),
        }

        let check = entry.get("check");
        match self.system(check) {
            Truth::Always => {}
            Truth::Never => return None,
            Truth::If(system) => when.only = Some(if system == ARM { ARM } else { X64 }),
            Truth::Unclear => unclear.push(format!("\"{check}\" is true")),
        }

        let version = entry.get("minversion");
        if windows_build(version) > 10240 {
            unclear.push(format!("Windows is at least {version}"));
        }
        match entry.get("onlybelowversion") {
            "" => {}
            version if windows_build(version) <= 10240 => return None,
            version => unclear.push(format!("Windows is older than {version}")),
        }
        if entry.has("languages") {
            unclear.push(format!("the language is \"{}\"", entry.get("languages")));
        }
        Some(Condition { when, unclear: (!unclear.is_empty()).then(|| unclear.join(" and ")) })
    }

    fn chosen_components(&self, text: &str) -> Truth {
        let known = |name: &str| self.components.get(&name.to_lowercase()).cloned().unwrap_or(Truth::Unclear);
        let truth = condition(text, &mut |name| known(name));
        if truth != Truth::Unclear {
            return truth;
        }
        // Parts that are always there do not decide anything.
        let is_required = |id: &str| self.sketch.components.iter().any(|part| part.id == id && part.required);
        condition(text, &mut |name| match known(name) {
            Truth::If(id) if is_required(&id) => Truth::Always,
            other => other,
        })
    }

    /// Functions about the computer that Inno Setup brings along.
    fn system(&self, check: &str) -> Truth {
        let targets = &self.sketch.targets;
        let is_for = |system: &'static str| match targets.as_slice() {
            [only] if *only == system => Truth::Always,
            [_] => Truth::Never,
            _ => Truth::If(system.to_owned()),
        };
        let truth = |text: &str| {
            condition(text, &mut |name| match name.to_lowercase().trim_end_matches("()") {
                "is64bitinstallmode" | "iswin64" => Truth::Always,
                "isx64" | "isx64os" | "isx64compatible" => is_for(X64),
                "isarm64" => is_for(ARM),
                "isx86" | "isx86os" => Truth::Never,
                "isadmin" | "isadmininstallmode" | "isadminloggedon" => match self.sketch.scope {
                    Some("machine") => Truth::Always,
                    Some("user") => Truth::Never,
                    _ => Truth::Unclear,
                },
                _ => Truth::Unclear,
            })
        };
        // With two systems, the opposite of one is the other.
        let opposite = check.trim().get(..4).filter(|start| start.eq_ignore_ascii_case("not "));
        match (truth(check), opposite.map(|start| truth(&check.trim()[start.len()..]))) {
            (Truth::Unclear, Some(Truth::If(system))) => {
                Truth::If(if system == ARM { X64 } else { ARM }.to_owned())
            }
            (truth, _) => truth,
        }
    }

    /// Says that something no longer depends on a condition.
    pub(super) fn explain(&mut self, line: &str, condition: &Condition, now: &str, thing: &str) {
        if let Some(unclear) = &condition.unclear {
            let text = format!("Only applies if {unclear}. Installwerk cannot check that {now}");
            self.sketch.note_about(line, text, thing);
        }
    }
}

const X64: &str = "windows-x64";
const ARM: &str = "windows-arm64";
