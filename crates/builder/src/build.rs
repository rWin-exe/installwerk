//! Putting runtime and files together.

use crate::{
    compile::{self, Compiled},
    files,
    load::Loaded,
    macos, packages,
    project::{Compression, Format},
    windows,
};
use anyhow::{Context, Result, anyhow, ensure};
use image::{
    RgbaImage,
    imageops::{FilterType, resize},
};
use installwerk_core::{
    Manifest, Os, Platform,
    container::{Content, Level, Source, Writer},
    manifest::Image,
    placeholder,
};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

/// The folder with the prebuilt programs that every installer starts with, one per system.
#[derive(Clone, Debug)]
pub struct Runtimes(Option<PathBuf>);

impl Runtimes {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Runtimes(Some(folder.into()))
    }

    /// Next to the running program or, for people who develop Installwerk, in the source folder.
    pub fn find() -> Runtimes {
        let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("runtimes")));
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtimes");
        let wanted = std::env::var_os("INSTALLWERK_RUNTIMES").map(PathBuf::from);
        Runtimes(wanted.into_iter().chain(beside).chain([source]).find(|p| p.is_dir()))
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
        // Archives and packages can be built without them.
        let folder = self.0.as_ref();
        let folder =
            folder.context("the folder \"runtimes\" is missing; please install Installwerk again")?;
        let path = folder.join(Self::file_name(target));
        fs::read(&path).with_context(|| {
            format!("this copy of Installwerk cannot build for {target} ({} is missing)", path.display())
        })
    }
}

#[derive(Clone, Debug)]
pub struct Built {
    pub target: Platform,
    pub format: Format,
    pub path: PathBuf,
    pub size: u64,
    /// Size of the installed files.
    pub unpacked: u64,
}

/// Everything that a project wants to have built, in a sensible order.
pub fn jobs(loaded: &Loaded) -> Vec<(Platform, Format)> {
    let formats = &loaded.project.build.formats;
    let wanted = |f: &Format| if formats.is_empty() { *f == Format::Installer } else { formats.contains(f) };
    let formats = Format::ALL.into_iter().filter(wanted);
    let targets = compile::targets(loaded).into_iter();
    targets.flat_map(|t| formats.clone().filter(move |f| f.fits(t.os)).map(move |f| (t, f))).collect()
}

/// Builds one file. `progress` receives finished and total bytes.
pub fn build(
    loaded: &Loaded,
    target: Platform,
    format: Format,
    level: Option<Level>,
    runtimes: &Runtimes,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Built> {
    let (compiled, messages) = compile::compile(loaded, target);
    let compiled = compiled.ok_or_else(|| {
        let first = messages.into_iter().min_by_key(|m| m.severity);
        anyhow!("{}", first.map_or_else(|| "the project contains errors".into(), |m| m.message.to_string()))
    })?;
    let level = level.unwrap_or(match loaded.project.build.compression {
        Compression::Small => Level::Small,
        Compression::Fast => Level::Fast,
    });
    let small = level == Level::Small;
    let needs = &loaded.project.requirements;

    let path = output_path(loaded, target, format, &compiled)?;
    let folder = path.parent().expect("a file inside the output folder");
    fs::create_dir_all(folder).with_context(|| format!("cannot create {}", folder.display()))?;
    // An unfinished file must never look like a finished one.
    let unfinished =
        path.with_file_name(format!("{}.unfinished", path.file_name().unwrap_or_default().to_string_lossy()));
    let mut unpacked = 0;
    let mut progress = |done: u64, total: u64| {
        unpacked = total;
        progress(done, total);
    };
    let result = match format {
        Format::Installer => {
            let mut runtime = runtimes.read(target)?;
            if target.os == Os::Windows {
                runtime = windows::brand(&runtime, &compiled.manifest.app, compiled.icon.as_ref())?;
            }
            if target.os == Os::Macos {
                write_bundle(&unfinished, runtime, compiled, level, &mut progress)
            } else {
                write_program(&unfinished, &runtime, compiled, level, &mut progress)
            }
        }
        Format::Dmg => create(&unfinished)
            .and_then(|out| {
                let installer = || {
                    let (app, icon) = (compiled.manifest.app.clone(), compiled.icon.clone());
                    let package = write_package(Vec::new(), compiled.clone(), level, &mut |_, _| {})?;
                    macos::bundle(runtimes.read(target)?, package, &app, icon.as_ref())
                };
                packages::dmg::write(out, &compiled, installer, small, &mut progress)
            })
            .and_then(finish),
        Format::Portable => create(&unfinished)
            .and_then(|out| packages::portable::write(out, &compiled, small, &mut progress))
            .and_then(finish),
        Format::Deb => packages::deb::write(&unfinished, &compiled, target, &needs.deb, small, &mut progress),
        Format::Rpm => packages::rpm::write(&unfinished, &compiled, target, &needs.rpm, small, &mut progress),
    };
    if let Err(e) = result {
        let _ = fs::remove_file(&unfinished);
        return Err(e);
    }
    fs::rename(&unfinished, &path).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(Built { target, format, size: path.metadata()?.len(), path, unpacked })
}

/// Windows and Linux: one file that consists of runtime and package.
fn write_program(
    path: &Path,
    runtime: &[u8],
    compiled: Compiled,
    level: Level,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let mut out = create(path)?;
    out.write_all(runtime)?;
    finish(write_package(out, compiled, level, progress)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, PermissionsExt::from_mode(0o755))?;
    }
    Ok(())
}

/// macOS: an application bundle inside of an archive.
fn write_bundle(
    path: &Path,
    runtime: Vec<u8>,
    compiled: Compiled,
    level: Level,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let (app, icon) = (compiled.manifest.app.clone(), compiled.icon.clone());
    let package = write_package(Vec::new(), compiled, level, progress)?;
    let (_, tree) = macos::bundle(runtime, package, &app, icon.as_ref())?;
    finish(packages::zip(create(path)?, &tree, &mut |_| {})?)
}

fn create(path: &Path) -> Result<BufWriter<File>> {
    let file = File::create(path).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(BufWriter::new(file))
}

fn finish(out: BufWriter<File>) -> Result<()> {
    let file = out.into_inner().map_err(|e| anyhow!("cannot write the installer: {e}"))?;
    file.sync_all().context("cannot write the installer")
}

/// Compresses all files.
fn write_package<W: Write>(
    out: W,
    compiled: Compiled,
    level: Level,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<W> {
    let Compiled { mut manifest, icon, banner, groups, software, .. } = compiled;
    let size = |s: &Source| match &s.content {
        Content::File(p) => p.metadata().map_or(0, |m| m.len()),
        Content::Bytes(b) => b.len() as u64,
    };
    let software: Vec<(usize, Source)> = software
        .into_iter()
        .map(|(i, path)| (i, Source { name: format!("software {i}"), content: Content::File(path) }))
        .collect();
    let total = groups.iter().flatten().chain(&software).map(|(_, s)| size(s)).sum();
    let mut done = 0;
    progress(0, total);
    let mut writer = Writer::new(out, level);
    let icon = icon.map(|i| if i.width() > 256 { resize(&i, 256, 256, FilterType::Lanczos3) } else { i });
    let pictures: Vec<_> = [("icon", icon), ("banner", banner)]
        .into_iter()
        .filter_map(|(name, image)| Some((name, image?)))
        .collect();
    let mut sources: Vec<Source> = pictures
        .iter()
        .map(|(name, i)| Source { name: (*name).into(), content: Content::Bytes(i.as_raw().clone()) })
        .collect();
    let icon = pictures.iter().find(|(name, _)| *name == "icon").map(|(_, image)| image);
    let uninstaller = uninstaller(&manifest, icon)?;
    sources.push(Source { name: "uninstaller".into(), content: Content::Bytes(uninstaller) });
    // Linux desktops want the icon as a file of its own.
    let icon_file = icon.filter(|_| manifest.platform.is_some_and(|p| p.os == Os::Linux));
    if let Some(icon) = icon_file {
        sources.push(Source { name: "icon.png".into(), content: Content::Bytes(windows::png(icon)?) });
    }
    let mut stored = writer.add_group(&sources, &mut |_| {})?;
    if icon_file.is_some() {
        manifest.icon_file = stored.pop();
    }
    manifest.uninstaller = stored.pop();
    for ((name, image), data) in pictures.iter().zip(stored) {
        let image = Some(Image { width: image.width(), height: image.height(), data });
        if *name == "icon" { manifest.design.icon = image } else { manifest.design.banner = image }
    }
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
    // Usually they are not needed, so each one can be skipped.
    for (position, source) in software {
        let stored = writer.add_group(&[source], &mut |n| {
            done += n;
            progress(done.min(total), total);
        })?;
        manifest.requirements.software[position].data = stored.into_iter().next();
    }
    progress(total, total);
    writer.finish(manifest)
}

/// What the uninstaller needs to show itself in the look and the languages of the installer.
fn uninstaller(manifest: &Manifest, icon: Option<&RgbaImage>) -> Result<Vec<u8>> {
    let mut small = Manifest {
        app: manifest.app.clone(),
        platform: manifest.platform,
        design: manifest.design.clone(),
        languages: manifest.languages.clone(),
        texts: manifest.texts.clone(),
        ..Default::default()
    };
    let mut writer = Writer::new(Vec::new(), Level::Small);
    if let Some(icon) = icon {
        let content = Content::Bytes(icon.as_raw().clone());
        let data = writer.add_group(&[Source { name: "icon".into(), content }], &mut |_| {})?;
        let data = data.into_iter().next().context("the icon was not stored")?;
        small.design.icon = Some(Image { width: icon.width(), height: icon.height(), data });
    }
    writer.finish(small)
}

fn output_path(loaded: &Loaded, target: Platform, format: Format, compiled: &Compiled) -> Result<PathBuf> {
    let build = &loaded.project.build;
    let folder = loaded.folder.join(&build.output);
    match format {
        // Package managers expect names of a certain kind.
        Format::Deb => return Ok(folder.join(packages::deb::file_name(compiled, target)?)),
        Format::Rpm => return Ok(folder.join(packages::rpm::file_name(compiled, target)?)),
        Format::Installer | Format::Portable | Format::Dmg => {}
    }
    let pattern = match format {
        Format::Portable if build.name.contains("Setup") => build.name.replace("Setup", "Portable"),
        Format::Portable => format!("{}-portable", build.name),
        // The name says everything if the image contains the program itself.
        Format::Dmg if packages::dmg::application(compiled).is_some() => {
            build.name.replace("-Setup", "").replace("Setup", "")
        }
        _ => build.name.clone(),
    };
    let app = &compiled.manifest.app;
    let name = placeholder::expand(&pattern, |name| match name {
        "name" => Some(app.name.clone()),
        "id" => Some(app.id.clone()),
        n => files::build_value(n, target, &app.version),
    })
    .context("build.name")?;
    // Spaces and special characters only cause trouble in download links.
    let name: String =
        name.chars().map(|c| if c.is_whitespace() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
    ensure!(!name.trim_matches(['-', '.']).is_empty(), "build.name results in an empty file name");
    let ending = match (format, target.os) {
        (Format::Dmg, _) => "dmg",
        (Format::Portable, Os::Linux) => "tar.gz",
        (Format::Portable, _) | (_, Os::Macos) => "zip",
        (_, Os::Windows) => "exe",
        (_, Os::Linux) => "run",
    };
    Ok(folder.join(format!("{name}.{ending}")))
}
