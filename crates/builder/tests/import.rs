//! Scripts of other installers become projects.
//!
//! The files next to this one show what comes out. After an intended change, look at what
//! `UPDATE_IMPORT=1 cargo test -p installwerk-builder --test import` writes.

use installwerk_builder::{
    Loaded, Project, Severity, compile,
    import::{Imported, import},
    load,
    project::{Offer, Scope},
};
use installwerk_core::{Os, Text, manifest::RegistryData};
use std::{collections::BTreeMap, fs, path::Path};
use tempfile::TempDir;

fn folder(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

fn read(dir: &TempDir, script: &str, definitions: &[(&str, &str)]) -> (Project, Imported) {
    let definitions = definitions.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    let imported = import(&dir.path().join(script), &definitions.collect::<BTreeMap<_, _>>()).unwrap();
    let project = load::parse(&imported.text).unwrap_or_else(|d| panic!("{d}\n{}", imported.text));
    (project, imported)
}

/// The remarks, each in one line.
fn notes(imported: &Imported) -> Vec<String> {
    imported.notes.iter().map(ToString::to_string).collect()
}

/// Compares a finished project with the one next to this file, and checks that it can be built.
fn compare(script: &str, dir: &TempDir) {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/import");
    fs::copy(here.join(script), dir.path().join(script)).unwrap();
    let icon = here.join("../../../../examples/notes/assets/icon.png");
    fs::copy(icon, dir.path().join("notes.ico")).unwrap();
    let (_, imported) = read(dir, script, &[]);

    let expected = here.join(script).with_file_name(format!("{script}.toml"));
    if std::env::var_os("UPDATE_IMPORT").is_some() {
        fs::write(&expected, &imported.text).unwrap();
    }
    let text = fs::read_to_string(&expected).unwrap_or_default().replace("\r\n", "\n");
    assert!(text == imported.text, "{script} becomes something else:\n{}", imported.text);

    let file = dir.path().join(load::FILE_NAME);
    let loaded = Loaded::from_text(&file, imported.text).unwrap_or_else(|p| panic!("{}", p.diagnostic));
    let messages = compile::check(&loaded).into_iter().filter(|m| m.severity != Severity::Hint);
    assert_eq!(messages.map(|m| m.to_string()).collect::<Vec<_>>(), Vec::<String>::new());

    // The command that is only suggested is a valid one as well.
    let start = text.find("# [[commands]]").expect("a suggestion");
    let command: String =
        text[start..].lines().map(|line| format!("{}\n", line.trim_start_matches("# "))).collect();
    let project = load::parse(&format!("[app]\nname = \"Notes\"\nversion = \"1.0\"\n{command}")).unwrap();
    assert_eq!(project.commands.len(), 1);
}

/// The same program for both.
const FILES: [(&str, &str); 15] = [
    ("version.h", "#define VERSION \"1.4.2\"\n"),
    ("dist/Notes.exe", ""),
    ("dist/Sync.exe", ""),
    ("dist/Tray.exe", ""),
    ("dist/core.dll", ""),
    ("dist/core.pdb", ""),
    ("dist/logs/today.log", ""),
    ("manual/notes.pdf", ""),
    ("samples/first.note", ""),
    ("defaults/settings.ini", ""),
    ("extra/shell.dll", ""),
    ("extra/x64.dll", ""),
    ("extra/convert.txt", ""),
    ("licence.txt", "text"),
    ("acme.ttf", ""),
];

#[test]
fn a_script_of_inno_setup() {
    compare("notes.iss", &folder(&FILES));
}

#[test]
fn a_script_of_nsis() {
    compare("notes.nsi", &folder(&FILES));
}

/// Sections for a script that needs nothing but a name.
fn inno(setup: &str, sections: &str) -> String {
    format!("[Setup]\nAppName=Notes\nAppVersion=1.0\nDefaultDirName={{autopf}}\\Notes\n{setup}\n{sections}")
}

#[test]
fn whoever_gets_the_program_decides_about_the_registry() {
    let values = "[Registry]
Root: HKLM; Subkey: Software\\Acme; ValueType: string; ValueName: Folder; ValueData: {app}; Check: IsAdminInstallMode
Root: HKCU; Subkey: Software\\Acme; ValueType: string; ValueName: Folder; ValueData: {app}; Check: not IsAdminInstallMode
Root: HKCU; Subkey: Software\\Acme\\Own; ValueType: dword; ValueName: Seen; ValueData: 1
Root: HKA64; Subkey: Software\\Acme\\Shared; ValueType: string; ValueName: x; ValueData: {{x}
";
    let keys = |setup: &str| {
        let dir = folder(&[("a.iss", &inno(setup, values))]);
        let (project, _) = read(&dir, "a.iss", &[]);
        let keys: Vec<String> = project.registry.iter().map(|value| value.key.clone()).collect();
        (project.install.scope, keys)
    };
    let narrow = ["Software\\WOW6432Node\\Acme", "HKCU\\Software\\Acme\\Own", "Software\\Acme\\Shared"];
    assert_eq!(keys(""), (Scope::Machine, narrow.map(str::to_owned).to_vec()));
    let wide = "ArchitecturesInstallIn64BitMode=x64compatible";
    let expected = ["Software\\Acme", "HKCU\\Software\\Acme\\Own", "Software\\Acme\\Shared"];
    assert_eq!(keys(wide), (Scope::Machine, expected.map(str::to_owned).to_vec()));
    let expected = ["Software\\Acme", "Software\\Acme\\Own", "Software\\Acme\\Shared"];
    assert_eq!(keys("PrivilegesRequired=lowest"), (Scope::User, expected.map(str::to_owned).to_vec()));
    let ask = "PrivilegesRequired=lowest\nPrivilegesRequiredOverridesAllowed=dialog";
    let expected = ["Software\\Acme", "HKCU\\Software\\Acme\\Own", "Software\\Acme\\Shared"];
    assert_eq!(keys(ask), (Scope::Ask, expected.map(str::to_owned).to_vec()));
}

#[test]
fn conditions_about_the_computer_choose_a_system() {
    let files = "[Files]
Source: x64\\notes.exe; DestDir: {app}; Check: not IsArm64
Source: arm64\\notes.exe; DestDir: {app}; Check: IsArm64
Source: x86\\notes.exe; DestDir: {app}; Check: not Is64BitInstallMode
Source: new.txt; DestDir: {app}; MinVersion: 10.0
Source: old.txt; DestDir: {app}; OnlyBelowVersion: 6.2
Source: later.txt; DestDir: {app}; Check: IsMonday; Languages: de
";
    let get = |setup: &str| {
        let dir = folder(&[("a.iss", &inno(setup, files))]);
        let (project, imported) = read(&dir, "a.iss", &[]);
        let files = project
            .files
            .iter()
            .map(|file| (file.from.clone(), format!("{:?}", file.only)))
            .collect::<Vec<_>>();
        (project.build.targets.iter().map(ToString::to_string).collect::<Vec<_>>(), files, notes(&imported))
    };
    let (targets, files, remarks) = get("ArchitecturesInstallIn64BitMode=x64compatible");
    assert_eq!(targets, ["windows-x64"]);
    assert_eq!(
        files.iter().map(|(name, _)| name).collect::<Vec<_>>(),
        ["x64/notes.exe", "new.txt", "later.txt"]
    );
    assert!(remarks[0].contains("\"IsMonday\" is true and the language is \"de\""), "{remarks:?}");

    let (targets, files, _) = get("ArchitecturesInstallIn64BitMode=x64compatible arm64");
    assert_eq!(targets, ["windows-x64", "windows-arm64"]);
    assert!(files[0].1.contains("X64") && files[1].1.contains("Arm64"), "{files:?}");
    assert_eq!(files.len(), 4);
}

#[test]
fn unusual_names_do_no_harm() {
    let values = "[Registry]
Root: HKCU; Subkey: Environment; ValueType: string; ValueName: acme.home; ValueData: {app}
Root: HKCU; Subkey: Environment; ValueType: string; ValueName: ACME_HOME; ValueData: {app}
";
    let get = |version: &str| {
        let script = inno("OutputBaseFilename=notes-1-setup\nPrivilegesRequired=lowest", values);
        read(&folder(&[("a.iss", &script.replace("AppVersion=1.0", version))]), "a.iss", &[]).0
    };
    let project = get("");
    assert_eq!((project.app.version.as_str(), project.build.name.as_str()), ("1.0.0", "notes-1-setup"));
    assert_eq!(project.environment.variables.keys().collect::<Vec<_>>(), ["ACME_HOME"]);
    assert_eq!(
        (project.registry[0].key.as_str(), project.registry[0].name.as_str()),
        ("Environment", "acme.home")
    );
    assert_eq!(get("AppVersion=1").build.name, "notes-1-setup");
}

#[test]
fn values_from_outside_stay_open() {
    let script = inno(
        "OutputBaseFilename=notes-{#AppVer}",
        "[Files]\nSource: {#Build}\\*; DestDir: {app}; Flags: recursesubdirs\n#ifdef Extra\nSource: extra.txt; DestDir: {app}\n#endif\n",
    );
    let script = script.replace("AppVersion=1.0", "AppVersion={#AppVer}");
    let dir = folder(&[("a.iss", &script)]);

    let (project, imported) = read(&dir, "a.iss", &[]);
    assert_eq!(project.app.version, "{env:AppVer}");
    assert_eq!(project.build.name, "notes-{version}");
    assert_eq!(project.files.iter().map(|file| &file.from).collect::<Vec<_>>(), ["{env:Build}"]);
    let remark = &notes(&imported)[0];
    assert!(remark.contains("AppVer") && remark.contains("Build") && remark.contains("--define"), "{remark}");

    let (project, imported) = read(&dir, "a.iss", &[("AppVer", "2.0"), ("build", "dist"), ("Extra", "")]);
    assert_eq!(project.app.version, "2.0");
    assert_eq!(project.files.iter().map(|file| &file.from).collect::<Vec<_>>(), ["dist", "extra.txt"]);
    assert_eq!(notes(&imported), Vec::<String>::new());
}

#[test]
fn other_files_belong_to_the_script() {
    let script = "#include \"parts/names.iss\"
[Setup]
AppName={#Name}
AppVerName={#Name} 2.1
SourceDir=..
OutputDir=setup\\out
[Languages]
Name: en; MessagesFile: compiler:Default.isl
Name: de; MessagesFile: compiler:Languages\\German.isl, setup\\german.isl
[CustomMessages]
en.Extra=Extra
[Tasks]
Name: extra; Description: {cm:Extra}
[Files]
Source: dist\\a.exe; DestDir: {app}
Source: {#SourcePath}\\b.txt; DestDir: {app}; Tasks: extra
";
    let dir = folder(&[
        ("setup/a.iss", script),
        // Every file finds others next to it.
        ("setup/parts/names.iss", "#include \"more/name.iss\"\n"),
        ("setup/parts/more/name.iss", "#define Name \"Acme\"\n"),
    ]);
    // Old scripts are neither UTF-8 nor UTF-16.
    fs::write(dir.path().join("setup/german.isl"), b"[CustomMessages]\nExtra=Zus\xe4tzliches\n").unwrap();
    let (project, imported) = read(&dir, "setup/a.iss", &[]);
    assert_eq!((project.app.name.as_str(), project.app.version.as_str()), ("Acme", "2.1"));
    let extra =
        [("de", "Zus\u{e4}tzliches"), ("en", "Extra")].map(|(code, text)| (code.to_owned(), text.to_owned()));
    assert_eq!(project.options[0].label, Text::PerLanguage(extra.into()));
    assert_eq!(project.files.iter().map(|file| &file.from).collect::<Vec<_>>(), ["../dist/a.exe", "b.txt"]);
    assert_eq!(project.build.output, "out");
    assert_eq!(notes(&imported), Vec::<String>::new());
}

#[test]
fn questions_about_shortcuts_are_asked_by_installwerk() {
    let sections = "[Tasks]
Name: icon; Description: Icon; Flags: unchecked
Name: icon\\all; Description: For everybody; Flags: unchecked exclusive
Name: start; Description: Start with Windows
[Icons]
Name: {commonprograms}\\Notes; Filename: {app}\\Notes.exe
Name: {commondesktop}\\Notes; Filename: {app}\\Notes.exe; Tasks: icon\\all
Name: {commondesktop}\\Viewer; Filename: {app}\\Viewer.exe; Tasks: icon\\all
Name: {userstartup}\\Notes; Filename: {app}\\Notes.exe; Tasks: start
[Registry]
Root: HKCU; Subkey: Software\\Notes; ValueType: string; ValueName: Autostart; ValueData: yes; Tasks: start
";
    let dir = folder(&[("a.iss", &inno("", sections))]);
    let (project, _) = read(&dir, "a.iss", &[]);
    assert_eq!(project.app.main.as_ref().and_then(|main| main.get(Os::Windows)), Some("Notes"));
    // The one about the desktop decides about nothing else, so it exists in every language already.
    assert_eq!(project.options.iter().map(|option| option.id.as_str()).collect::<Vec<_>>(), ["start"]);
    let optional: Offer = toml_value("optional");
    assert_eq!((project.shortcuts.menu, project.shortcuts.desktop), (Offer::Fixed(true), optional));
    let extra = &project.shortcuts.extra;
    assert_eq!((extra[0].desktop, extra[0].option.as_deref()), (optional, None));
    assert_eq!((extra[1].autostart, extra[1].option.as_deref()), (Offer::Fixed(true), Some("start")));
    assert_eq!(project.registry[0].value, RegistryData::Text("yes".into()));
}

fn toml_value<T: serde::de::DeserializeOwned>(text: &str) -> T {
    serde_json::from_value(serde_json::Value::from(text)).unwrap()
}

/// A script for NSIS that needs nothing but a name.
fn nsis(general: &str, section: &str) -> String {
    format!(
        "Name \"Notes\"\nInstallDir \"$PROGRAMFILES64\\Notes\"\n{general}\nSection\n{section}\nSectionEnd\n"
    )
}

fn read_nsis(general: &str, section: &str, definitions: &[(&str, &str)]) -> (Project, Vec<String>) {
    let dir = folder(&[("a.nsi", &nsis(general, section)), ("dist/a.txt", ""), ("dist/sub/b.dll", "")]);
    let (project, imported) = read(&dir, "a.nsi", definitions);
    let notes = notes(&imported).into_iter().filter(|note| !note.contains("which version it is"));
    (project, notes.collect())
}

/// Where each file comes from and goes to.
fn files(project: &Project) -> Vec<String> {
    let line = |file: &installwerk_builder::project::Files| {
        let rename = file.rename.as_ref().map(|name| format!("/{name}")).unwrap_or_default();
        format!("{} -> {}{rename}", file.from, file.to)
    };
    project.files.iter().map(line).collect()
}

#[test]
fn files_of_nsis_keep_their_place() {
    let (project, notes) = read_nsis(
        "",
        r#"
File "dist\a.txt"
File /r "dist\*.*"
File /r "dist"
SetOutPath "$INSTDIR\lib"
File /r "dist\*.dll"
File "dist\*"
File "/oname=c.txt" "dist\a.txt"
File "/oname=$INSTDIR\deep\d.txt" "dist\a.txt"
SetOutPath "$SYSDIR"
File "dist\sub\b.dll"
"#,
        &[],
    );
    assert_eq!(
        files(&project),
        [
            "dist -> {app}",
            "dist -> {app}/dist",
            "dist/**/*.dll -> {app}/lib",
            "dist/* -> {app}/lib",
            "dist/a.txt -> {app}/lib/c.txt",
            "dist/a.txt -> {app}/deep/d.txt",
            "dist/sub/b.dll -> {app}",
        ]
    );
    assert_eq!(notes.len(), 1);
    assert!(notes[0].starts_with("Line 15: Installwerk has no counterpart of $SYSDIR"), "{notes:?}");
}

/// Only the first words can be options of a command.
#[test]
fn slashes_and_variables_keep_their_meaning() {
    let (project, notes) = read_nsis(
        "Var Data\nVar Kind",
        r#"
StrCpy $Data "$INSTDIR\data"
SetOutPath $Data
File 1.txt
SetOutPath $Data
File 2.txt
CreateShortcut /NoWorkingDir "$DESKTOP\Notes.lnk" "$INSTDIR\notes.exe" "/quiet $Data"
WriteRegStr HKCU "Software\Notes" "Path" "/x"
ExecWait '"$INSTDIR\notes.exe" /install'
ReadRegStr $Kind HKCU "Software\Notes" "Kind"
ExecWait '"$INSTDIR\notes.exe" $Kind'
ExecShellWait "open" "$INSTDIR\setup.exe" "/S"
"#,
        &[],
    );
    assert_eq!(files(&project), ["1.txt -> {app}/data", "2.txt -> {app}/data"]);
    assert_eq!(project.shortcuts.extra[0].args, ["/quiet", "{app}\\data"]);
    assert_eq!(project.registry[0].value, RegistryData::Text("/x".into()));
    let commands =
        project.commands.iter().map(|c| format!("{} {}", c.run.get(Os::Windows).unwrap(), c.args.join(" ")));
    assert_eq!(commands.collect::<Vec<_>>(), ["notes /install", "setup /S"]);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("no counterpart of $KIND"), "{notes:?}");
}

#[test]
fn conditions_of_nsis_are_followed_as_far_as_they_are_certain() {
    let (project, notes) = read_nsis(
        "!define KIND full\nVar Choice",
        r#"
${If} ${RunningX64}
${AndIf} ${AtLeastWin7}
  File 1.txt
${ElseIf} $Choice == 1
  File never.txt
${Else}
  File never.txt
${EndIf}
StrCpy $0 "a"
${If} $0 == "b"
  File never.txt
${ElseIf} "${KIND}" == "full"
  File 2.txt
${EndIf}
${Unless} ${Silent}
  File 3.txt
${EndIf}
ReadRegStr $0 HKLM "Software\Acme" "Kind"
StrCmp $0 "a" yes no
yes:
  File 4.txt
  Goto done
no:
  File 5.txt
done:
File 6.txt
"#,
        &[],
    );
    let names: Vec<String> = (1..=6).map(|i| format!("{i}.txt -> {{app}}")).collect();
    assert_eq!(files(&project), names);
    let depends: Vec<&String> = notes.iter().filter(|note| note.contains("Only applies if")).collect();
    assert_eq!(depends.len(), 2, "{notes:?}");
    assert!(depends[0].contains("${Silent}") && depends[0].ends_with("3.txt"), "{depends:?}");
    assert!(depends[1].contains("StrCmp $0 a") && depends[1].ends_with("4.txt, 5.txt"), "{depends:?}");
}

#[test]
fn parts_of_nsis_become_components() {
    let sections = |general: &str| {
        let script = format!(
            "{}Section /o Extra\nFile extra.txt\nSectionEnd\nSection \"!Docs\"\nFile docs.txt\nSectionEnd\n",
            nsis(general, "File main.txt")
        );
        let (project, _) = read(&folder(&[("a.nsi", &script)]), "a.nsi", &[]);
        let parts = project.components.iter().map(|part| format!("{} {}", part.id, part.selected));
        (files(&project).len(), parts.collect::<Vec<_>>())
    };
    assert_eq!(sections("Page components"), (3, vec!["extra false".to_owned(), "docs true".to_owned()]));
    // Without a page, nobody can choose.
    assert_eq!(sections("Page instfiles"), (2, Vec::new()));
}

#[test]
fn nsis_says_who_gets_the_program() {
    let scope = |general: &str| {
        let value = "WriteRegStr HKCU \"Software\\Notes\" \"\" \"$APPDATA\\x\"";
        let (project, notes) = read_nsis(general, value, &[]);
        (project.install.scope, project.registry[0].key.clone(), notes.len())
    };
    let own = "HKCU\\Software\\Notes".to_owned();
    // In both cases, the folder needs an administrator. The second remark is about the folder for settings.
    assert_eq!(scope("RequestExecutionLevel admin"), (Scope::Machine, own.clone(), 1));
    assert_eq!(scope("RequestExecutionLevel user"), (Scope::Machine, own.clone(), 2));
    let folder = "InstallDir \"$LOCALAPPDATA\\Notes\"\nRequestExecutionLevel user";
    let (project, _) = read(
        &self::folder(&[(
            "a.nsi",
            &format!("Name Notes\n{folder}\nSection\nWriteRegStr HKCU Software\\Notes a b\nSectionEnd"),
        )]),
        "a.nsi",
        &[],
    );
    assert_eq!((project.install.scope, project.registry[0].key.as_str()), (Scope::User, "Software\\Notes"));
    let asks = "!insertmacro MULTIUSER_PAGE_INSTALLMODE";
    assert_eq!(scope(asks), (Scope::Ask, own, 0));
}

#[test]
fn versions_of_nsis_scripts_are_found() {
    let version = |general: &str, definitions: &[(&str, &str)]| {
        let (project, _) = read_nsis(general, "File dist\\a.txt", definitions);
        (project.app.name, project.app.version)
    };
    let is = |name: &str, version: &str| (name.to_owned(), version.to_owned());
    assert_eq!(version("Name \"Notes 2.1\"", &[]), is("Notes", "2.1"));
    assert_eq!(version("Name \"Dev 2.1 x64\"", &[]), is("Dev", "2.1"));
    assert_eq!(
        version("!define PRODUCT_VERSION 3.0\nName \"Notes v${PRODUCT_VERSION}\"", &[]),
        is("Notes", "3.0")
    );
    let outside = "Name \"Notes ${VERSION}\"\nVIAddVersionKey ProductVersion ${VERSION}";
    assert_eq!(version(outside, &[]), is("Notes", "{env:VERSION}"));
    assert_eq!(version(outside, &[("version", "4.0")]), is("Notes", "4.0"));
    assert_eq!(version("", &[]), is("Notes", "1.0.0"));
    // The program is not built yet.
    let (project, notes) =
        read_nsis("!getdllversion dist\\notes.exe V\nVIProductVersion ${V1}.${V2}", "File dist\\a.txt", &[]);
    assert_eq!(project.app.version, "1.0.0");
    assert_eq!(notes, [r"The version is in a file that is not there yet. Enter it in [app]: dist\notes.exe"]);
}

/// Whatever is missing or cut off, there is a project that can be read.
#[test]
fn damaged_scripts_are_no_reason_to_crash() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/import");
    for script in ["notes.iss", "notes.nsi"] {
        let text = fs::read_to_string(here.join(script)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let dir = folder(&FILES);
        for i in 0..lines.len() {
            let half = lines[i].char_indices().nth(lines[i].chars().count() / 2).map_or(0, |(at, _)| at);
            let (cut, left_out) = (
                lines[..i].join("\n") + "\n" + &lines[i][..half],
                [&lines[..i], &lines[i + 1..]].concat().join("\n"),
            );
            for text in [cut, left_out] {
                fs::write(dir.path().join(script), text).unwrap();
                read(&dir, script, &[]);
            }
        }
    }
}

#[test]
fn broken_scripts_are_no_reason_to_crash() {
    for text in [
        "",
        "[",
        "[Files]",
        "[Setup]\nAppName",
        "[Files]\nSource",
        "#if\n#else\n#endif\n#endif",
        "[Files]\nSource: \"a",
        "{#",
        "[Setup]\nAppName={cm:",
        "[Run]\nFilename: ;",
    ] {
        let dir = folder(&[("a.iss", text)]);
        let (project, imported) = read(&dir, "a.iss", &[]);
        assert!(!project.app.name.is_empty() && project.app.version == "1.0.0", "{text}");
        assert!(notes(&imported).iter().any(|note| note.contains("[app]")));
    }
    let dir = folder(&[("a.txt", "")]);
    let error = import(&dir.path().join("a.txt"), &BTreeMap::new()).unwrap_err().to_string();
    assert!(error.contains(".iss") && error.contains(".nsi"), "{error}");
}
