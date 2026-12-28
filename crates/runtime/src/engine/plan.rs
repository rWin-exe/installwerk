//! Working out what has to be done, without doing it.

use super::{
    action::{Action, Setting},
    journal::{Change, is_missing},
    reason::{Reason, explain},
};
use crate::sys;
use anyhow::{Result, ensure};
use installwerk_core::{
    container::file_hash,
    manifest::Data,
    record::{Item, Record},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

/// Everything an installation will change, in the order in which it happens.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// Files of the installed version where the new one has a folder, and folders where it has a file.
    pub in_the_way: Vec<Aside>,
    /// Folders to create, parents first.
    pub folders: Vec<PathBuf>,
    /// Files to write, in the order of the package.
    pub files: Vec<PlannedFile>,
    pub links: Vec<PlannedLink>,
    /// Files of the installed version that the new one no longer contains.
    pub obsolete: Vec<Aside>,
    /// Folders of the installed version that are deleted if nothing is left in them, deepest first.
    pub old_folders: Vec<PathBuf>,
    /// Files that are already there with the right contents.
    pub unchanged: usize,
    /// Number of bytes to write.
    pub bytes: u64,
    /// The installation afterwards.
    pub items: Vec<Item>,
}

/// Something of the installed version that goes. Until everything has worked out, it is kept under another name.
#[derive(Clone, Debug)]
pub struct Aside {
    pub path: PathBuf,
    pub backup: PathBuf,
}

impl From<PathBuf> for Aside {
    fn from(path: PathBuf) -> Self {
        Aside { backup: free_name(&path), path }
    }
}

#[derive(Clone, Debug)]
pub struct PlannedFile {
    pub path: PathBuf,
    pub data: Data,
    pub executable: bool,
    /// Where the existing file is kept until everything has worked out.
    pub backup: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct PlannedLink {
    pub path: PathBuf,
    pub target: String,
    pub backup: Option<PathBuf>,
}

/// What is currently at a place where a file should go.
enum Present {
    Nothing,
    File(Box<fs::Metadata>),
    Link,
    Folder,
}

/// What the new version needs, collected while looking at its entries.
#[derive(Default)]
struct Needs {
    /// All files, also those that are made on this computer. Their folders have to be there.
    places: BTreeSet<PathBuf>,
    /// The part of the record about files.
    items: BTreeMap<PathBuf, Item>,
    /// Folders at places where files should go.
    occupied: Vec<PathBuf>,
}

impl Plan {
    /// `others` are the records of all other programs.
    pub fn new(
        setting: &Setting,
        previous: Option<&Record>,
        others: &[Record],
        actions: &[Action],
    ) -> Result<Plan> {
        let mut plan = Plan::default();
        let mut needs = plan.add_entries(setting)?;
        // Files that are made here instead of being copied need folders and must not count as obsolete.
        let made: Vec<Item> = actions.iter().filter_map(Action::item).collect();
        needs.places.extend(made.iter().filter_map(Item::path).map(Path::to_owned));
        // The record needs its folder as well.
        needs.places.insert(setting.state.clone());

        let old = || previous.iter().flat_map(|r| &r.items);
        let ours: BTreeSet<&Path> = old().filter_map(Item::folder).collect();
        let mut gone = needs.leave_behind(old().filter(|item| !made.contains(item)));
        for folder in &needs.occupied {
            ensure!(is_left_over(folder, &gone, &ours), Reason::Occupied(folder.clone()));
        }
        let replaced = |path: &Path| needs.occupied.iter().any(|folder| path.starts_with(folder));
        gone.retain(|path| !replaced(path));

        // Programs can share a folder, for example one with the name of their publisher. The last one deletes it.
        let shared = others.iter().flat_map(|r| &r.items).filter_map(Item::folder);
        let known: BTreeSet<&Path> = ours.iter().copied().chain(shared).collect();
        let (kept, create) = folders_for(&needs.places, &known, &gone)?;
        plan.folders = create.iter().cloned().collect();

        let left: BTreeSet<_> = gone.extract_if(.., |path| !create.contains(path)).collect();
        plan.in_the_way = gone.into_iter().chain(needs.occupied.iter().cloned()).map(Aside::from).collect();
        plan.obsolete = left.into_iter().map(Aside::from).collect();

        let mut folders: BTreeSet<PathBuf> = kept.into_iter().chain(create).collect();
        let unused = |folder: &Path| !folders.contains(folder) && folder.is_dir() && !replaced(folder);
        plan.old_folders = ours.iter().rev().filter(|f| unused(f)).map(|f| f.to_path_buf()).collect();
        // They stay known until they are really gone.
        folders.extend(plan.old_folders.iter().cloned());
        plan.items = folders.into_iter().map(Item::Folder).chain(needs.items.into_values()).collect();
        Ok(plan)
    }

    /// Compares the entries of the package with what is on the disk.
    fn add_entries(&mut self, setting: &Setting) -> Result<Needs> {
        let mut needs = Needs::default();
        for entry in &setting.manifest.entries {
            // Files with placeholders are made on this computer and arrive as actions.
            if entry.fill || !setting.allows(&entry.when) {
                continue;
            }
            let path = setting.folders.resolve(&entry.path)?;
            if entry.data.is_none() && entry.link.is_none() {
                // Pretend there is a file inside; then the folder is handled like all others.
                needs.places.insert(path.join("_"));
                continue;
            }
            needs.places.insert(path.clone());
            let present = present(&path)?;
            let item = if entry.keep { Item::Keep(path.clone()) } else { Item::File(path.clone()) };
            needs.items.insert(path.clone(), item);
            if matches!(present, Present::Folder) {
                needs.occupied.push(path.clone());
            } else if entry.keep && !matches!(present, Present::Nothing) {
                self.unchanged += 1;
                continue;
            }
            if let Some(data) = &entry.data {
                if let Present::File(meta) = &present
                    && meta.len() == data.size
                    && (!entry.executable || sys::is_executable(meta))
                    && file_hash(&path).is_ok_and(|h| h == data.sha256)
                {
                    self.unchanged += 1;
                    continue;
                }
                self.bytes += data.size;
                self.files.push(PlannedFile {
                    backup: backup(&path, &present),
                    path,
                    data: data.clone(),
                    executable: entry.executable,
                });
            } else if let Some(target) = &entry.link {
                if fs::read_link(&path).is_ok_and(|t| t == Path::new(target)) {
                    self.unchanged += 1;
                    continue;
                }
                let backup = backup(&path, &present);
                self.links.push(PlannedLink { path, target: target.clone(), backup });
            }
        }
        self.files.sort_by(|a, b| (a.data.order(), &a.path).cmp(&(b.data.order(), &b.path)));
        Ok(needs)
    }

    /// All changes to files, for the journal.
    pub fn changes(&self) -> Vec<Change> {
        let place = |path: &PathBuf, backup: &Option<PathBuf>| match backup {
            Some(backup) => Change::Aside { path: path.clone(), backup: backup.clone() },
            None => Change::NewFile(path.clone()),
        };
        let aside = |a: &Aside| Change::Aside { path: a.path.clone(), backup: a.backup.clone() };
        let first = self.in_the_way.iter().map(aside);
        let folders = self.folders.iter().cloned().map(Change::NewFolder);
        let files = self.files.iter().map(|f| place(&f.path, &f.backup));
        let links = self.links.iter().map(|l| place(&l.path, &l.backup));
        let last = self.obsolete.iter().map(aside);
        first.chain(folders).chain(files).chain(links).chain(last).collect()
    }

    /// Checks whether there is enough space. A small reserve covers the file system itself.
    pub fn check_space(&self, folder: &Path) -> Result<()> {
        let needed = self.bytes + self.bytes / 50 + (1 << 20);
        let existing = folder.ancestors().find(|p| p.is_dir());
        if let Some(free) = existing.and_then(sys::free_space) {
            ensure!(self.bytes == 0 || free >= needed, Reason::Space { needed, free });
        }
        Ok(())
    }
}

impl Needs {
    /// Files of the old version that the new one does not have. Settings stay, and stay known, so that uninstalling can
    /// offer to delete them.
    fn leave_behind<'a>(&mut self, old: impl Iterator<Item = &'a Item>) -> BTreeSet<PathBuf> {
        let mut gone = BTreeSet::new();
        for item in old {
            match item {
                Item::File(path) if !self.items.contains_key(path) => {
                    if matches!(present(path), Ok(Present::File(_) | Present::Link)) {
                        gone.insert(path.clone());
                    }
                }
                Item::Keep(path) if !self.items.contains_key(path) => {
                    self.items.insert(path.clone(), item.clone());
                }
                _ => {}
            }
        }
        // Two names can mean the same file: Windows and macOS ignore case, and folders can have links to them. If the
        // new version needs the file, it is not gone.
        if !gone.is_empty() {
            let needed: BTreeSet<_> = self.places.iter().filter_map(|p| sys::identity(p)).collect();
            gone.retain(|p| sys::identity(p).is_none_or(|id| !needed.contains(&id)));
        }
        gone
    }
}

/// The folders above all these places: those that are there and `known` to an installer, and those that do not exist yet.
/// Files that are `gone` make room for them.
fn folders_for(
    places: &BTreeSet<PathBuf>,
    known: &BTreeSet<&Path>,
    gone: &BTreeSet<PathBuf>,
) -> Result<(BTreeSet<PathBuf>, BTreeSet<PathBuf>)> {
    let (mut kept, mut create) = (BTreeSet::new(), BTreeSet::new());
    for path in places {
        for folder in path.ancestors().skip(1) {
            if kept.contains(folder) || create.contains(folder) {
                break;
            }
            match fs::metadata(folder) {
                _ if gone.contains(folder) => {
                    create.insert(folder.to_owned());
                }
                Ok(meta) => {
                    ensure!(meta.is_dir(), Reason::Occupied(folder.to_owned()));
                    if !known.contains(folder) {
                        break;
                    }
                    kept.insert(folder.to_owned());
                }
                Err(e) if is_missing(&e) => {
                    create.insert(folder.to_owned());
                }
                Err(e) => return Err(explain(e, "open", folder)),
            }
        }
    }
    Ok((kept, create))
}

fn present(path: &Path) -> Result<Present> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_symlink() => Ok(Present::Link),
        Ok(meta) if meta.is_file() => Ok(Present::File(Box::new(meta))),
        Ok(meta) if meta.is_dir() => Ok(Present::Folder),
        Ok(_) => Err(Reason::Occupied(path.to_owned()).into()),
        Err(e) if is_missing(&e) => Ok(Present::Nothing),
        Err(e) => Err(explain(e, "open", path)),
    }
}

/// Whether a folder of the installed version contains nothing but files that are gone.
fn is_left_over(path: &Path, gone: &BTreeSet<PathBuf>, ours: &BTreeSet<&Path>) -> bool {
    if !matches!(present(path), Ok(Present::Folder)) {
        return gone.contains(path);
    }
    let left_over =
        |entry: io::Result<fs::DirEntry>| entry.is_ok_and(|e| is_left_over(&e.path(), gone, ours));
    ours.contains(path) && fs::read_dir(path).is_ok_and(|mut entries| entries.all(left_over))
}

/// Folders are out of the way before files arrive.
fn backup(path: &Path, present: &Present) -> Option<PathBuf> {
    matches!(present, Present::File(_) | Present::Link).then(|| free_name(path))
}

/// A name in the same folder that is not taken. Staying in the folder means staying on the same drive,
/// so putting the file aside and back is a mere renaming that cannot fail halfway.
pub(super) fn free_name(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    (0..)
        .map(|n| {
            path.with_file_name(if n == 0 { format!("{name}.iw-old") } else { format!("{name}.iw-old{n}") })
        })
        .find(|p| p.symlink_metadata().is_err())
        .expect("some name is free")
}
