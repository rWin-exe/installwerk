//! What the program adds to the system besides its files.

use super::{
    Compiler,
    names::{slug, some},
};
use crate::{
    diagnostic::{Diagnostic, say},
    project::{self, PerSystem},
};
use installwerk_core::{
    Manifest, Os,
    manifest::{self, RegistryData, When},
    placeholder,
};

impl Compiler<'_> {
    /// File types, links, environment, registry, services and commands.
    pub(super) fn integration(&mut self, m: &mut Manifest) {
        self.file_types(m);
        self.links(m);
        self.commands_in_terminal(m);
        self.variables(m);
        if self.target.os == Os::Windows {
            self.registry(m);
        }
        self.services(m);
        self.commands(m);
    }

    /// Endings of files that the program opens.
    fn file_types(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        let main = m.app.main.clone();
        for (i, t) in project.file_types.iter().enumerate() {
            let field = format!("file_types[{i}]");
            let Some(when) = self.applies(&field, &t.only, &t.component, &t.option) else { continue };
            let extension = t.extension.trim_start_matches('.').to_lowercase();
            if extension.is_empty()
                || !extension.chars().all(|c| c.is_ascii_alphanumeric() || "_+-".contains(c))
            {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.extension"),
                        say!("\"{}\" is not a file ending", t.extension),
                    )
                    .help(say!("write only the part behind the last dot, for example \"note\"")),
                );
            }
            let mime = t.mime.clone().unwrap_or_else(|| {
                format!("application/x-{}-{extension}", some(slug(&project.app.name), "file"))
            });
            let Some(target) = self.opener(m, &t.open_with, &main, &when, &field) else { continue };
            m.file_types.push(manifest::FileType { extension, name: t.name.clone(), mime, target, when });
        }
    }

    /// Kinds of web addresses that the program opens.
    fn links(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        let main = m.app.main.clone();
        for (i, l) in project.links.iter().enumerate() {
            let field = format!("links[{i}]");
            let Some(when) = self.applies(&field, &l.only, &l.component, &l.option) else { continue };
            let scheme = l.scheme.trim_end_matches("://").trim_end_matches(':').to_lowercase();
            let valid = scheme.starts_with(|c: char| c.is_ascii_lowercase())
                && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c));
            if !valid {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.scheme"),
                        say!("\"{}\" cannot be used for links", l.scheme),
                    )
                    .help(say!("use letters, digits and hyphens, for example \"acme-notes\"")),
                );
            } else if ["http", "https", "file", "mailto", "ftp", "tel", "javascript", "data"]
                .contains(&scheme.as_str())
            {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.scheme"),
                        say!("\"{}\" belongs to other programs", scheme),
                    )
                    .help(say!("choose a name of your own, for example \"acme-notes\"")),
                );
            }
            let Some(target) = self.opener(m, &l.open_with, &main, &when, &field) else { continue };
            m.url_schemes.push(manifest::UrlScheme { scheme, target, when });
        }
    }

    /// Programs that people start by their name.
    fn commands_in_terminal(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        for (i, command) in project.environment.commands.iter().enumerate() {
            let field = format!("environment.commands[{i}]");
            let Some(target) = self.program(m, command, &field) else { continue };
            let name = placeholder::readable(target.rsplit('/').next().unwrap_or(&target));
            let endings = [".exe", ".bat", ".cmd"];
            let name = endings.iter().fold(name.as_str(), |n, e| n.strip_suffix(e).unwrap_or(n));
            m.terminal.push(manifest::Terminal {
                name: name.to_owned(),
                target: target.clone(),
                when: When::default(),
            });
        }
    }

    /// Variables that other programs can read.
    fn variables(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        for (name, value) in &project.environment.variables {
            let field = format!("environment.variables.{name}");
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                self.messages.push(
                    Diagnostic::error(&field, say!("\"{}\" cannot be the name of a variable", name))
                        .help(say!("use letters, digits and underscores, for example ACME_HOME")),
                );
            }
            if name.eq_ignore_ascii_case("PATH") {
                self.messages.push(
                    Diagnostic::error(&field, say!("PATH must not be replaced"))
                        .help(say!("add your programs to the terminal commands instead"))
                        .notation(say!("list them in environment.commands")),
                );
            }
            self.refuse_passwords(&field, [value]);
            let value = self.fill(value, &field);
            m.variables.push(manifest::Variable { name: name.clone(), value, when: When::default() });
        }
    }

    /// Values in the registry of Windows.
    fn registry(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        for (i, r) in project.registry.iter().enumerate() {
            let field = format!("registry[{i}]");
            let when = project::when(&project::Systems::default(), &r.component, &r.option);
            self.condition(&when, &field);
            let key = r.key.replace('/', "\\").trim_matches('\\').to_owned();
            let root = key.split('\\').next().unwrap_or_default();
            if root.to_uppercase().starts_with("HK") && !["HKCU", "HKLM"].contains(&root) {
                self.messages.push(
                    Diagnostic::error(format!("{field}.key"), say!("\"{}\" is not possible here", root))
                        .help(say!("start with HKCU\\, HKLM\\ or directly with Software\\")),
                );
            }
            if root == "HKLM" && project.install.scope != project::Scope::Machine {
                self.messages.push(
                    Diagnostic::error(format!("{field}.key"), say!("HKLM needs administrator rights"))
                        .help(say!(
                            "leave the beginning out, so that the key fits whoever the program is installed for, or install for everyone"
                        ))
                        .notation(say!("set scope = \"machine\" in the section [install]")),
                );
            }
            // Only what belongs to one person is hidden from the others.
            if root != "HKCU" && project.install.scope != project::Scope::User {
                let texts: Vec<&String> = match &r.value {
                    RegistryData::Text(text) => vec![text],
                    RegistryData::List(list) => list.iter().collect(),
                    RegistryData::Number(_) => Vec::new(),
                };
                self.refuse_passwords(&format!("{field}.value"), texts);
            }
            let data = match &r.value {
                RegistryData::Text(t) => RegistryData::Text(self.fill(t, &format!("{field}.value"))),
                RegistryData::List(l) => {
                    RegistryData::List(l.iter().map(|t| self.fill(t, &format!("{field}.value"))).collect())
                }
                RegistryData::Number(n) => RegistryData::Number(*n),
            };
            m.registry.push(manifest::RegistryValue { key, name: r.name.clone(), data, when });
        }
    }

    /// Programs that run in the background.
    fn services(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        for (i, s) in project.services.iter().enumerate() {
            let field = format!("services[{i}]");
            let Some(when) = self.applies(&field, &s.only, &s.component, &s.option) else { continue };
            if s.name.is_empty() || !s.name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.name"),
                        say!("\"{}\" cannot be the name of a service", s.name),
                    )
                    .help(say!("use letters, digits and hyphens, for example \"acme-sync\"")),
                );
            }
            // Packages for package managers are always installed for everyone.
            let formats = &project.build.formats;
            let installer = formats.is_empty() || formats.contains(&project::Format::Installer);
            let strict = match self.target.os {
                Os::Windows => true,
                Os::Freebsd => installer,
                Os::Macos | Os::Linux => false,
            };
            if strict && project.install.scope != project::Scope::Machine {
                let system = self.target.os.label();
                self.messages.push(
                    Diagnostic::error(
                        &field,
                        say!("{} allows background services only with administrator rights", system),
                    )
                    .help(say!("install the program for everyone"))
                    .notation(say!("set scope = \"machine\" in the section [install]")),
                );
            }
            self.refuse_passwords(&format!("{field}.args"), &s.args);
            let Some(target) = self.program(m, &s.program, &format!("{field}.program")) else { continue };
            m.services.push(manifest::Service {
                name: s.name.clone(),
                label: some(s.label.clone(), &s.name),
                description: s.description.clone(),
                target,
                args: self.fill_all(&s.args, &format!("{field}.args")),
                automatic: s.start == project::Start::Automatic,
                when,
            });
        }
    }

    /// What is run besides copying files.
    fn commands(&mut self, m: &mut Manifest) {
        let project = &self.loaded.project;
        for (i, c) in project.commands.iter().enumerate() {
            let field = format!("commands[{i}]");
            let Some(when) = self.applies(&field, &c.only, &c.component, &c.option) else { continue };
            let before = c.moment == project::Moment::Before;
            let Some(run) = self.command(m, &c.run, &c.args, &field) else { continue };
            if before && run.program.starts_with("{app}/") {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.moment"),
                        say!("your own programs do not exist before the files are copied"),
                    )
                    .help(say!("run it after the files are copied, or use a program of the system")),
                );
            }
            if c.args.iter().any(|a| self.mentions_password(a)) {
                self.messages.push(
                    Diagnostic::warning(
                        format!("{field}.args"),
                        say!("others on the computer can see this password while the program runs"),
                    )
                    .help(say!("the program could read it from a file in which placeholders are filled in"))
                    .notation(say!("use a section [[files]] with fill = true")),
                );
            }
            if c.undo.iter().flat_map(|u| &u.args).any(|a| self.mentions_password(a)) {
                self.messages.push(
                    Diagnostic::error(
                        format!("{field}.undo"),
                        say!("a password is not known when uninstalling"),
                    )
                    .help(say!("passwords are never stored, so do without it here")),
                );
            }
            let undo =
                c.undo.as_ref().and_then(|u| self.command(m, &u.run, &u.args, &format!("{field}.undo")));
            let on = match c.on {
                project::Occasion::Both => manifest::Occasion::Both,
                project::Occasion::Install => manifest::Occasion::Install,
                project::Occasion::Upgrade => manifest::Occasion::Upgrade,
            };
            m.commands.push(manifest::Command { run, on, before, optional: c.optional, undo, when });
        }
    }

    /// The program for file types and links.
    pub(super) fn opener(
        &mut self,
        m: &Manifest,
        own: &Option<PerSystem>,
        main: &Option<String>,
        when: &When,
        field: &str,
    ) -> Option<String> {
        if self.target.os == Os::Macos {
            return self.bundle(m, own, main, when, field);
        }
        if let Some(own) = own {
            return self.program(m, own, &format!("{field}.open_with"));
        }
        if main.is_none() && self.loaded.project.app.main.is_none() {
            self.messages.push(
                Diagnostic::error(field, say!("it is not clear which program to open"))
                    .help(say!("choose the main program of the app, or one for this entry"))
                    .notation(say!("add main = \"…\" to [app] or open_with = \"…\" here")),
            );
        }
        main.clone()
    }

    /// A program of the project or, if there is none of that name, one of the system.
    pub(super) fn command(
        &mut self,
        m: &Manifest,
        run: &PerSystem,
        args: &[String],
        field: &str,
    ) -> Option<manifest::Run> {
        let name = run.get(self.target.os)?.to_owned();
        let count = self.messages.len();
        let program = match self.program(m, run, &format!("{field}.run")) {
            Some(program) => program,
            None => {
                self.messages.truncate(count);
                if name.contains('{') { self.path(&name, &format!("{field}.run")) } else { name }
            }
        };
        Some(manifest::Run { program, args: self.fill_all(args, &format!("{field}.args")) })
    }
}
