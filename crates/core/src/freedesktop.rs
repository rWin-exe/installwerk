//! Files that describe a program to the desktops of Linux and FreeBSD, and to whatever starts services there.
//! Installers and packages for package managers use the same ones.

use crate::{
    Manifest, Text,
    lang::{self, Msg},
    manifest::{FileType, Place, Service, When},
    text::escape_xml,
};
use anyhow::Result;

/// Where everything goes. All paths are written with `/`.
pub struct Layout<'a> {
    pub manifest: &'a Manifest,
    /// Folder for shared files, for example `/usr/share`.
    pub share: String,
    pub autostart: String,
    /// Folder for icons on the desktop, if there is one.
    pub desktop: Option<String>,
    /// Whether an icon with the ID as name is installed.
    pub icon: bool,
    /// The program that removes everything. Package managers do that themselves.
    pub uninstaller: Option<String>,
    /// Language for file names that people see.
    pub language: &'a str,
    /// Fills in the placeholders of a path or an argument.
    pub fill: &'a dyn Fn(&str) -> Result<String>,
    pub allows: &'a dyn Fn(&When) -> bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextFile {
    pub path: String,
    pub text: String,
    pub executable: bool,
}

impl Layout<'_> {
    /// Menu entries, icons on the desktop, autostart and the description of file types.
    pub fn files(&self) -> Result<Vec<TextFile>> {
        let m = self.manifest;
        let (id, share) = (&m.app.id, &self.share);
        let mut files = Vec::new();
        let mut add =
            |path: String, text: String, executable| files.push(TextFile { path, text, executable });
        let types: Vec<_> = m.file_types.iter().filter(|t| (self.allows)(&t.when)).collect();
        let schemes: Vec<_> = m.url_schemes.iter().filter(|s| (self.allows)(&s.when)).collect();
        if !types.is_empty() {
            add(format!("{share}/mime/packages/{id}.xml"), mime_file(&types), false);
        }

        // One menu entry for each program; file types and links belong to the entry of their program.
        let shortcuts: Vec<_> = m.shortcuts.iter().filter(|s| (self.allows)(&s.when)).collect();
        let menu = shortcuts.iter().filter(|s| s.place == Place::Menu).map(|s| &s.target);
        let mut targets: Vec<&String> = Vec::new();
        for target in menu.chain(types.iter().map(|t| &t.target)).chain(schemes.iter().map(|s| &s.target)) {
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
        let app_name = Text::from(m.app.name.as_str());
        for (i, target) in targets.into_iter().enumerate() {
            let types = types.iter().filter(|t| t.target == *target).map(|t| t.mime.clone());
            let schemes = schemes.iter().filter(|s| s.target == *target);
            let handled: Vec<String> =
                types.chain(schemes.map(|s| format!("x-scheme-handler/{}", s.scheme))).collect();
            let shortcut = shortcuts.iter().find(|s| s.place == Place::Menu && s.target == *target);
            let (name, args) = shortcut.map_or((&app_name, &[][..]), |s| (&s.name, &s.args[..]));
            let suffix = if i == 0 { String::new() } else { format!("-{}", i + 1) };
            let text = self.entry(name, target, args, &handled, shortcut.is_none())?;
            add(format!("{share}/applications/{id}{suffix}.desktop"), text, false);
        }
        for (i, s) in shortcuts.iter().enumerate() {
            let text = self.entry(&s.name, &s.target, &s.args, &[], false)?;
            let name = s.name.get(self.language).replace('/', "-");
            match (s.place, &self.desktop) {
                (Place::Desktop, Some(desktop)) => add(format!("{desktop}/{name}.desktop"), text, true),
                (Place::Autostart, _) => add(format!("{}/{id}-{i}.desktop", self.autostart), text, false),
                _ => {}
            }
        }
        Ok(files)
    }

    fn entry(
        &self,
        name: &Text,
        target: &str,
        args: &[String],
        mimes: &[String],
        hidden: bool,
    ) -> Result<String> {
        let m = self.manifest;
        let mut out = String::from("[Desktop Entry]\nType=Application\nVersion=1.5\n");
        let mut line = |key: &str, value: &str| out.push_str(&format!("{key}={}\n", escape(value)));
        localized(&mut line, "Name", name);
        localized(&mut line, "Comment", &m.app.description);
        let mut command = quote(&(self.fill)(target)?);
        for arg in args {
            command.push(' ');
            command.push_str(&quote(&(self.fill)(arg)?));
        }
        // The desktop puts files and links here.
        if !mimes.is_empty() {
            command.push_str(" %U");
        }
        line("Exec", &command);
        line("Path", &(self.fill)("{app}")?);
        if self.icon {
            line("Icon", &m.app.id);
        }
        line("Terminal", "false");
        line(if hidden { "NoDisplay" } else { "Categories" }, if hidden { "true" } else { "Utility;" });
        if !mimes.is_empty() {
            line("MimeType", &format!("{};", mimes.join(";")));
        }
        if let Some(uninstaller) = self.uninstaller.as_ref().filter(|_| !hidden) {
            line("Actions", "uninstall;");
            out.push_str("\n[Desktop Action uninstall]\n");
            let mut line = |key: &str, value: &str| out.push_str(&format!("{key}={}\n", escape(value)));
            localized(&mut line, "Name", &lang::everywhere(Msg::Remove, &m.languages, &m.texts));
            line("Exec", &quote(uninstaller));
        }
        Ok(out)
    }

    /// Description of a background service for systemd. `user` services only run while somebody is logged in.
    pub fn unit(&self, service: &Service, user: bool) -> Result<String> {
        let quote = |part: &str| {
            let part =
                part.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('%', "%%");
            format!("\"{part}\"")
        };
        let mut command = quote(&(self.fill)(&service.target)?);
        for arg in &service.args {
            // Behind the program, `$` stands for variables.
            command.push_str(&format!(" {}", quote(&(self.fill)(arg)?.replace('$', "$$"))));
        }
        Ok(format!(
            "[Unit]\nDescription={}\n\n[Service]\nExecStart={command}\nRestart=on-failure\n\n[Install]\nWantedBy={}\n",
            // A backslash at the end would add the next line.
            service.label.replace('\n', " ").replace('%', "%%").trim_end_matches('\\'),
            if user { "default.target" } else { "multi-user.target" }
        ))
    }

    /// Program and arguments of a background service, each of them written for the shell.
    pub fn words(&self, service: &Service) -> Result<Vec<String>> {
        let plain = |c: char| c.is_ascii_alphanumeric() || "/._-=:,+@%".contains(c);
        let word = |part: &String| {
            let part = (self.fill)(part)?;
            Ok(if !part.is_empty() && part.chars().all(plain) { part } else { shell_quote(&part) })
        };
        std::iter::once(&service.target).chain(&service.args).map(word).collect()
    }

    /// Script that starts and stops a background service on FreeBSD. There, `daemon` starts a program again when it
    /// has ended and passes its messages on to the log of the system.
    pub fn rc_script(&self, service: &Service) -> Result<String> {
        let name = rc_name(&service.name);
        let command = self.words(service)?.join(" ");
        let args = format!("-f -S -T {name} -r -P /var/run/{name}.pid -- {command}");
        Ok(format!(
            "#!/bin/sh\n\n\
             # PROVIDE: {name}\n# REQUIRE: LOGIN\n# KEYWORD: shutdown\n\n\
             . /etc/rc.subr\n\n\
             name={name}\ndesc={}\nrcvar={name}_enable\n\
             command=/usr/sbin/daemon\npidfile=/var/run/{name}.pid\ncommand_args={}\n\n\
             load_rc_config $name\n: ${{{name}_enable:=NO}}\n\
             run_rc_command \"$1\"\n",
            shell_quote(&service.label.replace('\n', " ")),
            shell_quote(&args),
        ))
    }
}

/// The name of a service on FreeBSD. It becomes a part of variables, so there are only letters, digits and
/// underscores.
pub fn rc_name(service: &str) -> String {
    let name: String = service.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) { format!("_{name}") } else { name }
}

/// Protects a text from the shell.
pub fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn mime_file(types: &[&FileType]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n",
    );
    for t in types {
        out.push_str(&format!("  <mime-type type=\"{}\">\n", escape_xml(&t.mime)));
        out.push_str(&format!("    <comment>{}</comment>\n", escape_xml(t.name.get("en"))));
        if let Text::PerLanguage(names) = &t.name {
            for (code, name) in names.iter().filter(|(c, _)| *c != "en") {
                out.push_str(&format!("    <comment xml:lang=\"{code}\">{}</comment>\n", escape_xml(name)));
            }
        }
        out.push_str(&format!("    <glob pattern=\"*.{}\"/>\n  </mime-type>\n", escape_xml(&t.extension)));
    }
    out + "</mime-info>\n"
}

fn localized(line: &mut dyn FnMut(&str, &str), key: &str, text: &Text) {
    if text.is_empty() {
        return;
    }
    line(key, text.get("en"));
    if let Text::PerLanguage(all) = text {
        for (code, value) in all.iter().filter(|(c, _)| *c != "en") {
            let name = match code.as_str() {
                "sr-Latn" => "sr@latin".to_owned(),
                code => code.replace('-', "_"),
            };
            line(&format!("{key}[{name}]"), value);
        }
    }
}

/// Quotes one part of a command line as the specification demands.
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '`' | '$' | '\\' => out.extend(['\\', c]),
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out + "\""
}

/// Values must not contain line breaks, and backslashes are doubled.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n").replace(['\r', '\t'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Shortcut;

    #[test]
    fn command_lines_are_quoted_twice() {
        assert_eq!(escape(&quote("/opt/My \"App\"/100%")), r#""/opt/My \\"App\\"/100%%""#);
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
    }

    fn service(label: &str, args: &[&str]) -> Service {
        Service {
            name: "acme-sync".into(),
            label: label.into(),
            description: String::new(),
            target: "{app}/sync".into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            automatic: true,
            when: When::default(),
        }
    }

    fn with_layout<T>(m: &Manifest, app: &str, use_it: impl FnOnce(&Layout) -> T) -> T {
        use_it(&Layout {
            manifest: m,
            share: "/usr/share".into(),
            autostart: "/etc/xdg/autostart".into(),
            desktop: None,
            icon: false,
            uninstaller: None,
            language: "en",
            fill: &|t| Ok(t.replace("{app}", app)),
            allows: &|_| true,
        })
    }

    #[test]
    fn services_for_systemd_get_exactly_their_arguments() {
        let service = service("100 %\nAcme\\", &["$HOME", "50%", "a \"b\"", "c\\d", "two\nlines"]);
        let unit = with_layout(&Manifest::default(), "/opt/$notes", |l| l.unit(&service, false)).unwrap();
        assert!(unit.contains("Description=100 %% Acme\n"), "{unit}");
        let command = r#"ExecStart="/opt/$notes/sync" "$$HOME" "50%%" "a \"b\"" "c\\d" "two\nlines""#;
        assert!(unit.lines().any(|l| l == command), "{unit}");
    }

    #[test]
    fn services_for_freebsd_survive_the_shell() {
        let service = service("It's Acme", &["--quiet", "a b"]);
        let m = Manifest::default();
        let script = with_layout(&m, "/usr/local/lib/notes", |l| l.rc_script(&service)).unwrap();
        for line in [
            "# PROVIDE: acme_sync",
            r"desc='It'\''s Acme'",
            "rcvar=acme_sync_enable",
            r"command_args='-f -S -T acme_sync -r -P /var/run/acme_sync.pid -- /usr/local/lib/notes/sync --quiet '\''a b'\'''",
            ": ${acme_sync_enable:=NO}",
        ] {
            assert!(script.lines().any(|l| l == line), "{line} is missing in {script}");
        }
        assert_eq!(rc_name("7zip.server"), "_7zip_server");
    }

    #[test]
    fn types_and_links_belong_to_the_entry_of_their_program() {
        let mut m = Manifest::default();
        (m.app.id, m.app.name) = ("acme.notes".into(), "Notes".into());
        let always = When::default;
        let target = || "{app}/notes".to_owned();
        for place in [Place::Menu, Place::Desktop] {
            m.shortcuts.push(Shortcut {
                place,
                name: "Notes".into(),
                target: target(),
                args: vec![],
                when: always(),
            });
        }
        m.file_types.push(FileType {
            extension: "note".into(),
            name: "Note".into(),
            mime: "application/x-note".into(),
            target: target(),
            when: always(),
        });
        let files = with_layout(&m, "/opt/notes", |l| l.files()).unwrap();
        let paths: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            ["/usr/share/mime/packages/acme.notes.xml", "/usr/share/applications/acme.notes.desktop"]
        );
        assert!(
            files[1].text.contains("Exec=\"/opt/notes/notes\" %U\nPath=/opt/notes\n"),
            "{}",
            files[1].text
        );
        assert!(
            files[1].text.contains("MimeType=application/x-note;\n") && !files[1].text.contains("uninstall")
        );
    }
}
