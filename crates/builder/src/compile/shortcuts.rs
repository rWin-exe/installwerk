//! Entries in menus, on the desktop and among the programs that start by themselves.

use super::{
    Compiler,
    contents::{programs, short},
};
use crate::{
    diagnostic::{Diagnostic, say},
    edit::quoted,
    project::{self, Asked, Offer, Updating},
};
use installwerk_core::{
    Manifest, Os, Text,
    lang::{self, Msg},
    manifest::{self, Place, Shortcut, When},
    placeholder,
    update::Updates,
};

impl Compiler<'_> {
    pub(super) fn shortcuts(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        let main = &project.shortcuts;
        if let Some(target) = m.app.main.clone() {
            let name = Text::from(m.app.name.as_str());
            for (place, offer) in
                [(Place::Menu, main.menu), (Place::Desktop, main.desktop), (Place::Autostart, main.autostart)]
            {
                self.shortcut(m, place, offer, name.clone(), &target, &[], &When::default());
            }
        } else if project.app.main.is_none()
            && *main != (project::Shortcuts { extra: main.extra.clone(), ..Default::default() })
        {
            self.messages.push(
                Diagnostic::warning("shortcuts", say!("shortcuts need a program to open"))
                    .help(say!("choose the main program of the app"))
                    .notation(say!("add main = \"…\" to [app]")),
            );
        } else if project.app.main.is_none() && main.extra.is_empty() {
            let programs = programs(m);
            if let Some(first) = programs.first().map(|p| short(p)) {
                let hint =
                    Diagnostic::hint("app.main", say!("the project does not say which program people start"))
                        .help(say!("the main program gets an entry in the start menu"))
                        .notation(say!("add main = \"…\" to [app]"));
                // With several programs, only the author knows which one it is.
                let fix = (say!("Use \"{}\"", first), quoted(&first));
                self.messages.push(if programs.len() == 1 { hint.fix(fix.0, fix.1) } else { hint });
            }
        }
        for (i, s) in main.extra.iter().enumerate() {
            let field = format!("shortcuts.extra[{i}]");
            let when = project::when(&s.only, &s.component, &s.option);
            self.condition(&when, &field);
            if !when.only.is_empty() && !when.only.iter().any(|p| p.applies_to(self.target)) {
                continue;
            }
            let Some(target) = self.program(m, &s.target, &format!("{field}.target")) else { continue };
            for (place, offer) in
                [(Place::Menu, s.menu), (Place::Desktop, s.desktop), (Place::Autostart, s.autostart)]
            {
                self.shortcut(m, place, offer, s.name.clone(), &target, &s.args, &self.narrow(&when));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn shortcut(
        &mut self,
        m: &mut Manifest,
        place: Place,
        offer: Offer,
        name: Text,
        target: &str,
        args: &[String],
        when: &When,
    ) {
        // macOS lists everything in the applications folder by itself.
        if offer == Offer::Fixed(false) || (self.target.os == Os::Macos && place == Place::Menu) {
            return;
        }
        let mut when = when.clone();
        if let Offer::Asked(asked) = offer {
            let (id, label) = match place {
                Place::Menu => ("shortcut-menu", Msg::OptionMenu),
                Place::Desktop => ("shortcut-desktop", Msg::OptionDesktop),
                Place::Autostart => ("shortcut-autostart", Msg::OptionAutostart),
            };
            if when.option.is_none() {
                when.option = Some(id.into());
                let selected = asked == Asked::Suggested;
                match m.options.iter_mut().find(|o| o.id == id) {
                    Some(option) => option.selected |= selected,
                    None => m.options.push(manifest::Choice {
                        id: id.into(),
                        label: lang::everywhere(label, &m.languages, &m.texts),
                        selected,
                    }),
                }
            }
        }
        m.shortcuts.push(Shortcut { place, name, target: target.into(), args: args.to_vec(), when });
    }

    /// Installed programs look for new versions themselves.
    pub(super) fn updates(&mut self, m: &mut Manifest) {
        let publish = &self.loaded.project.publish;
        let feed = crate::publish::feed(self.loaded).filter(|_| publish.updates != Updating::Off);
        // What is missing is reported once for all systems.
        let (Some(feed), Some(key)) = (feed, publish.key.clone()) else { return };
        m.updates = Some(Updates { feed, key });
        if publish.updates == Updating::Daily {
            let id = "update-check";
            let label = lang::everywhere(Msg::NewsOption, &m.languages, &m.texts);
            m.options.push(manifest::Choice { id: id.into(), label, selected: true });
            m.shortcuts.push(Shortcut {
                place: Place::Autostart,
                name: Text::from(format!("{} Updates", m.app.name).as_str()),
                target: format!("{{{}}}", placeholder::UPDATER),
                args: vec!["--offer-update".into()],
                when: When { option: Some(id.into()), ..Default::default() },
            });
        }
    }
}
