//! All settings of a project file: their names, explanations and places in the Studio.

use crate::lang::t;
use installwerk_builder::project::{self, Setting};
use installwerk_ui::icons::Icon;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Area {
    App,
    Files,
    Installation,
    Integration,
    Appearance,
    Build,
}

impl Area {
    pub const ALL: [Area; 6] =
        [Area::App, Area::Files, Area::Installation, Area::Integration, Area::Appearance, Area::Build];

    pub fn name(self) -> &'static str {
        match self {
            Area::App => t("App"),
            Area::Files => t("Files"),
            Area::Installation => t("Installation"),
            Area::Integration => t("Integration"),
            Area::Appearance => t("Appearance"),
            Area::Build => t("Build"),
        }
    }

    pub fn explanation(self) -> &'static str {
        match self {
            Area::App => t("What your program is called and who it comes from."),
            Area::Files => t("What gets installed and what people can leave out."),
            Area::Installation => t("Who gets the program, where it goes and what people are asked."),
            Area::Integration => t("How your program fits into the system. Add only what you need."),
            Area::Appearance => t("Look, procedure and languages of the installer."),
            Area::Build => t("Turns the project into finished installers, for all systems at once."),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Area::App => Icon::Box,
            Area::Files => Icon::Files,
            Area::Installation => Icon::Install,
            Area::Integration => Icon::Link,
            Area::Appearance => Icon::Brush,
            Area::Build => Icon::Hammer,
        }
    }

    /// Where a setting such as `files[0].from` can be found.
    pub fn of(path: &str) -> Area {
        match path.split(['.', '[']).next().unwrap_or_default() {
            "files" | "components" => Area::Files,
            "install" | "options" | "requirements" | "software" | "pages" => Area::Installation,
            "shortcuts" | "file_types" | "links" | "environment" | "registry" | "services" | "commands" => {
                Area::Integration
            }
            "design" | "texts" => Area::Appearance,
            "build" | "publish" | "signing" => Area::Build,
            _ => Area::App,
        }
    }
}

pub fn settings() -> &'static [Setting] {
    static ALL: OnceLock<Vec<Setting>> = OnceLock::new();
    ALL.get_or_init(project::settings)
}

/// `files[0].from` is the setting `files.from`.
pub fn without_numbers(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut inside = false;
    for c in path.chars() {
        match c {
            '[' => inside = true,
            ']' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// The setting itself or the one it belongs to: `app.name.de` is a part of `app.name`.
pub fn setting(path: &str) -> Option<&'static Setting> {
    let plain = without_numbers(path);
    let mut name = plain.as_str();
    loop {
        if let Some(found) = settings().iter().find(|s| s.path == name) {
            return Some(found);
        }
        name = name.rsplit_once('.')?.0;
    }
}

pub fn help(path: &str) -> &'static str {
    setting(path).map_or("", |s| t(&s.help))
}

/// Explanation of a word that can be chosen.
pub fn help_for_value(path: &str, value: &str) -> &'static str {
    let values = setting(path).map(|s| s.values.as_slice()).unwrap_or_default();
    values.iter().find(|(v, _)| v == value).map_or("", |(_, help)| t(help))
}

/// Short name of a setting for people.
pub fn label(path: &str) -> &'static str {
    let Some(setting) = setting(path) else { return "" };
    let name = setting.path.rsplit('.').next().unwrap_or_default();
    match setting.path.as_str() {
        "app.support" => t("Help address"),
        "app.main" => t("Main program"),
        "app.license" => t("Licence"),
        "files.from" => t("Source"),
        "files.to" => t("Target folder"),
        "files.keep" => t("Belongs to the user"),
        "files.executable" => t("Is a program"),
        "components.required" => t("Always installed"),
        "options.label" => t("Text"),
        "shortcuts.extra" => t("More shortcuts"),
        "shortcuts.extra.name" => t("Text under the icon"),
        "file_types.name" => t("Description"),
        "registry.name" => t("Name of the value"),
        "services.label" => t("Name for people"),
        "services.start" => t("Starts"),
        "commands.undo" => t("When uninstalling"),
        "commands.undo.run" => t("Program when uninstalling"),
        "commands.undo.args" => t("Arguments when uninstalling"),
        "design.style" => t("Procedure"),
        "files.fill" => t("Fill in placeholders"),
        "requirements.software" => t("Common software"),
        "publish.key" => t("Key for updates"),
        "signing.windows" => t("Command for Windows"),
        "signing.macos" => t("Command for macOS"),
        "signing.linux" => t("Command for Linux"),
        "signing.freebsd" => t("Command for FreeBSD"),
        "requirements.deb" => t("Debian packages"),
        "requirements.rpm" => t("RPM packages"),
        "requirements.pacman" => t("Arch packages"),
        "requirements.xbps" => t("Void packages"),
        "requirements.eopkg" => t("Solus packages"),
        "requirements.pisi" => t("PisiLinux packages"),
        "requirements.gpkg" => t("Gentoo packages"),
        "requirements.slackware" => t("Slackware packages"),
        "requirements.apk" => t("Alpine packages"),
        "requirements.pkg" => t("FreeBSD packages"),
        "software.found.path" => t("Recognised by a path"),
        "software.found.command" => t("Recognised by a command"),
        "software.found.registry" => t("Recognised by a registry value"),
        "software.found.version" => t("Oldest version"),
        "software.from" => t("Installer in the project"),
        "software.url" => t("Or its address"),
        "pages.fields.label" => t("Question"),
        "pages.fields.type" => t("Kind of answer"),
        "pages.fields.required" => t("Must be answered"),
        "build.name" => t("File name"),
        _ => match name {
            "app" => t("App"),
            "files" => t("Files"),
            "components" => t("Components"),
            "install" => t("Installation"),
            "options" => t("Options"),
            "requirements" => t("Requirements"),
            "software" => t("Other software"),
            "found" => t("Recognised by"),
            "pages" => t("Pages of your own"),
            "fields" => t("Questions"),
            "windows" => t("Oldest Windows"),
            "macos" => t("Oldest macOS"),
            "glibc" => t("Oldest Linux"),
            "freebsd" => t("Oldest FreeBSD"),
            "memory" => t("Memory"),
            "sha256" => t("Checksum"),
            "title" => t("Heading"),
            "text" => t("Explanation"),
            "help" => t("Explanation"),
            "default" => t("Suggested answer"),
            "min" => t("At least"),
            "max" => t("At most"),
            "choices" => t("Alternatives"),
            "shortcuts" => t("Shortcuts"),
            "file_types" => t("File types"),
            "links" => t("Links"),
            "environment" => t("Terminal"),
            "registry" => t("Registry"),
            "services" => t("Background services"),
            "design" => t("Appearance"),
            "build" => t("Build"),
            "texts" => t("Texts of the installer"),
            "id" => t("ID"),
            "name" => t("Name"),
            "version" => t("Version"),
            "publisher" => t("Publisher"),
            "description" => t("Description"),
            "website" => t("Website"),
            "copyright" => t("Copyright"),
            "icon" => t("Icon"),
            "scope" => t("Installed for"),
            "folder" => t("Installation folder"),
            "ask_folder" => t("Folder can be chosen"),
            "allow_downgrade" => t("Allow older versions"),
            "exclude" => t("Leave out"),
            "rename" => t("New file name"),
            "only" => t("On these systems"),
            "component" => t("Component"),
            "option" => t("Option"),
            "selected" => t("Ticked at the beginning"),
            "menu" => t("Start menu"),
            "desktop" => t("Desktop"),
            "autostart" => t("Start with the computer"),
            "target" => t("Opens"),
            "args" => t("Arguments"),
            "extension" => t("File ending"),
            "open_with" => t("Opened with"),
            "mime" => t("Technical name"),
            "scheme" => t("Beginning of the link"),
            "commands" if setting.path.starts_with("environment") => t("Terminal commands"),
            "commands" => t("Commands"),
            "variables" => t("Environment variables"),
            "key" => t("Key"),
            "value" => t("Value"),
            "program" => t("Program"),
            "run" => t("Program"),
            "on" => t("When"),
            "moment" => t("Moment"),
            "optional" => t("May fail"),
            "theme" => t("Light or dark"),
            "accent" => t("Colour"),
            "banner" => t("Picture at the side"),
            "background" => t("Picture in the disk image"),
            "languages" => t("Languages"),
            "output" => t("Output folder"),
            "targets" => t("Systems"),
            "publish" => t("Publish"),
            "signing" => t("Signatures"),
            "url" if setting.path.starts_with("publish") => t("Address for downloads"),
            "managers" => t("Package managers"),
            "updates" => t("Updates"),
            "news" => t("What is new"),
            "feed" => t("Address for updates"),
            "formats" => t("Forms"),
            "compression" => t("Compression"),
            _ => "",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_a_name_and_an_explanation() {
        for setting in settings() {
            assert_ne!(label(&setting.path), "", "{} has no name in the Studio", setting.path);
            assert_ne!(setting.help, "", "{} has no explanation", setting.path);
        }
        assert!(settings().len() > 80);
    }

    #[test]
    fn parts_belong_to_their_setting() {
        assert_eq!(label("app.name.de"), "Name");
        assert_eq!(label("shortcuts.extra[2].target"), "Opens");
        assert_eq!(label("environment.variables.PATH"), "Environment variables");
        assert_eq!(Area::of("services[0].program"), Area::Integration);
        assert!(help("files[3].from").starts_with("A folder"));
        assert!(!help("files[3].exclude").contains('['), "the notation is only for the file");
        assert!(help_for_value("install.scope", "machine").contains("administrator"));
    }
}
