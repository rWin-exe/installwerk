//! Putting runtime and files together.

use crate::{
    compile::{self, Compiled},
    files,
    load::Loaded,
    project::Compression,
};
use anyhow::{Context, Result, anyhow, ensure};
use installwerk_core::{
    Os, Platform,
    container::{Level, Source, Writer},
    placeholder,
};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

/// The prebuilt programs that every installer starts with, one per system.
#[derive(Clone, Debug)]
pub struct Runtimes(PathBuf);

impl Runtimes {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Runtimes(folder.into())
    }

    /// Next to the running program or, for people who develop Installwerk, in the source folder.
    pub fn find() -> Result<Runtimes> {
        let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("runtimes")));
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtimes");
        std::env::var_os("INSTALLWERK_RUNTIMES")
            .map(PathBuf::from)
            .into_iter()
            .chain(beside)
            .chain([source])
            .find(|p| p.is_dir())
            .map(Runtimes)
            .context("the folder \"runtimes\" is missing; please install Installwerk again")
    }

    /// The macOS program contains both architectures.
    pub fn file_name(target: Platform) -> String {
        match target.os {
            Os::Windows => format!("{target}.exe"),
            Os::Macos => "macos".into(),
            Os::Linux => target.to_string(),
        }
    }

    fn read(&self, target: Platform) -> Result<Vec<u8>> {
        let path = self.0.join(Self::file_name(target));
        fs::read(&path).with_context(|| {
            format!("this copy of Installwerk cannot build for {target} ({} is missing)", path.display())
        })
    }
}

#[derive(Clone, Debug)]
pub struct Built {
    pub target: Platform,
    pub path: PathBuf,
    pub size: u64,
    /// Size of the installed files.
    pub unpacked: u64,
}

/// Builds the installer for one system. `progress` receives finished and total bytes.
pub fn build(
    loaded: &Loaded,
    target: Platform,
    level: Option<Level>,
    runtimes: &Runtimes,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Built> {
    let (compiled, messages) = compile::compile(loaded, target);
    let compiled = compiled.ok_or_else(|| {
        let first = messages.into_iter().min_by_key(|m| m.severity);
        anyhow!("{}", first.map_or_else(|| "the project contains errors".into(), |m| m.message))
    })?;
    let runtime = runtimes.read(target)?;
    let level = level.unwrap_or(match loaded.project.build.compression {
        Compression::Small => Level::Small,
        Compression::Fast => Level::Fast,
    });

    let path = output_path(loaded, target, &compiled)?;
    let folder = path.parent().expect("a file inside the output folder");
    fs::create_dir_all(folder).with_context(|| format!("cannot create {}", folder.display()))?;
    // An unfinished file must never look like a finished installer.
    let unfinished = path.with_extension("unfinished");
    let result = write(&unfinished, &runtime, compiled, level, progress);
    let unpacked = match result {
        Ok(unpacked) => unpacked,
        Err(e) => {
            let _ = fs::remove_file(&unfinished);
            return Err(e);
        }
    };
    fs::rename(&unfinished, &path).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(Built { target, size: path.metadata()?.len(), path, unpacked })
}

fn write(
    path: &Path,
    runtime: &[u8],
    compiled: Compiled,
    level: Level,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<u64> {
    let file = File::create(path).with_context(|| format!("cannot write {}", path.display()))?;
    let mut out = BufWriter::new(file);
    out.write_all(runtime)?;
    let Compiled { mut manifest, groups } = compiled;
    let size = |s: &Source| match &s.content {
        installwerk_core::container::Content::File(p) => p.metadata().map_or(0, |m| m.len()),
        installwerk_core::container::Content::Bytes(b) => b.len() as u64,
    };
    let total = groups.iter().flatten().map(|(_, s)| size(s)).sum();
    let mut done = 0;
    progress(0, total);
    let mut writer = Writer::new(out, level);
    for group in groups {
        let (positions, sources): (Vec<usize>, Vec<Source>) = group.into_iter().unzip();
        let data = writer.add_group(&sources, &mut |n| {
            done += n;
            progress(done.min(total), total);
        })?;
        for (position, data) in positions.into_iter().zip(data) {
            manifest.entries[position].data = Some(data);
        }
    }
    progress(total, total);
    let out =
        writer.finish(manifest)?.into_inner().map_err(|e| anyhow!("cannot write the installer: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        out.set_permissions(PermissionsExt::from_mode(0o755))?;
    }
    out.sync_all()?;
    Ok(total)
}

fn output_path(loaded: &Loaded, target: Platform, compiled: &Compiled) -> Result<PathBuf> {
    let build = &loaded.project.build;
    let app = &compiled.manifest.app;
    let name = placeholder::expand(&build.name, |name| match name {
        "name" => Some(app.name.clone()),
        "id" => Some(app.id.clone()),
        n => files::build_value(n, target, &app.version),
    })
    .context("build.name")?;
    // Spaces and special characters only cause trouble in download links.
    let name: String =
        name.chars().map(|c| if c.is_whitespace() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
    ensure!(!name.trim_matches(['-', '.']).is_empty(), "build.name results in an empty file name");
    let ending = match target.os {
        Os::Windows => "exe",
        Os::Macos | Os::Linux => "run",
    };
    Ok(loaded.folder.join(&build.output).join(format!("{name}.{ending}")))
}
