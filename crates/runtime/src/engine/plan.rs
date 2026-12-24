//! Working out what has to be done, without doing it.

use super::{
    action::Action,
    journal::Change,
    reason::{Reason, explain},
};
use crate::{folders::Folders, sys};
use anyhow::{Result, ensure};
use installwerk_core::{
    Manifest, Os, Platform,
    container::file_hash,
    manifest::Data,
    record::{Choices, Item, Record},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

/// Everything an installation will change, in the order in which it happens.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// Folders to create, parents first.
    pub folders: Vec<PathBuf>,
    /// Files to write, in the order of the package.
    pub files: Vec<PlannedFile>,
    pub links: Vec<PlannedLink>,
    /// Files of the installed version that the new one no longer contains.
    pub obsolete: Vec<PathBuf>,
    /// Folders of the installed version that are deleted if nothing is left in them, deepest first.
    pub old_folders: Vec<PathBuf>,
    /// Files that are already there with the right contents.
    pub unchanged: usize,
    /// Number of bytes to write.
    pub bytes: u64,
    /// The installation afterwards.
    pub items: Vec<Item>,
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
}

impl Plan {
    pub fn new(
        manifest: &Manifest,
        choices: &Choices,
        previous: Option<&Record>,
        actions: &[Action],
    ) -> Result<Plan> {
        let folders = Folders::of(choices);
        let platform = Platform::new(Os::current(), Some(sys::native_arch()));
        let mut plan = Plan::default();
        let mut needed = BTreeSet::new();
        let mut wanted: BTreeMap<PathBuf, Item> = BTreeMap::new();

        for entry in &manifest.entries {
            // Files with placeholders are made on this computer and arrive as actions.
            if entry.fill || !entry.when.allows(platform, &choices.components, &choices.options) {
                continue;
            }
            let path = folders.resolve(&entry.path)?;
            if entry.data.is_none() && entry.link.is_none() {
                // Pretend there is a file inside; then the folder is handled like all others.
                needed.insert(path.join("_"));
                continue;
            }
            needed.insert(path.clone());
            let present = present(&path)?;
            let item = if entry.keep { Item::Keep(path.clone()) } else { Item::File(path.clone()) };
            wanted.insert(path.clone(), item);
            if entry.keep && !matches!(present, Present::Nothing) {
                plan.unchanged += 1;
                continue;
            }
            if let Some(data) = &entry.data {
                if let Present::File(meta) = &present
                    && meta.len() == data.size
                    && file_hash(&path).is_ok_and(|h| h == data.sha256)
                {
                    plan.unchanged += 1;
                    continue;
                }
                plan.bytes += data.size;
                plan.files.push(PlannedFile {
                    backup: backup(&path, &present),
                    path,
                    data: data.clone(),
                    executable: entry.executable,
                });
            } else if let Some(target) = &entry.link {
                if fs::read_link(&path).is_ok_and(|t| t == Path::new(target)) {
                    plan.unchanged += 1;
                    continue;
                }
                let backup = backup(&path, &present);
                plan.links.push(PlannedLink { path, target: target.clone(), backup });
            }
        }
        // Files that are made here instead of being copied need folders and must not count as obsolete.
        let made: Vec<Item> = actions.iter().filter_map(Action::item).collect();
        for path in made.iter().filter_map(Item::path) {
            needed.insert(path.to_owned());
        }
        plan.files.sort_by(|a, b| {
            (a.data.group, a.data.offset, &a.path).cmp(&(b.data.group, b.data.offset, &b.path))
        });

        // Folders that do not exist yet, and those that an earlier version created.
        let ours: BTreeSet<&Path> = previous
            .iter()
            .flat_map(|r| &r.items)
            .filter_map(|i| if let Item::Folder(p) = i { Some(p.as_path()) } else { None })
            .collect();
        let mut kept = BTreeSet::new();
        let mut create = BTreeSet::new();
        for path in &needed {
            for folder in path.ancestors().skip(1) {
                if kept.contains(folder) || create.contains(folder) {
                    break;
                }
                match fs::metadata(folder) {
                    Ok(meta) => {
                        ensure!(meta.is_dir(), Reason::Occupied(folder.to_owned()));
                        if !ours.contains(folder) {
                            break;
                        }
                        kept.insert(folder.to_owned());
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        create.insert(folder.to_owned());
                    }
                    Err(e) => return Err(explain(e, "open", folder)),
                }
            }
        }
        plan.folders = create.iter().cloned().collect();

        // What the old version had and the new one does not.
        for item in previous.iter().flat_map(|r| &r.items) {
            match item {
                Item::File(path) if !wanted.contains_key(path) && !made.contains(item) => {
                    if matches!(present(path), Ok(Present::File(_) | Present::Link)) {
                        plan.obsolete.push(path.clone());
                    }
                }
                // Settings stay, and stay known, so that uninstalling can offer to delete them.
                Item::Keep(path) if !wanted.contains_key(path) && !made.contains(item) => {
                    wanted.insert(path.clone(), item.clone());
                }
                _ => {}
            }
        }

        let mut folders: BTreeSet<PathBuf> = kept.into_iter().chain(create).collect();
        for folder in ours.iter().filter(|f| !folders.contains(**f) && f.is_dir()).rev() {
            plan.old_folders.push(folder.to_path_buf());
        }
        // They stay known until they are really gone.
        folders.extend(plan.old_folders.iter().cloned());
        plan.items = folders.into_iter().map(Item::Folder).chain(wanted.into_values()).collect();
        Ok(plan)
    }

    /// All changes to files, for the journal.
    pub fn changes(&self) -> Vec<Change> {
        let place = |path: &PathBuf, backup: &Option<PathBuf>| match backup {
            Some(backup) => Change::Aside { path: path.clone(), backup: backup.clone() },
            None => Change::NewFile(path.clone()),
        };
        let folders = self.folders.iter().cloned().map(Change::NewFolder);
        let files = self.files.iter().map(|f| place(&f.path, &f.backup));
        let links = self.links.iter().map(|l| place(&l.path, &l.backup));
        let obsolete = self.obsolete.iter().map(|p| Change::Aside { path: p.clone(), backup: free_name(p) });
        folders.chain(files).chain(links).chain(obsolete).collect()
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

fn present(path: &Path) -> Result<Present> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_symlink() => Ok(Present::Link),
        Ok(meta) if meta.is_file() => Ok(Present::File(Box::new(meta))),
        Ok(_) => Err(Reason::Occupied(path.to_owned()).into()),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
            Ok(Present::Nothing)
        }
        Err(e) => Err(explain(e, "open", path)),
    }
}

fn backup(path: &Path, present: &Present) -> Option<PathBuf> {
    (!matches!(present, Present::Nothing)).then(|| free_name(path))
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
