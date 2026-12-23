//! Files that describe a program to Linux desktops and to systemd. Installers and packages for package
//! managers use the same ones.

use crate::{
    Manifest, Text,
    lang::{self, Msg},
    manifest::{FileType, Place, Service, When},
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
            localized(&mut line, "Name", &lang::everywhere(Msg::Remove, &m.languages));
            line("Exec", &quote(uninstaller));
        }
        Ok(out)
    }

    /// Description of a background service. `user` services only run while somebody is logged in.
    pub fn unit(&self, service: &Service, user: bool) -> Result<String> {
        let args = service.args.iter().map(|a| (self.fill)(a));
        let command: Vec<String> = std::iter::once((self.fill)(&service.target))
            .chain(args)
            .map(|part| {
                Ok(format!("\"{}\"", part?.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%")))
            })
            .collect::<Result<_>>()?;
        Ok(format!(
            "[Unit]\nDescription={}\n\n[Service]\nExecStart={}\nRestart=on-failure\n\n[Install]\nWantedBy={}\n",
            service.label,
            command.join(" "),
            if user { "default.target" } else { "multi-user.target" }
        ))
    }
}

/// Protects a text from the shell.
pub fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn mime_file(types: &[&FileType]) -> String {
    let safe =
        |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n",
    );
    for t in types {
        out.push_str(&format!("  <mime-type type=\"{}\">\n", safe(&t.mime)));
        out.push_str(&format!("    <comment>{}</comment>\n", safe(t.name.get("en"))));
        if let Text::PerLanguage(names) = &t.name {
            for (code, name) in names.iter().filter(|(c, _)| *c != "en") {
                out.push_str(&format!("    <comment xml:lang=\"{code}\">{}</comment>\n", safe(name)));
            }
        }
        out.push_str(&format!("    <glob pattern=\"*.{}\"/>\n  </mime-type>\n", safe(&t.extension)));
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
            line(&format!("{key}[{}]", code.replace('-', "_")), value);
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
        let layout = Layout {
            manifest: &m,
            share: "/usr/share".into(),
            autostart: "/etc/xdg/autostart".into(),
            desktop: None,
            icon: false,
            uninstaller: None,
            language: "en",
            fill: &|t| Ok(t.replace("{app}", "/opt/notes")),
            allows: &|_| true,
        };
        let files = layout.files().unwrap();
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
