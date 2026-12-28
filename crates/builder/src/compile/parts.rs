//! Components, options and the conditions that depend on them.

use super::Compiler;
use crate::{
    diagnostic::{Diagnostic, say, similar},
    edit::quoted,
    project,
};
use installwerk_core::{
    Manifest,
    manifest::{self, When},
};
use std::collections::BTreeSet;

impl Compiler<'_> {
    /// Components and options.
    pub(super) fn parts(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        let ids = project.components.iter().enumerate().map(|(i, c)| (format!("components[{i}].id"), &c.id));
        let ids =
            ids.chain(project.options.iter().enumerate().map(|(i, o)| (format!("options[{i}].id"), &o.id)));
        let mut seen = BTreeSet::new();
        for (field, id) in ids {
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                self.messages.push(
                    Diagnostic::error(field, say!("\"{}\" cannot be used as short name", id))
                        .help(say!("use letters, digits and hyphens, for example \"docs\"")),
                );
            } else if !seen.insert(id.as_str()) {
                self.messages.push(Diagnostic::error(field, say!("\"{}\" is used twice", id)));
            }
        }
        m.components = project
            .components
            .iter()
            .map(|c| manifest::Component {
                id: c.id.clone(),
                name: c.name.clone(),
                description: c.description.clone().unwrap_or_default(),
                required: c.required,
                selected: c.selected || c.required,
            })
            .collect();
        m.options = project
            .options
            .iter()
            .map(|o| manifest::Choice { id: o.id.clone(), label: o.label.clone(), selected: o.selected })
            .collect();
    }

    /// Checks the names used in conditions.
    pub(super) fn condition(&mut self, when: &When, field: &str) {
        let project = &self.loaded.project;
        let components: Vec<&str> = project.components.iter().map(|c| c.id.as_str()).collect();
        let options: Vec<&str> = project.options.iter().map(|o| o.id.as_str()).collect();
        for (kind, name, known) in
            [("component", &when.component, components), ("option", &when.option, options)]
        {
            let Some(name) = name else { continue };
            if known.contains(&name.as_str()) {
                continue;
            }
            let message = if kind == "component" {
                say!("there is no component called \"{}\"", name)
            } else {
                say!("there is no option called \"{}\"", name)
            };
            let d = Diagnostic::error(format!("{field}.{kind}"), message);
            self.messages.push(match similar(name, known.iter().copied()) {
                Some(best) => {
                    d.help(say!("did you mean \"{}\"?", best)).fix(say!("Use \"{}\"", best), quoted(best))
                }
                None => d.notation(say!("add a section [[{}s]] with id = \"{}\"", kind, name)),
            });
        }
    }

    /// The condition of an entry, or nothing if it is not meant for this system.
    pub(super) fn applies(
        &mut self,
        field: &str,
        only: &project::Systems,
        component: &Option<String>,
        option: &Option<String>,
    ) -> Option<When> {
        let when = project::when(only, component, option);
        self.condition(&when, field);
        let fits = when.only.is_empty() || when.only.iter().any(|p| p.applies_to(self.target));
        fits.then(|| self.narrow(&when))
    }

    /// Drops the system from a condition when the target already answers it.
    pub(super) fn narrow(&self, when: &When) -> When {
        let decided = self.target.arch.is_some() || when.only.iter().any(|p| p.arch.is_none());
        When { only: if decided { Vec::new() } else { when.only.clone() }, ..when.clone() }
    }

    /// Components without any files for this system would only confuse people.
    pub(super) fn unused_parts(&mut self, m: &mut Manifest) {
        let whens = || {
            let entries = m.entries.iter().map(|e| &e.when).chain(m.shortcuts.iter().map(|s| &s.when));
            let types = m.file_types.iter().map(|t| &t.when).chain(m.url_schemes.iter().map(|s| &s.when));
            let registry = m.registry.iter().map(|r| &r.when).chain(m.services.iter().map(|s| &s.when));
            let needs =
                m.forms.iter().map(|f| &f.when).chain(m.requirements.software.iter().map(|s| &s.when));
            entries.chain(types).chain(registry).chain(needs).chain(m.commands.iter().map(|c| &c.when))
        };
        let components: BTreeSet<String> = whens().filter_map(|w| w.component.clone()).collect();
        let options: BTreeSet<String> = whens().filter_map(|w| w.option.clone()).collect();
        // Entries may be wrong or meant for another system; they still name the component.
        let p = &self.loaded.project;
        let mut named: Vec<&Option<String>> = p.files.iter().map(|e| &e.component).collect();
        named.extend(p.shortcuts.extra.iter().map(|e| &e.component));
        named.extend(p.file_types.iter().map(|e| &e.component));
        named.extend(p.links.iter().map(|e| &e.component));
        named.extend(p.registry.iter().map(|e| &e.component));
        named.extend(p.services.iter().map(|e| &e.component));
        named.extend(p.commands.iter().map(|e| &e.component));
        named.extend(p.software.iter().map(|e| &e.component));
        named.extend(p.pages.iter().map(|e| &e.component));
        let named: BTreeSet<&String> = named.into_iter().flatten().collect();
        for (i, c) in p.components.iter().enumerate() {
            if !named.contains(&c.id) && !c.id.is_empty() {
                self.messages.push(
                    Diagnostic::warning(
                        format!("components[{i}]"),
                        say!("the component \"{}\" is not used anywhere", c.id),
                    )
                    .help(say!("choose it at the files, shortcuts, commands or other entries it belongs to"))
                    .notation(say!("add component = \"{}\" to an entry", c.id)),
                );
            }
        }
        m.components.retain(|c| components.contains(&c.id));
        m.options.retain(|o| options.contains(&o.id));
    }
}
