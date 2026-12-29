//! What a computer looks like, as far as installers can change it. Two of these states can be compared.

use installwerk_builder::compile::short_name;
use installwerk_core::{Manifest, Os, container::file_hash, manifest::Scope};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Files up to this size are compared by their contents, all others by the time of their last change.
const SMALL: u64 = 1 << 20;
/// Deep enough for everything.
const ALL: usize = usize::MAX;

/// Where to look.
#[derive(Clone, Debug)]
pub struct Place {
    path: PathBuf,
    /// How many levels of folders to look at. Folders of the system are too large to look at everything.
    depth: usize,
    /// Whether the contents matter as well. Other programs change their files all the time.
    contents: bool,
}

impl Place {
    /// Everything in a folder.
    pub fn whole(path: impl AsRef<Path>) -> Place {
        Place { path: uniform(path.as_ref()), depth: ALL, contents: true }
    }

    /// Only which files and folders there are.
    pub fn names(path: impl AsRef<Path>, depth: usize) -> Place {
        Place { path: uniform(path.as_ref()), depth, contents: false }
    }

    fn exact(path: impl AsRef<Path>, depth: usize) -> Place {
        Place { path: uniform(path.as_ref()), depth, contents: true }
    }
}

/// Windows accepts two separators. With only one of them, everything has a single name.
fn uniform(path: &Path) -> PathBuf {
    path.components().collect()
}

/// Names that a program and its publisher use for their folders and keys.
pub fn own_names(manifest: &Manifest) -> Vec<String> {
    let app = &manifest.app;
    let mut names =
        vec![app.name.clone(), app.id.clone(), app.publisher.clone(), short_name(&app.name, &app.id)];
    names.retain(|name| !name.trim().is_empty() && !name.contains(['/', '\\']));
    // Most systems do not care about the case.
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup_by_key(|name| name.to_lowercase());
    names
}

/// The places where installers usually leave something. `home` is the personal folder, and `own` are the names that the
/// program uses.
pub fn usual_places(scope: Scope, home: &Path, own: &[String]) -> Vec<Place> {
    let var = |name: &str| env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    // In these folders, every program has one of its own. The others may do there whatever they like.
    let shared = |folder: PathBuf| {
        let is_own = |entry: &fs::DirEntry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            own.iter().any(|own| own.to_lowercase() == name)
        };
        let entries = fs::read_dir(&folder).into_iter().flatten().flatten().filter(is_own);
        let own = entries.map(|entry| Place::names(entry.path(), 3));
        [Place::names(&folder, 1)].into_iter().chain(own).collect::<Vec<_>>()
    };
    let is_machine = scope == Scope::Machine;
    let mut places = Vec::new();
    match Os::current() {
        Os::Windows => {
            if let Some(local) = var("LOCALAPPDATA") {
                places.extend(shared(local.join("Programs")));
                places.push(Place::whole(local.join("Installwerk")));
                places.extend(shared(local));
            }
            for (name, is_shared) in [("APPDATA", false), ("ProgramData", true)] {
                let Some(folder) = var(name).filter(|_| !is_shared || is_machine) else { continue };
                places.push(Place::exact(folder.join("Microsoft/Windows/Start Menu/Programs"), 3));
                places.extend(shared(folder));
            }
            places.extend([Place::names(home, 1), Place::exact(home.join("Desktop"), 1)]);
            if is_machine {
                places.extend(var("PUBLIC").map(|public| Place::exact(public.join("Desktop"), 1)));
                let programs = ["ProgramFiles", "ProgramFiles(x86)", "CommonProgramFiles"];
                places.extend(programs.iter().filter_map(|name| var(name)).flat_map(&shared));
                places.extend(var("CommonProgramFiles").map(|p| Place::whole(p.join("Installwerk"))));
            }
        }
        Os::Macos => {
            let library = home.join("Library");
            places.extend([Place::exact(home, 1), Place::names(&library, 1)]);
            places.push(Place::exact(library.join("LaunchAgents"), 1));
            places.extend(shared(library.join("Application Support")));
            if is_machine {
                let folders = ["/Applications", "/Library", "/Library/Application Support"];
                places.extend(folders.map(PathBuf::from).into_iter().flat_map(&shared));
                let exact = ["/Library/LaunchDaemons", "/Library/LaunchAgents", "/private/etc"];
                places.extend(exact.map(|path| Place::exact(path, 1)));
                places.push(Place::names("/usr/local", 2));
                places.push(Place::whole("/Library/Application Support/Installwerk"));
            }
        }
        Os::Linux | Os::Freebsd => {
            places.extend([Place::exact(home, 1), Place::exact(home.join(".config/systemd"), ALL)]);
            let names = [".config/autostart", ".local/bin", ".local/share/applications"];
            places.extend(names.map(|name| Place::names(home.join(name), 1)));
            places.extend([".config", ".local/share"].into_iter().flat_map(|name| shared(home.join(name))));
            if is_machine {
                places.extend(["/etc", "/usr/local/etc"].map(|path| Place::exact(path, 3)));
                places.extend(["/usr/local", "/usr/share"].map(|path| Place::names(path, 3)));
                let folders = ["/opt", "/srv", "/var/lib", "/var/db"];
                places.extend(folders.map(PathBuf::from).into_iter().flat_map(&shared));
                let states = ["/var/lib/installwerk", "/var/db/installwerk"];
                places.extend(states.map(Place::whole));
            }
        }
    }
    places
}

/// The system writes these anew whenever it likes.
const RESTLESS: [&str; 5] =
    ["/etc/adjtime", "/etc/cups", "/etc/ld.so.cache", "/etc/mtab", "/etc/resolv.conf"];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Thing {
    Folder,
    Link(PathBuf),
    File {
        size: u64,
        hash: String,
    },
    LargeFile {
        size: u64,
        changed: Option<SystemTime>,
    },
    /// A value in the registry.
    #[cfg_attr(not(windows), allow(dead_code))]
    Value(Vec<u8>),
    /// Something is there, and more does not matter.
    Something,
}

/// Names with what is there. In the registry, values are behind the name of their key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State(BTreeMap<String, Thing>);

impl State {
    /// Looks at all these places and, on Windows, at the parts of the registry that installers use.
    pub fn take(places: &[Place], manifest: &Manifest, scope: Scope) -> State {
        let mut state = State::default();
        for place in places {
            // The place itself may appear or disappear as well.
            if place.path.is_dir() {
                state.0.insert(place.path.display().to_string(), Thing::Folder);
            }
            state.look(&place.path, place.depth, place.contents);
        }
        #[cfg(windows)]
        super::registry::look(manifest, scope, &mut |name, value| {
            let thing = value.map_or(Thing::Something, Thing::Value);
            // A place that is looked at twice counts with all its details.
            if thing != Thing::Something || !state.0.contains_key(&name) {
                state.0.insert(name, thing);
            }
        });
        #[cfg(not(windows))]
        let _ = (manifest, scope);
        state
    }

    fn look(&mut self, folder: &Path, depth: usize, contents: bool) {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if RESTLESS.iter().any(|restless| path == Path::new(restless)) {
                continue;
            }
            let Ok(about) = path.symlink_metadata() else { continue };
            let size = about.len();
            let thing = if about.is_dir() {
                Thing::Folder
            } else if !contents {
                Thing::Something
            } else if about.is_symlink() {
                Thing::Link(fs::read_link(&path).unwrap_or_default())
            } else if about.is_file() && size <= SMALL {
                Thing::File { size, hash: file_hash(&path).unwrap_or_default() }
            } else {
                Thing::LargeFile { size, changed: about.modified().ok() }
            };
            let name = path.display().to_string();
            if thing != Thing::Something || !self.0.contains_key(&name) {
                self.0.insert(name, thing);
            }
            if about.is_dir() && depth > 1 {
                self.look(&path, depth - 1, contents);
            }
        }
    }

    /// Everything except for one folder.
    pub fn without(mut self, folder: &Path) -> State {
        let name = uniform(folder).display().to_string();
        self.0.retain(|other, _| !is_in(other, &name) && *other != name);
        self
    }

    /// What has happened between `before` and this state.
    pub fn since(&self, before: &State) -> Changes {
        let missing = |from: &State, other: &State| {
            from.0.keys().filter(|name| !other.0.contains_key(*name)).cloned().collect::<Vec<_>>()
        };
        let changed = self.0.iter().filter(|(name, thing)| before.0.get(*name).is_some_and(|t| t != *thing));
        Changes {
            new: missing(self, before),
            gone: missing(before, self),
            changed: changed.map(|(name, _)| name.clone()).collect(),
        }
    }
}

fn is_in(name: &str, folder: &str) -> bool {
    name.strip_prefix(folder).is_some_and(|rest| rest.starts_with(['/', '\\']))
}

/// The difference between two states, each sorted by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub new: Vec<String>,
    pub gone: Vec<String>,
    pub changed: Vec<String>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.new.is_empty() && self.gone.is_empty() && self.changed.is_empty()
    }
}

/// The names without the folders that are only there because of something else on the list.
pub fn outermost(names: &[String]) -> Vec<&String> {
    let folders: BTreeSet<&str> = names.iter().flat_map(|name| parents(name)).collect();
    names.iter().filter(|name| !folders.contains(name.as_str())).collect()
}

fn parents(name: &str) -> impl Iterator<Item = &str> {
    name.match_indices(['/', '\\']).map(|(end, _)| &name[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take(folder: &Path) -> State {
        State::take(&[Place::whole(folder)], &Manifest::default(), Scope::User)
    }

    #[test]
    fn every_change_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        fs::create_dir_all(path("a/b")).unwrap();
        for name in ["a/b/one", "a/two", "three"] {
            fs::write(path(name), name).unwrap();
        }
        let before = take(dir.path());
        assert!(take(dir.path()).since(&before).is_empty());

        fs::write(path("a/two"), "TWO").unwrap();
        fs::remove_file(path("three")).unwrap();
        fs::create_dir_all(path("new/folder")).unwrap();
        fs::write(path("new/folder/file"), "").unwrap();
        fs::write(path("new.txt"), "").unwrap();
        let changes = take(dir.path()).since(&before);
        let name = |name: &&str| uniform(&path(name)).display().to_string();
        let names = |list: &[&str]| list.iter().map(name).collect::<Vec<_>>();
        assert_eq!(changes.gone, names(&["three"]));
        assert_eq!(changes.changed, names(&["a/two"]));
        assert_eq!(changes.new, names(&["new", "new.txt", "new/folder", "new/folder/file"]));
        let new: Vec<String> = outermost(&changes.new).into_iter().cloned().collect();
        assert_eq!(new, names(&["new.txt", "new/folder/file"]));
        assert!(take(dir.path()).without(&path("new")).since(&before).new == names(&["new.txt"]));
    }

    /// Services of the system write there at any time, for example those that tidy up logs.
    #[test]
    fn others_may_do_what_they_like_in_their_folders() {
        let dir = tempfile::tempdir().unwrap();
        let share = dir.path().join(if cfg!(target_os = "macos") {
            "Library/Application Support"
        } else {
            ".local/share"
        });
        for folder in ["other", "ACME/data"] {
            fs::create_dir_all(share.join(folder)).unwrap();
        }
        let mut manifest = Manifest::default();
        (manifest.app.name, manifest.app.publisher) = ("Notes".into(), "Acme".into());
        let take = || {
            let mut places = usual_places(Scope::User, dir.path(), &own_names(&manifest));
            // On Windows, the real folders are somewhere else.
            places.retain(|place| place.path.starts_with(dir.path()));
            State::take(&places, &Manifest::default(), Scope::User)
        };
        let before = take();
        fs::write(share.join("other/log"), "").unwrap();
        assert!(take().since(&before).is_empty());
        if cfg!(not(windows)) {
            fs::write(share.join("ACME/data/left"), "").unwrap();
            fs::create_dir(share.join("new")).unwrap();
            assert_eq!(take().since(&before).new.len(), 2);
        }
    }

    #[test]
    fn places_of_the_system_are_only_looked_at_from_above() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("a/b/c")).unwrap();
        fs::write(dir.path().join("a/file"), "1").unwrap();
        let take = || State::take(&[Place::names(dir.path(), 2)], &Manifest::default(), Scope::User);
        let before = take();
        fs::write(dir.path().join("a/file"), "2").unwrap();
        fs::write(dir.path().join("a/b/deep"), "").unwrap();
        assert!(take().since(&before).is_empty(), "others may change their files");
        fs::write(dir.path().join("a/new"), "").unwrap();
        assert_eq!(take().since(&before).new.len(), 1);
    }
}
