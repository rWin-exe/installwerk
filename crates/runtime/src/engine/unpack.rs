//! Getting files out of the package.

use super::{
    journal::{remove_file, retry},
    reason::explain,
};
use crate::sys;
use anyhow::Result;
use installwerk_core::{
    container::{GroupReader, Package},
    manifest::{Data, Entry},
    placeholder,
};
use std::{
    fs::{self, File},
    io::Write,
    path::{Component, Path, PathBuf},
};

/// Reads files in the order of the package, so that every block is unpacked only once.
pub struct Unpacker<'a> {
    package: &'a Package,
    /// Everything that somebody will ask for, in this order.
    wanted: Vec<&'a Data>,
    group: Option<(usize, GroupReader)>,
    /// The package contains identical files only once. All others are copies of the last one, if it was written.
    last: Option<(&'a Data, Option<PathBuf>)>,
}

impl<'a> Unpacker<'a> {
    /// `wanted` has to be sorted by [`Data::order`].
    pub fn new(package: &'a Package, wanted: impl Iterator<Item = &'a Data>) -> Self {
        let mut wanted: Vec<&Data> = wanted.collect();
        wanted.dedup();
        Unpacker { package, wanted, group: None, last: None }
    }

    /// Writes a file to a place where nothing is. `step` learns how many bytes were added.
    pub fn write(
        &mut self,
        data: &'a Data,
        path: &Path,
        step: &mut dyn FnMut(u64) -> Result<()>,
    ) -> Result<()> {
        if let Some((last, Some(same))) = &self.last
            && *last == data
        {
            fs::copy(same, path).map_err(|e| explain(e, "write", path))?;
            return step(data.size);
        }
        let mut out = retry(|| File::create_new(path)).map_err(|e| explain(e, "create", path))?;
        self.read(data, &mut |bytes| {
            // Small steps keep the progress smooth and cancelling immediate.
            for part in bytes.chunks(1 << 20) {
                out.write_all(part).map_err(|e| explain(e, "write", path))?;
                step(part.len() as u64)?;
            }
            Ok(())
        })?;
        self.last = Some((data, Some(path.to_owned())));
        Ok(())
    }

    /// Only finds out whether the contents are complete and undamaged.
    pub fn check(&mut self, data: &'a Data) -> Result<()> {
        if self.last.as_ref().is_none_or(|(last, _)| *last != data) {
            self.read(data, &mut |_| Ok(()))?;
            self.last = Some((data, None));
        }
        Ok(())
    }

    fn read(&mut self, data: &Data, sink: &mut dyn FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let mut group = self.group.take().filter(|(number, _)| *number == data.group);
        if group.is_none() {
            let mine: Vec<&Data> = self.wanted.iter().copied().filter(|d| d.group == data.group).collect();
            group = Some((data.group, self.package.read_group(data.group, &mine)?));
        }
        self.group = group;
        self.group.iter_mut().try_for_each(|(_, reader)| reader.read(data, sink))
    }
}

/// All files of the package in its order.
fn files(package: &Package) -> Vec<(&Entry, &Data)> {
    let entries = package.manifest.entries.iter();
    let mut files: Vec<_> = entries.filter_map(|entry| Some((entry, entry.data.as_ref()?))).collect();
    files.sort_by_key(|(_, data)| data.order());
    files
}

/// Checks every file in the package.
pub fn verify(package: &Package) -> Result<()> {
    for data in package.manifest.requirements.software.iter().filter_map(|s| s.data.as_ref()) {
        package.read(data)?;
    }
    let files = files(package);
    let mut unpacker = Unpacker::new(package, files.iter().map(|(_, data)| *data));
    files.iter().try_for_each(|(_, data)| unpacker.check(data))
}

/// Unpacks the package without installing anything.
pub fn extract(package: &Package, folder: &Path) -> Result<()> {
    let place = |entry: &Entry| -> Result<PathBuf> {
        // `{app}` becomes the folder itself, the others get folders of their own.
        let relative = placeholder::expand(&entry.path, |name| match name {
            "app" => Some(String::new()),
            other => Some(other.replace(':', "-")),
        })?;
        let inside = Path::new(&relative).components().filter(|c| matches!(c, Component::Normal(_)));
        let path = folder.join(inside.collect::<PathBuf>());
        let parent = path.parent().unwrap_or(folder);
        fs::create_dir_all(parent).map_err(|e| explain(e, "create", parent))?;
        Ok(path)
    };
    // Whoever unpacks into the same folder again wants to have the new files.
    let make_room = |path: &Path| remove_file(path).map_err(|e| explain(e, "replace", path));
    let files = files(package);
    let mut unpacker = Unpacker::new(package, files.iter().map(|(_, data)| *data));
    for (entry, data) in &files {
        let path = place(entry)?;
        make_room(&path)?;
        unpacker.write(data, &path, &mut |_| Ok(()))?;
        sys::set_executable(&path, entry.executable).map_err(|e| explain(e, "change", &path))?;
    }
    for entry in package.manifest.entries.iter().filter(|entry| entry.data.is_none()) {
        let path = place(entry)?;
        let result = match &entry.link {
            Some(target) => make_room(&path).map(|()| sys::create_link(target, &path))?,
            None => fs::create_dir_all(&path),
        };
        result.map_err(|e| explain(e, "create", &path))?;
    }
    Ok(())
}
