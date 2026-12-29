//! Installs into temporary folders and compares the result with what was there before.

#[cfg(unix)]
use installwerk_core::manifest::{Command, Component, Occasion, Run};
use installwerk_core::{
    Manifest,
    container::{Content, Level, Package, Source, Writer},
    manifest::{Entry, Form, Kind, Question, Sign, Software, When},
    record::{Choices, Record, Stage},
};
use installwerk_runtime::{
    engine::{
        self, Installer, Observer,
        reason::{Reason, Trouble},
    },
    folders::{Folders, TEST_STATE},
    log::Log,
};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};
use tempfile::TempDir;

/// Stands in for the runtime in front of the package.
const RUNTIME: &[u8] = b"the runtime";

struct Fixture {
    dir: TempDir,
    app: PathBuf,
    id: String,
    log: Log,
}

/// A file for the test package; the letters are flags: `k`eep, `x` executable, `d`ocs component, `f`ill.
type TestFile = (&'static str, &'static str, &'static str);

const ONE: &[TestFile] = &[
    ("{app}/notes", "program 1", "x"),
    ("{app}/lib/core.so", "library", ""),
    ("{app}/lib/copy.so", "library", ""),
    ("{app}/lib/old/legacy.so", "legacy", ""),
    ("{app}/settings.ini", "default", "k"),
    ("{app}/docs/manual.txt", "manual 1", "d"),
    ("{app}/empty", "", ""),
];

/// Only the first version has this folder.
const OLD_FOLDER: &str = "{app}/spool/incoming";

const TWO: &[TestFile] = &[
    ("{app}/notes", "program 2, larger", "x"),
    ("{app}/lib/core.so", "library", ""),
    ("{app}/lib/new/extra.so", "extra", ""),
    ("{app}/settings.ini", "new default", "k"),
    ("{app}/docs/manual.txt", "manual 2", "d"),
];

impl Fixture {
    fn new(name: &str) -> Fixture {
        static ROOT: OnceLock<TempDir> = OnceLock::new();
        let root = ROOT.get_or_init(|| tempfile::tempdir().unwrap());
        TEST_STATE.get_or_init(|| root.path().join("state"));
        let dir = tempfile::tempdir().unwrap();
        let log = Log::create(dir.path().join("setup.log"));
        Fixture { app: dir.path().join("place/of/notes"), id: format!("test.{name}"), dir, log }
    }

    fn package(&self, version: &str, files: &[TestFile]) -> Package {
        self.package_with(version, files, None, Vec::new())
    }

    /// The software comes with the contents of its installer.
    fn package_with(
        &self,
        version: &str,
        files: &[TestFile],
        software: Option<(Software, Vec<u8>)>,
        questions: Vec<Question>,
    ) -> Package {
        let path = self.dir.path().join(format!("setup-{version}"));
        let mut out = File::create(&path).unwrap();
        out.write_all(RUNTIME).unwrap();
        let mut writer = Writer::new(out, Level::Fast);
        let mut manifest = Manifest::default();
        manifest.app.id = self.id.clone();
        manifest.app.name = "Notes".into();
        manifest.app.version = version.into();
        for part in ["", "d"] {
            let mine: Vec<_> = files.iter().filter(|f| f.2.contains('d') == (part == "d")).collect();
            let sources: Vec<Source> = mine
                .iter()
                .map(|f| Source { name: f.0.into(), content: Content::Bytes(f.1.into()) })
                .collect();
            let data = writer.add_group(&sources, &mut |_| {}).unwrap();
            for (file, data) in mine.iter().zip(data) {
                manifest.entries.push(Entry {
                    path: file.0.into(),
                    data: Some(data),
                    executable: file.2.contains('x'),
                    keep: file.2.contains('k'),
                    fill: file.2.contains('f'),
                    when: When { component: (part == "d").then(|| "docs".into()), ..Default::default() },
                    ..Default::default()
                });
            }
        }
        let docs =
            installwerk_core::manifest::Component { id: "docs".into(), selected: true, ..Default::default() };
        manifest.components.push(docs);
        for folder in ["{app}/plugins", OLD_FOLDER].iter().take(if version == "1.0" { 2 } else { 1 }) {
            manifest.entries.push(Entry { path: (*folder).into(), ..Default::default() });
        }
        manifest.forms.push(Form { questions, ..Default::default() });
        if let Some((software, bytes)) = software {
            let source = Source { name: "software".into(), content: Content::Bytes(bytes) };
            let data = writer.add_group(&[source], &mut |_| {}).unwrap().pop();
            manifest.requirements.software.push(Software { data, ..software });
        }
        writer.finish(manifest).unwrap();
        Package::open(&path).unwrap().unwrap()
    }

    fn choices(&self, package: &Package) -> Choices {
        Choices { folder: self.app.clone(), ..Choices::suggested(&package.manifest, None) }
    }

    fn install(&self, package: &Package, observer: &dyn Observer) -> Result<engine::Done, engine::Failed> {
        self.install_with(package, &self.choices(package), observer)
    }

    fn install_with(
        &self,
        package: &Package,
        choices: &Choices,
        observer: &dyn Observer,
    ) -> Result<engine::Done, engine::Failed> {
        let runtime = self.dir.path().join(format!("setup-{}", package.manifest.app.version));
        Installer { package, runtime: &runtime, observer, log: &self.log }.install(choices)
    }

    fn state(&self) -> PathBuf {
        Folders::new(Default::default(), PathBuf::new()).state(&self.id)
    }

    fn record(&self) -> Option<Record> {
        Record::load(&self.state()).unwrap()
    }

    fn uninstall(&self, delete_settings: bool) -> Vec<PathBuf> {
        assert!(self.record().is_some(), "there is something to uninstall");
        engine::uninstall(&self.state(), delete_settings, &Quiet, &self.log).unwrap()
    }

    /// Everything on the disk that an installation could have touched.
    fn snapshot(&self) -> BTreeMap<String, String> {
        let mut all = BTreeMap::new();
        list(&self.dir.path().join("place"), "app", &mut all);
        list(&self.state(), "state", &mut all);
        all
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.app.join(name)).unwrap_or_else(|e| format!("({e})"))
    }
}

fn list(path: &Path, name: &str, all: &mut BTreeMap<String, String>) {
    let Ok(meta) = path.symlink_metadata() else { return };
    if meta.is_dir() {
        all.insert(name.into(), "folder".into());
        for entry in fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            list(&entry.path(), &format!("{name}/{}", entry.file_name().to_string_lossy()), all);
        }
    } else {
        all.insert(name.into(), format!("{} {}", mode(&meta), fs::read_to_string(path).unwrap()));
    }
}

#[cfg(unix)]
fn mode(meta: &fs::Metadata) -> String {
    use std::os::unix::fs::PermissionsExt;
    format!("{:o}", meta.permissions().mode() & 0o777)
}

#[cfg(not(unix))]
fn mode(_: &fs::Metadata) -> String {
    String::new()
}

struct Quiet;
impl Observer for Quiet {}

/// Stops at a certain step, either politely or like a power failure.
struct StopAt {
    step: usize,
    crash: bool,
    count: AtomicUsize,
}

impl StopAt {
    fn new(step: usize, crash: bool) -> Self {
        StopAt { step, crash, count: AtomicUsize::new(0) }
    }
}

impl Observer for StopAt {
    fn cancelled(&self) -> bool {
        let stop = self.count.fetch_add(1, Ordering::Relaxed) == self.step;
        assert!(!(stop && self.crash), "simulated power failure");
        stop
    }
}

#[test]
fn installs_and_leaves_nothing_behind() {
    let f = Fixture::new("basic");
    let before = f.snapshot();
    let package = f.package("1.0", ONE);
    f.install(&package, &Quiet).unwrap();
    assert_eq!(f.read("notes"), "program 1");
    assert_eq!(f.read("lib/copy.so"), "library");
    assert_eq!(f.read("empty"), "");
    assert!(f.app.join("plugins").is_dir());
    #[cfg(unix)]
    {
        let modes = f.snapshot();
        assert!(modes["app/of/notes/notes"].starts_with("755 "));
        assert!(modes["app/of/notes/lib/core.so"].starts_with("644 "));
    }
    assert_eq!(fs::read(f.state().join(engine::UNINSTALLER)).unwrap(), RUNTIME);
    assert!(!f.state().join("journal").exists());
    assert_eq!(f.record().unwrap().app.version, "1.0");

    assert_eq!(f.uninstall(true), Vec::<PathBuf>::new());
    assert_eq!(f.snapshot(), before);
}

/// Another installer that needs the same folder and is a bit faster.
struct Rival(PathBuf);

impl Observer for Rival {
    fn stage(&self, stage: Stage) {
        if stage == Stage::Files {
            fs::create_dir_all(&self.0).unwrap();
        }
    }
}

#[test]
fn others_may_create_the_same_folder_first() {
    let f = Fixture::new("rival");
    f.install(&f.package("1.0", ONE), &Rival(f.dir.path().join("place/of"))).unwrap();
    assert_eq!(f.read("notes"), "program 1");
    f.uninstall(true);
    assert_eq!(f.snapshot(), BTreeMap::new());
}

/// Another uninstaller that deletes the folders around this program, because they are empty.
struct Tidy(PathBuf);

impl Observer for Tidy {
    fn stage(&self, stage: Stage) {
        if stage == Stage::Files {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
}

#[test]
fn others_may_delete_the_empty_folder_around_it() {
    let f = Fixture::new("tidy");
    fs::create_dir_all(f.dir.path().join("place/of")).unwrap();
    f.install(&f.package("1.0", ONE), &Tidy(f.dir.path().join("place"))).unwrap();
    assert_eq!(f.read("notes"), "program 1");
    f.uninstall(true);
    // It was there before, so it stays.
    assert_eq!(f.snapshot().keys().collect::<Vec<_>>(), ["app", "app/of"]);
}

#[test]
fn foreign_files_and_settings_survive() {
    let f = Fixture::new("foreign");
    f.install(&f.package("1.0", ONE), &Quiet).unwrap();
    fs::write(f.app.join("settings.ini"), "mine").unwrap();
    fs::write(f.app.join("lib/my-plugin.so"), "mine too").unwrap();
    f.uninstall(false);
    let left: Vec<String> = f.snapshot().into_keys().collect();
    let expected = [
        "app",
        "app/of",
        "app/of/notes",
        "app/of/notes/lib",
        "app/of/notes/lib/my-plugin.so",
        "app/of/notes/settings.ini",
    ];
    assert_eq!(left, expected);
}

#[test]
fn upgrades_in_place() {
    let f = Fixture::new("upgrade");
    f.install(&f.package("1.0", ONE), &Quiet).unwrap();
    fs::write(f.app.join("settings.ini"), "mine").unwrap();
    f.install(&f.package("2.0", TWO), &Quiet).unwrap();
    assert_eq!(f.read("notes"), "program 2, larger");
    assert_eq!(f.read("settings.ini"), "mine", "settings are never overwritten");
    assert_eq!(f.read("lib/new/extra.so"), "extra");
    for gone in ["lib/copy.so", "lib/old", "empty", "spool"] {
        assert!(!f.app.join(gone).exists(), "{gone} is obsolete");
    }
    assert!(!f.snapshot().keys().any(|k| k.contains("iw-old")), "no backups are left");
    assert_eq!(f.record().unwrap().app.version, "2.0");
    f.uninstall(true);
    assert_eq!(f.snapshot(), BTreeMap::new());
}

/// Whether this drive takes `a` and `A` for the same name, like those of Windows and macOS usually do.
fn ignores_case(folder: &Path) -> bool {
    fs::write(folder.join("probe"), "").unwrap();
    folder.join("PROBE").exists()
}

/// The folder of the program under another name.
fn alias(f: &Fixture) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        let link = f.dir.path().join("link");
        std::os::unix::fs::symlink(&f.app, &link).unwrap();
        Some(link)
    }
    #[cfg(not(unix))]
    ignores_case(f.dir.path()).then(|| f.dir.path().join("Place/OF/Notes"))
}

#[test]
fn another_name_of_the_same_folder_does_not_move_the_program() {
    let f = Fixture::new("alias");
    f.install(&f.package("1.0", ONE), &Quiet).unwrap();
    let Some(folder) = alias(&f) else { return };
    let package = f.package("2.0", TWO);
    let choices = Choices { folder, ..f.choices(&package) };
    f.install_with(&package, &choices, &Quiet).unwrap();
    assert_eq!((f.read("notes").as_str(), f.read("lib/core.so").as_str()), ("program 2, larger", "library"));
    assert!(!f.app.join("lib/copy.so").exists());
    assert_eq!(f.record().unwrap().choices.folder, f.app);
    f.uninstall(true);
    assert_eq!(f.snapshot(), BTreeMap::new());
}

#[test]
fn a_program_can_move_to_another_folder() {
    let f = Fixture::new("move");
    f.install(&f.package("1.0", ONE), &Quiet).unwrap();
    fs::write(f.app.join("settings.ini"), "mine").unwrap();
    let package = f.package("2.0", TWO);
    let folder = f.dir.path().join("place/elsewhere");
    let choices = Choices { folder: folder.clone(), ..f.choices(&package) };
    f.install_with(&package, &choices, &Quiet).unwrap();
    assert_eq!(fs::read_to_string(folder.join("notes")).unwrap(), "program 2, larger");
    assert!(!f.app.join("notes").exists());
    assert_eq!(f.read("settings.ini"), "mine");
    f.uninstall(true);
    assert_eq!(f.snapshot(), BTreeMap::new());
}

#[test]
fn files_that_are_only_written_differently_stay() {
    let f = Fixture::new("case");
    let old = &[("{app}/Notes.txt", "one", ""), ("{app}/Lib/core.so", "same", ""), ("{app}/OLD.txt", "", "")];
    let new = &[("{app}/notes.txt", "two", ""), ("{app}/lib/core.so", "same", "")];
    f.install(&f.package("1.0", old), &Quiet).unwrap();
    f.install(&f.package("2.0", new), &Quiet).unwrap();
    assert_eq!((f.read("notes.txt").as_str(), f.read("lib/core.so").as_str()), ("two", "same"));
    assert_eq!(f.app.join("Notes.txt").exists(), ignores_case(f.dir.path()));
    assert!(!f.app.join("OLD.txt").exists());
    f.uninstall(true);
    assert_eq!(f.snapshot(), BTreeMap::new());
}

/// Versions where a file takes the place of a folder, and the other way round.
const FILE: &[TestFile] = &[("{app}/notes", "program 1", "x"), ("{app}/data", "one file", "")];
const FOLDER: &[TestFile] = &[
    ("{app}/notes/notes", "program 2", "x"),
    ("{app}/notes/lib/core.so", "library", ""),
    ("{app}/data", "one file", ""),
];

#[test]
fn files_can_become_folders_and_folders_files() {
    let f = Fixture::new("exchange");
    f.install(&f.package("1.0", FILE), &Quiet).unwrap();
    f.install(&f.package("2.0", FOLDER), &Quiet).unwrap();
    assert_eq!(
        (f.read("notes/notes").as_str(), f.read("notes/lib/core.so").as_str()),
        ("program 2", "library")
    );
    f.install(&f.package("3.0", FILE), &Quiet).unwrap();
    assert_eq!(f.read("notes"), "program 1");
    assert!(!f.snapshot().keys().any(|k| k.contains("iw-old")), "no backups are left");
    f.uninstall(true);
    assert_eq!(f.snapshot(), BTreeMap::new());

    // Whatever others have put into the folder must not disappear with it.
    f.install(&f.package("4.0", FOLDER), &Quiet).unwrap();
    fs::write(f.app.join("notes/lib/precious"), "mine").unwrap();
    let before = f.snapshot();
    let failed = f.install(&f.package("5.0", FILE), &Quiet).unwrap_err();
    assert_eq!(failed.error.downcast_ref(), Some(&Reason::Occupied(f.app.join("notes"))));
    assert_eq!(f.snapshot(), before);
}

#[test]
fn interrupting_after_any_step_changes_nothing() {
    let versions = [
        (None, TWO, "notes", "program 2, larger"),
        (Some(ONE), TWO, "notes", "program 2, larger"),
        (Some(FILE), FOLDER, "notes/notes", "program 2"),
        (Some(FOLDER), FILE, "notes", "program 1"),
    ];
    for (name, crash) in [("cancel", false), ("crash", true)] {
        for (number, (old, new, program, contents)) in versions.into_iter().enumerate() {
            let f = Fixture::new(&format!("{name}-{number}"));
            if let Some(old) = old {
                f.install(&f.package("1.0", old), &Quiet).unwrap();
            }
            if f.app.join("settings.ini").exists() {
                fs::write(f.app.join("settings.ini"), "mine").unwrap();
            }
            let before = f.snapshot();
            let package = f.package("2.0", new);
            let mut step = 0;
            loop {
                let observer = StopAt::new(step, crash);
                let result = catch_unwind(AssertUnwindSafe(|| f.install(&package, &observer)));
                match result {
                    Ok(Ok(_)) => break,
                    Ok(Err(failed)) => {
                        let reason = failed.error.downcast_ref();
                        assert_eq!(reason, Some(&Reason::Cancelled), "{:#}", failed.error);
                        assert_eq!(failed.problems, Vec::<String>::new());
                    }
                    Err(_) => {
                        assert!(crash, "only the simulated power failure may stop like this");
                        assert_ne!(f.snapshot(), before, "the interruption was real");
                        // What the next start does first.
                        let journal = engine::journal::Journal::open(&f.state(), &f.log).unwrap();
                        journal.remove().unwrap();
                    }
                }
                assert_eq!(f.snapshot(), before, "{name}, version {number}, step {step}");
                step += 1;
            }
            assert!(step > new.len() + 5, "only {step} steps were tested");
            assert_eq!(f.read(program), contents);
            f.uninstall(true);
            assert_eq!(f.snapshot(), BTreeMap::new());
        }
    }
}

#[test]
fn an_interrupted_installation_is_undone_by_the_next_one() {
    let f = Fixture::new("recover");
    let package = f.package("1.0", ONE);
    assert!(catch_unwind(AssertUnwindSafe(|| f.install(&package, &StopAt::new(12, true)))).is_err());
    f.install(&package, &Quiet).unwrap();
    f.uninstall(true);
    assert_eq!(f.snapshot(), BTreeMap::new());
}

/// The new version is complete, but the computer was switched off before the end. Uninstalling first brings the old
/// version back and then has to remove that one.
#[test]
fn uninstalling_after_an_interrupted_upgrade_leaves_nothing_behind() {
    for step in 0..200 {
        let f = Fixture::new("interrupted");
        f.install(&f.package("1.0", ONE), &Quiet).unwrap();
        let package = f.package("2.0", TWO);
        let result = catch_unwind(AssertUnwindSafe(|| f.install(&package, &StopAt::new(step, true))));
        assert!(result.is_err(), "the record was never written before the end");
        if f.record().unwrap().app.version == "2.0" {
            f.uninstall(true);
            assert_eq!(f.snapshot(), BTreeMap::new());
            return;
        }
    }
}

#[test]
fn an_interrupted_installation_can_be_uninstalled() {
    let f = Fixture::new("half");
    let package = f.package("1.0", ONE);
    assert!(catch_unwind(AssertUnwindSafe(|| f.install(&package, &StopAt::new(12, true)))).is_err());
    assert_eq!(engine::uninstall(&f.state(), true, &Quiet, &f.log).unwrap(), Vec::<PathBuf>::new());
    assert_eq!(f.snapshot(), BTreeMap::new());
}

#[test]
fn older_versions_are_refused_unless_allowed() {
    let f = Fixture::new("downgrade");
    f.install(&f.package("2.0", TWO), &Quiet).unwrap();
    let before = f.snapshot();
    let mut old = f.package("1.0", ONE);
    let failed = f.install(&old, &Quiet).unwrap_err();
    assert_eq!(failed.error.downcast_ref(), Some(&Reason::Newer("2.0".into())));
    assert_eq!(f.snapshot(), before);
    old.manifest.install.allow_downgrade = true;
    f.install(&old, &Quiet).unwrap();
    assert_eq!(f.read("notes"), "program 1");
    f.uninstall(true);
    assert_eq!(f.snapshot(), BTreeMap::new());
}

#[test]
fn repairing_touches_only_what_is_broken() {
    let f = Fixture::new("repair");
    let package = f.package("1.0", ONE);
    f.install(&package, &Quiet).unwrap();
    let time = |name: &str| fs::metadata(f.app.join(name)).unwrap().modified().unwrap();
    let untouched = time("lib/core.so");
    fs::write(f.app.join("notes"), "broken").unwrap();
    fs::remove_file(f.app.join("lib/copy.so")).unwrap();
    let installer = Installer { package: &package, runtime: Path::new(""), observer: &Quiet, log: &f.log };
    let plan = installer.plan(&f.choices(&package)).unwrap();
    assert_eq!(plan.files.len(), 2);
    f.install(&package, &Quiet).unwrap();
    assert_eq!((f.read("notes").as_str(), f.read("lib/copy.so").as_str()), ("program 1", "library"));
    assert_eq!(time("lib/core.so"), untouched);
    f.uninstall(true);
    assert_eq!(f.snapshot(), BTreeMap::new());
}

/// A new version may only differ in the right to start a file.
#[cfg(unix)]
#[test]
fn the_right_to_start_a_file_is_restored() {
    let f = Fixture::new("rights");
    let mode = |f: &Fixture| f.snapshot()["app/of/notes/tool.sh"][..3].to_owned();
    f.install(&f.package("1.0", &[("{app}/tool.sh", "#!/bin/sh\n", "")]), &Quiet).unwrap();
    assert_eq!(mode(&f), "644");
    f.install(&f.package("2.0", &[("{app}/tool.sh", "#!/bin/sh\n", "x")]), &Quiet).unwrap();
    assert_eq!(mode(&f), "755");
}

#[test]
fn deselected_components_are_removed_again() {
    let f = Fixture::new("components");
    let package = f.package("1.0", ONE);
    let mut choices = f.choices(&package);
    f.install_with(&package, &choices, &Quiet).unwrap();
    assert!(f.app.join("docs/manual.txt").exists());
    choices.components.clear();
    f.install_with(&package, &choices, &Quiet).unwrap();
    assert!(!f.app.join("docs").exists());
    assert_eq!(Choices::suggested(&package.manifest, f.record().as_ref()).components.len(), 0);
    f.uninstall(true);
    assert_eq!(f.snapshot(), BTreeMap::new());
}

/// Commands that write down when they run and when they are taken back.
#[cfg(unix)]
struct Diary(PathBuf);

#[cfg(unix)]
impl Diary {
    fn write(&self, text: &str) -> Run {
        Run {
            program: "sh".into(),
            args: vec!["-c".into(), format!("echo {text} >> '{}'", self.0.display())],
        }
    }

    fn command(&self, name: &str, on: Occasion) -> Command {
        Command {
            run: self.write(name),
            on,
            before: false,
            optional: false,
            undo: Some(self.write(&format!("no-{name}"))),
            when: When::default(),
        }
    }

    /// What has happened since somebody asked for the last time.
    fn news(&self) -> String {
        let text = fs::read_to_string(&self.0).unwrap_or_default();
        let _ = fs::remove_file(&self.0);
        text.lines().collect::<Vec<_>>().join(" ")
    }
}

#[cfg(unix)]
#[test]
fn commands_know_new_installations_upgrades_and_repairs() {
    let f = Fixture::new("occasion");
    let diary = Diary(f.dir.path().join("diary"));
    let package = |version: &str, works: bool| {
        let mut package = f.package(version, ONE);
        package.manifest.commands = vec![
            Command { before: true, ..diary.command("ground", Occasion::Install) },
            diary.command("always", Occasion::Both),
            diary.command("first", Occasion::Install),
            diary.command("later", Occasion::Upgrade),
        ];
        if !works {
            let run = Run { program: "sh".into(), args: vec!["-c".into(), "exit 1".into()] };
            let fails = Command { run, undo: None, ..diary.command("", Occasion::Both) };
            package.manifest.commands.push(fails);
        }
        package
    };
    f.install(&package("1.0", true), &Quiet).unwrap();
    assert_eq!(diary.news(), "ground always first");
    f.install(&package("1.0", true), &Quiet).unwrap();
    assert_eq!(diary.news(), "always", "a repair is neither of both");

    // What is not done again does not have to be taken back either.
    let before = f.snapshot();
    f.install(&package("2.0", false), &Quiet).unwrap_err();
    assert_eq!(diary.news(), "always later no-later no-always always");
    assert_eq!(f.snapshot(), before);

    f.install(&package("2.0", true), &Quiet).unwrap();
    assert_eq!(diary.news(), "always later");
    f.install(&package("2.0", true), &Quiet).unwrap();
    assert_eq!(diary.news(), "always");
    f.uninstall(true);
    assert_eq!(diary.news(), "no-later no-first no-always no-ground", "everything is taken back in the end");
    assert_eq!(f.snapshot(), BTreeMap::new());
}

#[cfg(unix)]
#[test]
fn what_was_done_once_is_taken_back_the_way_it_was_recorded() {
    let f = Fixture::new("once");
    let diary = Diary(f.dir.path().join("diary"));
    let package = |version: &str| {
        let mut package = f.package(version, ONE);
        // The version is a part of the command, so it looks different every time.
        package.manifest.commands = vec![diary.command(&format!("first-{version}"), Occasion::Install)];
        // Only later versions have this one, so nobody who upgrades has ever run it.
        if version != "1.0" {
            package.manifest.commands.push(diary.command("new", Occasion::Install));
        }
        package
    };
    for version in ["1.0", "2.0", "2.0", "3.0"] {
        f.install(&package(version), &Quiet).unwrap();
    }
    assert_eq!(diary.news(), "first-1.0");
    f.uninstall(true);
    assert_eq!(diary.news(), "no-first-1.0");
    assert_eq!(f.snapshot(), BTreeMap::new());
}

#[cfg(unix)]
#[test]
fn a_part_that_is_chosen_later_is_new() {
    let f = Fixture::new("part");
    let diary = Diary(f.dir.path().join("diary"));
    let package = |version: &str| {
        let mut package = f.package(version, ONE);
        let docs = |c: Command| Command { when: When { component: Some("docs".into()), ..c.when }, ..c };
        package.manifest.commands = vec![
            docs(diary.command("first", Occasion::Install)),
            docs(diary.command("later", Occasion::Upgrade)),
        ];
        // A part that nobody can leave out belongs to the program, and that is not new when upgrading.
        if version != "1.0" {
            let core = Component { id: "core".into(), required: true, ..Default::default() };
            package.manifest.components.push(core);
            package.manifest.commands.push(Command {
                when: When { component: Some("core".into()), ..Default::default() },
                ..diary.command("core", Occasion::Install)
            });
        }
        package
    };
    let install = |version: &str, docs: bool| {
        let package = package(version);
        let mut choices = f.choices(&package);
        if !docs {
            choices.components.remove("docs");
        }
        f.install_with(&package, &choices, &Quiet).unwrap();
        diary.news()
    };
    assert_eq!(install("1.0", false), "");
    assert_eq!(install("2.0", true), "first", "new, although the program is not");
    assert_eq!(install("3.0", true), "later");
    assert_eq!(install("3.0", false), "no-later no-first");
    assert_eq!(install("3.0", true), "first");
    f.uninstall(true);
    assert_eq!(diary.news(), "no-first");
    assert_eq!(f.snapshot(), BTreeMap::new());
}

/// They keep the connection for error messages open, and nobody wants to wait for its end.
#[cfg(unix)]
#[test]
fn commands_may_leave_programs_running() {
    let f = Fixture::new("background");
    let start = std::time::Instant::now();
    for (version, text, reason) in [
        ("1.0", "sleep 20 &", None),
        ("2.0", "echo no luck >&2; sleep 20 & exit 3", Some(Reason::Command("no luck".into()))),
    ] {
        let mut package = f.package(version, ONE);
        let run = Run { program: "sh".into(), args: vec!["-c".into(), text.into()] };
        package.manifest.commands = vec![Command {
            run,
            on: Occasion::Both,
            before: false,
            optional: false,
            undo: None,
            when: When::default(),
        }];
        let result = f.install(&package, &Quiet);
        let found = result.err().map(|failed| failed.error.downcast_ref::<Reason>().cloned().unwrap());
        assert_eq!(found, reason);
    }
    assert!(start.elapsed().as_secs() < 10, "waited for the program in the background");
}

/// A part may have set something up with a command, for example a service of its own.
#[cfg(unix)]
#[test]
fn commands_of_deselected_components_are_taken_back() {
    let f = Fixture::new("dropped");
    let mark = f.dir.path().join("mark");
    let shell = |text: &str| Run { program: "sh".into(), args: vec!["-c".into(), text.into()] };
    let package = |version: &str, works: bool| {
        let mut package = f.package(version, ONE);
        // The undo only works as long as the files of its component are there.
        let manual = f.app.join("docs/manual.txt");
        let undo = format!("test -f '{}' && rm '{}'", manual.display(), mark.display());
        let docs = |run, undo: Option<Run>| Command {
            run,
            on: Default::default(),
            before: false,
            optional: false,
            undo,
            when: When { component: Some("docs".into()), ..Default::default() },
        };
        package.manifest.commands =
            vec![docs(shell(&format!("touch '{}'", mark.display())), Some(shell(&undo)))];
        if !works {
            package.manifest.commands.push(Command { run: shell("exit 1"), ..docs(shell(""), None) });
            package.manifest.commands[1].when = When::default();
        }
        package
    };
    let good = package("1.0", true);
    let mut choices = f.choices(&good);
    f.install_with(&good, &choices, &Quiet).unwrap();
    assert!(mark.exists());

    // If anything fails afterwards, the command runs once more.
    choices.components.clear();
    let before = f.snapshot();
    f.install_with(&package("1.1", false), &choices, &Quiet).unwrap_err();
    assert_eq!((mark.exists(), f.snapshot()), (true, before));

    f.install_with(&good, &choices, &Quiet).unwrap();
    assert_eq!((mark.exists(), f.app.join("docs").exists()), (false, false));
    f.install_with(&good, &choices, &Quiet).unwrap();
    f.uninstall(true);
    assert_eq!(f.snapshot(), BTreeMap::new());
}

#[test]
fn a_foreign_folder_in_the_way_stops_everything() {
    let f = Fixture::new("occupied");
    fs::create_dir_all(f.app.join("notes/precious")).unwrap();
    let before = f.snapshot();
    let failed = f.install(&f.package("1.0", ONE), &Quiet).unwrap_err();
    assert_eq!(failed.error.downcast_ref(), Some(&Reason::Occupied(f.app.join("notes"))));
    assert_eq!(f.snapshot(), before);
}

#[test]
fn a_damaged_package_is_noticed_and_undone() {
    let f = Fixture::new("damaged");
    let package = f.package("1.0", ONE);
    assert!(engine::verify(&package).is_ok());
    let path = f.dir.path().join("setup-1.0");
    let mut bytes = fs::read(&path).unwrap();
    bytes[RUNTIME.len() + 40] ^= 1;
    fs::write(&path, bytes).unwrap();
    assert!(engine::is_damaged(&engine::verify(&package).unwrap_err()));
    let failed = f.install(&package, &Quiet).unwrap_err();
    assert!(engine::is_damaged(&failed.error), "{:#}", failed.error);
    assert_eq!(f.snapshot(), BTreeMap::new());
}

/// Identical files are stored once, and an empty file has the same position as whatever follows it. The contents have
/// to be larger than what is read at once.
#[test]
fn large_copies_and_empty_files_do_not_get_in_each_others_way() {
    let f = Fixture::new("copies");
    let letters =
        (0..36_000_000u32).map(|i| char::from(b'a' + (i.wrapping_mul(2_654_435_761) >> 27) as u8 % 26));
    let large: &'static str = letters.collect::<String>().leak();
    let files = [("{app}/0/b.dat", large, ""), ("{app}/a.dat", "", ""), ("{app}/z/b.dat", large, "")];
    let package = f.package("1.0", &files);
    engine::verify(&package).unwrap();
    f.install(&package, &Quiet).unwrap();
    assert!(f.read("0/b.dat") == large && f.read("z/b.dat") == large && f.read("a.dat").is_empty());
}

#[test]
fn packages_can_be_unpacked_without_installing() {
    let f = Fixture::new("extract");
    let out = f.dir.path().join("out");
    let mut package = f.package("1.0", ONE);
    #[cfg(unix)]
    package.manifest.entries.push(Entry {
        path: "{app}/lib/link.so".into(),
        link: Some("core.so".into()),
        ..Default::default()
    });
    package.manifest.entries[0].path = "{config}/{{notes}}".into();
    // The second time replaces the files of the first one.
    for contents in ["", "old"] {
        engine::extract(&package, &out).unwrap();
        assert_eq!(fs::read_to_string(out.join("lib/copy.so")).unwrap(), "library", "{contents}");
        assert_eq!(fs::read_to_string(out.join("docs/manual.txt")).unwrap(), "manual 1");
        assert_eq!(fs::read_to_string(out.join("config/{notes}")).unwrap(), "program 1");
        assert!(out.join("plugins").is_dir() && out.join("spool/incoming").is_dir());
        #[cfg(unix)]
        assert_eq!(fs::read_link(out.join("lib/link.so")).unwrap(), Path::new("core.so"));
        fs::write(out.join("lib/copy.so"), "old").unwrap();
    }
}

#[test]
fn two_installations_at_once_are_prevented() {
    let f = Fixture::new("lock");
    let running = engine::journal::Journal::open(&f.state(), &f.log).unwrap();
    let failed = f.install(&f.package("1.0", ONE), &Quiet).unwrap_err();
    assert!(failed.error.to_string().contains("still running"), "{:#}", failed.error);
    running.remove().unwrap();
}

/// An installer of somebody else that writes a line into `marker` and ends with a certain result.
fn other_installer(marker: &Path, result: i32) -> (Software, Vec<u8>) {
    let marker = marker.display().to_string();
    let (file, bytes, args) = if cfg!(windows) {
        let bytes = fs::read("C:\\Windows\\System32\\cmd.exe").unwrap();
        ("setup.exe", bytes, vec!["/d".into(), "/c".into(), format!("echo x>>{marker}&exit {result}")])
    } else {
        (
            "setup.sh",
            format!("#!/bin/sh\necho x >> \"$1\"; exit {result}\n").into_bytes(),
            vec![marker.clone()],
        )
    };
    let found = vec![Sign::Path(marker.replace('\\', "/"))];
    (Software { name: "Driver".into(), found, file: file.into(), args, ..Default::default() }, bytes)
}

#[test]
fn missing_software_is_installed_first_but_only_once() {
    let f = Fixture::new("software");
    let marker = f.dir.path().join("marker.txt");
    let package = f.package_with("1.0", ONE, Some(other_installer(&marker, 0)), Vec::new());
    engine::verify(&package).unwrap();
    f.install(&package, &Quiet).unwrap();
    f.install(&package, &Quiet).unwrap();
    assert_eq!(fs::read_to_string(&marker).unwrap().lines().count(), 1, "it was there the second time");
    f.uninstall(true);
    assert!(marker.exists(), "software of others stays");
}

#[test]
fn failing_software_prevents_the_installation() {
    let f = Fixture::new("software-fails");
    let before = f.snapshot();
    let package =
        f.package_with("1.0", ONE, Some(other_installer(&f.dir.path().join("marker"), 7)), Vec::new());
    let failed = f.install(&package, &Quiet).unwrap_err();
    assert_eq!(failed.error.downcast_ref(), Some(&Reason::Software("Driver".into(), Trouble::Code(7))));
    assert_eq!(f.snapshot(), before);
}

#[test]
fn answers_end_up_in_files_but_passwords_nowhere_else() {
    let f = Fixture::new("answers");
    let files: &[TestFile] = &[
        (
            "{app}/server.json",
            "{ \"port\": {answer:port}, \"home\": \"{app}\", \"key\": \"{answer:key}\" }",
            "f",
        ),
        ("{app}/own.ini", "port={answer:port}", "fk"),
    ];
    let question = |id: &str, kind| Question { id: id.into(), kind, required: true, ..Default::default() };
    let questions = vec![question("port", Kind::Number), question("key", Kind::Password)];
    let package = f.package_with("1.0", files, None, questions);
    let install = |port: &str| {
        let mut choices = f.choices(&package);
        choices.answers.insert("port".into(), port.into());
        choices.answers.insert("key".into(), "very \"secret\"".into());
        f.install_with(&package, &choices, &Quiet).unwrap();
    };
    install("80");
    let json: serde_json::Value = serde_json::from_str(&f.read("server.json")).unwrap();
    assert_eq!((json["port"].as_u64(), json["key"].as_str()), (Some(80), Some("very \"secret\"")));
    assert_eq!(json["home"].as_str(), f.app.to_str(), "paths with backslashes do not break the file");
    assert_eq!(f.record().unwrap().choices.answers.keys().collect::<Vec<_>>(), ["port"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |name: &str| f.app.join(name).metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!((mode("server.json"), mode("own.ini")), (0o600, 0o644), "nobody else reads the password");
    }

    install("81");
    assert!(f.read("server.json").contains("81"));
    assert_eq!(f.read("own.ini"), "port=80", "this file belongs to the user");
    let log = fs::read_to_string(f.log.path()).unwrap();
    let record = fs::read_to_string(f.state().join("record.json")).unwrap();
    assert!(!log.contains("secret") && !record.contains("secret"));
    assert_eq!(f.uninstall(true), Vec::<PathBuf>::new());
    assert!(!f.app.exists());
}

/// Reads along in the journal, which is a file until everything is done.
#[cfg(unix)]
struct Spy {
    journal: PathBuf,
    seen: std::sync::Mutex<String>,
}

#[cfg(unix)]
impl Observer for Spy {
    fn cancelled(&self) -> bool {
        *self.seen.lock().unwrap() += &fs::read_to_string(&self.journal).unwrap_or_default();
        false
    }
}

#[cfg(unix)]
#[test]
fn passwords_for_commands_are_never_written_down() {
    let f = Fixture::new("typed-command");
    let question = Question { id: "key".into(), kind: Kind::Password, ..Default::default() };
    let command = |word: &str| Command {
        run: Run { program: "echo".into(), args: vec![word.into()] },
        on: Default::default(),
        before: false,
        optional: false,
        undo: Some(Run { program: "echo".into(), args: vec!["undo".into()] }),
        when: When::default(),
    };
    let spy = Spy { journal: f.state().join("journal"), seen: Default::default() };
    for version in ["1.0", "2.0"] {
        let mut package = f.package_with(version, ONE, None, vec![question.clone()]);
        package.manifest.commands = vec![command("{answer:key}"), command("harmless")];
        let mut choices = f.choices(&package);
        choices.answers.insert("key".into(), "very secret".into());
        f.install_with(&package, &choices, &spy).unwrap();
    }
    let seen = spy.seen.into_inner().unwrap();
    assert!(seen.contains("harmless"), "an upgrade remembers commands in case that it fails");
    assert!(!seen.contains("secret"));
    assert!(!fs::read_to_string(f.log.path()).unwrap().contains("secret"));
}

/// Not a test, but the program that stays open in the next one.
#[test]
#[ignore = "started by another test"]
fn stay_open() {
    std::thread::sleep(std::time::Duration::from_secs(60));
}

#[test]
fn open_programs_are_found_by_their_file_and_closed() {
    let f = Fixture::new("open");
    f.install(&f.package("1.0", ONE), &Quiet).unwrap();
    // A real program that runs for a while takes the place of the installed one.
    let (program, args) = (std::env::current_exe().unwrap(), ["--ignored", "--exact", "stay_open"]);
    let installed = f.app.join("notes");
    fs::copy(&program, &installed).unwrap();
    let start = |path: &Path| {
        let mut command = std::process::Command::new(path);
        command.args(args).stdout(std::process::Stdio::null());
        // Other tests start programs as well, and until these run, they have a copy of the open file.
        engine::journal::retry(|| command.spawn()).unwrap()
    };
    let other = f.dir.path().join("notes");
    fs::copy(&program, &other).unwrap();
    let mut mine = start(&installed);
    let mut foreign = start(&other);
    std::thread::sleep(std::time::Duration::from_millis(300));

    #[cfg_attr(windows, allow(unused_mut))]
    let mut record = f.record().unwrap();
    // Somebody may have installed through a link to the folder.
    #[cfg(unix)]
    {
        let link = f.dir.path().join("link");
        std::os::unix::fs::symlink(&f.app, &link).unwrap();
        for item in &mut record.items {
            if let installwerk_core::record::Item::File(path) = item {
                *path = link.join(path.strip_prefix(&f.app).unwrap());
            }
        }
    }
    let open: Vec<u32> = engine::open_programs(&record).iter().map(|(id, _)| *id).collect();
    assert_eq!(open, [mine.id()], "the same name in another folder does not count");
    let waiter = std::thread::spawn(move || mine.wait().unwrap());
    assert!(engine::close_programs(&record, true, &f.log));
    waiter.join().unwrap();
    assert!(foreign.try_wait().unwrap().is_none(), "others keep running");
    foreign.kill().unwrap();
    foreign.wait().unwrap();
    f.uninstall(true);
}

/// Windows refuses to replace files that a program has opened exclusively.
#[cfg(windows)]
#[test]
fn files_in_use_are_named_and_everything_is_undone() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = Fixture::new("in-use");
    f.install(&f.package("1.0", ONE), &Quiet).unwrap();
    let before = f.snapshot();
    let open = File::options().read(true).share_mode(0).open(f.app.join("notes")).unwrap();
    let failed = f.install(&f.package("2.0", TWO), &Quiet).unwrap_err();
    assert_eq!(failed.error.downcast_ref(), Some(&Reason::InUse(f.app.join("notes"))));
    drop(open);
    assert_eq!(f.snapshot(), before);
    f.uninstall(true);
}
