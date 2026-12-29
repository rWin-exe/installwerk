//! `installwerk test` has to find what is wrong with an installer, and must never harm what is installed for real.

mod common;

use common::{EXE, Test, runtimes};
use std::{env, fs, path::Path, process::Command, sync::Mutex};

/// On Windows, every trial looks at the same places, so another installation at that moment would disturb it.
static ALONE: Mutex<()> = Mutex::new(());

const PROJECT: &str = "\
[app]
id = \"ID\"
name = \"NAME\"
version = \"1.0\"
main = \"notes\"

[[files]]
from = \"dist\"
exclude = [\"*.ini\"]

[[files]]
from = \"dist/notes.ini\"
keep = true

[shortcuts]
desktop = true
";

/// A program with settings. `more` is added to the project.
fn project(name: &str, more: &str) -> Test {
    let t = Test::new(name);
    t.write(&format!("dist/notes{}", if cfg!(windows) { ".cmd" } else { "" }), "#!/bin/sh\n");
    t.write("dist/notes.ini", "size=1\n");
    fs::create_dir_all(t.path("home")).unwrap();
    let text = PROJECT.replace("ID", &t.id).replace("NAME", &t.id);
    t.write("installwerk.toml", &format!("{text}{more}"));
    t
}

/// Something that leaves a file behind, in the way of each system.
fn command(file: &str, undo: bool) -> String {
    let (run, write, delete) = if cfg!(windows) {
        // For `del`, a slash begins an option.
        let file = file.replace('/', "\\");
        ("cmd", format!("\"/d\", \"/c\", 'echo x>{file}'"), format!("\"/d\", \"/c\", 'del {file}'"))
    } else {
        ("sh", format!("\"-c\", 'echo x > \"{file}\"'"), format!("\"-c\", 'rm \"{file}\"'"))
    };
    let undo =
        if undo { format!("undo = {{ run = \"{run}\", args = [{delete}] }}\n") } else { String::new() };
    format!("\n[[commands]]\nrun = \"{run}\"\nargs = [{write}]\n{undo}")
}

fn attempt(t: &Test, args: &[&str]) -> (i32, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_installwerk"));
    command.arg("test").args(args).current_dir(t.dir.path());
    if cfg!(unix) {
        command.env("HOME", t.path("home"));
    }
    let out = command.output().unwrap();
    let text = [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).into_owned()).concat();
    (out.status.code().unwrap(), text)
}

/// The file itself; on macOS that is an archive.
fn installer(t: &Test, version: &str) -> String {
    t.build(version);
    let mut files = fs::read_dir(t.path("out")).unwrap().map(|e| e.unwrap().path());
    let file = files.find(|p| p.to_string_lossy().contains(&format!("-{version}-"))).unwrap();
    file.to_str().unwrap().to_owned()
}

#[test]
fn a_good_installer_passes() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let t = project("trial-good", "");
    let old = installer(&t, "1.0");
    let new = installer(&t, "2.0");
    let (code, text) = attempt(&t, &[&new, "--from", &old]);
    assert_eq!(code, 0, "{text}");
    for expected in [
        "complete and undamaged",
        "Installed 2.0",
        "Nothing was added or lost",
        "Installed 1.0",
        "Upgraded to 2.0",
        "Settings of the user have survived",
        "The installer is fine.",
    ] {
        assert!(text.contains(expected), "{expected:?} is missing: {text}");
    }
    assert_eq!(text.matches("The computer is as it was before.").count(), 2, "{text}");
    assert!(!t.state().exists());
}

#[test]
fn whatever_commands_leave_behind_is_found() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    // The placeholder is filled in by the installer, so the file is in the folder of the trial.
    let name = format!("installwerk-test-left-{}.txt", std::process::id());
    let left = |undo| project("trial-left", &command(&format!("{{config}}/{name}"), undo));
    let t = left(false);
    let (code, text) = attempt(&t, &[&installer(&t, "1.0")]);
    // Where the real folder is used, somebody has to tidy up.
    if cfg!(windows) {
        fs::remove_file(Path::new(&env::var("APPDATA").unwrap()).join(&name)).unwrap();
    }
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("Something is left behind:") && text.contains(&name), "{text}");
    assert!(text.contains("\"undo\"") && text.contains("The installer has a problem."), "{text}");
    let t = left(true);
    let (code, text) = attempt(&t, &[&installer(&t, "1.0")]);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn settings_that_do_not_survive_an_upgrade_are_found() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let t = project("trial-settings", "");
    let old = installer(&t, "1.0");
    // The author has forgotten that these are the settings of others.
    let text = fs::read_to_string(t.path("installwerk.toml")).unwrap().replace("keep = true", "");
    t.write("installwerk.toml", &text);
    let new = installer(&t, "2.0");
    let (code, text) = attempt(&t, &[&new, "--from", &old]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("replaced or deleted settings") && text.contains("notes.ini"), "{text}");
}

#[test]
fn installed_programs_and_real_settings_stay() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let t = project("trial-installed", "");
    let new = installer(&t, "1.0");
    assert_eq!(t.run(&t.unpack(Path::new(&new)), &["--silent"]), 0);
    let record = fs::read(t.state().join("record.json")).unwrap();
    let (code, text) = attempt(&t, &[&new]);
    // Only Windows has no personal folder just for the trial.
    if cfg!(windows) {
        assert!(code == 1 && text.contains("is installed on this computer"), "{text}");
    } else {
        assert_eq!(code, 0, "{text}");
    }
    assert_eq!(fs::read(t.state().join("record.json")).unwrap(), record, "{text}");

    // Without the program, its settings are still there.
    assert_eq!(t.run(&t.state().join(format!("uninstall{EXE}")), &["--silent"]), 0);
    let settings = t.path("folder/notes.ini");
    t.write("folder/notes.ini", "size=2\n");
    let (code, text) = attempt(&t, &[&new, "--", "--folder", t.path("folder").to_str().unwrap()]);
    assert!(code == 1 && text.contains("the trial would delete them"), "{text}");
    assert_eq!(fs::read_to_string(settings).unwrap(), "size=2\n");
}

#[test]
fn a_failing_installer_explains_itself() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let page = "\n[[pages]]\ntitle = \"Server\"\n[[pages.fields]]\nid = \"port\"\nlabel = \"Port\"\nrequired = true\n";
    let failing = if cfg!(windows) {
        "\n[[commands]]\nrun = \"cmd\"\nargs = [\"/d\", \"/c\", \"echo The port is taken.>&2& exit {answer:port}\"]\n"
    } else {
        "\n[[commands]]\nrun = \"sh\"\nargs = [\"-c\", \"echo The port is taken. >&2; exit {answer:port}\"]\n"
    };
    let t = project("trial-failing", &format!("{page}{failing}"));
    let new = installer(&t, "1.0");
    let (code, text) = attempt(&t, &[&new]);
    assert!(code == 1 && text.contains("--answer port") && text.contains("two hyphens"), "{text}");
    let (code, text) = attempt(&t, &[&new, "--", "--answer", "port=3"]);
    assert!(code == 1 && text.contains("The port is taken."), "{text}");
    assert!(text.contains("After the failure, the computer is as it was before."), "{text}");
    let (code, text) = attempt(&t, &[&new, "--", "--answer", "port=0"]);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn other_files_are_told_apart() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let t = project("trial-foreign", "");
    t.write("dist/notes", "#!/bin/sh\n");
    // Whether the program inside fits does not matter, because nobody starts it.
    let foreign = if cfg!(target_os = "linux") { "freebsd-x64" } else { "linux-x64" };
    let folder = t.path("runtimes");
    fs::create_dir_all(&folder).unwrap();
    let own = fs::read_dir(runtimes()).unwrap().next().unwrap().unwrap().path();
    fs::copy(own, folder.join(foreign)).unwrap();
    let mut build = Command::new(env!("CARGO_BIN_EXE_installwerk"));
    build.args(["build", "--fast", "--target", foreign]).current_dir(t.dir.path());
    assert!(build.env("INSTALLWERK_RUNTIMES", &folder).status().unwrap().success());
    let file = fs::read_dir(t.path("out")).unwrap().next().unwrap().unwrap().path();
    let file = file.to_str().unwrap();
    let (code, text) = attempt(&t, &[file]);
    assert!(code == 1 && text.contains("skipped") && text.contains("none of these"), "{text}");

    t.write("other.txt", "no installer");
    for name in ["other.txt", "missing.run"] {
        let (code, text) = attempt(&t, &[name]);
        assert!(code == 1 && text.contains(name), "{text}");
    }
    // Packages come from Installwerk as well, but the system installs them.
    t.write("Notes.msi", "a package");
    let (code, text) = attempt(&t, &["Notes.msi"]);
    assert!(code == 1 && text.contains("Only installers can be tried"), "{text}");
    let own = installer(&t, "2.0");
    let (code, text) = attempt(&t, &[file, &own]);
    assert!(code == 0 && text.contains("skipped") && text.contains("Installed 2.0"), "{text}");
}
