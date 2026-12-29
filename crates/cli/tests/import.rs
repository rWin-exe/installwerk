//! Taking over scripts on the command line, and getting rid of what their installers have left on the computer.

mod common;

use common::Test;
use std::fs;

/// On Windows, all installations share the same places, and a trial would notice another one.
#[cfg(windows)]
static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

const SCRIPT: &str = "\
[Setup]
AppId=ID
AppName=ID
AppVersion=1.0
PrivilegesRequired=lowest
DefaultDirName={autopf}\\ID

[Files]
Source: dist\\notes.cmd; DestDir: {app}

[Icons]
Name: {group}\\ID; Filename: {app}\\notes.cmd

[INI]
Filename: {app}\\notes.ini; Section: a; Key: b; String: c
";

fn script(name: &str) -> Test {
    let t = Test::new(name);
    t.write("dist/notes.cmd", "exit");
    t.write("old/setup.iss", &SCRIPT.replace("ID", &t.id).replace("dist\\", "..\\dist\\"));
    t
}

#[test]
fn a_script_becomes_a_project_next_to_it() {
    let t = script("import");
    let text = t.installwerk(&["import", "old/setup.iss"]);
    // The remark is on the screen and in the file.
    let project = fs::read_to_string(t.path("old/installwerk.toml")).unwrap();
    assert!(project.contains("from = \"../dist/notes.cmd\""), "{project}");
    for text in [&text, &project] {
        assert!(text.contains("Line 15: Installwerk does not change single lines of a file"), "{text}");
    }
    assert!(text.contains("The project is fine."), "{text}");

    // Nobody loses a project that exists already.
    let import = |args: &[&str]| t.command(env!("CARGO_BIN_EXE_installwerk"), args);
    t.write("old/installwerk.toml", "# mine");
    let again = import(&["import", "old/setup.iss"]);
    assert!(!again.status.success() && String::from_utf8_lossy(&again.stderr).contains("--force"));
    assert_eq!(fs::read_to_string(t.path("old/installwerk.toml")).unwrap(), "# mine");
    t.installwerk(&["import", "old/setup.iss", "--force", "--define", "Name=x"]);
    assert_eq!(fs::read_to_string(t.path("old/installwerk.toml")).unwrap(), project);
    let wrong = import(&["import", "old/setup.iss", "--force", "--define", "Name"]);
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("NAME=VALUE"));
}

/// The same program for both installers, only for the current user.
#[cfg(windows)]
const PROGRAMS: [(&str, &str); 2] = [
    (
        "setup.iss",
        r#"
#define Name "ID"
[Setup]
AppName={#Name}
AppVersion=1.0
AppPublisher=ID publisher
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#Name}
UninstallDisplayIcon={app}\notes.cmd
[Components]
Name: main; Description: Program; Types: full custom; Flags: fixed
Name: manual; Description: Manual; Types: full
[Tasks]
Name: icon; Description: {cm:CreateDesktopIcon}
[Files]
Source: dist\*; DestDir: {app}; Excludes: *.txt; Components: main; Flags: recursesubdirs
Source: dist\manual.txt; DestDir: {app}\manual; Components: manual
[Icons]
Name: {group}\{#Name}; Filename: {app}\notes.cmd
Name: {autodesktop}\{#Name}; Filename: {app}\notes.cmd; Tasks: icon
[Registry]
Root: HKCU; Subkey: Software\Classes\.ID; ValueType: string; ValueData: ID.File
Root: HKCU; Subkey: Software\Classes\ID.File; ValueType: string; ValueData: A note
Root: HKCU; Subkey: Software\Classes\ID.File\shell\open\command; ValueType: string; ValueData: """{app}\notes.cmd"" ""%1"""
Root: HKCU; Subkey: Software\ID publisher\{#Name}; ValueType: string; ValueName: Folder; ValueData: {app}
Root: HKCU; Subkey: Environment; ValueType: expandsz; ValueName: Path; ValueData: "{olddata};{app}"
[Run]
Filename: {cmd}; Parameters: "/d /c echo x>""{app}\made.txt"""; Flags: runhidden
[UninstallRun]
Filename: {cmd}; Parameters: "/d /c del ""{app}\made.txt"""; Flags: runhidden; RunOnceId: made
"#,
    ),
    (
        "setup.nsi",
        r#"
!include MUI2.nsh
!define NAME "ID"
!define LIST "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"
Name "${NAME} 1.0"
OutFile "${NAME}-1.0-setup.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
Section "Program"
  SectionIn RO
  SetOutPath "$INSTDIR"
  File /r /x "*.txt" "dist\*"
  CreateDirectory "$SMPROGRAMS\${NAME}"
  CreateShortcut "$SMPROGRAMS\${NAME}\${NAME}.lnk" "$INSTDIR\notes.cmd"
  CreateShortcut "$SMPROGRAMS\${NAME}\Uninstall.lnk" "$INSTDIR\uninstall.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${LIST}" "DisplayVersion" "1.0"
  WriteRegStr HKCU "${LIST}" "Publisher" "ID publisher"
  WriteRegStr HKCU "Software\ID publisher\${NAME}" "Folder" "$INSTDIR"
  WriteRegStr HKCR ".ID" "" "ID.File"
  WriteRegStr HKCR "ID.File" "" "A note"
  WriteRegStr HKCR "ID.File\shell\open\command" "" '"$INSTDIR\notes.cmd" "%1"'
  EnVar::AddValue "PATH" "$INSTDIR"
  nsExec::ExecToLog 'cmd.exe /d /c echo x>"$INSTDIR\made.txt"'
SectionEnd
Section "Manual"
  SetOutPath "$INSTDIR\manual"
  File "dist\manual.txt"
SectionEnd
Section "Icon on the desktop"
  CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\notes.cmd"
SectionEnd
Section "Uninstall"
  nsExec::ExecToLog 'cmd.exe /d /c del "$INSTDIR\made.txt"'
  Delete "$INSTDIR\uninstall.exe"
  RMDir /r "$SMPROGRAMS\${NAME}"
SectionEnd
"#,
    ),
];

/// From the script to an installer that installs everything and leaves nothing behind.
#[cfg(windows)]
#[test]
fn programs_move_with_everything_they_need() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    for (name, text) in PROGRAMS {
        let mut t = Test::new(&format!("import-{}", &name[6..]));
        for (file, text) in
            [("notes.cmd", "exit"), ("data/a.dat", "1"), ("manual.txt", "?"), ("todo.txt", "?")]
        {
            t.write(&format!("dist/{file}"), text);
        }
        t.write(name, &text.replace("ID", &t.id));
        let shown = t.installwerk(&["import", name]);
        assert!(!shown.contains("need your attention"), "nothing is missing: {shown}");
        let installer = t.build("1.0");
        let project = fs::read_to_string(t.path("installwerk.toml")).unwrap();
        t.id = project.split("id = \"").nth(1).unwrap().split('"').next().unwrap().to_owned();

        // As people would see it.
        assert_eq!(t.run(&installer, &["--silent"]), 0);
        let record = fs::read_to_string(t.state().join("record.json")).unwrap();
        for part in ["notes.cmd", "a.dat", "manual.txt", "made.txt", "Folder", "searchpath", "Desktop"] {
            assert!(record.contains(part), "{name}: {part} is missing in {record}");
        }
        assert!(!record.contains("todo.txt"), "{name}: {record}");
        assert_eq!(t.run(&t.state().join("uninstall.exe"), &["--silent"]), 0);

        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_installwerk"));
        let out = command.arg("test").arg(&installer).output().unwrap();
        assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stdout));
    }
}

/// Otherwise people would have the program twice after the change to Installwerk.
#[cfg(windows)]
#[test]
fn the_suggested_command_removes_the_old_program() {
    use std::process::Command;

    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let run = |program: &str, args: &[&str]| Command::new(program).args(args).output().unwrap().status.code();
    // Imitations of Windows have no working PowerShell.
    if run("powershell", &["-NoProfile", "-Command", "exit 7"]) != Some(7) {
        println!("skipped: there is no PowerShell");
        return;
    }
    let t = script("import-old");
    t.installwerk(&["import", "old/setup.iss"]);
    let project = fs::read_to_string(t.path("old/installwerk.toml")).unwrap();
    let (project, suggestion) = project.split_once("# [[commands]]").expect("a suggestion");
    let suggestion = suggestion.replace("\n# ", "\n");
    t.write("installwerk.toml", &format!("{}[[commands]]{suggestion}", project.replace("../dist", "dist")));

    // What the old installer has left: an entry in the list of programs and its uninstaller, in a folder with a space.
    let key = format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{}_is1", t.id);
    let uninstaller = format!("@echo %*>\"%~dp0arguments.txt\"\r\n@reg delete \"{key}\" /f\r\n");
    t.write("old program/unins000.cmd", &uninstaller);
    let file = format!("\"{}\"", t.path("old program/unins000.cmd").display()).replace('/', "\\");
    assert_eq!(run("reg", &["add", &key, "/v", "UninstallString", "/d", &file, "/f"]), Some(0));

    let installer = t.build("1.0");
    assert_eq!(t.run(&installer, &["--silent"]), 0);
    let arguments = fs::read_to_string(t.path("old program/arguments.txt")).expect("the uninstaller has run");
    assert!(arguments.contains("/VERYSILENT") && arguments.contains("/NORESTART"), "{arguments}");
    assert_eq!(run("reg", &["query", &key]), Some(1), "the entry is gone");

    // Without an old program, nothing happens.
    fs::remove_file(t.path("old program/arguments.txt")).unwrap();
    assert_eq!(t.run(&t.state().join("uninstall.exe"), &["--silent"]), 0);
    assert_eq!(t.run(&installer, &["--silent"]), 0);
    assert!(!t.path("old program/arguments.txt").exists());
    assert_eq!(t.run(&t.state().join("uninstall.exe"), &["--silent"]), 0);
}
