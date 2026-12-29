use super::{about::reflow, *};
use installwerk_core::{container::Content, manifest::Place};
use std::fs;

/// Creates files and a project in a temporary folder and checks it.
fn run(files: &[&str], toml: &str, target: &str) -> (Option<Compiled>, Vec<Diagnostic>) {
    let dir = tempfile::tempdir().unwrap();
    for f in files {
        let path = dir.path().join(f);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("#!{f}")).unwrap();
    }
    let loaded = Loaded::from_text(&dir.path().join("installwerk.toml"), toml.into())
        .unwrap_or_else(|p| panic!("{}", p.diagnostic));
    compile(&loaded, target.parse().unwrap())
}

const APP: &str =
    "[app]\nid = \"acme.notes\"\nname = \"Acme Notes\"\nversion = \"1.0\"\npublisher = \"Acme\"\n";

fn errors(files: &[&str], toml: &str, target: &str) -> String {
    let (compiled, messages) = run(files, toml, target);
    assert!(compiled.is_none(), "should have failed");
    messages
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| {
            let help =
                d.help.iter().chain(&d.notation).map(ToString::to_string).collect::<Vec<_>>().join("; ");
            format!("{}: {} | {help}\n", d.field, d.message)
        })
        .collect()
}

#[test]
fn a_short_project_becomes_a_complete_installer() {
    let toml = format!("{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n");
    let (compiled, messages) = run(&["dist/notes", "dist/lib/a.so"], &toml, "linux-x64");
    assert_eq!(messages, []);
    let m = compiled.unwrap().manifest;
    assert_eq!(m.app.main.as_deref(), Some("{app}/notes"));
    assert_eq!(m.install.user_folder, "{programs}/acme-notes");
    assert_eq!(m.entries.len(), 2);
    let places: Vec<_> = m.shortcuts.iter().map(|s| (s.place, s.when.option.as_deref())).collect();
    assert_eq!(places, [(Place::Menu, None), (Place::Desktop, Some("shortcut-desktop"))]);
    assert_eq!(m.options.len(), 1);
    assert_eq!(m.options[0].label.get("de"), "Symbol auf dem Desktop anlegen");
}

#[test]
fn programs_are_found_by_their_short_name() {
    let toml = format!("{APP}main = \"notes\"\n[[files]]\nfrom = \"dist/{{os}}\"\n");
    let files = ["dist/windows/Notes.exe", "dist/macos/Notes.app/Contents/MacOS/Notes", "dist/linux/notes"];
    for (target, main, folder) in [
        ("windows-x64", "{app}/notes.exe", "{programs}/Acme Notes"),
        ("macos", "{app}/notes.app", "{programs}"),
        ("linux-arm64", "{app}/notes", "{programs}/acme-notes"),
    ] {
        let (compiled, messages) = run(&files, &toml, target);
        let m = compiled.unwrap_or_else(|| panic!("{target}: {messages:?}")).manifest;
        assert_eq!(m.app.main.as_deref(), Some(main));
        assert_eq!(m.install.user_folder, folder);
    }
}

#[test]
fn a_later_section_overrides_an_earlier_one() {
    let toml = format!("{APP}[[files]]\nfrom = \"dist\"\n[[files]]\nfrom = \"dist/app.ini\"\nkeep = true\n");
    let m = run(&["dist/app.ini", "dist/x"], &toml, "linux").0.unwrap().manifest;
    let keep: Vec<_> = m.entries.iter().map(|e| (e.path.as_str(), e.keep)).collect();
    assert_eq!(keep, [("{app}/app.ini", true), ("{app}/x", false)]);
}

#[test]
fn components_without_files_for_a_system_disappear() {
    let toml = format!(
        "{APP}[[files]]\nfrom = \"dist/x\"\n[[files]]\nfrom = \"dist/driver\"\nonly = \"windows\"\ncomponent = \"driver\"\n\
         [[components]]\nid = \"driver\"\nname = \"Driver\"\n"
    );
    let files = ["dist/x", "dist/driver"];
    let get = |target| run(&files, &toml, target).0.unwrap();
    assert_eq!(get("windows").manifest.components.len(), 1);
    assert_eq!(get("windows").groups.len(), 2);
    assert_eq!(get("linux").manifest.components.len(), 0);
    assert_eq!(get("linux").groups.len(), 1);
}

#[test]
fn mistakes_name_the_remedy() {
    let files = ["dist/acme-notes", "dist/b.txt"];
    for (toml, expected) in [
        (format!("{APP}main = \"acme-note\"\n[[files]]\nfrom = \"dist\"\n"), "did you mean \"acme-notes\"?"),
        (format!("{APP}main = \"editor\"\n[[files]]\nfrom = \"dist\"\n"), "programs found: acme-notes"),
        (APP.to_string(), "write a section [[files]]"),
        (format!("{APP}[[files]]\nfrom = \"dist\"\nto = \"bin\"\n"), "write \"{app}/bin\""),
        (format!("{APP}[[files]]\nfrom = \"dist\"\nto = \"{{ap}}/bin\"\n"), "did you mean {app}?"),
        (format!("{APP}[[files]]\nfrom = \"dist\"\nto = \"{{app}}/../x\"\n"), "must not contain \"..\""),
        (format!("{APP}[[files]]\nfrom = \"dist\"\ncomponent = \"docs\"\n"), "id = \"docs\""),
        (
            format!("{APP}icon = \"dist/b.txt\"\n[[files]]\nfrom = \"dist\"\n"),
            "neither a PNG nor an ICO image",
        ),
        (format!("{APP}website = \"acme.example\"\n[[files]]\nfrom = \"dist\"\n"), "starts with https://"),
        (format!("{APP}[[files]]\nfrom = \"dist\"\n[design]\naccent = \"blue\"\n"), "#2f6fed"),
        (format!("{APP}[[files]]\nfrom = \"dist\"\n[design]\nlanguages = [\"xx\"]\n"), "available: en"),
        (format!("{APP}[[files]]\nfrom = \"dist\"\n[texts.en]\nnxt = \"Go\"\n"), "did you mean \"next\"?"),
        (
            format!("{APP}[[files]]\nfrom = \"dist\"\n[install]\nfolder = \"{{app}}/x\"\n"),
            "start with {programs}",
        ),
    ] {
        let found = errors(&files, &toml, "linux");
        assert!(found.contains(expected), "expected {expected:?} in {found}");
    }
}

/// Such a file can only be created on other systems.
#[cfg(unix)]
#[test]
fn names_that_windows_does_not_know_are_reported() {
    let toml = format!("{APP}[[files]]\nfrom = \"dist\"\n");
    let names = errors(&["dist/a:b.txt", "dist/COM2.txt", "dist/lpt9.log"], &toml, "windows");
    for part in ["a:b.txt", "COM2.txt", "lpt9.log"] {
        assert!(names.contains(&format!("Windows does not allow the name \"{part}\"")), "{names}");
    }
    assert!(run(&["dist/com10.txt"], &toml, "windows").0.is_some(), "only COM1 to COM9 are reserved");
}

#[test]
fn components_may_gate_entries_without_files() {
    let toml = format!(
        "{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n[[components]]\nid = \"service\"\nname = \"Service\"\n\
         [[services]]\nname = \"sync\"\nprogram = \"notes\"\ncomponent = \"service\"\n"
    );
    let (compiled, messages) = run(&["dist/notes"], &toml, "linux");
    let compiled = compiled.unwrap_or_else(|| panic!("{messages:?}"));
    assert!(messages.iter().all(|m| m.severity != Severity::Warning), "{messages:?}");
    assert!(compiled.manifest.components.iter().any(|c| c.id == "service"));
    // Some entries are only meant for other systems.
    for entry in [
        "[[registry]]\nkey = \"Software\\\\Acme\"\nvalue = 1\n",
        "[[links]]\nscheme = \"acme\"\nonly = \"windows\"\n",
    ] {
        let toml = format!(
            "{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n[[components]]\nid = \"extra\"\nname = \"Extra\"\n\
             {entry}component = \"extra\"\n"
        );
        assert_eq!(run(&["dist/notes"], &toml, "linux").1, [], "{toml}");
    }
    let unused = format!(
        "{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n[[components]]\nid = \"unused\"\nname = \"Unused\"\n"
    );
    let messages = run(&["dist/notes"], &unused, "linux").1;
    assert!(messages.iter().any(|m| m.message.to_string().contains("is not used anywhere")), "{messages:?}");
}

#[test]
fn a_forgotten_main_program_is_mentioned() {
    let project = format!("{APP}[[files]]\nfrom = \"dist\"\n");
    let hint = |files: &[&str], target: &str| {
        let messages = run(files, &project, target).1;
        messages.into_iter().find(|m| m.field == "app.main").map(|m| m.fix.map(|f| f.value))
    };
    assert_eq!(hint(&["dist/notes.exe", "dist/a.dll"], "windows"), Some(Some("\"notes\"".into())));
    assert_eq!(hint(&["dist/notes.exe", "dist/b.exe"], "windows"), Some(None), "nobody can know which one");
    assert_eq!(hint(&["dist/font.ttf"], "windows"), None, "there is nothing to start");
}

#[test]
fn integration_is_complete_and_checked() {
    let files = ["dist/notes.exe", "dist/notes"];
    let base = format!("{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n");
    let good = format!(
        "{base}[[file_types]]\nextension = \".Note\"\nname = \"Acme note\"\n[[links]]\nscheme = \"acme://\"\n\
         [environment]\ncommands = [\"notes\"]\nvariables = {{ ACME = \"{{app}}/{{version}}\" }}\n\
         [[registry]]\nkey = \"Software/Acme\"\nname = \"Number\"\nvalue = 7\n\
         [[commands]]\nrun = \"notes\"\nargs = [\"--init\"]\nundo = {{ run = \"cleanup-tool\" }}\n"
    );
    for (target, program) in [("windows", "{app}/notes.exe"), ("linux", "{app}/notes")] {
        let (compiled, messages) = run(&files, &good, target);
        let m = compiled.unwrap_or_else(|| panic!("{messages:?}")).manifest;
        assert_eq!((m.file_types[0].extension.as_str(), m.file_types[0].target.as_str()), ("note", program));
        assert_eq!(m.file_types[0].mime, "application/x-acme-notes-note");
        assert_eq!(m.url_schemes[0].scheme, "acme");
        assert_eq!(m.terminal[0].name, "notes");
        assert_eq!(m.variables[0].value, "{app}/1.0");
        assert_eq!(m.registry.len(), usize::from(target == "windows"));
        assert_eq!(m.commands[0].run.program, program);
        assert_eq!(m.commands[0].undo.as_ref().unwrap().program, "cleanup-tool");
    }
    for (extra, expected) in [
        ("[[file_types]]\nextension = \"my file\"\nname = \"x\"\n", "not a file ending"),
        (
            "[[file_types]]\nextension = \"x\"\nname = \"x\"\nopen_with = \"note\"\n",
            "did you mean \"notes\"?",
        ),
        ("[[links]]\nscheme = \"https\"\n", "belongs to other programs"),
        ("[environment]\nvariables = { Path = \"x\" }\n", "list them in environment.commands"),
        ("[environment]\nvariables = { A = \"{ap}\" }\n", "unknown placeholder {ap}"),
        ("[[registry]]\nkey = \"HKLM\\\\Software\"\nvalue = 1\n", "needs administrator rights"),
        ("[[registry]]\nkey = \"HKCR\\\\x\"\nvalue = 1\n", "\"HKCR\" is not possible here"),
        ("[[services]]\nname = \"sync\"\nprogram = \"notes\"\n", "scope = \"machine\""),
        ("[[commands]]\nrun = \"notes\"\nmoment = \"before\"\n", "do not exist before the files are copied"),
    ] {
        let found = errors(&files, &format!("{base}{extra}"), "windows");
        assert!(found.contains(expected), "expected {expected:?} in {found}");
    }
    let service = format!("{base}[[services]]\nname = \"sync\"\nprogram = \"notes\"\n");
    assert!(errors(&files, &service, "freebsd").contains("FreeBSD allows background services only"));
    let package = format!("{service}[build]\nformats = [\"pkg\"]\n");
    assert!(run(&files, &package, "freebsd").0.is_some(), "packages are for everyone");
    assert!(run(&files, &service, "linux").0.is_some());
}

#[test]
fn warns_when_files_would_overwrite_each_other() {
    for (name, targets, format, expected) in [
        // The endings already tell these apart: .exe, .zip and .run, or .zip and .tar.gz.
        ("Acme-{version}", "\"windows-x64\", \"macos\", \"linux-x64\"", "installer", false),
        ("Acme-{version}-{arch}", "\"windows-x64\", \"linux-x64\"", "installer", false),
        ("Acme-{version}", "\"windows-x64\", \"linux-x64\"", "portable", false),
        ("Acme-{version}", "\"linux-x64\", \"freebsd-x64\"", "installer", true),
        ("Acme-{version}", "\"windows-x64\", \"macos\"", "portable", true),
        ("Acme-{version}-{os}", "\"windows-x64\", \"windows-arm64\"", "installer", true),
        ("Acme-{version}-{os}-{arch}", "\"windows-x64\", \"windows-arm64\"", "installer", false),
        ("Acme-{version}-{target}", "\"linux-x64\", \"freebsd-x64\"", "installer", false),
        // Package managers expect certain names.
        ("Acme", "\"linux-x64\", \"linux-arm64\"", "deb", false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("dist")).unwrap();
        fs::write(dir.path().join("dist/tool"), "x").unwrap();
        let build = format!("[build]\ntargets = [{targets}]\nformats = [\"{format}\"]\nname = \"{name}\"\n");
        let toml = format!("{APP}main = \"tool\"\n[[files]]\nfrom = \"dist\"\n{build}");
        let messages = check(&Loaded::from_text(&dir.path().join("installwerk.toml"), toml.clone()).unwrap());
        assert!(messages.iter().all(|m| m.severity != Severity::Error), "{messages:?}");
        let found = messages.iter().any(|m| m.message.to_string().contains("same file name"));
        assert_eq!(found, expected, "{toml}\n{messages:?}");
    }
}

#[test]
fn file_types_and_links_never_stop_a_build_for_macos() {
    let bundle = "main = \"Notes.app\"\n";
    for (file, main, open_with, expected) in [
        // The program is only there on other systems, or nobody has named one.
        ("dist/notes", "main = \"notes\"\n", "open_with = \"viewer\"\n", "needs an application bundle"),
        ("dist/notes", "", "", "needs an application bundle"),
        ("dist/Notes.app/Contents/MacOS/Notes", bundle, "", "has no Contents/Info.plist"),
        ("dist/Notes.app/Contents/Info.plist", bundle, "", "Info.plist of the application cannot be changed"),
    ] {
        for entry in
            ["[[file_types]]\nextension = \"note\"\nname = \"Note\"\n", "[[links]]\nscheme = \"acme\"\n"]
        {
            let toml = format!("{APP}{main}[[files]]\nfrom = \"dist\"\n{entry}{open_with}");
            let (compiled, messages) = run(&[file], &toml, "macos");
            assert!(compiled.is_some(), "{toml}\n{messages:?}");
            assert!(messages.iter().any(|m| m.message.to_string().contains(expected)), "{messages:?}");
        }
    }
}

#[test]
fn choices_of_people_cannot_change_an_application_for_macos() {
    let option = "[[options]]\nid = \"open\"\nlabel = \"Open notes\"\n";
    let part = |more: &str| format!("[[components]]\nid = \"notes\"\nname = \"Notes\"\n{more}");
    for (more, on_files, on_type, expected) in [
        (option.to_owned(), "", "option = \"open\"\n", false),
        (part(""), "", "component = \"notes\"\n", false),
        // The whole application depends on the same choice, or nobody can choose anything.
        (part(""), "component = \"notes\"\n", "component = \"notes\"\n", true),
        (part("required = true\n"), "", "component = \"notes\"\n", true),
        (part(""), "component = \"notes\"\n", "", true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("dist/Notes.app/Contents")).unwrap();
        fs::write(dir.path().join("dist/Notes.app/Contents/Info.plist"), "<plist><dict/></plist>").unwrap();
        let toml = format!(
            "{APP}main = \"Notes.app\"\n[[files]]\nfrom = \"dist\"\n{on_files}{more}\
             [[file_types]]\nextension = \"note\"\nname = \"Note\"\n{on_type}[[links]]\nscheme = \"acme\"\n{on_type}"
        );
        let loaded = Loaded::from_text(&dir.path().join("installwerk.toml"), toml.clone()).unwrap();
        let (compiled, messages) = compile(&loaded, "macos".parse().unwrap());
        let compiled = compiled.unwrap_or_else(|| panic!("{toml}\n{messages:?}"));
        let hints = messages.iter().filter(|m| m.message.to_string().contains("cannot depend on a choice"));
        assert_eq!(hints.count(), if expected { 0 } else { 2 }, "{toml}\n{messages:?}");
        let changed = compiled.groups.iter().flatten().any(|(_, s)| matches!(s.content, Content::Bytes(_)));
        assert_eq!(changed, expected, "{toml}");
        // Nobody is asked about something that makes no difference.
        assert!(compiled.manifest.options.iter().all(|o| o.id != "open"), "{toml}");
    }
}

#[test]
fn macos_bundles_get_file_types_and_links() {
    let project = format!(
        "{APP}main = \"Notes.app\"\n[[files]]\nfrom = \"dist\"\n\
         [[file_types]]\nextension = \"note\"\nname = {{ en = \"Acme note\", de = \"Acme-Notiz\" }}\n\
         [[links]]\nscheme = \"acme-notes\"\n"
    );
    let plist = |extra: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n\t<key>CFBundleName</key>\n\t<string>Notes</string>\n{extra}</dict>\n</plist>\n"
        )
    };
    let dir = tempfile::tempdir().unwrap();
    for (name, data) in [
        ("dist/Notes.app/Contents/Info.plist", plist("")),
        ("dist/Notes.app/Contents/MacOS/Notes", "MZ".into()),
    ] {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }
    let loaded = Loaded::from_text(&dir.path().join("installwerk.toml"), project.clone()).unwrap();
    let (compiled, messages) = compile(&loaded, "macos".parse().unwrap());
    let compiled = compiled.unwrap_or_else(|| panic!("{messages:?}"));
    assert_eq!(messages, []);
    let m = &compiled.manifest;
    assert_eq!(
        (m.file_types[0].extension.as_str(), m.file_types[0].target.as_str()),
        ("note", "{app}/Notes.app")
    );
    assert_eq!(
        (m.url_schemes[0].scheme.as_str(), m.url_schemes[0].target.as_str()),
        ("acme-notes", "{app}/Notes.app")
    );
    let source =
        compiled.groups.iter().flatten().find(|(_, s)| s.name.ends_with("Contents/Info.plist")).unwrap();
    let Content::Bytes(bytes) = &source.1.content else { panic!("Info.plist was not changed") };
    let value = plist::Value::from_reader(std::io::Cursor::new(bytes)).unwrap();
    let dict = value.as_dictionary().unwrap();
    assert_eq!(dict.get("CFBundleName").and_then(plist::Value::as_string), Some("Notes"));
    let types = dict.get("CFBundleDocumentTypes").and_then(plist::Value::as_array).unwrap();
    assert_eq!(types.len(), 1);
    let doc = types[0].as_dictionary().unwrap();
    assert_eq!(doc.get("CFBundleTypeName").and_then(plist::Value::as_string), Some("Acme note"));
    assert!(
        doc.get("CFBundleTypeExtensions")
            .and_then(plist::Value::as_array)
            .unwrap()
            .iter()
            .any(|v| v.as_string() == Some("note"))
    );
    let urls = dict.get("CFBundleURLTypes").and_then(plist::Value::as_array).unwrap();
    assert!(urls.iter().any(|v| {
        v.as_dictionary()
            .and_then(|d| d.get("CFBundleURLSchemes"))
            .and_then(plist::Value::as_array)
            .is_some_and(|a| a.iter().any(|s| s.as_string() == Some("acme-notes")))
    }));

    // A signed application bundle is left untouched. There is only a warning if it lacks something.
    let signed = dir.path().join("dist/Notes.app/Contents/_CodeSignature/CodeResources");
    fs::create_dir_all(signed.parent().unwrap()).unwrap();
    fs::write(signed, "signature").unwrap();
    let info = dir.path().join("dist/Notes.app/Contents/Info.plist");
    fs::write(&info, bytes).unwrap();
    assert_eq!(compile(&loaded, "macos".parse().unwrap()).1, []);
    fs::write(&info, plist("")).unwrap();
    let (compiled, messages) = compile(&loaded, "macos".parse().unwrap());
    assert!(compiled.is_some());
    assert!(messages.iter().any(|m| m.message.to_string().contains("signed")), "{messages:?}");
    let source = compiled
        .unwrap()
        .groups
        .iter()
        .flatten()
        .map(|(_, s)| s)
        .find(|s| s.name.ends_with("Contents/Info.plist"))
        .unwrap()
        .clone();
    assert!(matches!(source.content, Content::File(_)), "signed Info.plist must not be changed");
}

#[test]
fn needs_and_questions_are_complete_and_checked() {
    let files = ["dist/notes.exe", "dist/notes", "dist/server.ini", "redist/driver.exe"];
    let base = format!("{APP}main = \"notes\"\n[[files]]\nfrom = \"dist\"\n");
    let good = format!(
        "{base}[[files]]\nfrom = \"dist/server.ini\"\nfill = true\n\
         [requirements]\nwindows = \"11\"\nmemory = 4\nsoftware = [\"dotnet-desktop-10\"]\n\
         [[software]]\nname = \"Driver\"\nfrom = \"redist/driver.exe\"\nargs = [\"/S\"]\nonly = \"windows\"\n\
         found = {{ registry = \"HKLM\\\\Software\\\\Acme\\\\Version\", version = \"2\" }}\n\
         [[pages]]\ntitle = \"Server\"\n\
         [[pages.fields]]\nid = \"port\"\nlabel = \"Port\"\ntype = \"number\"\ndefault = 8080\nmin = 1\n\
         [[pages.fields]]\nid = \"size\"\nlabel = \"Size\"\ntype = \"choice\"\nchoices = [\"small\", {{ value = \"l\", label = \"Large\" }}]\n\
         [[commands]]\nrun = \"notes\"\nargs = [\"--port={{answer:port}}\"]\n"
    );
    let (compiled, messages) = run(&files, &good, "windows");
    let compiled = compiled.unwrap_or_else(|| panic!("{messages:?}"));
    let m = &compiled.manifest;
    assert_eq!((m.requirements.windows, m.requirements.memory), (Some(22000), Some(4 << 30)));
    let names: Vec<_> = m.requirements.software.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Microsoft .NET 10 Desktop Runtime", "Driver"]);
    assert_eq!(compiled.software[0].0, 1, "the installer of the driver is a part of the package");
    let questions = &m.forms[0].questions;
    assert_eq!((questions[0].default.as_str(), questions[1].default.as_str()), ("8080", "small"));
    assert_eq!(m.commands[0].run.args, ["--port={answer:port}"]);
    assert!(m.entries.iter().find(|e| e.path == "{app}/server.ini").unwrap().fill);
    let linux = run(&files, &good, "linux").0.unwrap().manifest;
    assert!(linux.requirements.software.is_empty() && linux.requirements.windows.is_none());

    let page = "[[pages]]\ntitle = \"P\"\n[[pages.fields]]\nid = \"port\"\nlabel = \"Port\"\n";
    for (extra, expected) in [
        ("[requirements]\nwindows = \"XP\"\n".to_owned(), "not a known version of Windows"),
        ("[requirements]\nsoftware = [\"vcredits\"]\n".into(), "did you mean \"vcredist\"?"),
        (
            "[[software]]\nname = \"X\"\nfound = { command = \"x\" }\n".into(),
            "where the installer comes from",
        ),
        (
            "[[software]]\nname = \"X\"\nfound = {}\nurl = \"http://x.example/x.exe\"\n".into(),
            "start with https://",
        ),
        (format!("{page}type = \"number\"\ndefault = \"many\"\n"), "would not be accepted"),
        (format!("{page}type = \"choice\"\n"), "nothing to choose from"),
        (format!("{page}[[pages.fields]]\nid = \"port\"\nlabel = \"Again\"\n"), "is used twice"),
        (
            format!("{page}[[commands]]\nrun = \"notes\"\nargs = [\"{{answer:prot}}\"]\n"),
            "did you mean \"port\"?",
        ),
        (
            format!(
                "{page}type = \"password\"\n[[commands]]\nrun = \"notes\"\nundo = {{ run = \"notes\", args = [\"{{answer:port}}\"] }}\n"
            ),
            "a password is not known when uninstalling",
        ),
        (
            format!(
                "{page}type = \"password\"\n[environment]\nvariables = {{ SECRET = \"{{answer:port}}\" }}\n"
            ),
            "others on the computer could read this password",
        ),
        (
            format!(
                "{page}type = \"password\"\n[install]\nscope = \"machine\"\n[[services]]\nname = \"s\"\nprogram = \"notes\"\nargs = [\"{{answer:port}}\"]\n"
            ),
            "others on the computer could read this password",
        ),
    ] {
        let found = errors(&files, &format!("{base}{extra}"), "windows");
        assert!(found.contains(expected), "expected {expected:?} in {found}");
    }
}

#[test]
fn msi_packages_tell_what_they_cannot_do() {
    let files = ["dist/notes.exe", "dist/sync.exe", "dist/macro.txt"];
    let project = |version: &str, more: &str| {
        let app = APP.replace("1.0", version);
        format!(
            "{app}main = \"notes\"\n[[files]]\nfrom = \"dist\"\nexclude = [\"macro.txt\"]\n{more}\
             [build]\ntargets = [\"windows-x64\"]\nformats = [\"msi\"]\n"
        )
    };
    // A package is for everyone, so it may have services without saying that there is no other way.
    let service = "[[services]]\nname = \"sync\"\nprogram = \"sync\"\n";
    let (compiled, messages) = run(&files, &project("2026.12.24", service), "windows-x64");
    assert!(compiled.is_some() && messages.is_empty(), "{messages:?}");
    let with_installer = project("1.0", service).replace("[\"msi\"]", "[\"installer\", \"msi\"]");
    assert!(
        errors(&files, &with_installer, "windows-x64").contains("Windows allows background services only")
    );

    assert!(
        errors(&files, &project("1.70000", ""), "windows-x64").contains("cannot have the version 1.70000")
    );
    let choice = "[[components]]\nid = \"sync\"\nname = \"Synchronisation\"\n";
    for (more, field, expected) in [
        (
            "[[files]]\nfrom = \"dist/macro.txt\"\nto = \"{documents}/Notes\"\n",
            "build.formats",
            "the MSI package lacks 1 files",
        ),
        (
            "[requirements]\nsoftware = [\"vcredist\"]\n",
            "requirements.software",
            "cannot install other software: Microsoft Visual C++",
        ),
        (
            &format!("{choice}{service}component = \"sync\"\n"),
            "services",
            "administrators cannot choose the service sync",
        ),
        (
            "[[registry]]\nkey = \"HKCU/Software/Acme\"\nname = \"Size\"\nvalue = 1\n",
            "registry",
            "1 values in the registry only reach the person who installs",
        ),
    ] {
        let (compiled, messages) = run(&files, &project("1.0", more), "windows-x64");
        assert!(compiled.is_some(), "{messages:?}");
        let found = messages.iter().any(|m| m.field == field && m.message.to_string().contains(expected));
        assert!(found, "expected {expected:?} in {messages:?}");
    }
}

#[test]
fn hard_line_breaks_in_licences_disappear() {
    let text = "MIT License\n\nCopyright (c) 2026\n\n\
                Permission is hereby granted, free of charge, to any person obtaining a copy\n\
                of this software and associated documentation files, to deal in it.\n\n\
                1. The first condition is long enough to look like a line that was broken\n\
                2. The second one starts on its own line\n   indented text stays where it is\n";
    let expected = "MIT License\n\nCopyright (c) 2026\n\n\
                Permission is hereby granted, free of charge, to any person obtaining a copy \
                of this software and associated documentation files, to deal in it.\n\n\
                1. The first condition is long enough to look like a line that was broken\n\
                2. The second one starts on its own line\n   indented text stays where it is";
    assert_eq!(reflow(text), expected);
}

#[test]
fn the_id_is_suggested_once_and_can_be_fixed() {
    let toml = "[app]\nname = \"Notizen für Ärzte\"\nversion = \"1\"\npublisher = \"Acme GmbH\"\n[[files]]\nfrom = \"dist\"\n";
    let (compiled, messages) = run(&["dist/a"], toml, "linux");
    assert_eq!(compiled.unwrap().manifest.app.id, "acme-gmbh.notizen-fuer-aerzte");
    assert_eq!(messages[0].fix.as_ref().unwrap().value, "\"acme-gmbh.notizen-fuer-aerzte\"");
}

#[test]
fn the_same_mistake_on_several_systems_is_one_message() {
    let dir = tempfile::tempdir().unwrap();
    for (file, contents) in
        [("dist/windows/notes.exe", "MZ"), ("dist/linux/notes", "#!"), ("dist/linux/note", "#!")]
    {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
    let messages = |main: &str| {
        let text = format!(
            "{APP}main = \"{main}\"\n[[files]]\nfrom = \"dist/{{os}}\"\n[build]\ntargets = [\"windows\", \"linux\"]\n"
        );
        check(&Loaded::from_text(&dir.path().join("installwerk.toml"), text).unwrap())
    };
    let found = messages("notess");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].message.to_string(), "\"notess\" is not among the files for Windows, Linux");
    assert_eq!(found[0].fix.as_ref().unwrap().value, "\"notes\"");
    let found = messages("note");
    assert_eq!(found[0].message.to_string(), "\"note\" is not among the files for Windows");
    assert_eq!(found[0].fix, None, "the name is right for Linux");
}

#[test]
fn check_reports_each_problem_once_with_its_line() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("dist")).unwrap();
    for (from, count) in [("dst", 1), ("dist/{os}", 3)] {
        let text = format!(
            "{APP}[build]\ntargets = [\"linux\", \"windows\", \"macos\"]\n[[files]]\nfrom = \"{from}\"\n"
        );
        let loaded = Loaded::from_text(&dir.path().join("installwerk.toml"), text).unwrap();
        let messages = check(&loaded);
        assert_eq!(messages.len(), count, "{messages:?}");
        assert!(messages.iter().all(|d| d.place.unwrap().line == 9));
    }
}
