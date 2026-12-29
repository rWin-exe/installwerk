//! The whole way on the real system: create a project, build it, install, upgrade, uninstall.
//!
//! Uses the runtimes in the folder `INSTALLWERK_RUNTIMES`, if set. Otherwise the runtime is compiled first.

mod common;

use common::{EXE, Test, runtimes};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[test]
fn questions_can_be_answered_beforehand() {
    let t = Test::new("answers");
    t.write("dist/notes", "#!/bin/sh\n");
    t.write("dist/server.json", "{ \"port\": {answer:port}, \"mode\": \"{answer:mode}\" }");
    t.write(
        "installwerk.toml",
        &format!(
            "[app]\nid = \"{}\"\nname = \"Answers\"\nversion = \"0\"\n\
             [[files]]\nfrom = \"dist\"\nexclude = [\"*.json\"]\n\
             [[files]]\nfrom = \"dist/server.json\"\nfill = true\n\
             [[pages]]\ntitle = \"Server\"\n\
             [[pages.fields]]\nid = \"port\"\nlabel = \"Port\"\ntype = \"number\"\nrequired = true\n\
             [[pages.fields]]\nid = \"mode\"\nlabel = \"Mode\"\ntype = \"choice\"\nchoices = [\"calm\", \"quick\"]\n",
            t.id
        ),
    );
    let setup = t.build("1.0");
    let app = t.path("target");
    let folder = app.to_str().unwrap();
    assert_eq!(t.run(&setup, &["--silent", "--folder", folder]), 2, "the port is missing");
    assert_eq!(t.run(&setup, &["--silent", "--folder", folder, "--answer", "prot=1"]), 2);
    assert!(!app.exists());

    let file = t.path("answers.json");
    let save = ["--dry-run", "--folder", folder, "--answer", "port=8080", "--save-answers"];
    assert_eq!(t.run(&setup, &[&save[..], &[file.to_str().unwrap()]].concat()), 0);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"port\": \"8080\"") && text.contains("\"mode\": \"calm\""), "{text}");
    fs::write(&file, text.replace("calm", "quick")).unwrap();
    assert_eq!(t.run(&setup, &["--silent", "--answers", file.to_str().unwrap()]), 0);
    let server = fs::read_to_string(app.join("server.json")).unwrap();
    assert_eq!(server, "{ \"port\": 8080, \"mode\": \"quick\" }");

    // A new version remembers the answers.
    assert_eq!(t.run(&t.build("2.0"), &["--silent"]), 0);
    assert_eq!(fs::read_to_string(app.join("server.json")).unwrap(), server);
    assert_eq!(t.run(&t.state().join(format!("uninstall{EXE}")), &["--silent"]), 0);
    assert!(wait_until_gone(&app) && wait_until_gone(&t.state()));
}

/// Finished installers only know English and what the builder has put into them.
#[test]
fn the_terminal_speaks_the_language_of_the_user() {
    let t = Test::new("terminal");
    t.write("dist/notes", "#!/bin/sh\n");
    let args = if cfg!(windows) {
        fs::copy("C:\\Windows\\System32\\cmd.exe", t.path("driver.exe")).unwrap();
        "[\"/d\", \"/c\", \"exit 0\"]"
    } else {
        t.write("driver.exe", "#!/bin/sh\nexit 0\n");
        "[]"
    };
    t.write(
        "installwerk.toml",
        &format!(
            "[app]\nid = \"{}\"\nname = \"Terminal\"\nversion = \"1.0\"\n[[files]]\nfrom = \"dist\"\n\
             [[software]]\nname = \"Driver\"\nfound = {{ command = \"installwerk-missing\" }}\n\
             from = \"driver.exe\"\nargs = {args}\n",
            t.id
        ),
    );
    let setup = t.build("1.0");
    let folder = t.path("app");
    let options = ["--text", "--yes", "--language", "de", "--folder", folder.to_str().unwrap()];
    let out = t.command(&setup, &options);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    for expected in ["Driver wird installiert…", "Terminal ist startklar"] {
        assert!(text.contains(expected), "{expected} is missing in {text}");
    }
    let out = t.command(t.state().join(format!("uninstall{EXE}")), &["--text", "--yes"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("Terminal wurde entfernt"), "{out:?}");
}

fn is_native(runtime: &Path) -> bool {
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let name = runtime.file_stem().unwrap().to_string_lossy().into_owned();
    name == env::consts::OS || name == format!("{}-{arch}", env::consts::OS)
}

/// Windows deletes the uninstaller a moment after it has ended.
fn wait_until_gone(path: &Path) -> bool {
    let start = Instant::now();
    while path.exists() && start.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(100));
    }
    !path.exists()
}

#[test]
fn from_folder_to_installer_and_back() {
    let t = Test::new("basic");
    // Any real program will do; the runtime is at hand.
    let program = format!("dist/acme-notes{EXE}");
    t.write(&program, "");
    let runtime = fs::read_dir(runtimes()).unwrap().map(|e| e.unwrap().path());
    fs::copy(runtime.max_by_key(|p| is_native(p)).unwrap(), t.path(&program)).unwrap();
    t.write("dist/data/old.txt", "only in version 1");
    t.write("dist/data/shared.txt", "one");
    t.write("LICENSE.txt", "Be nice.");
    fs::create_dir(t.path("home")).unwrap();

    t.installwerk(&["new", "--yes"]);
    let project = fs::read_to_string(t.path("installwerk.toml")).unwrap();
    assert!(project.contains("name = \"Acme Notes\""), "{project}");
    let id = project.lines().find(|l| l.starts_with("id")).unwrap();
    fs::write(t.path("installwerk.toml"), project.replace(id, &format!("id = \"{}\"", t.id))).unwrap();
    assert!(t.installwerk(&["check"]).contains("The project is fine."));

    // First version.
    let app = t.path("place/Acme Notes");
    let folder = app.to_str().unwrap().to_owned();
    let one = t.build("1.0");
    assert_eq!(t.run(&one, &["--verify"]), 0);
    assert_eq!(t.run(&one, &["--dry-run", "--folder", &folder]), 0);
    assert!(!app.exists(), "a dry run changes nothing");
    assert_eq!(t.run(&one, &["--slient"]), 2);
    assert!(String::from_utf8_lossy(&t.command(&one, &["--licenses"]).stdout).contains("Inter (font)"));
    assert_eq!(t.run(&one, &["--silent", "--folder", &folder]), 0);
    let installed = app.join(format!("acme-notes{EXE}"));
    assert!(t.command(&installed, &["--version"]).status.success(), "the installed program runs");
    assert!(t.state().join("record.json").exists());

    // Whoever only wants to look at something does not lose the program.
    let uninstaller = t.state().join(format!("uninstall{EXE}"));
    for (options, code) in [
        (&["--dry-run"][..], 0),
        (&["--dry-run", "--uninstall"], 0),
        (&["--list"], 2),
        (&["--verify"], 2),
        (&["--licenses"], 2),
        (&["--extract", "unpacked"], 2),
        (&["--update", "--dry-run"], 2),
        (&["--uninstall", "--verify"], 2),
    ] {
        assert_eq!(t.run(&uninstaller, &[&["--silent"], options].concat()), code, "{options:?}");
        assert!(installed.is_file(), "{options:?}");
    }
    assert_eq!(t.run(&one, &["--silent", "--dry-run", "--uninstall"]), 0);
    let plan = String::from_utf8(t.command(&uninstaller, &["--dry-run"]).stdout).unwrap();
    let program = installed.components().collect::<PathBuf>();
    assert!(plan.contains(&format!("delete   {}", program.display())), "{plan}");

    // Second version, installed over the first one without naming the folder again.
    fs::remove_file(t.path("dist/data/old.txt")).unwrap();
    t.write("dist/data/shared.txt", "two");
    t.write("dist/data/new.txt", "only in version 2");
    let two = t.build("2.0");
    assert_eq!(t.run(&two, &["--silent"]), 0);
    assert_eq!(fs::read_to_string(app.join("data/shared.txt")).unwrap(), "two");
    assert!(app.join("data/new.txt").exists() && !app.join("data/old.txt").exists());
    assert_eq!(t.run(&one, &["--silent"]), 5, "older versions are refused");

    // And away.
    assert_eq!(t.run(&uninstaller, &["--silent"]), 0);
    assert!(!app.exists(), "the program folder is gone");
    assert!(wait_until_gone(&t.state()), "the uninstaller is gone");
    assert_eq!(fs::read_dir(t.path("home")).unwrap().count(), 0, "nothing is left in the home folder");
    // Windows needs a moment to let go of the uninstaller, which was moved to the shared folder.
    let shared = t.state().parent().unwrap().to_owned();
    let left = || fs::read_dir(&shared).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    for path in left().iter().filter(|p| p.extension().is_some()) {
        assert!(wait_until_gone(path), "left behind: {}", path.display());
    }
}

/// With a licence to agree to, dragging the application would not be enough.
#[test]
#[cfg(target_os = "macos")]
fn disk_images_contain_the_installer() {
    let t = Test::new("disk-image");
    t.write("dist/notes", "#!/bin/sh\necho hello\n");
    t.write("LICENSE", "Do what you want.");
    t.write(
        "installwerk.toml",
        &format!(
            "[app]\nid = \"{}\"\nname = \"Disk image\"\nversion = \"1.0\"\nlicense = \"LICENSE\"\n\
             [[files]]\nfrom = \"dist\"\n[build]\nformats = [\"dmg\"]\n",
            t.id
        ),
    );
    t.installwerk(&["build", "--fast"]);
    let image = fs::read_dir(t.path("out")).unwrap().next().unwrap().unwrap().path();
    let mounted = t.path("mounted");
    fs::create_dir_all(&mounted).unwrap();
    let hdiutil = |args: &[&str]| {
        let out = t.command("hdiutil", args);
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    };
    hdiutil(&["attach", "-nobrowse", "-mountpoint", mounted.to_str().unwrap(), image.to_str().unwrap()]);
    let app = t.path("app");
    let setup = mounted.join("Install Disk image.app/Contents/MacOS/installer");
    let code = t.run(&setup, &["--silent", "--folder", app.to_str().unwrap()]);
    let installed = app.join("notes").is_file();
    hdiutil(&["detach", "-force", mounted.to_str().unwrap()]);
    assert!(code == 0 && installed, "{code}");
    assert_eq!(t.run(&t.state().join("uninstall"), &["--silent"]), 0);
}

#[test]
fn a_shortened_download_is_recognised() {
    let t = Test::new("damaged");
    t.write("dist/notes.sh", "#!/bin/sh\n");
    t.write(
        "installwerk.toml",
        &format!("[app]\nid = \"{}\"\nname = \"X\"\nversion = \"1.0\"\n[[files]]\nfrom = \"dist\"\n", t.id),
    );
    let setup = t.build("1.0");
    let package = setup.parent().unwrap().join("../Resources/installer.pack");
    let package = if package.exists() { package } else { setup.clone() };
    let bytes = fs::read(&package).unwrap();
    fs::write(&package, &bytes[..bytes.len() - 100]).unwrap();
    assert_eq!(t.run(&setup, &["--silent"]), 6);
}

/// Installers for this system that were built on other systems, collected in the folder
/// `INSTALLWERK_FOREIGN`. They are made from `examples/notes`.
#[test]
fn installers_from_other_systems_work() {
    let Some(folder) = env::var_os("INSTALLWERK_FOREIGN") else { return };
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let wanted =
        if cfg!(target_os = "macos") { "-macos.".into() } else { format!("-{}-{arch}.", env::consts::OS) };
    let mut count = 0;
    for origin in fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
        for file in fs::read_dir(&origin).unwrap().map(|e| e.unwrap().path()) {
            let name = file.file_name().unwrap().to_string_lossy();
            // Disk images and packages for Windows Installer are tested by themselves.
            let other = [".dmg", ".msi"].iter().any(|ending| name.ends_with(ending));
            if !name.contains("-Setup-") || !name.contains(&wanted) || other {
                continue;
            }
            println!("{}", file.display());
            count += 1;
            let t = Test { dir: tempfile::tempdir().unwrap(), id: "example.acme-notes".into() };
            fs::create_dir(t.path("home")).unwrap();
            #[cfg(unix)]
            {
                // Archives of the continuous integration do not keep rights.
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
            }
            let setup = t.unpack(&file);
            let app = t.path("place/Acme Notes");
            assert_eq!(t.run(&setup, &["--verify"]), 0);
            assert_eq!(t.run(&setup, &["--silent", "--folder", app.to_str().unwrap()]), 0);
            let program = app.join(if cfg!(windows) { "notes.cmd" } else { "notes" });
            let out = t.command(&program, &[]);
            assert!(String::from_utf8_lossy(&out.stdout).contains("Acme Notes 1.4.0"), "{out:?}");
            assert!(app.join("templates/diary.md").exists() && app.join("settings.ini").exists());
            let uninstaller = t.state().join(format!("uninstall{EXE}"));
            assert_eq!(t.run(&uninstaller, &["--silent", "--delete-settings"]), 0);
            assert!(!app.exists() && wait_until_gone(&t.state()));
        }
    }
    assert!(count > 0, "no installer for this system was found");
}
