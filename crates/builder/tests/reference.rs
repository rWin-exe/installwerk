//! The schema and the reference are generated from the comments in `project.rs`. This test keeps them up to
//! date. After a change, run `UPDATE_DOCS=1 cargo test -p installwerk-builder --test reference`.

use installwerk_builder::project::Setting;
use serde_json::Value;
use std::{collections::HashMap, fmt::Write, path::PathBuf};

fn compare(file: &str, expected: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(file);
    if std::env::var_os("UPDATE_DOCS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, expected).unwrap();
    }
    let actual = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(actual == expected, "{file} is outdated; run the tests again with UPDATE_DOCS=1");
}

#[test]
fn schema_is_up_to_date() {
    compare("schema/installwerk.schema.json", &format!("{:#}\n", installwerk_builder::project::schema()));
}

#[test]
fn reference_is_up_to_date() {
    let mut out = String::from(
        "# Project file reference\n\n\
         *Generated from the source code; changes belong into `crates/builder/src/project.rs`.*\n\n\
         A project is a file called `installwerk.toml`. Only `[app]` with a name and a version and one\n\
         `[[files]]` section are required.\n",
    );
    for setting in installwerk_builder::project::settings() {
        let path = &setting.path;
        let depth = path.matches('.').count();
        if depth == 0 || path == "shortcuts.extra" {
            let title = if setting.list { format!("[[{path}]]") } else { format!("[{path}]") };
            let _ =
                write!(out, "\n{} `{title}`\n\n{help}\n", "#".repeat(depth + 2), help = meaning(&setting));
            if path != "texts" {
                out.push_str("\n| Setting | Meaning | Default |\n|---|---|---|\n");
            }
        } else {
            row(&mut out, &setting);
        }
    }
    out.push_str("\n## Folders\n\nPaths on the target computer start with one of these:\n\n| Placeholder | Stands for |\n|---|---|\n");
    for (name, meaning) in installwerk_core::placeholder::FOLDERS {
        let _ = writeln!(out, "| `{{{name}}}` | {meaning} |");
    }
    out.push_str(
        "\n`{name}`, `{version}`, `{publisher}`, `{id}`, `{os}`, `{arch}`, `{target}` and `{env:NAME}` are filled in\n\
         while building. Write `{{` and `}}` for plain braces.\n",
    );
    compare("docs/reference.md", &out);
}

fn german_help() -> HashMap<String, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/studio/lang/de.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// German wording of the second paragraph of a setting's documentation.
fn german_notation(text: &str) -> &str {
    match text {
        "A list: `[\"*.pdb\", \"logs/**\"]`. A name alone counts in every folder, and `./logs` only at the top." => {
            "Eine Liste: `[\"*.pdb\", \"logs/**\"]`. Ein Name allein gilt in jedem Ordner, `./logs` nur ganz oben."
        }
        "A list: `[\"/quiet\", \"/norestart\"]`." => "Eine Liste: `[\"/quiet\", \"/norestart\"]`.",
        "For example `\"10\"`, `\"11 24H2\"` or a build number such as `\"19045\"`." => {
            "Zum Beispiel `\"10\"`, `\"11 24H2\"` oder eine Build-Nummer wie `\"19045\"`."
        }
        "For example `\"windows\"` or `[\"macos\", \"linux-x64\"]`. Default: all." => {
            "Zum Beispiel `\"windows\"` oder `[\"macos\", \"linux-x64\"]`. Standard: alle."
        }
        "For example `[\"en\", \"de\"]`. Default: all that Installwerk knows." => {
            "Zum Beispiel `[\"en\", \"de\"]`. Standard: alle, die Installwerk kennt."
        }
        "For example `[\"installer\", \"portable\", \"deb\"]`. Default: `[\"installer\"]`." => {
            "Zum Beispiel `[\"installer\", \"portable\", \"deb\"]`. Standard: `[\"installer\"]`."
        }
        "For example `[\"notes\"]`." => "Zum Beispiel `[\"notes\"]`.",
        "For example `[\"small\", \"large\"]` or `[{ value = \"s\", label = \"Small\" }]`." => {
            "Zum Beispiel `[\"small\", \"large\"]` oder `[{ value = \"s\", label = \"Small\" }]`."
        }
        "For example `[\"vcredist\", \"dotnet-desktop-10\"]`. Known are `vcredist`, `webview2` and, with any version at the end, `dotnet-10`, `dotnet-desktop-10` and `aspnetcore-10`." => {
            "Zum Beispiel `[\"vcredist\", \"dotnet-desktop-10\"]`. Bekannt sind `vcredist`, `webview2` und, mit beliebiger Version am Ende, `dotnet-10`, `dotnet-desktop-10` und `aspnetcore-10`."
        }
        "For example `[\"windows-x64\", \"macos\", \"linux-x64\"]`." => {
            "Zum Beispiel `[\"windows-x64\", \"macos\", \"linux-x64\"]`."
        }
        "For example `[\"winget\", \"homebrew\"]`. The files are in folders of the same name next to the installers." => {
            "Zum Beispiel `[\"winget\", \"homebrew\"]`. Die Dateien liegen in gleichnamigen Ordnern neben den Installern."
        }
        "For example `codesign --force --options runtime --timestamp --sign \"Developer ID\" \"{file}\"`." => {
            "Zum Beispiel `codesign --force --options runtime --timestamp --sign \"Developer ID\" \"{file}\"`."
        }
        "For example `gpg --batch --detach-sign \"{file}\"`." => {
            "Zum Beispiel `gpg --batch --detach-sign \"{file}\"`."
        }
        "For example `https://acme.example/downloads`. `{version}` is replaced, which suits download pages with a folder for each version." => {
            "Zum Beispiel `https://acme.example/downloads`. `{version}` wird ersetzt; das passt zu Downloadseiten mit einem Ordner je Version."
        }
        "For example `signtool sign /a /fd sha256 /tr http://timestamp.digicert.com /td sha256 \"{file}\"`." => {
            "Zum Beispiel `signtool sign /a /fd sha256 /tr http://timestamp.digicert.com /td sha256 \"{file}\"`."
        }
        "For example `{ ACME_HOME = \"{app}\" }`." => "Zum Beispiel `{ ACME_HOME = \"{app}\" }`.",
        "For example `{ path = \"C:/Acme/driver.dll\" }`, `{ command = \"acme\" }` or `{ registry = \"HKLM\\\\Software\\\\Acme\\\\Version\", version = \"2.1\" }`." => {
            "Zum Beispiel `{ path = \"C:/Acme/driver.dll\" }`, `{ command = \"acme\" }` oder `{ registry = \"HKLM\\\\Software\\\\Acme\\\\Version\", version = \"2.1\" }`."
        }
        "For example `{ run = \"notes\", args = [\"--cleanup\"] }`." => {
            "Zum Beispiel `{ run = \"notes\", args = [\"--cleanup\"] }`."
        }
        "Inside of quotes, every backslash has to be written twice." => {
            "In Anführungszeichen muss jeder Backslash doppelt geschrieben werden."
        }
        "One file or one per language: `{ en = \"license.en.txt\", de = \"license.de.txt\" }`." => {
            "Eine Datei oder eine je Sprache: `{ en = \"license.en.txt\", de = \"license.de.txt\" }`."
        }
        "One file or one per language: `{ en = \"news.en.txt\", de = \"news.de.txt\" }`." => {
            "Eine Datei oder eine je Sprache: `{ en = \"news.en.txt\", de = \"news.de.txt\" }`."
        }
        "Only for `apk`. The libraries that your programs use are found automatically." => {
            "Nur für `apk`. Die Bibliotheken, die deine Programme benutzen, werden automatisch gefunden."
        }
        "Only for `deb`. The common libraries that your programs use are found automatically." => {
            "Nur für `deb`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden."
        }
        "It becomes a little darker or lighter where writing could not be read otherwise." => {
            "Sie wird etwas dunkler oder heller, wo Schrift sonst nicht lesbar wäre."
        }
        "Only for `dmg`. Without one, an arrow in your colour shows where to drag the application." => {
            "Nur für `dmg`. Ohne eines zeigt ein Pfeil in deiner Farbe, wohin die Anwendung gezogen werden muss."
        }
        "Only for `eopkg`. The common libraries that your programs use are found automatically." => {
            "Nur für `eopkg`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden."
        }
        "Only for `pacman`. The common libraries that your programs use are found automatically." => {
            "Nur für `pacman`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden."
        }
        "Only for `gpkg`. The common libraries that your programs use are found automatically." => {
            "Nur für `gpkg`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden."
        }
        "Only for `pisi`. The common libraries that your programs use are found automatically." => {
            "Nur für `pisi`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden."
        }
        "Only for `slackware`, which installs nothing by itself. The package names those that are missing, and also the libraries that your programs use." => {
            "Nur für `slackware`, das nichts von selbst mitinstalliert. Das Paket nennt die fehlenden, ebenso Bibliotheken, die deine Programme benutzen."
        }
        "Only for `pkg`. The libraries that your programs use are found automatically." => {
            "Nur für `pkg`. Die Bibliotheken, die deine Programme benutzen, werden automatisch gefunden."
        }
        "Only for `rpm`. The libraries that your programs use are found automatically." => {
            "Nur für `rpm`. Die Bibliotheken, die deine Programme benutzen, werden automatisch gefunden."
        }
        "Only for `xbps`. The common libraries that your programs use are found automatically." => {
            "Nur für `xbps`. Die üblichen Bibliotheken, die deine Programme benutzen, werden automatisch gefunden."
        }
        "Only needed if the address for downloads contains `{version}`. It is found automatically for download pages of GitHub." => {
            "Nur nötig, wenn die Adresse für Downloads `{version}` enthält. Bei Downloadseiten von GitHub wird sie automatisch gefunden."
        }
        "Per language: `[texts.en]`. The command `installwerk texts` lists all of them." => {
            "Je Sprache: `[texts.en]`. Der Befehl `installwerk texts` listet alle auf."
        }
        "Possible only when `from` is a single file." => "Nur möglich, wenn `from` eine einzelne Datei ist.",
        "The command `installwerk key` creates it." => "Der Befehl `installwerk key` legt ihn an.",
        "The path is relative to the installation folder." => "Der Pfad ist relativ zum Installationsordner.",
        "The project file and the folder with the finished installers are left out automatically." => {
            "Die Projektdatei und der Ordner mit den fertigen Installern bleiben automatisch außen vor."
        }
        "`\"off\"`, `\"manual\"` or `\"daily\"`. A file ending in `.update.json` is written next to the installers; upload it together with them." => {
            "`\"off\"`, `\"manual\"` oder `\"daily\"`. Eine Datei mit der Endung `.update.json` wird neben die Installer geschrieben; lade sie zusammen mit ihnen hoch."
        }
        "`{delete_settings}` becomes `true` or `false`, depending on whether people want to get rid of their settings as well." => {
            "`{delete_settings}` wird zu `true` oder `false`, je nachdem, ob die Leute ihre Einstellungen auch loswerden wollen."
        }
        "" => "",
        other => panic!("missing German notation: {other:?}"),
    }
}

fn german_meaning(setting: &Setting, help: &HashMap<String, String>) -> String {
    let translate = |text: &str| {
        if text.is_empty() {
            String::new()
        } else {
            help.get(text).unwrap_or_else(|| panic!("missing German help: {text:?}")).clone()
        }
    };
    format!("{} {}", translate(&setting.help), german_notation(&setting.notation)).trim_end().to_owned()
}

fn german_row(out: &mut String, setting: &Setting, help: &HashMap<String, String>) {
    let name = setting.path.trim_start_matches("shortcuts.extra.");
    let name = if name == setting.path { setting.path.split_once('.').unwrap().1 } else { name };
    let mut meaning = german_meaning(setting, help).replace('|', "\\|");
    for (word, text) in &setting.values {
        let text = help.get(text).unwrap_or_else(|| panic!("missing German value help: {text:?}"));
        let _ = write!(meaning, "<br>`{word}`: {text}");
    }
    let default = match &setting.default {
        _ if setting.required => "**erforderlich**".into(),
        Value::Null => String::new(),
        Value::String(s) if s.is_empty() => String::new(),
        Value::Array(a) if a.is_empty() => String::new(),
        value => format!("`{value}`"),
    };
    let _ = writeln!(out, "| `{name}` | {meaning} | {default} |");
}

fn german_reference() -> String {
    let help = german_help();
    let mut out = String::from(
        "# Referenz der Projektdatei\n\n\
         *Aus dem Quellcode erzeugt; Änderungen gehören in `crates/builder/src/project.rs`.*\n\n\
         Eine Projektdatei heißt `installwerk.toml`. Nötig sind nur `[app]` mit Name und Version und ein\n\
         Abschnitt `[[files]]`.
",
    );
    for setting in installwerk_builder::project::settings() {
        let path = &setting.path;
        let depth = path.matches('.').count();
        if depth == 0 || path == "shortcuts.extra" {
            let title = if setting.list { format!("[[{path}]]") } else { format!("[{path}]") };
            let meaning = german_meaning(&setting, &help);
            let _ = write!(out, "\n{} `{title}`\n\n{meaning}\n", "#".repeat(depth + 2));
            if path != "texts" {
                out.push_str("\n| Einstellung | Bedeutung | Standard |\n|---|---|---|\n");
            }
        } else {
            german_row(&mut out, &setting, &help);
        }
    }
    out.push_str(
        "\n## Ordner\n\nPfade auf dem Zielcomputer beginnen mit einem dieser Platzhalter:\n\n\
         | Platzhalter | Steht für |\n|---|---|\n",
    );
    for (name, meaning) in installwerk_core::placeholder::FOLDERS {
        let text = help.get(*meaning).unwrap_or_else(|| panic!("missing German folder: {meaning:?}"));
        let _ = writeln!(out, "| `{{{name}}}` | {text} |");
    }
    out.push_str(
        "\n`{name}`, `{version}`, `{publisher}`, `{id}`, `{os}`, `{arch}`, `{target}` und `{env:NAME}` werden\n\
         beim Bauen eingesetzt. Schreibe `{{` und `}}` für einfache geschweifte Klammern.\n",
    );
    out
}

#[test]
fn german_reference_is_up_to_date() {
    compare("docs/de/referenz.md", &german_reference());
}

fn meaning(setting: &Setting) -> String {
    format!("{} {}", setting.help, setting.notation).trim_end().to_owned()
}

fn row(out: &mut String, setting: &Setting) {
    let name = setting.path.trim_start_matches("shortcuts.extra.");
    let name = if name == setting.path { setting.path.split_once('.').unwrap().1 } else { name };
    let mut meaning = meaning(setting).replace('|', "\\|");
    for (word, help) in &setting.values {
        let _ = write!(meaning, "<br>`{word}`: {help}");
    }
    let default = match &setting.default {
        _ if setting.required => "**required**".into(),
        Value::Null => String::new(),
        Value::String(s) if s.is_empty() => String::new(),
        Value::Array(a) if a.is_empty() => String::new(),
        value => format!("`{value}`"),
    };
    let _ = writeln!(out, "| `{name}` | {meaning} | {default} |");
}
