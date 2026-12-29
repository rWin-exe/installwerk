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
        // A real program, so that there is something to find out about it. Only those for the right processor count,
        // so it always claims to be for the one that most packages are built for here.
        let mut program = fs::read(env::current_exe().unwrap()).unwrap();
        if program.starts_with(b"\x7fELF") {
            program[18..20].copy_from_slice(&62u16.to_le_bytes());
        }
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

fn name_of(path: &Path) -> &str {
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
        assert_eq!(name_of(&archive), expected);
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
    [[commands]]\nrun = \"notes\"\nargs = [\"--set-up\"]\n\
    undo = { run = \"notes\", args = [\"--delete-data={delete_settings}\"] }\n\n\
    [requirements]\nglibc = \"2.28\"\nfreebsd = \"14.3\"\ndeb = [\"ffmpeg\"]\nrpm = [\"ffmpeg >= 6\", \"(a >= 1 or b)\"]\n\
    pacman = [\"ffmpeg>=6\"]\nxbps = [\"ffmpeg\"]\neopkg = [\"ffmpeg >= 6\"]\npisi = [\"ffmpeg >= 6\"]\n\
    gpkg = [\"media-video/ffmpeg >= 6\"]\nslackware = [\"ffmpeg\"]\napk = [\"ffmpeg\"]\npkg = [\"ffmpeg\"]\n";

#[test]
fn debian_packages_are_complete() {
    let project = Project::new(SETTINGS);
    let package = project.build("linux-x64", "deb");
    assert_eq!(name_of(&package), "acme-notes_2.0.0~beta.1_amd64.deb", "a trial version is older");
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
    assert!(text("DEBIAN/prerm").contains("'--delete-data=false'"), "settings stay");
    assert!(text("usr/share/applications/acme.notes.desktop").contains("Exec=\"/opt/acme-notes/notes\" %U"));
    for script in ["postinst", "prerm"] {
        run("sh", &["-n", &format!("DEBIAN/{script}")], &content);
    }
}

#[test]
fn rpm_packages_are_complete() {
    let project = Project::new(SETTINGS);
    let package = project.build("linux-x64", "rpm");
    assert_eq!(name_of(&package), "acme-notes-2.0.0~beta.1-1.x86_64.rpm");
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
    check_text(&needs, &["ffmpeg >= 6\n", "libc.so.6(GLIBC_2.28)(64bit)\n", "\n(a >= 1 or b)\n"]);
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

/// Builds a package, checks its name and unpacks it with the programs of this computer. The package managers
/// themselves only exist on their own systems; `.github/packages.sh` tries them.
fn unpacked(project: &Project, target: &str, format: &str, expected: &str) -> Option<PathBuf> {
    let package = project.build(target, format);
    assert_eq!(name_of(&package), expected);
    if !cfg!(target_os = "linux") || !has("tar") || !has("zstd") {
        return None;
    }
    let folder = project.path("content");
    fs::create_dir_all(&folder).unwrap();
    let file = package.to_str().unwrap();
    match format {
        "eopkg" | "pisi" => {
            run("python3", &["-m", "zipfile", "-e", file, "."], &folder);
            run("tar", &["-xJf", "install.tar.xz"], &folder);
        }
        "gpkg" => {
            run("tar", &["-xf", file, "--strip-components=1"], &folder);
            run("tar", &["-xJf", "metadata.tar.xz"], &folder);
            run("tar", &["-xJf", "image.tar.xz", "--strip-components=1"], &folder);
        }
        "pacman" => drop(run("tar", &["--zstd", "-xf", file], &folder)),
        "apk" => drop(run("tar", &["-xzf", file], &folder)),
        _ => drop(run("tar", &["-xJf", file], &folder)),
    }
    let app = if format == "pkg" { "usr/local/lib/acme-notes" } else { "opt/acme-notes" };
    assert_eq!(fs::read(folder.join(app).join(LONG)).unwrap(), b"long");
    assert_eq!(
        fs::read(folder.join(app).join("notes")).unwrap(),
        fs::read(project.path("app/notes")).unwrap()
    );
    Some(folder)
}

/// Every part has to be somewhere in the text.
fn check_text(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "{part:?} is missing in\n{text}");
    }
}

#[test]
fn arch_packages_are_complete() {
    let project = Project::new(SETTINGS);
    let name = "acme-notes-2.0.0beta1-1-x86_64.pkg.tar.zst";
    let Some(folder) = unpacked(&project, "linux-x64", "pacman", name) else { return };
    let text = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
    check_text(
        &text(".PKGINFO"),
        &[
            "pkgname = acme-notes\n",
            "pkgver = 2.0.0beta1-1\n",
            "pkgdesc = Writes notes\n",
            "backup = opt/acme-notes/settings.ini\n",
            "depend = ffmpeg>=6\n",
            "depend = glibc>=2.28\n",
            // Found in the program itself.
            "depend = libgcc\n",
        ],
    );
    check_text(
        &text(".INSTALL"),
        &["post_upgrade() {", "systemctl enable 'acme-sync.service'", "pre_remove() {"],
    );
    run("bash", &["-n", ".INSTALL"], &folder);
    let list = run("sh", &["-c", "gzip -dc < .MTREE"], &folder);
    check_text(
        &list,
        &[
            "./usr/bin/notes time=1767225600.0 mode=777 type=link link=/opt/acme-notes/notes\n",
            "/\\303\\274bersicht\\040f\\303\\274r\\040alle.txt time=1767225600.0 size=4 sha256digest=",
        ],
    );
}

#[test]
fn void_packages_are_complete() {
    let project = Project::new(SETTINGS);
    let name = "acme-notes-2.0.0beta1_1.x86_64.xbps";
    let Some(folder) = unpacked(&project, "linux-x64", "xbps", name) else { return };
    let text = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
    check_text(
        &text("props.plist"),
        &[
            "<key>pkgver</key>\n\t<string>acme-notes-2.0.0beta1_1</string>",
            "<string>ffmpeg&gt;=0</string>",
            "<string>glibc&gt;=2.28_1</string>",
            "<string>libgcc&gt;=0</string>",
        ],
    );
    let files = text("files.plist");
    let settings = files.split("<key>conf_files</key>").nth(1).unwrap().split("</array>").next().unwrap();
    check_text(settings, &["<string>/opt/acme-notes/settings.ini</string>"]);
    check_text(&files, &["<key>target</key>\n\t\t\t<string>/opt/acme-notes/notes</string>"]);
    assert_eq!(text("etc/sv/acme-sync/run"), "#!/bin/sh\nexec 2>&1\nexec /opt/acme-notes/notes\n");
    check_text(&text("INSTALL"), &["ln -sfn /etc/sv/acme-sync ", "'--set-up'", "update-desktopdb"]);
    check_text(
        &text("REMOVE"),
        &["if [ \"$4\" != yes ]; then\n'/opt/acme-notes/notes' '--delete-data=false'"],
    );
    for script in ["INSTALL", "REMOVE", "etc/sv/acme-sync/run"] {
        run("sh", &["-n", script], &folder);
    }
}

#[test]
fn solus_packages_are_complete() {
    let project = Project::new(SETTINGS);
    let name = "acme-notes-2.0.0_beta1-1999999-1-x86_64.eopkg";
    let Some(folder) = unpacked(&project, "linux-x64", "eopkg", name) else { return };
    let text = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
    check_text(
        &text("metadata.xml"),
        &[
            "<Update release=\"1999999\"><Date>2026-01-01</Date><Version>2.0.0_beta1</Version>",
            "<Dependency versionFrom=\"2.28\">glibc</Dependency><Dependency>libgcc</Dependency>",
            "<Dependency versionFrom=\"6\">ffmpeg</Dependency>",
        ],
    );
    check_text(
        &text("files.xml"),
        &["<Path>opt/acme-notes/settings.ini</Path><Type>config</Type><Size>4</Size>"],
    );
    let link = folder.join("usr/lib/systemd/system/multi-user.target.wants/acme-sync.service");
    assert_eq!(fs::read_link(link).unwrap(), Path::new("../acme-sync.service"));
}

#[test]
fn pisilinux_packages_are_complete() {
    let project = Project::new(SETTINGS);
    let name = "acme-notes-2.0.0_beta1-1999999-p2-x86_64.pisi";
    let Some(folder) = unpacked(&project, "linux-x64", "pisi", name) else { return };
    let text = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
    let hash = run("sha1sum", &["install.tar.xz"], &folder);
    check_text(
        &text("metadata.xml"),
        &[
            "<Dependency versionFrom=\"6\">ffmpeg</Dependency>",
            "<COMAR script=\"0.py\" name=\"acme_sync\">System.Service</COMAR>",
            "<COMAR script=\"1.py\">System.Package</COMAR>",
            "<Distribution>PisiLinux</Distribution>",
            &format!("<InstallTarHash>{}</InstallTarHash>", &hash[..40]),
        ],
    );
    assert_eq!(text("etc/env.d/50acme-notes"), "ACME=\"it's /opt/acme-notes\"\n");
    check_text(
        &text("comar/0.py"),
        &["serviceDefault = \"on\"", "\"acme-sync\", \"/opt/acme-notes/notes\"]"],
    );
    let package = text("comar/1.py");
    check_text(&package, &["'--set-up'", "enabled/acme_sync", "if os.path.exists(\"/opt/acme-notes/"]);
    // The files are gone when it removes something, so the program itself cannot do it.
    assert!(!package.contains("--delete-data") && !package.contains("*.py"));
    project.write("app/tool.py", b"print()\n");
    let Some(folder) = unpacked(&project, "linux-x64", "pisi", name) else { return };
    let package = fs::read_to_string(folder.join("comar/1.py")).unwrap();
    check_text(&package, &["find '/opt/acme-notes' -name '*.py[co]' -delete"]);
    run("python3", &["-m", "py_compile", "comar/0.py", "comar/1.py"], &folder);
}

#[test]
fn gentoo_packages_are_complete() {
    let project = Project::new(SETTINGS);
    let name = "acme-notes-2.0.0_beta1-1.gpkg.tar";
    let Some(folder) = unpacked(&project, "linux-x64", "gpkg", name) else { return };
    // The order of the parts and the names of their folders are prescribed.
    let list = run("tar", &["-tf", project.path("out").join(name).to_str().unwrap()], &folder);
    let parts = ["gpkg-1", "metadata.tar.xz", "image.tar.xz", "Manifest"];
    let expected: String = parts.map(|part| format!("acme-notes-2.0.0_beta1-1/{part}\n")).concat();
    assert_eq!(list, expected);
    let list = run("tar", &["-tf", "metadata.tar.xz"], &folder);
    assert!(list.lines().all(|name| name.starts_with("metadata/") && !name.ends_with('/')), "{list}");
    let text = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
    let sums: Vec<String> = ["b2sum", "sha512sum"]
        .map(|program| run(program, &["image.tar.xz"], &folder).split(' ').next().unwrap().to_owned())
        .to_vec();
    let size = folder.join("image.tar.xz").metadata().unwrap().len();
    check_text(
        &text("Manifest"),
        &["DATA gpkg-1 0 ", &format!("DATA image.tar.xz {size} BLAKE2B {} SHA512 {}\n", sums[0], sums[1])],
    );
    for (name, expected) in
        [("CATEGORY", "app-misc\n"), ("PF", "acme-notes-2.0.0_beta1\n"), ("KEYWORDS", "amd64\n")]
    {
        assert_eq!(text(&format!("metadata/{name}")), expected);
    }
    check_text(
        &text("metadata/RDEPEND"),
        &[">=sys-libs/glibc-2.28 ", "sys-devel/gcc ", ">=media-video/ffmpeg-6\n"],
    );
    check_text(
        &text("metadata/NEEDED.ELF.2"),
        &["X86_64;/opt/acme-notes/notes;;;", "libc.so.6", ";x86_64\n"],
    );
    assert_eq!(text("etc/env.d/50acme-notes"), "CONFIG_PROTECT=\"/opt/acme-notes/settings.ini\"\n");
    // Its users choose between two kinds of services.
    assert!(folder.join("etc/init.d/acme-sync").is_file());
    assert!(folder.join("usr/lib/systemd/system/acme-sync.service").is_file());
    let functions = run("bash", &["-c", "bzip2 -dc < metadata/environment.bz2"], &folder);
    check_text(
        &functions,
        &["pkg_postinst () {", "rc-update -q add acme-sync default", "[ -z \"$REPLACED_BY_VERSION\" ]"],
    );
    run("bash", &["-n", "-c", &functions], &folder);
    run("bash", &["-n", "metadata/acme-notes-2.0.0_beta1.ebuild"], &folder);

    // Both processors would have the same name otherwise.
    assert_eq!(name_of(&project.build("linux-arm64", "gpkg")), "acme-notes-2.0.0_beta1-2.gpkg.tar");
}

/// Everything except for the commands is tried like the package manager does it, in a folder of its own.
#[test]
fn slackware_packages_keep_settings_and_leave_nothing_behind() {
    let project = Project::new(SETTINGS);
    let name = "acme-notes-2.0.0_beta.1-x86_64-1";
    let Some(folder) = unpacked(&project, "linux-x64", "slackware", &format!("{name}.txz")) else { return };
    let text = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
    let list = run("tar", &["-tf", project.path(&format!("out/{name}.txz")).to_str().unwrap()], &folder);
    assert!(list.starts_with("./\n"), "{list}");
    let about = text("install/slack-desc");
    assert_eq!(about.lines().count(), 11);
    check_text(&about, &["acme-notes: acme-notes (Writes notes)\nacme-notes:\nacme-notes: Writes notes.\n"]);
    assert_eq!(text("install/slack-required"), "ffmpeg\n");
    let (install, remove) = (text("install/doinst.sh"), text("install/douninst.sh"));
    check_text(
        &install,
        &[
            "\n( cd usr/bin ; rm -rf notes )\n( cd usr/bin ; ln -sf /opt/acme-notes/notes notes )\n",
            "'libgcc_s.so.1'",
            "for package in 'ffmpeg'",
            "/etc/rc.d/init.d/acme-sync restart",
        ],
    );
    assert!(!remove.contains("--delete-data"), "the program is already gone");
    for script in ["install/doinst.sh", "install/douninst.sh", "etc/rc.d/init.d/acme-sync"] {
        run("sh", &["-n", script], &folder);
    }

    let script = |name: &str, text: &str| {
        fs::write(folder.join(name), text).unwrap();
        run("sh", &[name], &folder);
    };
    let settings = folder.join("opt/acme-notes/settings.ini");
    let new = folder.join("opt/acme-notes/settings.ini.new");
    // The package manager writes down what it has unpacked.
    fs::create_dir_all(folder.join("var/lib/pkgtools/packages")).unwrap();
    fs::write(folder.join("var/lib/pkgtools/packages").join(name), &list).unwrap();
    script("doinst.sh", &install);
    assert_eq!(fs::read(&settings).unwrap(), b"[a]\n");
    assert!(!new.exists() && folder.join("etc/rc.d/rc3.d/S90acme-sync").is_symlink());
    // Another version brings other settings. They replace the old ones only if nobody has changed those.
    for (own, expected) in [(&b"[a]\n"[..], &b"[b]\n"[..]), (b"mine", b"mine")] {
        fs::write(&settings, own).unwrap();
        fs::write(&new, b"[b]\n").unwrap();
        fs::create_dir_all(folder.join("run")).unwrap();
        script(&format!("{name}-upgraded-today"), &remove);
        assert_eq!(fs::read_to_string(folder.join("run/acme-notes.upgrade")).unwrap(), "2.0.0_beta.1\n");
        assert_eq!(fs::read(&settings).unwrap(), expected);
        script("doinst.sh", &install);
        assert!(!folder.join("run/acme-notes.upgrade").exists());
        let _ = fs::remove_file(&new);
    }
    // The package manager does not find names with umlauts again, so the script deletes them.
    assert!(folder.join("opt/acme-notes").join(LONG).exists());
    script(name, &remove);
    assert!(!folder.join("opt/acme-notes").join(LONG).exists());
    assert_eq!(fs::read(&settings).unwrap(), b"mine");
}

#[test]
fn alpine_packages_are_complete() {
    let project = Project::new(SETTINGS);
    let name = "acme-notes-2.0.0_beta1-r0.x86_64.apk";
    let Some(folder) = unpacked(&project, "linux-x64", "apk", name) else { return };
    let text = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
    check_text(
        &text(".PKGINFO"),
        &["pkgver = 2.0.0_beta1-r0\n", "arch = x86_64\n", "depend = ffmpeg\n", "depend = so:libgcc_s.so.1\n"],
    );
    // This program was built for other distributions.
    check_text(&text(".PKGINFO"), &["depend = gcompat\n"]);
    assert_eq!(text("etc/apk/protected_paths.d/acme-notes.list"), "+opt/acme-notes\n");
    check_text(
        &text("etc/init.d/acme-sync"),
        &["#!/sbin/openrc-run\n", "\ncommand='/opt/acme-notes/notes'\n"],
    );
    check_text(&text(".post-upgrade"), &["rc-update -q add acme-sync default", "'--set-up'"]);
    for script in [".post-install", ".pre-deinstall", "etc/init.d/acme-sync"] {
        run("sh", &["-n", script], &folder);
    }
}

#[test]
fn freebsd_packages_are_complete() {
    let project = Project::new(SETTINGS);
    let name = "acme-notes-2.0.0.beta1-freebsd-arm64.pkg";
    let Some(folder) = unpacked(&project, "freebsd-arm64", "pkg", name) else { return };
    let text = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
    let about: serde_json::Value = serde_json::from_str(&text("+MANIFEST")).unwrap();
    for (key, value) in [
        ("version", "2.0.0.beta1"),
        ("abi", "FreeBSD:*:aarch64"),
        // Without this one, the package manager crashes.
        ("arch", "freebsd:*:aarch64:64"),
        ("comment", "Writes notes"),
    ] {
        assert_eq!(about[key], value);
    }
    assert_eq!(about["annotations"]["FreeBSD_version"], "1403000");
    assert_eq!(about["deps"]["ffmpeg"]["origin"], "ffmpeg");
    let file = about["files"][format!("/usr/local/lib/acme-notes/{LONG}")].as_str().unwrap();
    assert!(file.starts_with("1$") && file.len() == 66, "{file}");
    let link = fs::read_link(folder.join("usr/local/bin/notes")).unwrap();
    assert_eq!(link, Path::new("../lib/acme-notes/notes"));
    assert!(folder.join("usr/local/share/applications/acme.notes.desktop").is_file());

    // Changed settings stay when the package is removed, because it only contains a sample of them.
    assert!(!folder.join("usr/local/lib/acme-notes/settings.ini").exists());
    assert_eq!(text("usr/local/lib/acme-notes/settings.ini.sample"), "[a]\n");
    let scripts = &about["scripts"];
    check_text(
        scripts["post-install"].as_str().unwrap(),
        &["|| cp -p '/usr/local/lib/acme-notes/settings.ini.sample'", "sysrc -q acme_sync_enable=YES"],
    );
    let removing = scripts["pre-deinstall"].as_str().unwrap();
    check_text(removing, &["if [ -z \"$PKG_UPGRADE\" ]; then", "service acme-sync onestop", "if cmp -s "]);
    check_text(about["messages"][0]["message"].as_str().unwrap(), &["\nservice acme-sync restart\n"]);
    check_text(&text("usr/local/etc/rc.d/acme-sync"), &["\nrcvar=acme_sync_enable\n"]);
    run("sh", &["-n", "usr/local/etc/rc.d/acme-sync"], &folder);
    for (_, script) in scripts.as_object().unwrap() {
        run("sh", &["-n", "-c", script.as_str().unwrap()], &folder);
    }
}

/// Runs the scripts of every package the way its package manager does it, and looks at what the commands have written.
/// Everything in a table of an MSI package, with `-` for nothing.
fn rows(package: &mut msi::Package<fs::File>, table: &str) -> Vec<String> {
    let text = |value: &msi::Value| match value {
        msi::Value::Null => "-".into(),
        msi::Value::Int(number) => number.to_string(),
        msi::Value::Str(text) => text.clone(),
        msi::Value::Binary => "data".into(),
    };
    let rows = package.select_rows(msi::Select::table(table)).unwrap();
    rows.map(|row| (0..row.len()).map(|i| text(&row[i])).collect::<Vec<_>>().join("|")).collect()
}

/// On Windows, other tests install such packages. Here, everybody can see what is inside.
#[test]
fn msi_packages_are_complete() {
    let choices = "\n[shortcuts]\ndesktop = \"suggested\"\nautostart = \"optional\"\n\n\
        [[components]]\nid = \"extra-things\"\nname = \"Extra\"\nselected = false\n\n\
        [[files]]\nfrom = \"app/settings.ini\"\nto = \"{data}/Acme\"\ncomponent = \"extra-things\"\n";
    let project = Project::new(&format!("{SETTINGS}{choices}"));
    for (target, processor) in [("windows-x64", "x64"), ("windows-arm64", "Arm64")] {
        let file = project.build(target, "msi");
        assert_eq!(name_of(&file), format!("Acme-Notes-Setup-2.0.0-beta.1-{target}.msi"));
        let mut package = msi::open_rw(&file).unwrap();
        let about = package.summary_info();
        assert_eq!(
            (about.arch(), about.subject(), about.author()),
            (Some(processor), Some("Acme Notes"), Some("Acme"))
        );
        let mut has = |table: &str, expected: &[&str]| {
            let rows = rows(&mut package, table);
            for line in expected {
                assert!(rows.iter().any(|row| row.contains(line)), "{line} is missing in {table}: {rows:#?}");
            }
            rows
        };
        has("Property", &["ProductVersion|2.0.0", "ALLUSERS|1", "Manufacturer|Acme"]);
        has("Directory", &["INSTALLDIR|ProgramFiles64Folder|", "|Acme Notes"]);
        let features =
            ["extra_things|Main|Extra|", "|1000|-|8", "shortcut_desktop|Main|", "shortcut_autostart|Main|"];
        assert_eq!(has("Feature", &features).len(), 4);
        let files =
            has("File", &["|notes|", "|übersicht für alle.txt|4|", "|.hidden|0|", "|settings.ini|4|"]);
        assert_eq!(files.len(), 5);
        // Windows recognises older versions by these numbers. If they ever changed, nobody could upgrade any more.
        has("Property", &["UpgradeCode|{F4E949D6-DEDE-58D9-9B34-B5DEB559C6C4}"]);
        has(
            "Component",
            &[
                "has_notes|{1A7A4F5D-854F-5B45-8A55-02403633725D}|",
                "with_Main|{217E32C8-B044-5430-AA07-078A33D81154}|",
                "shortcuts_Main|{2119C6C6-B019-5C5A-848D-22C25B9E869B}|",
            ],
        );
        // The settings are never replaced and never removed.
        has("Component", &["|INSTALLDIR|400|-|file_settings.ini"]);
        has("Registry", &["|2|Software\\Classes\\.note|-|acme.notes.note|", "\"[INSTALLDIR]notes\" \"%1\""]);
        has("Environment", &["|=-*PATH|[~];[APPFOLDER]|", "|=-*ACME|it's [APPFOLDER]|"]);
        has("ServiceInstall", &["|acme-sync|acme-sync|16|2|32769|", "|has_notes|"]);
        has(
            "Shortcut",
            &["|DesktopFolder|", "|StartupFolder|", "|ProgramMenuFolder|", "|[INSTALLDIR]notes|"],
        );
        // Shortcuts are by themselves, as Microsoft recommends.
        has("Component", &["|INSTALLDIR|260|-|value_shortcuts_Main"]);
        has("Registry", &["|1|Software\\Installwerk\\Packages\\acme.notes|shortcuts_Main|#1|shortcuts_Main"]);
        has(
            "CustomAction",
            &[
                "Command1|3106|INSTALLDIR|\"[INSTALLDIR]notes\" --set-up|",
                "Command1Undo|3170|INSTALLDIR|\"[INSTALLDIR]notes\" --delete-data=false|",
            ],
        );
        assert_eq!(has("Upgrade", &["|0.0.0|2.0.0|", "|2.0.0|2.0.0|", "|2.0.0|-|"]).len(), 3);
        let steps = has("InstallExecuteSequence", &["RemoveExistingProducts|-|1501", "StartServices|-|5900"]);
        let mut numbers: Vec<&str> = steps.iter().filter_map(|row| row.rsplit('|').next()).collect();
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.len(), steps.len(), "every step has a place of its own: {steps:#?}");
        // Every row that another one refers to exists.
        for (table, column, others) in [
            ("Component", 2, "Directory"),
            ("File", 1, "Component"),
            ("Registry", 5, "Component"),
            ("FeatureComponents", 0, "Feature"),
            ("FeatureComponents", 1, "Component"),
            ("Shortcut", 1, "Directory"),
        ] {
            let known: Vec<String> = has(others, &[]);
            let known: Vec<&str> = known.iter().filter_map(|row| row.split('|').next()).collect();
            for row in has(table, &[]) {
                assert!(known.contains(&row.split('|').nth(column).unwrap()), "{table}: {row}");
            }
        }
    }
}

#[test]
fn packages_tell_new_installations_from_upgrades() {
    let project = Project::new("");
    project.write("app/notes", b"#!/bin/sh\n");
    let diary = project.path("diary");
    let mut settings = fs::read_to_string(project.path("installwerk.toml")).unwrap();
    for (name, when) in [
        ("ground", "on = \"install\"\nmoment = \"before\""),
        ("always", ""),
        ("first", "on = \"install\""),
        ("later", "on = \"upgrade\""),
    ] {
        let line = format!("echo {name} >> \"{}\"", diary.display());
        settings += &format!("\n[[commands]]\nrun = \"sh\"\nargs = [\"-c\", '{line}']\n{when}\n");
    }
    project.write("installwerk.toml", settings.as_bytes());
    fs::create_dir_all(project.path("run")).unwrap();

    // Each script comes with the values that it gets.
    let check = |what: &str, scripts: [(&str, &str); 2], variable: Option<&str>, expected: &str| {
        for (script, values) in scripts {
            // The real place for notes belongs to the administrator.
            let script = script.replace("/run/", &format!("{}/", project.path("run").display()));
            let mut command = Command::new("sh");
            command
                .args(["-c", &script, "sh"])
                .args(values.split(' '))
                .envs(variable.map(|name| (name, "true")));
            assert!(command.status().unwrap().success(), "{what}: {values}\n{script}");
        }
        let ran = fs::read_to_string(&diary).unwrap_or_default();
        let _ = fs::remove_file(&diary);
        assert_eq!(ran.lines().collect::<Vec<_>>().join(" "), expected, "{what}: {scripts:#?}");
    };
    let (new, upgrade, repair) = ("ground always first", "always later", "always");

    if cfg!(target_os = "linux") && has("dpkg-deb") {
        let package = project.build("linux-x64", "deb");
        run("dpkg-deb", &["-e", package.to_str().unwrap(), "deb"], project.0.path());
        let script = |name: &str| fs::read_to_string(project.path("deb").join(name)).unwrap();
        let (pre, post) = (script("preinst"), script("postinst"));
        for (what, first, second, expected) in [
            ("deb, new", "install", "configure ", new),
            ("deb, upgrade", "upgrade 1.0 2.0.0~beta.1", "configure 1.0", upgrade),
            ("deb, repair", "upgrade 2.0.0~beta.1 2.0.0~beta.1", "configure 2.0.0~beta.1", repair),
            // The package had been removed, but its settings were still there, and with them the version.
            ("deb, again", "install 2.0.0~beta.1 2.0.0~beta.1", "configure 2.0.0~beta.1", new),
            ("deb, repair", "upgrade 2.0.0~beta.1 2.0.0~beta.1", "configure 2.0.0~beta.1", repair),
        ] {
            check(what, [(&pre, first), (&post, second)], None, expected);
        }
    }
    if cfg!(target_os = "linux") && has("rpm") {
        let package = project.build("linux-x64", "rpm");
        let file = package.to_str().unwrap();
        let script = |tag: &str| run("rpm", &["-qp", "--nosignature", "--qf", tag, file], project.0.path());
        let (pre, post) = (script("%{PREIN}"), script("%{POSTIN}"));
        check("rpm, new", [(&pre, "1"), (&post, "1")], None, new);
        check("rpm, upgrade", [(&pre, "2"), (&post, "2")], None, upgrade);
    }
    for (target, format, name) in [
        ("linux-x64", "pacman", "acme-notes-2.0.0beta1-1-x86_64.pkg.tar.zst"),
        ("linux-x64", "xbps", "acme-notes-2.0.0beta1_1.x86_64.xbps"),
        ("linux-x64", "apk", "acme-notes-2.0.0_beta1-r0.x86_64.apk"),
        ("linux-x64", "pisi", "acme-notes-2.0.0_beta1-1999999-p2-x86_64.pisi"),
        ("linux-x64", "gpkg", "acme-notes-2.0.0_beta1-1.gpkg.tar"),
        ("linux-x64", "slackware", "acme-notes-2.0.0_beta.1-x86_64-1.txz"),
        ("freebsd-x64", "pkg", "acme-notes-2.0.0.beta1-freebsd-x64.pkg"),
    ] {
        let _ = fs::remove_dir_all(project.path("content"));
        let Some(folder) = unpacked(&project, target, format, name) else { return };
        let text = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
        match format {
            "pacman" => {
                let call = |name: &str| format!("{}\n{name} \"$@\"\n", text(".INSTALL"));
                let (pre, post) = (call("pre_install"), call("post_install"));
                check("pacman, new", [(&pre, "2-1"), (&post, "2-1")], None, new);
                let (pre, post) = (call("pre_upgrade"), call("post_upgrade"));
                check("pacman, upgrade", [(&pre, "2-1 1-1"), (&post, "2-1 1-1")], None, upgrade);
                check("pacman, repair", [(&pre, "2-1 2-1"), (&post, "2-1 2-1")], None, repair);
            }
            "xbps" => {
                let script = text("INSTALL");
                for (what, replaces, expected) in
                    [("xbps, new", "no", new), ("xbps, upgrade", "yes", upgrade)]
                {
                    let values = |step: &str| format!("{step} acme-notes 2_1 {replaces} no x86_64");
                    check(what, [(&script, &values("pre")), (&script, &values("post"))], None, expected);
                }
            }
            "apk" => {
                let (pre, post) = (text(".pre-install"), text(".post-install"));
                check("apk, new", [(&pre, "2-r0"), (&post, "2-r0")], None, new);
                let (pre, post) = (text(".pre-upgrade"), text(".post-upgrade"));
                check("apk, upgrade", [(&pre, "2-r0 1-r0"), (&post, "2-r0 1-r0")], None, upgrade);
                check("apk, repair", [(&pre, "2-r0 2-r0"), (&post, "2-r0 2-r0")], None, repair);
            }
            "gpkg" => {
                let functions = text("metadata/acme-notes-2.0.0_beta1.ebuild");
                for (what, old, expected) in [
                    ("gpkg, new", "", new),
                    ("gpkg, upgrade", "1.0", upgrade),
                    ("gpkg, repair", "2.0.0_beta1", repair),
                ] {
                    let call = |name: &str| format!("{functions}\nREPLACING_VERSIONS={old}\n{name}\n");
                    check(what, [(&call("pkg_preinst"), ""), (&call("pkg_postinst"), "")], None, expected);
                }
            }
            // The old version leaves a note. Nothing can happen before the files are there.
            "pisi" | "slackware" => {
                let place = project.path("run").display().to_string();
                let (name, version, script) = if format == "pisi" {
                    let script = text("comar/0.py").replace("/run/", &format!("{place}/"));
                    fs::write(folder.join("package.py"), script).unwrap();
                    let call = "import package; package.postInstall(\"\", \"\", \"2\", \"2\")";
                    // It also says itself which version was there, for example if that one had no script.
                    let upgrades = format!(
                        "cd '{}'; python3 -c '{}'",
                        folder.display(),
                        call.replacen("\"\"", "\"1\"", 1)
                    );
                    check("pisi, first script", [(":", ""), (&upgrades, "")], None, upgrade);
                    ("pisi", "2.0.0_beta1", format!("cd '{}'; python3 -c '{call}'", folder.display()))
                } else {
                    // The commands only run in the system itself.
                    let script = text("install/doinst.sh").replace("./run/", "/run/");
                    let (_, commands) = script.split_once("if [ \"$PWD\" = / ]").unwrap();
                    ("slackware", "2.0.0_beta.1", format!("if true{commands}"))
                };
                for (what, old, expected) in [
                    ("new", None, "always first"),
                    ("upgrade", Some("1.0"), upgrade),
                    ("repair", Some(version), repair),
                ] {
                    let note = project.path("run/acme-notes.upgrade");
                    if let Some(old) = old {
                        fs::write(&note, old).unwrap();
                    }
                    check(&format!("{name}, {what}"), [(":", ""), (&script, "")], None, expected);
                    assert!(!note.exists(), "{name}, {what}");
                }
            }
            _ => {
                let about: serde_json::Value = serde_json::from_str(&text("+MANIFEST")).unwrap();
                // The settings are copied from their sample.
                let place = format!("{}/usr/local/", folder.display());
                let script =
                    |name: &str| about["scripts"][name].as_str().unwrap().replace("/usr/local/", &place);
                let (pre, post) = (script("pre-install"), script("post-install"));
                check("pkg, new", [(&pre, ""), (&post, "")], None, new);
                check("pkg, upgrade", [(&pre, ""), (&post, "")], Some("PKG_UPGRADE"), upgrade);
            }
        }
    }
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
    assert_eq!(name_of(&image), "Acme-Notes-2.0-macos.dmg");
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
    let all = ["portable", "deb", "rpm", "pacman", "xbps", "gpkg", "slackware", "apk"];
    let others = [("linux-x64", "eopkg"), ("linux-x64", "pisi"), ("freebsd-x64", "pkg")];
    let windows = [("windows-x64", "msi"), ("windows-arm64", "msi")];
    for (target, format) in all.map(|format| ("linux-arm64", format)).into_iter().chain(others).chain(windows)
    {
        let first = fs::read(project.build(target, format)).unwrap();
        assert!(first == fs::read(project.build(target, format)).unwrap(), "{format} changed");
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
