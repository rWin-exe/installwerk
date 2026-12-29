//! Writes the project file for a script that was taken over.

use super::{
    paths::is_program,
    sketch::{Command, Data, Place, Run, Shortcut, Sketch, When},
};
use crate::{
    compile::suggested_id,
    edit::{
        self,
        toml_edit::{Array, DocumentMut, InlineTable, Value},
    },
};
use installwerk_core::{Text, placeholder};

/// Begins the list of everything that needs attention.
pub const REMARKS: &str = "# These parts of ";

pub fn write(sketch: &Sketch, source: &str) -> String {
    let mut d = DocumentMut::new();
    about(&mut d, sketch);
    files(&mut d, sketch);
    parts(&mut d, sketch);
    shortcuts(&mut d, sketch);
    openers(&mut d, sketch);
    system(&mut d, sketch);
    programs(&mut d, sketch);
    build(&mut d, sketch);

    let mut out = format!("# Taken over from {source}. Build it with: installwerk build\n");
    if !sketch.notes.is_empty() {
        out.push_str("# What needs your attention is at the end of this file.\n");
    }
    out += &format!("\n{}", d.to_string().trim_start());
    if !sketch.notes.is_empty() {
        out += &format!("\n{REMARKS}{source} need your attention:\n#\n");
        sketch.notes.iter().for_each(|note| comment(&mut out, ["# -", "#  "], &note.to_string()));
    }
    if let Some(command) = old_version(sketch) {
        out.push('\n');
        let text = "People who already have the program would see it twice in the list of installed programs, because it \
                    was installed by another installer. This command removes the old one first, with everything that it \
                    has installed. Try it before you publish it: settings are lost if they are next to the program.";
        comment(&mut out, ["#", "#"], text);
        out.push_str("#\n");
        command.trim().lines().for_each(|line| out += &format!("# {line}\n"));
    }
    out
}

/// Writes a comment that can be read without scrolling. `starts` are the beginnings of the first and of all other lines.
fn comment(out: &mut String, starts: [&str; 2], text: &str) {
    const WIDTH: usize = 76;
    let mut line = starts[0].to_owned();
    for word in text.split_whitespace() {
        if line.chars().count() + word.chars().count() >= WIDTH && !starts.contains(&line.as_str()) {
            *out += &format!("{line}\n");
            line = starts[1].to_owned();
        }
        line += &format!(" {word}");
    }
    *out += &format!("{line}\n");
}

/// Sets one value of an entry such as `files[0]`.
type Set<'a> = &'a mut dyn FnMut(&str, Value);

/// Adds an entry to a list such as `files`.
fn entry(d: &mut DocumentMut, list: &str, fill: impl FnOnce(Set)) {
    let i = edit::add(d, list);
    fill(&mut |name, value| edit::set(d, &format!("{list}[{i}].{name}"), value));
}

fn about(d: &mut DocumentMut, s: &Sketch) {
    edit::set(d, "app.id", suggested_id(&s.publisher, &s.name));
    let texts = [
        ("name", &s.name),
        ("version", &s.version),
        ("publisher", &s.publisher),
        ("copyright", &s.copyright),
        ("website", &s.website),
        ("support", &s.support),
    ];
    for (name, value) in texts.into_iter().filter(|(_, value)| !value.is_empty()) {
        edit::set(d, &format!("app.{name}"), value.as_str());
    }
    if let Some(description) = &s.description {
        edit::set(d, "app.description", words(description));
    }
    if let Some(main) = &s.main {
        edit::set(d, "app.main", short(main));
    }
    if let Some(icon) = &s.icon {
        edit::set(d, "app.icon", icon.as_str());
    }
    if let Some(license) = &s.license {
        edit::set(d, "app.license", words(license));
    }
    if let Some(scope) = s.scope {
        edit::set(d, "install.scope", scope);
    }
    // The usual folder has the name of the program.
    let usual = format!("{{programs}}/{}", placeholder::escape(&s.name));
    if let Some(folder) = s.folder.as_ref().filter(|folder| **folder != usual) {
        edit::set(d, "install.folder", folder.as_str());
    }
    if s.fixed_folder {
        edit::set(d, "install.ask_folder", false);
    }
}

fn files(d: &mut DocumentMut, s: &Sketch) {
    for file in &s.files {
        entry(d, "files", |set| {
            set("from", file.from.as_str().into());
            if file.to != "{app}" {
                set("to", file.to.as_str().into());
            }
            if let Some(name) = &file.rename {
                set("rename", name.as_str().into());
            }
            if !file.exclude.is_empty() {
                set("exclude", list(&file.exclude));
            }
            if file.keep {
                set("keep", true.into());
            }
            when(&file.when, set);
        });
    }
}

fn parts(d: &mut DocumentMut, s: &Sketch) {
    for part in &s.components {
        entry(d, "components", |set| {
            set("id", part.id.as_str().into());
            set("name", words(&part.name));
            if let Some(description) = &part.description {
                set("description", words(description));
            }
            if part.required {
                set("required", true.into());
            } else if !part.selected {
                set("selected", false.into());
            }
        });
    }
    for part in s.options.iter().filter(|part| s.asked_place(&part.id).is_none()) {
        entry(d, "options", |set| {
            set("id", part.id.as_str().into());
            set("label", words(&part.name));
            if part.selected {
                set("selected", true.into());
            }
        });
    }
}

fn shortcuts(d: &mut DocumentMut, s: &Sketch) {
    // Those of the main program with its own name are single settings.
    let is_usual = |shortcut: &Shortcut| {
        let when = &shortcut.when;
        Some(&shortcut.target) == s.main.as_ref()
            && shortcut.args.is_empty()
            && shortcut.name.variants().iter().all(|name| *name == s.name)
            && when.component.is_none()
            && when.only.is_none()
            && when.option.as_ref().is_none_or(|option| s.asked_place(option).is_some())
    };
    let offer = |shortcut: &Shortcut| -> Value {
        let asked = shortcut.when.option.as_ref().filter(|option| s.asked_place(option).is_some());
        match asked.and_then(|id| s.options.iter().find(|part| part.id == *id)) {
            Some(option) if option.selected => "suggested".into(),
            Some(_) => "optional".into(),
            None => true.into(),
        }
    };
    if s.main.is_some() {
        for (place, name, usual) in [
            (Place::Menu, "menu", Some(true)),
            (Place::Desktop, "desktop", None),
            (Place::Autostart, "autostart", Some(false)),
        ] {
            let found = s.shortcuts.iter().find(|shortcut| shortcut.place == place && is_usual(shortcut));
            let value = found.map_or(false.into(), offer);
            if value.as_bool().is_none() || value.as_bool() != usual {
                edit::set(d, &format!("shortcuts.{name}"), value);
            }
        }
    }
    // The same one in several places is a single entry.
    let mut extra: Vec<Vec<&Shortcut>> = Vec::new();
    for shortcut in s.shortcuts.iter().filter(|shortcut| !is_usual(shortcut)) {
        let same = |others: &&mut Vec<&Shortcut>| {
            Shortcut { place: shortcut.place, ..others[0].clone() } == *shortcut
        };
        match extra.iter_mut().find(same) {
            Some(others) => others.push(shortcut),
            None => extra.push(vec![shortcut]),
        }
    }
    for shortcuts in extra {
        let first = shortcuts[0];
        entry(d, "shortcuts.extra", |set| {
            set("name", words(&first.name));
            let target = if is_program(&first.target) { short(&first.target) } else { &first.target };
            set("target", target.into());
            if !first.args.is_empty() {
                set("args", list(&first.args));
            }
            for (place, name, usual) in [
                (Place::Menu, "menu", true),
                (Place::Desktop, "desktop", false),
                (Place::Autostart, "autostart", false),
            ] {
                let value = shortcuts.iter().find(|s| s.place == place).map_or(false.into(), |s| offer(s));
                if value.as_bool() != Some(usual) {
                    set(name, value);
                }
            }
            let option = first.when.option.clone().filter(|option| s.asked_place(option).is_none());
            when(&When { option, ..first.when.clone() }, set);
        });
    }
}

/// Files and links that the program opens.
fn openers(d: &mut DocumentMut, s: &Sketch) {
    let open_with = |program: &String, set: Set| {
        if Some(program) != s.main.as_ref() {
            set("open_with", short(program).into());
        }
    };
    for t in &s.file_types {
        entry(d, "file_types", |set| {
            set("extension", t.extension.as_str().into());
            set("name", t.name.as_str().into());
            open_with(&t.open_with, set);
            if let Some(mime) = &t.mime {
                set("mime", mime.as_str().into());
            }
            when(&t.when, set);
        });
    }
    for l in &s.links {
        entry(d, "links", |set| {
            set("scheme", l.scheme.as_str().into());
            open_with(&l.open_with, set);
            when(&l.when, set);
        });
    }
}

fn system(d: &mut DocumentMut, s: &Sketch) {
    for program in &s.terminal {
        edit::push(d, "environment.commands", short(program));
    }
    for (name, value) in &s.variables {
        edit::set(d, &format!("environment.variables.{name}"), value.as_str());
    }
    for value in &s.registry {
        entry(d, "registry", |set| {
            set("key", value.key.as_str().into());
            if !value.name.is_empty() {
                set("name", value.name.as_str().into());
            }
            let data = match &value.data {
                Data::Text(text) => text.as_str().into(),
                Data::Number(number) => i64::from(*number).into(),
                Data::List(texts) => list(texts),
            };
            set("value", data);
            when(&value.when, set);
        });
    }
}

fn programs(d: &mut DocumentMut, s: &Sketch) {
    for service in &s.services {
        entry(d, "services", |set| {
            set("name", service.name.as_str().into());
            for (name, value) in [("label", &service.label), ("description", &service.description)] {
                if !value.is_empty() {
                    set(name, value.as_str().into());
                }
            }
            set("program", short(&service.program).into());
            if !service.args.is_empty() {
                set("args", list(&service.args));
            }
            if service.manual {
                set("start", "manual".into());
            }
        });
    }
    s.commands.iter().for_each(|c| entry(d, "commands", |set| command(c, set)));
}

fn command(command: &Command, set: Set) {
    set("run", command.run.program.as_str().into());
    if !command.run.args.is_empty() {
        set("args", list(&command.run.args));
    }
    if command.optional {
        set("optional", true.into());
    }
    if let Some(Run { program, args }) = &command.undo {
        let mut undo = InlineTable::new();
        undo.insert("run", program.as_str().into());
        if !args.is_empty() {
            undo.insert("args", list(args));
        }
        set("undo", undo.into());
    }
    when(&command.when, set);
}

fn build(d: &mut DocumentMut, s: &Sketch) {
    if let Some(windows) = &s.windows {
        edit::set(d, "requirements.windows", windows.as_str());
    }
    if !s.software.is_empty() {
        edit::set(d, "requirements.software", list(&s.software));
    }
    if let Some(theme) = s.theme {
        edit::set(d, "design.theme", theme);
    }
    // A single language most often means that nobody has thought about others. Installwerk offers all that it knows.
    if s.languages.len() > 1 {
        edit::set(d, "design.languages", list(&s.languages));
    }
    if let Some(output) = &s.output {
        edit::set(d, "build.output", output.as_str());
    }
    if let Some(name) = &s.file_name {
        edit::set(d, "build.name", name.as_str());
    }
    edit::set(d, "build.targets", s.targets.iter().copied().collect::<Array>());
    if s.fast {
        edit::set(d, "build.compression", "fast");
    }
}

/// A command that removes the program of the old installer. Windows knows where its uninstaller is.
fn old_version(s: &Sketch) -> Option<String> {
    let old = s.old.as_ref()?;
    let roots: &[&str] = match s.scope {
        Some("user") => &["HKCU:\\Software"],
        Some("machine") => &["HKLM:\\Software", "HKLM:\\Software\\WOW6432Node"],
        _ => &["HKCU:\\Software", "HKLM:\\Software", "HKLM:\\Software\\WOW6432Node"],
    };
    let key = old.key.replace('\'', "''");
    let key = |root: &&str| format!("'{root}\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{key}'");
    let script = format!(
        "Get-ItemProperty -LiteralPath {} -ErrorAction Ignore | ForEach-Object {{ Start-Process -Wait \
         $_.UninstallString.Trim([char]34) '{}' }}",
        roots.iter().map(key).collect::<Vec<_>>().join(", "),
        old.args
    );
    let mut d = DocumentMut::new();
    entry(&mut d, "commands", |set| {
        set("run", "powershell".into());
        set("args", list(&["-NoProfile".into(), "-Command".into(), placeholder::escape(&script)]));
        set("on", "install".into());
        set("moment", "before".into());
        set("optional", true.into());
        set("only", "windows".into());
    });
    Some(d.to_string())
}

fn when(when: &When, set: Set) {
    if let Some(only) = when.only {
        set("only", only.into());
    }
    if let Some(component) = &when.component {
        set("component", component.as_str().into());
    }
    if let Some(option) = &when.option {
        set("option", option.as_str().into());
    }
}

fn words(text: &Text) -> Value {
    match text {
        Text::Same(text) => text.as_str().into(),
        Text::PerLanguage(texts) => {
            let mut table = InlineTable::new();
            for (code, text) in texts {
                table.insert(code, text.as_str().into());
            }
            table.into()
        }
    }
}

fn list(texts: &[String]) -> Value {
    Value::Array(texts.iter().map(String::as_str).collect())
}

/// Endings are found by themselves, also for other systems.
fn short(program: &str) -> &str {
    program.strip_suffix(".exe").or_else(|| program.strip_suffix(".EXE")).unwrap_or(program)
}
