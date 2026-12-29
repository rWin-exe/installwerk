//! Lets Windows Installer install, repair, upgrade and remove packages. That changes the whole computer and needs
//! administrator rights, so it only runs when `INSTALLWERK_TEST_ADMIN` is set, as in continuous integration.
#![cfg(windows)]

mod common;

use common::is_imitation;
use std::{
    collections::BTreeSet,
    env, fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, MutexGuard},
};

const ID: &str = "installwerk-msi-test";
const PROGRAM: &str = "C:\\Program Files\\MSI Test";

const PROJECT: &str = r##"
[app]
id = "installwerk-msi-test"
name = "MSI Test"
version = "VERSION"
publisher = "Acme"
description = "Tests – with an umlaut: ü"
main = "note.cmd"
icon = "icon.png"

[install]
scope = "machine"

[[files]]
from = "dist"
exclude = ["*.ini", "docs", "more"]

[[files]]
from = "dist/settings.ini"
keep = true

[[files]]
from = "dist/filled.ini"
fill = true

[[files]]
from = "dist/docs"
to = "{app}/docs"
component = "docs"

[[files]]
from = "dist/more"
to = "{data}/MSI Test"
component = "more"

[[components]]
id = "docs"
name = "Manual"

[[components]]
id = "more"
name = "More"
selected = false

[[pages]]
title = "Server"
[[pages.fields]]
id = "port"
label = "Port"
type = "number"
default = 8080

[shortcuts]
desktop = "suggested"

[[shortcuts.extra]]
name = "MSI Test – Ü"
target = "note.cmd"
args = ["{app}", "a b"]

[[file_types]]
extension = "msitest"
name = "MSI test"

[[links]]
scheme = "msi-test"

[environment]
commands = ["bin/tool.cmd"]
variables = { MSI_TEST = "{app}" }

[[registry]]
key = "Software/Installwerk MSI Test"
name = "List"
value = ["a[1]", "#b"]

[[registry]]
key = "Software/Installwerk MSI Test"
name = "Number"
value = 7

[[commands]]
run = "note.cmd"
args = ["always", "{app}", "{data}", "x y", "{answer:port}"]
undo = { run = "note.cmd", args = ["undone"] }

[[commands]]
run = "note.cmd"
args = ["install"]
on = "install"

[[commands]]
run = "note.cmd"
args = ["upgrade"]
on = "upgrade"

[[commands]]
run = "cmd"
args = ["/c", "echo first>>C:\\ProgramData\\installwerk-msi-test.log"]
moment = "before"

[requirements]
windows = "10"

[build]
targets = ["windows-x64"]
"##;

/// All packages have the same number, so only one of them can be there.
static ALONE: Mutex<()> = Mutex::new(());

struct Workshop {
    dir: tempfile::TempDir,
    before: BTreeSet<String>,
    _alone: MutexGuard<'static, ()>,
}

/// If a test fails, the others should not find what it has installed.
impl Drop for Workshop {
    fn drop(&mut self) {
        if std::thread::panicking() {
            for package in walk(&self.dir.path().join("out")) {
                if package.extension().is_some_and(|ending| ending == "msi") {
                    self.msiexec("x", &package, "");
                }
            }
        }
    }
}

impl Workshop {
    fn new() -> Option<Workshop> {
        env::var_os("INSTALLWERK_TEST_ADMIN")?;
        let alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut workshop = Workshop { dir, before: BTreeSet::new(), _alone: alone };
        workshop.write("dist/note.cmd", &format!("@>>\"C:\\ProgramData\\{ID}.log\" echo %*\r\n"));
        workshop.write("dist/bin/tool.cmd", "@echo tool\r\n");
        workshop.write("dist/settings.ini", "a=1\r\n");
        workshop.write("dist/filled.ini", "port={answer:port}\r\n");
        workshop.write("dist/docs/The manual.txt", "read me");
        workshop.write("dist/more/more.txt", "more");
        let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/notes/assets/icon.png");
        fs::copy(icon, workshop.dir.path().join("icon.png")).unwrap();
        let _ = fs::remove_dir_all(PROGRAM);
        let _ = fs::remove_file(diary());
        workshop.before = state();
        Some(workshop)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn build(&self, version: &str, format: &str, more: &str) -> PathBuf {
        self.build_from(&format!("{}\n{more}", PROJECT.replace("VERSION", version)), version, format)
    }

    fn build_from(&self, project: &str, version: &str, format: &str) -> PathBuf {
        self.write("installwerk.toml", project);
        let mut command = Command::new(env!("CARGO_BIN_EXE_installwerk"));
        command.args(["build", "--fast", "--format", format]).current_dir(self.dir.path());
        let out = command.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let mut files = fs::read_dir(self.dir.path().join("out")).unwrap().map(|e| e.unwrap().path());
        let ending = if format == "msi" { ".msi" } else { ".exe" };
        files.find(|p| p.to_string_lossy().contains(&format!("-{version}-windows-x64{ending}"))).unwrap()
    }

    /// `what` is a letter such as `i`. More arguments are passed on as they are.
    fn msiexec(&self, what: &str, package: &Path, more: &str) -> i32 {
        let log = self.dir.path().join("msi.log");
        let _ = fs::remove_file(&log);
        let mut command = Command::new("msiexec");
        command.raw_arg(format!("/{what} \"{}\" /qn /l*v \"{}\" {more}", package.display(), log.display()));
        let code = command.status().unwrap().code().unwrap();
        println!("msiexec /{what} {} {more}: {code}", package.file_name().unwrap().to_string_lossy());
        code
    }

    /// Fails with the important parts of the log if the result is another one.
    fn expect(&self, code: i32, what: &str, package: &Path, more: &str) {
        let found = self.msiexec(what, package, more);
        if found == code {
            return;
        }
        println!("{}", common::log_of_windows_installer(&self.dir.path().join("msi.log")));
        panic!("msiexec /{what}: {found} instead of {code}");
    }

    /// A part of the registry with all letters, some of which other commands cannot show.
    fn export(&self, key: &str) -> String {
        let file = self.dir.path().join("export.reg");
        let out = Command::new("reg").args(["export", key]).arg(&file).arg("/y").output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let bytes = fs::read(file).unwrap();
        let units: Vec<u16> = bytes.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        String::from_utf16_lossy(&units)
    }

    /// Nothing is left but the settings, which belong to the user.
    fn expect_clean(&self, folder: &str) {
        let left: Vec<String> = files(folder).into_iter().collect();
        assert_eq!(left, ["settings.ini"], "in {folder}");
        fs::remove_dir_all(folder).unwrap();
        self.expect_state(&self.before);
    }

    fn expect_state(&self, expected: &BTreeSet<String>) {
        let state = state();
        let new: Vec<&String> = state.difference(expected).collect();
        let gone: Vec<&String> = expected.difference(&state).collect();
        assert!(new.is_empty() && gone.is_empty(), "new: {new:#?}\ngone: {gone:#?}");
    }
}

fn diary() -> PathBuf {
    Path::new("C:\\ProgramData").join(format!("{ID}.log"))
}

/// What the commands have written since the last time.
fn told() -> Vec<String> {
    let text = fs::read_to_string(diary()).unwrap_or_default();
    let _ = fs::remove_file(diary());
    text.lines().map(|line| line.trim().to_owned()).collect()
}

/// All files in a folder with their paths.
fn files(folder: &str) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    let mut folders = vec![PathBuf::from(folder)];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).into_iter().flatten().flatten() {
            if entry.file_type().unwrap().is_dir() {
                folders.push(entry.path());
            } else {
                all.insert(entry.path().strip_prefix(folder).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    all
}

/// All keys and values below a key. Each value follows the name of its key.
fn registry(key: &str) -> BTreeSet<String> {
    let out = Command::new("reg").args(["query", key, "/s"]).output().unwrap();
    let mut all = BTreeSet::new();
    if out.status.success() {
        all.insert(key.to_owned());
    }
    let mut place = "";
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    for line in text.lines().map(str::trim_end).filter(|line| !line.is_empty()) {
        if line.starts_with("HKEY_") {
            place = line;
            all.insert(line.to_owned());
        } else {
            all.insert(format!("{place}{line}"));
        }
    }
    all
}

const ENVIRONMENT: &str = "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment";
const LIST: &str = "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";

/// Everything that a package could have changed, in lines.
fn state() -> BTreeSet<String> {
    let keys = [
        ENVIRONMENT,
        LIST,
        "HKLM\\Software\\Installwerk",
        "HKCU\\Software\\Installwerk",
        "HKLM\\Software\\Installwerk MSI Test",
        "HKLM\\Software\\Classes\\.msitest",
        "HKLM\\Software\\Classes\\msi-test",
        "HKLM\\Software\\Classes\\installwerk-msi-test.msitest",
    ];
    let mut all: BTreeSet<String> = keys.iter().flat_map(|key| registry(key)).collect();
    if is_imitation() {
        // It leaves separators behind when it takes a folder out of the search path.
        all = all.into_iter().map(|line| line.replace(";", "")).collect();
    }
    for folder in [
        "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs",
        "C:\\Users\\Public\\Desktop",
        "C:\\ProgramData\\MSI Test",
        "C:\\Program Files\\Common Files\\Installwerk",
    ] {
        all.extend(files(folder).into_iter().map(|name| format!("{folder}\\{name}")));
    }
    all
}

fn shows(state: &BTreeSet<String>, parts: &[&str]) -> bool {
    state.iter().any(|line| parts.iter().all(|part| line.contains(part)))
}

/// The versions of this program in the list of all programs. Others may have similar ones.
fn listed() -> Vec<String> {
    let all = registry(LIST);
    let value = |name: &str| {
        let name = format!("    {name}    REG_SZ    ");
        let found = all.iter().filter_map(move |line| line.split_once(&name));
        found.map(|(key, value)| (key.to_owned(), value.to_owned())).collect::<Vec<_>>()
    };
    let ours: Vec<String> =
        value("DisplayName").into_iter().filter(|(_, name)| name == "MSI Test").map(|(key, _)| key).collect();
    value("DisplayVersion").into_iter().filter(|(key, _)| ours.contains(key)).map(|(_, v)| v).collect()
}

#[test]
fn packages_come_and_go() {
    let Some(w) = Workshop::new() else { return };
    w.write("dist/old.txt", "old");
    let first = w.build("1.0", "msi", "");
    fs::remove_file(w.dir.path().join("dist/old.txt")).unwrap();
    w.write("dist/New file.txt", "new");
    let second = w.build("2.0", "msi", "");

    w.expect(0, "i", &first, "");
    let usual =
        ["bin\\tool.cmd", "docs\\The manual.txt", "filled.ini", "note.cmd", "old.txt", "settings.ini"];
    assert_eq!(files(PROGRAM).into_iter().collect::<Vec<_>>(), usual);
    assert_eq!(fs::read_to_string(format!("{PROGRAM}\\filled.ini")).unwrap(), "port=8080\r\n");
    let always = format!("always \"{PROGRAM}\" \"C:\\ProgramData\\\\\" \"x y\" 8080");
    assert_eq!(told(), ["first", &always, "install"]);
    let state = state();
    for parts in [
        &["Publisher", "Acme"][..],
        &["InstallLocation", PROGRAM],
        &["MSI_TEST", PROGRAM],
        &["List", "REG_MULTI_SZ", "a[1]\\0#b"],
        &["Number", "0x7"],
        &["note.cmd\" \"%1\""],
        &["Folder", PROGRAM],
    ] {
        assert!(shows(&state, parts), "{parts:?} is missing in {state:#?}");
    }
    assert_eq!(listed(), ["1.0.0"]);
    let path = state.iter().find(|line| line.to_lowercase().contains("environment    path ")).unwrap();
    assert!(path.contains("C:\\Program Files\\MSI Test\\bin"), "{path}");
    if !is_imitation() {
        assert!(shows(&state, &["Start Menu", "MSI Test\\MSI Test.lnk"]), "{state:#?}");
        assert!(shows(&state, &["Start Menu", "MSI Test\\MSI Test – Ü.lnk"]), "{state:#?}");
        assert!(shows(&state, &["Public\\Desktop\\MSI Test.lnk"]), "{state:#?}");
        // Windows shows the package with its size and its icon, of which it keeps a copy.
        assert!(shows(&state, &["EstimatedSize"]), "{state:#?}");
        let icons = registry("HKLM\\Software\\Classes\\Installer\\Products");
        let icon = icons.iter().find(|line| line.contains("ProductIcon") && line.contains("app.ico"));
        let icon = icon.and_then(|line| line.split("REG_SZ").nth(1)).expect("the icon");
        assert!(Path::new(icon.trim()).is_file(), "{icon}");
    }

    // Windows brings back what is missing, but settings stay as they are.
    fs::remove_file(format!("{PROGRAM}\\note.cmd")).unwrap();
    fs::write(format!("{PROGRAM}\\settings.ini"), "a=2").unwrap();
    let repair = if is_imitation() { ("i", "REINSTALL=ALL") } else { ("fa", "") };
    w.expect(0, repair.0, &first, repair.1);
    assert_eq!(files(PROGRAM).into_iter().collect::<Vec<_>>(), usual);
    assert_eq!(told(), ["first", &always]);

    w.expect(0, "i", &second, "");
    let now =
        ["New file.txt", "bin\\tool.cmd", "docs\\The manual.txt", "filled.ini", "note.cmd", "settings.ini"];
    assert_eq!(files(PROGRAM).into_iter().collect::<Vec<_>>(), now);
    assert_eq!(fs::read_to_string(format!("{PROGRAM}\\settings.ini")).unwrap(), "a=2");
    let told_now = told();
    if !is_imitation() {
        assert_eq!(told_now, ["first", &always, "upgrade"]);
    }

    // Nobody goes back by mistake.
    let code = w.msiexec("i", &first, "");
    assert!(code == 1603 || is_imitation(), "{code}");
    assert_eq!(files(PROGRAM).into_iter().collect::<Vec<_>>(), now);
    assert!(told().is_empty());
    assert_eq!(listed(), ["2.0.0"]);

    w.expect(0, "x", &second, "");
    assert_eq!(told(), ["undone"]);
    w.expect_clean(PROGRAM);
}

#[test]
fn choices_stay_for_the_next_version() {
    let Some(w) = Workshop::new() else { return };
    let (first, second) = (w.build("1.0", "msi", ""), w.build("2.0", "msi", ""));
    let folder = "C:\\Program Files\\Another folder\\Notes";
    // Many people write a backslash at the end.
    w.expect(0, "i", &first, &format!("INSTALLDIR=\"{folder}\\\" ADDLOCAL=Main,more"));
    let usual = ["bin\\tool.cmd", "filled.ini", "note.cmd", "settings.ini"];
    assert_eq!(files(folder).into_iter().collect::<Vec<_>>(), usual);
    let state = state();
    assert!(shows(&state, &["C:\\ProgramData\\MSI Test\\more.txt"]), "{state:#?}");
    assert!(shows(&state, &["MSI_TEST", folder]) && !shows(&state, &["Desktop\\MSI Test.lnk"]), "{state:#?}");
    assert!(!Path::new(PROGRAM).exists());

    w.expect(0, "i", &second, "");
    let state = self::state();
    assert_eq!(listed(), ["2.0.0"]);
    assert!(shows(&state, &["MSI_TEST", folder]), "{state:#?}");
    if !is_imitation() {
        assert_eq!(files(folder).into_iter().collect::<Vec<_>>(), usual);
        assert!(shows(&state, &["C:\\ProgramData\\MSI Test\\more.txt"]), "{state:#?}");
        assert!(!shows(&state, &["Desktop\\MSI Test.lnk"]), "{state:#?}");
    }
    w.expect(0, "x", &second, "");
    w.expect_clean(folder);
    fs::remove_dir("C:\\Program Files\\Another folder").unwrap();
    told();
}

#[test]
fn a_failure_undoes_everything() {
    let Some(w) = Workshop::new() else { return };
    let failing = "[[commands]]\nrun = \"cmd\"\nargs = [\"/c\", \"exit 3\"]\n";
    let package = w.build("1.0", "msi", failing);
    let code = w.msiexec("i", &package, "");
    assert!(code == 1603 || is_imitation() && code != 0, "{code}");
    let told_now = told();
    assert_eq!(told_now[0], "first");
    if is_imitation() {
        return;
    }
    assert_eq!(told_now.last().map(String::as_str), Some("undone"));
    assert!(!Path::new(PROGRAM).exists());
    w.expect_state(&w.before);

    // The installed version comes back if the next one cannot be installed.
    w.expect(0, "i", &w.build("0.9", "msi", ""), "");
    let (files_before, before) = (files(PROGRAM), state());
    told();
    w.expect(1603, "i", &package, "");
    assert_eq!(files(PROGRAM), files_before);
    w.expect_state(&before);
    assert!(!told().contains(&"undone".into()));
    w.expect(0, "x", &w.build("0.9", "msi", ""), "");
    told();
    w.expect_clean(PROGRAM);
}

/// Companies may have distributed the installer before, or people may have chosen another folder themselves.
#[test]
fn packages_replace_the_installer() {
    let Some(w) = Workshop::new() else { return };
    if env::var_os("INSTALLWERK_RUNTIMES").is_none() {
        return;
    }
    w.write("dist/old.txt", "old");
    let setup = w.build("0.9", "installer", "");
    fs::remove_file(w.dir.path().join("dist/old.txt")).unwrap();
    let package = w.build("1.0", "msi", "");
    let folder = "C:\\Program Files\\Another folder\\Notes";
    let status = Command::new(&setup).args(["--silent", "--folder", folder]).status().unwrap();
    assert!(status.success());
    fs::write(format!("{folder}\\settings.ini"), "a=3").unwrap();
    let record = ["Common Files\\Installwerk\\installwerk-msi-test\\record.json"];
    assert!(shows(&state(), &record));

    w.expect(0, "i", &package, "");
    if !is_imitation() {
        assert!(!shows(&state(), &record), "{:#?}", state());
        assert_eq!(listed(), ["1.0.0"]);
        assert!(!files(folder).contains("old.txt") && files(folder).contains("note.cmd"));
    }
    // The program finds its settings, because it is where it was before.
    assert!(!Path::new(PROGRAM).exists());
    assert_eq!(fs::read_to_string(format!("{folder}\\settings.ini")).unwrap(), "a=3");
    w.expect(0, "x", &package, "");
    told();
    w.expect_clean(folder);
    fs::remove_dir("C:\\Program Files\\Another folder").unwrap();
}

/// Paths are filled into files while building, so they have to be right.
#[test]
fn files_with_paths_need_the_usual_folder() {
    let Some(w) = Workshop::new() else { return };
    w.write("paths.txt", "{app}|{data}");
    let package = w.build("1.0", "msi", "[[files]]\nfrom = \"paths.txt\"\nfill = true\n");
    let code = w.msiexec("i", &package, "INSTALLDIR=\"C:\\Program Files\\Another folder\"");
    assert!(code == 1603 || is_imitation() && code != 0, "{code}");
    w.expect(0, "i", &package, &format!("INSTALLDIR=\"{PROGRAM}\\\""));
    let paths = fs::read_to_string(format!("{PROGRAM}\\paths.txt")).unwrap();
    assert_eq!(paths, format!("{PROGRAM}|C:\\ProgramData"));
    w.expect(0, "x", &package, "");
    told();
    w.expect_clean(PROGRAM);
}

/// Nobody closes a program because the company distributes a new version at that moment. Windows does it.
#[test]
fn open_programs_do_not_stop_a_new_version() {
    let Some(w) = Workshop::new() else { return };
    if is_imitation() {
        return;
    }
    let program = fs::read(env::current_exe().unwrap()).unwrap();
    let mut packages = Vec::new();
    for version in ["1.0", "2.0"] {
        // A few letters at the end make it another file.
        let open = [&program, version.as_bytes()].concat();
        fs::write(w.dir.path().join("dist/open.exe"), open).unwrap();
        packages.push(w.build(version, "msi", ""));
    }
    w.expect(0, "i", &packages[0], "");
    let path = format!("{PROGRAM}\\open.exe");
    // It gets a console of its own. Windows closes everything that shares it, and that would be these tests as well.
    const OWN_CONSOLE: u32 = 0x0800_0000;
    let mut command = Command::new(&path);
    let mut open =
        command.args(["--ignored", "--exact", "wait"]).creation_flags(OWN_CONSOLE).spawn().unwrap();
    let code = w.msiexec("i", &packages[1], "/norestart");
    let closed = open.try_wait().unwrap().is_some();
    let _ = open.kill();
    let _ = open.wait();
    // Whatever happens to the old file, the new one is there at once.
    assert!(closed && (code == 0 || code == 3010), "closed: {closed}, code: {code}");
    assert!(fs::read(&path).unwrap().ends_with(b"2.0"));
    assert_eq!(listed(), ["2.0.0"]);
    let code = w.msiexec("x", &packages[1], "/norestart");
    assert!(code == 0 || code == 3010, "{code}");
    told();
    w.expect_clean(PROGRAM);
}

/// Stands for a program that somebody uses.
#[test]
#[ignore = "started by another test"]
fn wait() {
    std::thread::sleep(std::time::Duration::from_secs(120));
}

/// Much of what programs consist of cannot become smaller, and Windows unpacks large ones in several parts.
#[test]
fn large_programs_arrive_complete() {
    let Some(w) = Workshop::new() else { return };
    let mut state = 88_172_645_463_325_252u64;
    let mut noise = vec![0; 20_000_000];
    for byte in &mut noise {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *byte = state as u8;
    }
    // Repetitions between pieces that never appear again
    let mut mixed = noise[..4_000_000].to_vec();
    mixed.chunks_mut(20_000).step_by(2).for_each(|piece| piece.copy_from_slice(&noise[..piece.len()]));
    w.write("dist/empty.txt", "");
    fs::write(w.dir.path().join("dist/mixed.bin"), &mixed).unwrap();
    fs::write(w.dir.path().join("dist/noise.bin"), &noise).unwrap();
    for i in 0..300 {
        w.write(&format!("dist/many/{i}.txt"), &format!("file {i}"));
    }
    let package = w.build("1.0", "msi", "");
    w.expect(0, "i", &package, "");
    let same = |name: &str, expected: &[u8]| fs::read(format!("{PROGRAM}\\{name}")).unwrap() == expected;
    assert!(same("mixed.bin", &mixed) && same("noise.bin", &noise) && same("empty.txt", b""));
    assert!((0..300).all(|i| same(&format!("many\\{i}.txt"), format!("file {i}").as_bytes())));
    w.expect(0, "x", &package, "");
    told();
    w.expect_clean(PROGRAM);
}

/// Packages are written in another way if two bytes are not enough to count all texts.
#[test]
fn packages_can_have_many_texts() {
    let Some(w) = Workshop::new() else { return };
    let key = "Software/Installwerk MSI Test/Many";
    let many: String = (0..22_000)
        .map(|i| format!("[[registry]]\nkey = \"{key}\"\nname = \"name {i}\"\nvalue = \"value {i}\"\n"))
        .collect();
    let package = w.build("1.0", "msi", &many);
    w.expect(0, "i", &package, "");
    let found = w.export("HKLM\\Software\\Installwerk MSI Test\\Many");
    assert_eq!(found.lines().filter(|line| line.starts_with("\"name ")).count(), 22_000);
    for i in [0, 12_345, 21_999] {
        assert!(found.contains(&format!("\"name {i}\"=\"value {i}\"")), "{i}");
    }
    w.expect(0, "x", &package, "");
    told();
    w.expect_clean(PROGRAM);
}

/// All names are in one table, and Windows has to know what kind of letters they have.
#[test]
fn names_in_every_script_arrive() {
    let Some(w) = Workshop::new() else { return };
    let name = "Заметки メモ – ü";
    let project = format!(
        "[app]\nid = \"{ID}\"\nname = \"{name}\"\nversion = \"1.0\"\npublisher = \"Компания\"\n\
         description = \"مفكرة 📝\"\nmain = \"note.cmd\"\n\
         [install]\nscope = \"machine\"\n\
         [[files]]\nfrom = \"dist/note.cmd\"\n[[files]]\nfrom = \"letters\"\nto = \"{{app}}/メモ\"\n\
         [[registry]]\nkey = \"Software/Installwerk MSI Test\"\nname = \"名前\"\nvalue = \"日本語 {{app}}\"\n\
         [build]\ntargets = [\"windows-x64\"]\n"
    );
    w.write("letters/заметка ä.txt", "text");
    let package = w.build_from(&project, "1.0", "msi");
    w.expect(0, "i", &package, "");
    let folder = format!("C:\\Program Files\\{name}");
    let expected = ["note.cmd", "メモ\\заметка ä.txt"];
    assert_eq!(files(&folder).into_iter().collect::<Vec<_>>(), expected);
    assert!(w.export(LIST).contains(&format!("\"DisplayName\"=\"{name}\"")));
    let value = format!("\"名前\"=\"日本語 C:\\\\Program Files\\\\{name}\"");
    let values = w.export("HKLM\\Software\\Installwerk MSI Test");
    assert!(values.contains(&value), "{value} is missing in {values}");
    if !is_imitation() {
        assert!(shows(&state(), &["Start Menu", &format!("{name}.lnk")]), "{:#?}", state());
        assert!(w.export(LIST).contains("\"Comments\"=\"مفكرة 📝\""));
    }
    w.expect(0, "x", &package, "");
    assert!(!Path::new(&folder).exists());
    w.expect_state(&w.before);
}

/// The rules of Microsoft for packages, checked by its own database with the tool of WiX.
#[test]
fn packages_follow_the_rules() {
    let Some(w) = Workshop::new() else { return };
    let tool = env::var_os("WIX").map(|folder| Path::new(&folder).join("bin").join("smoke.exe"));
    let Some(tool) = tool.filter(|tool| tool.is_file()) else {
        println!("skipped: there is no smoke.exe");
        return;
    };
    let package = w.build("1.0", "msi", "");
    let out = Command::new(tool).arg("-nologo").arg(&package).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    // On purpose, all files are replaced (40), and the same version may be installed again (61).
    let known =
        |line: &str| line.contains(" : warning ") && (line.contains("ICE40") || line.contains("ICE61"));
    let remarks: Vec<&str> = text.lines().skip(1).filter(|line| !line.is_empty() && !known(line)).collect();
    assert!(out.status.success() && remarks.is_empty(), "{text}");
}

/// Packages that were built on other systems.
#[test]
fn packages_from_other_systems_work() {
    let Some(folder) = env::var_os("INSTALLWERK_FOREIGN") else { return };
    let mut packages: Vec<PathBuf> = walk(Path::new(&folder));
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    packages.retain(|path| path.to_string_lossy().ends_with(&format!("-windows-{arch}.msi")));
    assert!(packages.len() > 1, "{packages:?}");
    let program = Path::new("C:\\Program Files\\Acme Notes\\notes.cmd");
    for package in packages {
        let run = |what: &str| {
            let mut command = Command::new("msiexec");
            // Behind an ordinary slash, it would look for an option.
            let path = package.to_string_lossy().replace('/', "\\");
            command.raw_arg(format!("/{what} \"{path}\" /qn"));
            assert_eq!(command.status().unwrap().code(), Some(0), "{what} {}", package.display());
        };
        println!("{}", package.display());
        run("i");
        assert!(program.is_file());
        run("x");
        assert!(!program.exists());
    }
}

fn walk(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    entries.flat_map(|path| if path.is_dir() { walk(&path) } else { vec![path] }).collect()
}
