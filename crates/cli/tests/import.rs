//! Taking over scripts on the command line, and getting rid of what their installers have left on the computer.

mod common;

use common::Test;
use std::fs;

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

/// Otherwise people would have the program twice after the change to Installwerk.
#[cfg(windows)]
#[test]
fn the_suggested_command_removes_the_old_program() {
    use std::process::Command;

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
