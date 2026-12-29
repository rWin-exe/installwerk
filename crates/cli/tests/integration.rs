//! Everything a program can leave in a system: menu entries, file types, links, commands and so on. The test
//! installs, looks at each of them, uninstalls and compares with the state before.

mod common;

use common::{EXE, runtimes};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};
use tempfile::TempDir;

struct Computer {
    dir: TempDir,
    id: String,
    scope: &'static str,
}

impl Computer {
    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn run(&self, program: &Path, args: &[&str]) -> (i32, String) {
        let mut command = Command::new(program);
        command.args(args).current_dir(self.dir.path());
        if cfg!(unix) {
            command
                .env("HOME", self.path("home"))
                .env_remove("XDG_DATA_HOME")
                .env_remove("XDG_CONFIG_HOME")
                // Do not write into the metadata store of the desktop session of the developer.
                .env("GIO_USE_VFS", "local");
        }
        let out = command.output().unwrap_or_else(|e| panic!("{}: {e}", program.display()));
        let text = [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).into_owned()).concat();
        (out.status.code().unwrap(), text)
    }

    /// Builds the installer for the project `toml`; `{id}` and `{scope}` are filled in.
    fn build(&self, version: &str, toml: &str) -> PathBuf {
        let toml = toml.replace("ID", &self.id).replace("SCOPE", self.scope).replace("VERSION", version);
        fs::write(self.path("installwerk.toml"), toml).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_installwerk"));
        command.args(["build", "--fast"]).current_dir(self.dir.path());
        let out = command.env("INSTALLWERK_RUNTIMES", runtimes()).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let mut files = fs::read_dir(self.path("out")).unwrap().map(|e| e.unwrap().path());
        let is_installer = |name: &str| name.contains(&format!("-{version}-")) && !name.contains("Portable");
        let file = files.find(|p| is_installer(&p.to_string_lossy())).unwrap();
        if file.extension().is_none_or(|e| e != "zip") {
            return file;
        }
        let folder = self.path(&format!("unpacked-{version}"));
        fs::create_dir_all(&folder).unwrap();
        assert!(
            Command::new("unzip").arg("-q").arg(&file).arg("-d").arg(&folder).status().unwrap().success()
        );
        fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path().join("Contents/MacOS/installer")
    }

    fn uninstaller(&self) -> PathBuf {
        let state = match (env::consts::OS, self.scope) {
            ("windows", "user") => PathBuf::from(env::var_os("LOCALAPPDATA").unwrap()).join("Installwerk"),
            ("windows", _) => PathBuf::from(env::var_os("CommonProgramFiles").unwrap()).join("Installwerk"),
            ("macos", "user") => self.path("home/Library/Application Support/Installwerk"),
            ("macos", _) => "/Library/Application Support/Installwerk".into(),
            (_, "user") => self.path("home/.local/share/installwerk"),
            ("freebsd", _) => "/var/db/installwerk".into(),
            _ => "/var/lib/installwerk".into(),
        };
        state.join(&self.id).join(format!("uninstall{EXE}"))
    }

    fn uninstall(&self) {
        assert_eq!(self.run(&self.uninstaller(), &["--silent", "--delete-settings"]).0, 0);
    }
}

/// All files below a folder with their contents.
fn snapshot(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            all.insert(path.clone(), Vec::new());
            all.extend(snapshot(&path));
        } else {
            all.insert(path.clone(), fs::read(&path).unwrap_or_default());
        }
    }
    all
}

const PROJECT: &str = r#"
[app]
id = "ID"
name = "Acme Notes"
version = "VERSION"
publisher = "Acme"
description = { en = "Simple notes", de = "Einfache Notizen" }
main = "notes"
icon = "icon.png"

[install]
scope = "SCOPE"

[[files]]
from = "dist/{os}"

[shortcuts]
desktop = true
autostart = true

[[file_types]]
extension = "acmenote"
name = { en = "Acme note", de = "Acme-Notiz" }
only = ["windows", "linux", "freebsd"]

[[links]]
scheme = "acme-notes-test"
only = ["windows", "linux", "freebsd"]

[environment]
commands = ["notes"]
variables = { ACME_NOTES_TEST = "{app}" }

[[registry]]
key = "Software\\Acme\\Notes Test"
name = "Folder"
value = "{app}"

[[registry]]
key = "Software\\Acme\\Notes Test"
name = "Count"
value = 3

[[commands]]
run = "notes"
args = ["{app}/ran.txt"]
undo = { run = "notes", args = ["{app}/ran.txt", "delete"] }
"#;

/// The tests look at the whole system, so only one of them may change it at a time.
static ALONE: Mutex<()> = Mutex::new(());

fn computer(name: &str, scope: &'static str) -> Computer {
    let id = format!("installwerk-test-{name}-{}", std::process::id());
    let c = Computer { dir: tempfile::tempdir().unwrap(), id, scope };
    fs::create_dir_all(c.path("home/Desktop")).unwrap();
    fs::create_dir_all(c.path("dist/windows")).unwrap();
    for file in ["home/.profile", "home/.zprofile"] {
        fs::write(c.path(file), "# mine\n").unwrap();
    }
    // The command writes a file, the counterpart deletes it.
    let script = "#!/bin/sh\nif [ \"$2\" = delete ]; then rm \"$1\"; else echo done > \"$1\"; fi\n";
    for os in ["linux", "freebsd", "macos"] {
        fs::create_dir_all(c.path(&format!("dist/{os}"))).unwrap();
        fs::write(c.path(&format!("dist/{os}/notes")), script).unwrap();
    }
    let script = "@echo off\r\nif \"%2\"==\"delete\" (del \"%~f1\") else (echo done> \"%~f1\")\r\n";
    fs::write(c.path("dist/windows/notes.cmd"), script).unwrap();
    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/notes/assets/icon.png");
    fs::copy(icon, c.path("icon.png")).unwrap();
    c
}

#[test]
fn everything_appears_and_disappears() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let c = computer("system", "user");
    let home = c.path("home");
    let before = (snapshot(&home), system_state());
    let app = c.path("Acme Notes");
    let setup = c.build("1.0", PROJECT);
    let install = || c.run(&setup, &["--silent", "--folder", app.to_str().unwrap()]);
    assert_eq!(install(), (0, String::new()));
    assert_eq!(fs::read_to_string(app.join("ran.txt")).unwrap().trim(), "done");
    check_present(&c, &app);

    // A repair neither duplicates nor loses anything.
    let installed = (snapshot(&home), system_state());
    assert_eq!(install().0, 0);
    let again = (snapshot(&home), system_state());
    let files = |s: &BTreeMap<PathBuf, Vec<u8>>| s.keys().cloned().collect::<Vec<_>>();
    assert_eq!(files(&installed.0), files(&again.0));
    assert_eq!(installed.1, again.1);

    // The next version drops most of it.
    let start = PROJECT.find("[shortcuts]").unwrap();
    let small = format!("{}\n[shortcuts]\nmenu = false\ndesktop = false\n", &PROJECT[..start]);
    let two = c.build("2.0", &small);
    assert_eq!(c.run(&two, &["--silent"]).0, 0);
    check_absent(&c);

    // And back, to uninstall the full version.
    assert_eq!(c.run(&setup, &["--silent"]).0, 5, "no downgrade");
    let three = c.build("3.0", PROJECT);
    assert_eq!(c.run(&three, &["--silent"]).0, 0);
    check_present(&c, &app);
    c.uninstall();
    assert_eq!((snapshot(&home), system_state()), before);
}

/// Commands and variables have to arrive in every shell, also after upgrades and as long as any program needs them.
#[cfg(unix)]
#[test]
fn shells_find_commands_until_the_last_program_is_gone() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let c = computer("shells", "user");
    let home = c.path("home");
    // Nobody promises that these files are valid texts. Bash ignores the first one as soon as the second one exists.
    fs::write(home.join(".profile"), b"# caf\xe9\n").unwrap();
    fs::write(home.join(".bash_profile"), "# mine\n").unwrap();
    for os in ["linux", "freebsd", "macos"] {
        fs::copy(c.path(&format!("dist/{os}/notes")), c.path(&format!("dist/{os}/other"))).unwrap();
    }
    let before = snapshot(&home);

    let start = PROJECT.find("[shortcuts]").unwrap();
    let project = |id: &str, command: &str| {
        // Without the icon, only the records of both programs share a folder in some places.
        let head = PROJECT[..start].replace("ID", id).replace("Acme Notes", command);
        let head = head.replace("icon = \"icon.png\"\n", "");
        let variables = "variables = { ACME_TEXT = \"one\\ntwo\" }\n";
        format!(
            "{head}[shortcuts]\nmenu = false\ndesktop = false\n[environment]\ncommands = [\"{command}\"]\n{variables}"
        )
    };
    let bin = home.join(".local/bin");
    // What people have after they have logged in again.
    let path = env::join_paths([&bin, Path::new("/usr/bin"), Path::new("/bin")]).unwrap();
    let install = |setup: &Path, folder: &str| {
        let mut command = Command::new(setup);
        command.args(["--silent", "--folder"]).arg(c.path(folder)).env("PATH", &path).env("HOME", &home);
        assert!(command.env_remove("XDG_DATA_HOME").status().unwrap().success());
    };
    let check = |command: &str| {
        for shell in ["sh", "bash", "zsh"] {
            let script = format!("command -v {command} && echo \"$ACME_TEXT\"");
            let mut login = Command::new(shell);
            login.args(["-l", "-c", &script]).env_clear().env("HOME", &home).env("PATH", "/usr/bin:/bin");
            let Ok(out) = login.output() else { continue };
            let expected = format!("{}\none\ntwo\n", bin.join(command).display());
            assert_eq!(String::from_utf8_lossy(&out.stdout), expected, "{command} in {shell}");
        }
    };

    assert_eq!(c.run(&c.build("1.0", &project("ID", "notes")), &["--silent"]).0, 0);
    check("notes");
    install(&c.build("2.0", &project("ID", "notes")), "notes");
    check("notes");
    let other = format!("{}-other", c.id);
    install(&c.build("3.0", &project(&other, "other")), "other");
    c.uninstall();
    check("other");
    let uninstaller = c.uninstaller().parent().unwrap().with_file_name(&other).join("uninstall");
    assert_eq!(c.run(&uninstaller, &["--silent"]).0, 0);
    assert_eq!(snapshot(&home), before);
}

/// Templates of other programs often have names like that. Nothing may take them for placeholders.
#[test]
fn braces_in_names_and_arguments_stay() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let c = computer("braces", "user");
    let names = ["a{b}.txt", "{{name}}.tpl", "{x}/y.txt"];
    for os in ["windows", "linux", "freebsd", "macos"] {
        for name in names {
            let path = c.path(&format!("dist/{os}/{name}"));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, name).unwrap();
        }
    }
    let start = PROJECT.find("[shortcuts]").unwrap();
    let rest = "[shortcuts]\nmenu = false\ndesktop = false\n[[commands]]\nrun = \"notes\"\nargs = [\"{app}/{{ran}}.txt\"]\n\
                [build]\nformats = [\"installer\", \"portable\"]\n";
    let setup = c.build("1.0", &format!("{}{rest}", &PROJECT[..start]));
    let list = c.run(&setup, &["--list"]).1;
    let (app, unpacked) = (c.path("Acme Notes"), c.path("unpacked"));
    assert_eq!(c.run(&setup, &["--extract", unpacked.to_str().unwrap()]).0, 0);
    assert_eq!(c.run(&setup, &["--silent", "--folder", app.to_str().unwrap()]), (0, String::new()));
    for name in names {
        assert!(list.contains(&format!("{{app}}/{name}\n")), "{list}");
        for folder in [&app, &unpacked] {
            assert_eq!(fs::read_to_string(folder.join(name)).unwrap(), name);
        }
    }
    assert_eq!(fs::read_to_string(app.join("{ran}.txt")).unwrap().trim(), "done");
    if cfg!(target_os = "linux") {
        let mut files = fs::read_dir(c.path("out")).unwrap().map(|e| e.unwrap().path());
        let archive = files.find(|p| p.extension().is_some_and(|e| e == "gz")).unwrap();
        let contents = Command::new("tar").arg("-tzf").arg(archive).output().unwrap().stdout;
        let contents = String::from_utf8_lossy(&contents).into_owned();
        assert!(names.iter().all(|name| contents.contains(&format!("/{name}\n"))), "{contents}");
    }
    fs::remove_file(app.join("{ran}.txt")).unwrap();
    c.uninstall();
    assert!(!app.exists());
}

/// Programs with data of their own have to know whether people want to get rid of that as well.
#[test]
fn commands_know_whether_settings_are_deleted() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let c = computer("settings", "user");
    let start = PROJECT.find("[shortcuts]").unwrap();
    // The command writes a file with the answer as its name.
    let answer = c.path("{delete_settings}");
    let command = format!("run = \"notes\"\nargs = ['{}']\n", c.path("installed").display());
    let undo = format!("undo = {{ run = \"notes\", args = ['{}'] }}\n", answer.display());
    let shortcuts = "[shortcuts]\nmenu = false\ndesktop = false\n";
    let setup = c.build("1.0", &format!("{}{shortcuts}[[commands]]\n{command}{undo}", &PROJECT[..start]));
    let app = c.path("Acme Notes");
    for (options, expected) in [(&["--silent"][..], "false"), (&["--silent", "--delete-settings"], "true")] {
        assert_eq!(c.run(&setup, &["--silent", "--folder", app.to_str().unwrap()]).0, 0);
        assert_eq!(c.run(&c.uninstaller(), options).0, 0);
        assert!(c.path(expected).is_file(), "{expected}");
        fs::remove_file(c.path(expected)).unwrap();
    }

    // Whoever undoes a failed installation does not want to lose anything.
    let failing =
        format!("{undo}[[commands]]\nrun = \"notes\"\nargs = ['{}']\n", c.path("no/folder").display());
    let setup = c.build("2.0", &format!("{}{shortcuts}[[commands]]\n{command}{failing}", &PROJECT[..start]));
    // Batch files report success although they could not write; then there is nothing to test.
    if c.run(&setup, &["--silent", "--folder", app.to_str().unwrap()]).0 != 0 || cfg!(unix) {
        assert!(c.path("false").is_file());
    }
}

/// The installed version keeps working, including what its commands have set up.
#[test]
fn a_failed_upgrade_brings_back_the_old_version() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let c = computer("back", "user");
    let start = PROJECT.find("[shortcuts]").unwrap();
    let command = &PROJECT[PROJECT.find("[[commands]]").unwrap()..];
    let project = format!("{}[shortcuts]\nmenu = false\ndesktop = false\n\n{command}", &PROJECT[..start]);
    let app = c.path("Acme Notes");
    let setup = c.build("1.0", &project);
    assert_eq!(c.run(&setup, &["--silent", "--folder", app.to_str().unwrap()]).0, 0);
    fs::write(app.join("ran.txt"), "by the first version").unwrap();
    let before = snapshot(&app);

    // Programs that do not exist fail on every system.
    let two = c.build("2.0", &format!("{project}\n[[commands]]\nrun = \"installwerk-missing\"\n"));
    let (code, text) = c.run(&two, &["--silent"]);
    assert_eq!(code, 1, "{text}");
    assert_eq!(fs::read_to_string(app.join("ran.txt")).unwrap().trim(), "done", "the command has run again");
    fs::write(app.join("ran.txt"), "by the first version").unwrap();
    assert_eq!(snapshot(&app), before);
    c.uninstall();
    assert!(!app.exists());
}

/// Programs on Windows have always asked for a restart with this result.
#[cfg(windows)]
#[test]
fn commands_can_ask_for_a_restart() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let c = computer("restart", "user");
    let start = PROJECT.find("[shortcuts]").unwrap();
    let command = "[[commands]]\nrun = \"cmd\"\nargs = [\"/c\", \"exit 3010\"]\n";
    let project = format!("{}[shortcuts]\nmenu = false\ndesktop = false\n\n{command}", &PROJECT[..start]);
    let app = c.path("Acme Notes");
    assert_eq!(c.run(&c.build("1.0", &project), &["--silent", "--folder", app.to_str().unwrap()]).0, 10);
    c.uninstall();
    assert!(!app.exists());
}

/// Virus scanners look at programs at any time, even when the uninstaller is just about to disappear.
#[cfg(windows)]
#[test]
fn a_busy_uninstaller_disappears_as_well() {
    use std::{os::windows::fs::OpenOptionsExt, thread, time::Duration};
    const FILE_SHARE_READ: u32 = 1;

    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let c = computer("busy", "user");
    let start = PROJECT.find("[shortcuts]").unwrap();
    let project = format!("{}[shortcuts]\nmenu = false\ndesktop = false\n", &PROJECT[..start]);
    let app = c.path("Acme Notes");
    assert_eq!(c.run(&c.build("1.0", &project), &["--silent", "--folder", app.to_str().unwrap()]).0, 0);
    // Nobody can rename or delete a file that is open like this.
    let file = fs::File::options().read(true).share_mode(FILE_SHARE_READ).open(c.uninstaller()).unwrap();
    let scanner = thread::spawn(move || {
        thread::sleep(Duration::from_millis(700));
        drop(file);
    });
    c.uninstall();
    assert!(!c.uninstaller().parent().unwrap().exists());
    scanner.join().unwrap();
}

/// If a command fails, nothing of all this remains.
#[test]
fn a_failing_command_undoes_everything() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let c = computer("failing", "user");
    let home = c.path("home");
    let before = (snapshot(&home), system_state());
    let app = c.path("Acme Notes");
    let failing =
        format!("{PROJECT}\n[[commands]]\nrun = \"notes\"\nargs = [\"{{app}}/missing/folder/x\"]\n");
    let setup = c.build("1.0", &failing);
    let (code, text) = c.run(&setup, &["--silent", "--folder", app.to_str().unwrap()]);
    if cfg!(windows) && code == 0 {
        // Batch files report success although they could not write; then there is nothing to test.
        c.uninstall();
        return;
    }
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("failed"), "{text}");
    assert_eq!((snapshot(&home), system_state()), before);
    assert!(!app.exists());
}

/// On these systems everything is in the personal folder.
#[cfg(unix)]
fn system_state() -> Vec<String> {
    Vec::new()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn check_present(c: &Computer, app: &Path) {
    let home = c.path("home");
    let entry = home.join(format!(".local/share/applications/{}.desktop", c.id));
    let text = fs::read_to_string(&entry).unwrap();
    let app = app.display();
    for expected in [
        "Name=Acme Notes\n".to_owned(),
        "Comment=Simple notes\n".into(),
        "Comment[de]=Einfache Notizen\n".into(),
        format!("Exec=\"{app}/notes\" %U\n"),
        format!("Icon={}\n", c.id),
        "MimeType=application/x-acme-notes-acmenote;x-scheme-handler/acme-notes-test;\n".into(),
        "[Desktop Action uninstall]\n".into(),
    ] {
        assert!(text.contains(&expected), "expected {expected:?} in {text}");
    }
    if let Ok(out) = Command::new("desktop-file-validate").arg(&entry).output() {
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    }
    let png = fs::read(home.join(format!(".local/share/icons/hicolor/256x256/apps/{}.png", c.id))).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    let mime = fs::read_to_string(home.join(format!(".local/share/mime/packages/{}.xml", c.id))).unwrap();
    assert!(mime.contains("<glob pattern=\"*.acmenote\"/>") && mime.contains("xml:lang=\"de\">Acme-Notiz<"));
    assert!(home.join("Desktop/Acme Notes.desktop").exists());
    assert!(
        home.join(format!(".config/autostart/{}-2.desktop", c.id)).exists(),
        "{:?}",
        snapshot(&home).keys()
    );
    assert_eq!(fs::read_link(home.join(".local/bin/notes")).unwrap(), Path::new(&format!("{app}/notes")));
    let profile = fs::read_to_string(home.join(".profile")).unwrap();
    assert!(profile.starts_with("# mine\nexport PATH=\"$HOME/.local/bin:$PATH\""), "{profile}");
    assert_eq!(profile.matches(&format!("export ACME_NOTES_TEST='{app}'")).count(), 1, "{profile}");
}

#[cfg(all(unix, not(target_os = "macos")))]
fn check_absent(c: &Computer) {
    let home = c.path("home");
    assert_eq!(fs::read_to_string(home.join(".profile")).unwrap(), "# mine\n");
    for gone in ["Desktop/Acme Notes.desktop", ".local/bin/notes", ".local/share/applications", ".config"] {
        assert!(home.join(gone).symlink_metadata().is_err(), "{gone} is still there");
    }
}

#[cfg(target_os = "macos")]
fn check_present(c: &Computer, app: &Path) {
    let home = c.path("home");
    assert_eq!(fs::read_link(home.join("Desktop/Acme Notes")).unwrap(), app.join("notes"));
    assert_eq!(fs::read_link(home.join(".local/bin/notes")).unwrap(), app.join("notes"));
    let mut agents = fs::read_dir(home.join("Library/LaunchAgents")).unwrap();
    let agent = agents.next().unwrap().unwrap().path();
    assert!(Command::new("plutil").arg("-lint").arg(&agent).status().unwrap().success());
    let profile = fs::read_to_string(home.join(".zprofile")).unwrap();
    assert!(profile.starts_with("# mine\nexport PATH="), "{profile}");
    assert_eq!(profile.matches("export ACME_NOTES_TEST='").count(), 1, "{profile}");
}

#[cfg(target_os = "macos")]
fn check_absent(c: &Computer) {
    let home = c.path("home");
    assert_eq!(fs::read_to_string(home.join(".zprofile")).unwrap(), "# mine\n");
    for gone in ["Desktop/Acme Notes", ".local/bin/notes", "Library/LaunchAgents"] {
        assert!(home.join(gone).symlink_metadata().is_err(), "{gone} is still there");
    }
}

/// Everything in the registry that the test could have changed.
#[cfg(windows)]
fn system_state() -> Vec<String> {
    let query = |args: &[&str]| {
        let out = Command::new("reg").arg("query").args(args).output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let programs = query(&["HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall", "/s"]);
    vec![
        query(&["HKCU\\Environment"]),
        query(&["HKCU\\Software\\Acme", "/s"]),
        ["acme-notes-test", ".acmenote"]
            .map(|k| query(&[&format!("HKCU\\Software\\Classes\\{k}"), "/s"]))
            .concat(),
        programs.lines().filter(|l| !l.contains("InstallDate")).collect::<Vec<_>>().join("\n"),
    ]
}

#[cfg(windows)]
fn check_present(c: &Computer, app: &Path) {
    let [environment, acme, classes, programs] = system_state().try_into().unwrap();
    let app = app.to_string_lossy();
    assert!(environment.lines().any(|l| l.contains("Path") && l.contains(&*app)), "{environment}");
    assert!(environment.contains("ACME_NOTES_TEST"), "{environment}");
    assert!(acme.contains("Folder") && acme.contains("0x3"), "{acme}");
    for part in ["acme-notes-test", "URL Protocol", ".acmenote", "notes.cmd\\\" \\\"%1"] {
        assert!(classes.contains(&part.replace("\\\"", "\"")), "expected {part} in {classes}");
    }
    assert!(programs.contains(&c.id) && programs.contains("QuietUninstallString"), "{programs}");
    for folder in shortcut_folders() {
        assert!(folder.join("Acme Notes.lnk").exists(), "no shortcut in {}", folder.display());
    }
}

#[cfg(windows)]
fn shortcut_folders() -> [PathBuf; 3] {
    let menu =
        PathBuf::from(env::var_os("APPDATA").unwrap()).join("Microsoft\\Windows\\Start Menu\\Programs");
    let desktop = Command::new("powershell")
        .args(["-NoProfile", "-Command", "[Environment]::GetFolderPath('Desktop')"])
        .output()
        .unwrap();
    let desktop = String::from_utf8_lossy(&desktop.stdout).trim().to_owned();
    [menu.join("Startup"), menu, desktop.into()]
}

#[cfg(windows)]
fn check_absent(_: &Computer) {
    let [environment, acme, classes, _] = system_state().try_into().unwrap();
    assert!(!environment.contains("ACME_NOTES_TEST") && !environment.contains("Acme Notes"), "{environment}");
    assert!(!acme.contains("Notes Test"), "{acme}");
    assert!(!classes.contains("acme-notes-test"), "{classes}");
    for folder in shortcut_folders() {
        assert!(!folder.join("Acme Notes.lnk").exists());
    }
}

/// Small desktops lack libraries for windows. Whoever starts the installer with a click must not be left with nothing.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn without_a_window_the_installer_asks_in_a_terminal() {
    use std::{os::unix::fs::PermissionsExt, process::Stdio};
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let c = computer("terminal", "user");
    let installer = c.build("1.0.0", PROJECT);
    // Stands for the program that opens a terminal. It types, shows nothing and ends at the end.
    let (folder, shown) = (c.path("programs"), c.path("shown.txt"));
    fs::create_dir(&folder).unwrap();
    let terminal = folder.join("xdg-terminal-exec");
    let script = format!(
        "#!/bin/sh\nyes \"$ANSWER\" | \"$@\" > '{0}.new' 2>&1\nmv '{0}.new' '{0}'\n",
        shown.display()
    );
    fs::write(&terminal, script).unwrap();
    fs::set_permissions(&terminal, fs::Permissions::from_mode(0o755)).unwrap();
    let start = |program: &Path, answer: &str, search_path: &str| {
        let mut command = Command::new(program);
        command.args(["--language", "en"]).current_dir(c.dir.path()).stdin(Stdio::null());
        command.env("PATH", search_path).env("ANSWER", answer);
        // A screen that nobody can reach.
        command.env("DISPLAY", ":4711").env_remove("WAYLAND_DISPLAY").env_remove("WAYLAND_SOCKET");
        command.env("HOME", c.path("home")).env_remove("XDG_DATA_HOME").env_remove("XDG_CONFIG_HOME");
        let out = command.output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let (code, error) = start(&installer, "", "/nowhere");
    assert!(code == Some(1) && !error.is_empty() && !c.uninstaller().exists(), "{code:?} {error}");

    let search_path = format!("{}:{}", folder.display(), env::var("PATH").unwrap());
    assert_eq!(start(&installer, "", &search_path), (Some(0), String::new()));
    let wait = || {
        for _ in 0..200 {
            if let Ok(text) = fs::read_to_string(&shown) {
                fs::remove_file(&shown).unwrap();
                return text;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("nothing was shown");
    };
    let text = wait();
    assert!(text.contains("Acme Notes is ready") && text.trim_end().ends_with("Close / Enter"), "{text}");
    assert!(c.uninstaller().is_file());

    assert_eq!(start(&c.uninstaller(), "y", &search_path), (Some(0), String::new()));
    let text = wait();
    assert!(text.contains("Acme Notes") && !c.uninstaller().exists(), "{text}");
}
