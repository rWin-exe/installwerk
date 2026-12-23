//! Portable archives and packages for package managers, checked with the programs that people use for them.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const LONG: &str = "a-folder-with-a-rather-long-name/and-another-one-inside-of-it-that-is-long-as-well/übersicht für alle.txt";

struct Project(tempfile::TempDir);

impl Project {
    fn new(settings: &str) -> Project {
        let project = Project(tempfile::tempdir().unwrap());
        // A real program, so that there is something to find out about it.
        let program = fs::read(env::current_exe().unwrap()).unwrap();
        project.write("app/notes", &program);
        project.write("app/settings.ini", b"[a]\n");
        project.write(&format!("app/{LONG}"), b"long");
        project.write("app/empty/keep/.hidden", b"");
        let text = format!(
            "[app]\nname = \"Acme Notes\"\nid = \"acme.notes\"\nversion = \"2.0.0-beta.1\"\npublisher = \"Acme\"\n\
             main = \"notes\"\ndescription = \"Writes notes.\\nAnd keeps them.\"\n\n\
             [[files]]\nfrom = \"app/**\"\n\n[[files]]\nfrom = \"app/settings.ini\"\nkeep = true\n\n{settings}"
        );
        project.write("installwerk.toml", text.as_bytes());
        project
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn write(&self, name: &str, data: &[u8]) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    /// Builds one form and returns the only file that comes out.
    fn build(&self, target: &str, format: &str) -> PathBuf {
        let _ = fs::remove_dir_all(self.path("out"));
        let mut args = vec!["build", ".", "--target", target, "--format", format];
        // The test program in the packages is large, the one in disk images is small.
        if format != "dmg" {
            args.push("--fast");
        }
        run(env!("CARGO_BIN_EXE_installwerk"), &args, self.0.path());
        let files: Vec<PathBuf> =
            fs::read_dir(self.path("out")).unwrap().map(|e| e.unwrap().path()).collect();
        assert_eq!(files.len(), 1, "{files:?}");
        files.into_iter().next().unwrap()
    }
}

fn run(program: &str, args: &[&str], folder: &Path) -> String {
    let out = Command::new(program).args(args).current_dir(folder).output();
    let out = out.unwrap_or_else(|e| panic!("cannot start {program}: {e}"));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{program} {args:?}\n{text}{}", String::from_utf8_lossy(&out.stderr));
    text
}

/// Not every computer has these programs, but the automatic tests must not skip anything.
fn has(program: &str) -> bool {
    let found = Command::new(program).arg("--version").output().is_ok();
    assert!(found || env::var_os("CI").is_none() || !cfg!(target_os = "linux"), "{program} is missing");
    found
}

fn name(path: &Path) -> &str {
    path.file_name().unwrap().to_str().unwrap()
}

#[test]
fn portable_archives_contain_the_program_in_a_folder() {
    let project = Project::new("");
    for (target, expected) in [
        ("linux-x64", "Acme-Notes-Portable-2.0.0-beta.1-linux-x64.tar.gz"),
        ("windows-x64", "Acme-Notes-Portable-2.0.0-beta.1-windows-x64.zip"),
    ] {
        let archive = project.build(target, "portable");
        assert_eq!(name(&archive), expected);
        // Nobody unpacks an archive for Linux there, and the tool of Windows does not know its umlauts.
        if cfg!(windows) && target == "linux-x64" {
            continue;
        }
        let folder = project.path(target);
        fs::create_dir_all(&folder).unwrap();
        // GNU tar does not know ZIP archives.
        if cfg!(target_os = "linux") && target == "windows-x64" {
            run("python3", &["-m", "zipfile", "-e", archive.to_str().unwrap(), "."], &folder);
        } else {
            run("tar", &["-xf", archive.to_str().unwrap()], &folder);
        }
        let root = folder.join("Acme Notes 2.0.0-beta.1");
        assert_eq!(fs::read(root.join(LONG)).unwrap(), b"long");
        assert!(root.join("empty/keep/.hidden").is_file());
        assert_eq!(fs::read(root.join("notes")).unwrap(), fs::read(project.path("app/notes")).unwrap());
        #[cfg(unix)]
        if target == "linux-x64" {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(root.join("notes").metadata().unwrap().permissions().mode() & 0o777, 0o755);
        }
    }
}

const SETTINGS: &str = "[environment]\ncommands = [\"notes\"]\nvariables = { ACME = \"it's {app}\" }\n\n\
    [[file_types]]\nextension = \"note\"\nname = \"Note\"\n\n\
    [[services]]\nname = \"acme-sync\"\nprogram = \"notes\"\n\n\
    [requirements]\nglibc = \"2.28\"\ndeb = [\"ffmpeg\"]\nrpm = [\"ffmpeg >= 6\"]\n";

#[test]
fn debian_packages_are_complete() {
    let project = Project::new(SETTINGS);
    let package = project.build("linux-x64", "deb");
    assert_eq!(name(&package), "acme-notes_2.0.0~beta.1_amd64.deb", "a trial version is older");
    if !has("dpkg-deb") {
        return;
    }
    let file = package.to_str().unwrap();
    let field = |name: &str| run("dpkg-deb", &["-f", file, name], project.0.path()).trim().to_owned();
    assert_eq!(field("Maintainer"), "Acme");
    assert_eq!(field("Description"), "Writes notes\n Writes notes.\n And keeps them.");
    let depends = field("Depends");
    assert!(depends.starts_with("libc6 (>= 2.28)") && depends.ends_with("ffmpeg"), "{depends}");
    if cfg!(target_os = "linux") {
        assert!(depends.contains("libgcc-s1"), "found in the program itself: {depends}");
    }

    run("dpkg-deb", &["-R", file, "content"], project.0.path());
    let content = project.path("content");
    assert_eq!(fs::read(content.join("opt/acme-notes").join(LONG)).unwrap(), b"long");
    let list = run("dpkg-deb", &["-c", file], project.0.path());
    assert!(list.contains("./usr/bin/notes -> /opt/acme-notes/notes\n"), "{list}");
    let text = |path: &str| fs::read_to_string(content.join(path)).unwrap();
    assert_eq!(text("etc/profile.d/acme-notes.sh"), "export ACME='it'\\''s /opt/acme-notes'\n");
    assert_eq!(text("DEBIAN/conffiles"), "/opt/acme-notes/settings.ini\n");
    assert!(text("DEBIAN/postinst").contains("systemctl enable 'acme-sync.service'"));
    assert!(text("DEBIAN/prerm").contains("systemctl disable --now 'acme-sync.service'"));
    assert!(text("usr/share/applications/acme.notes.desktop").contains("Exec=\"/opt/acme-notes/notes\" %U"));
    for script in ["postinst", "prerm"] {
        run("sh", &["-n", &format!("DEBIAN/{script}")], &content);
    }
}

#[test]
fn rpm_packages_are_complete() {
    let project = Project::new(SETTINGS);
    let package = project.build("linux-x64", "rpm");
    assert_eq!(name(&package), "acme-notes-2.0.0~beta.1-1.x86_64.rpm");
    if !has("rpm") {
        return;
    }
    let file = package.to_str().unwrap();
    let query =
        |args: &[&str]| run("rpm", &[&["-qp", "--nosignature"], args, &[file]].concat(), project.0.path());
    run("rpm", &["-K", "--nosignature", file], project.0.path());
    assert_eq!(
        query(&["--qf", "%{NAME} %{VENDOR} %{ARCH} %{SUMMARY}"]),
        "acme-notes Acme x86_64 Writes notes"
    );
    let needs = query(&["--requires"]);
    assert!(needs.contains("ffmpeg >= 6") && needs.contains("libc.so.6(GLIBC_2.28)(64bit)"), "{needs}");
    if cfg!(target_os = "linux") {
        assert!(needs.contains("libgcc_s.so.1()(64bit)"), "{needs}");
    }
    let files = query(&["-l"]);
    assert!(files.contains(&format!("/opt/acme-notes/{LONG}\n")), "{files}");
    assert!(!files.lines().any(|l| l == "/opt" || l == "/usr/bin"), "folders of the system belong to nobody");
    assert_eq!(query(&["-c"]), "/opt/acme-notes/settings.ini\n");
    assert!(query(&["--scripts"]).contains("systemctl enable 'acme-sync.service'"));

    // The real thing, but into a folder of its own.
    let root = project.path("root");
    fs::create_dir_all(&root).unwrap();
    let root = root.to_str().unwrap();
    let own = ["--root", root, "--dbpath", "/var/lib/rpm"];
    let install = Command::new("rpm")
        .args(own)
        .args(["-i", "--nodeps", "--noscripts", "--nosignature", file])
        .output()
        .unwrap();
    let message = String::from_utf8_lossy(&install.stderr);
    // Only the administrator may change the root folder.
    if message.contains("chroot") || message.contains("not permitted") {
        assert!(!install.status.success());
        return;
    }
    assert!(install.status.success(), "{message}");
    assert_eq!(fs::read(Path::new(root).join("opt/acme-notes").join(LONG)).unwrap(), b"long");
    run("rpm", &[&own[..], &["-V", "--nodeps", "--noscripts", "acme-notes"]].concat(), project.0.path());
}

/// An application for the Mac, with everything that is easily lost on the way.
fn application() -> Project {
    let project = Project(tempfile::tempdir().unwrap());
    let app = "dist/Acme Notes.app/Contents";
    project.write(&format!("{app}/Info.plist"), b"<plist><dict/></plist>");
    project.write(&format!("{app}/MacOS/notes"), b"#!/bin/sh\necho hello\n");
    project.write(&format!("{app}/Resources/empty.txt"), b"");
    project.write(
        &format!("{app}/Resources/large.bin"),
        &(0..3_000_000u32).map(|i| (i.wrapping_mul(i) >> 7) as u8).collect::<Vec<_>>(),
    );
    for i in 0..300 {
        project.write(&format!("{app}/Resources/für alle/Datei {i}.txt"), i.to_string().as_bytes());
    }
    #[cfg(unix)]
    {
        project.write(&format!("{app}/Frameworks/Core.framework/Versions/A/Core"), b"core");
        let link = project.path(&format!("{app}/Frameworks/Core.framework/Versions/Current"));
        std::os::unix::fs::symlink("A", link).unwrap();
    }
    let text = "[app]\nname = \"Acme Notes\"\nid = \"acme.notes\"\nversion = \"2.0\"\nmain = \"Acme Notes.app\"\n\n\
                [[files]]\nfrom = \"dist\"\n";
    project.write("installwerk.toml", text.as_bytes());
    project
}

/// Looks up every name, because the file system of disk images writes umlauts in another way.
fn compare_folders(expected: &Path, found: &Path) {
    let count = |folder: &Path| fs::read_dir(folder).unwrap().count();
    assert_eq!(count(expected), count(found), "{}", found.display());
    for entry in fs::read_dir(expected).unwrap().map(Result::unwrap) {
        let (from, to) = (entry.path(), found.join(entry.file_name()));
        let kind = entry.file_type().unwrap();
        if kind.is_symlink() {
            assert_eq!(fs::read_link(from).unwrap(), fs::read_link(to).unwrap());
        } else if kind.is_dir() {
            compare_folders(&from, &to);
        } else {
            assert!(fs::read(&from).unwrap() == fs::read(&to).unwrap(), "{}", to.display());
        }
    }
}

#[test]
fn disk_images_contain_the_application() {
    let project = application();
    let image = project.build("macos", "dmg");
    assert_eq!(name(&image), "Acme-Notes-2.0-macos.dmg");
    let bytes = fs::read(&image).unwrap();
    assert_eq!(&bytes[bytes.len() - 512..][..4], b"koly");
    if !cfg!(target_os = "macos") {
        return;
    }
    // The system itself judges best.
    let (file, folder) = (image.to_str().unwrap(), project.0.path());
    run("hdiutil", &["verify", file], folder);
    let mounted = project.path("mounted");
    fs::create_dir_all(&mounted).unwrap();
    let place = mounted.to_str().unwrap();
    let attached = run("hdiutil", &["attach", "-nobrowse", "-mountpoint", place, file], folder);
    let result = std::panic::catch_unwind(|| {
        let device = attached.split_whitespace().find(|w| w.starts_with("/dev/disk")).unwrap();
        run("fsck_hfs", &["-n", "-f", &device.replace("/dev/disk", "/dev/rdisk")], folder);
        compare_folders(&project.path("dist/Acme Notes.app"), &mounted.join("Acme Notes.app"));
        assert_eq!(fs::read_link(mounted.join("Applications")).unwrap(), Path::new("/Applications"));
        assert_eq!(run("mounted/Acme Notes.app/Contents/MacOS/notes", &[], folder), "hello\n");
        assert!(run("diskutil", &["info", place], folder).contains("Acme Notes"));
    });
    run("hdiutil", &["detach", "-force", place], folder);
    result.unwrap();
}

#[test]
fn the_same_files_give_the_same_packages() {
    let project = Project::new(SETTINGS);
    for format in ["portable", "deb", "rpm"] {
        let first = fs::read(project.build("linux-arm64", format)).unwrap();
        assert!(first == fs::read(project.build("linux-arm64", format)).unwrap(), "{format} changed");
    }
    let project = application();
    let first = fs::read(project.build("macos", "dmg")).unwrap();
    assert!(first == fs::read(project.build("macos", "dmg")).unwrap(), "the disk image changed");
}

#[test]
fn package_managers_get_their_descriptions() {
    let project = Project::new(
        "[environment]\ncommands = [\"notes\"]\n\n\
         [requirements]\nwindows = \"11\"\n\n\
         [build]\ntargets = [\"windows-x64\", \"windows-arm64\", \"macos\"]\nformats = [\"portable\"]\n\n\
         [publish]\nurl = \"https://acme.example/{version}/\"\nmanagers = [\"scoop\", \"homebrew\"]\n",
    );
    run(env!("CARGO_BIN_EXE_installwerk"), &["build", ".", "--fast"], project.0.path());
    let read = |path: &str| fs::read_to_string(project.path(path)).unwrap();
    let scoop: serde_json::Value = serde_json::from_str(&read("out/scoop/acme-notes.json")).unwrap();
    let file = &scoop["architecture"]["64bit"];
    assert_eq!(
        file["url"],
        "https://acme.example/2.0.0-beta.1/Acme-Notes-Portable-2.0.0-beta.1-windows-x64.zip"
    );
    assert_eq!(file["hash"].as_str().unwrap().len(), 64);
    assert_eq!(scoop["bin"], serde_json::json!([["notes", "notes"]]));
    assert_eq!(scoop["persist"], serde_json::json!(["settings.ini"]));
    assert!(scoop["architecture"]["arm64"].is_object());
    // Without an application bundle, there is nothing that could simply be copied.
    assert!(!project.path("out/homebrew").exists());

    let app = application();
    let text = fs::read_to_string(app.path("installwerk.toml")).unwrap();
    app.write(
        "installwerk.toml",
        format!(
            "{text}[requirements]\nmacos = \"13.1\"\n[build]\ntargets = [\"macos\"]\n\
             formats = [\"dmg\", \"portable\"]\n\
             [publish]\nurl = \"https://acme.example\"\nmanagers = [\"homebrew\"]\n"
        )
        .as_bytes(),
    );
    run(env!("CARGO_BIN_EXE_installwerk"), &["build", ".", "--fast"], app.0.path());
    let cask = fs::read_to_string(app.path("out/homebrew/acme-notes.rb")).unwrap();
    for part in [
        "cask \"acme-notes\" do\n  version \"2.0\"\n  sha256 \"",
        "\n  url \"https://acme.example/Acme-Notes-2.0-macos.dmg\"\n",
        "\n  depends_on macos: \">= :ventura\"\n",
        "\n  app \"Acme Notes.app\"\nend\n",
    ] {
        assert!(cask.contains(part), "{part:?} is missing:\n{cask}");
    }

    // A command for the terminal is linked as well.
    let text = fs::read_to_string(app.path("installwerk.toml")).unwrap();
    let command = "[environment]\ncommands = [\"Acme Notes.app/Contents/MacOS/notes\"]\n";
    app.write("installwerk.toml", format!("{text}{command}").as_bytes());
    run(env!("CARGO_BIN_EXE_installwerk"), &["build", ".", "--fast", "--format", "portable"], app.0.path());
    let cask = fs::read_to_string(app.path("out/homebrew/acme-notes.rb")).unwrap();
    let line = "\n  binary \"#{appdir}/Acme Notes.app/Contents/MacOS/notes\", target: \"notes\"\n";
    assert!(cask.contains(line), "{cask}");
}
