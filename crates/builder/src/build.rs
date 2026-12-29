//! Putting runtime and files together.

use crate::{
    compile::{self, Compiled},
    diagnostic::{Explain, say},
    files,
    load::Loaded,
    macos,
    packages::{self, Tree},
    project::{Compression, Format},
    signing::Signer,
    windows,
};
use anyhow::{Context, Result, ensure};
use image::{
    RgbaImage,
    imageops::{FilterType, resize},
};
use installwerk_core::{
    Manifest, Os, Platform,
    container::{Content, Level, Source, Writer},
    lang,
    manifest::Image,
    placeholder,
};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    time::Duration,
};

/// A test keeps this list complete.
const NOTICES: &str = include_str!("notices.txt");

/// The folder with the prebuilt programs that every installer starts with, one per system.
#[derive(Clone, Debug)]
pub struct Runtimes(Option<PathBuf>);

impl Runtimes {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Runtimes(Some(folder.into()))
    }

    /// Next to the running program or, for people who develop Installwerk, in the source folder.
    pub fn find() -> Runtimes {
        // The command in the terminal may be a link. On macOS, the folder is among the resources.
        let program = std::env::current_exe().and_then(fs::canonicalize).ok();
        let folder = program.as_deref().and_then(Path::parent);
        let beside = folder.into_iter().flat_map(|f| [f.join("runtimes"), f.join("../Resources/runtimes")]);
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtimes");
        let wanted = std::env::var_os("INSTALLWERK_RUNTIMES").map(PathBuf::from);
        Runtimes(wanted.into_iter().chain(beside).chain([source]).find(|p| p.is_dir()))
    }

    /// The macOS program contains both architectures.
    pub fn file_name(target: Platform) -> String {
        match target.os {
            Os::Windows => format!("{target}.exe"),
            Os::Macos => "macos".into(),
            Os::Linux | Os::Freebsd => target.to_string(),
        }
    }

    fn read(&self, target: Platform) -> Result<Vec<u8>> {
        // Archives and packages can be built without them.
        let folder = self.0.as_ref();
        let folder = folder
            .ok_or_else(|| say!("the folder \"runtimes\" is missing; please install Installwerk again"))?;
        let path = folder.join(Self::file_name(target));
        fs::read(&path).explain(|| {
            say!("this copy of Installwerk cannot build for {}: {} is missing", target, path.display())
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
    targets.flat_map(|t| formats.clone().filter(move |f| f.fits(t)).map(move |f| (t, f))).collect()
}

/// What gets built for one system, with the names that the files will have.
pub fn outputs(loaded: &Loaded, compiled: &Compiled, target: Platform) -> Vec<PathBuf> {
    let formats = jobs(loaded).into_iter().filter(|(t, _)| *t == target).map(|(_, format)| format);
    formats.filter_map(|format| output_path(loaded, target, format, compiled).ok()).collect()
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
        first.map_or_else(|| say!("the project contains errors"), |m| m.message)
    })?;
    let level = level.unwrap_or(match loaded.project.build.compression {
        Compression::Small => Level::Small,
        Compression::Fast => Level::Fast,
    });
    let path = output_path(loaded, target, format, &compiled)?;
    let workshop = Workshop::new(&path)?;
    let mut unpacked = 0;
    let signer = Signer::new(loaded, target.os);
    let job = Job { loaded, target, format, level, runtimes, signer: signer.as_ref(), workshop: &workshop };
    job.write(compiled, &mut |done, total| {
        unpacked = total;
        progress(done, total);
    })?;
    // Archives cannot carry a signature, except for Linux and FreeBSD, where it is a separate file.
    let signed = match target.os {
        Os::Windows => matches!(format, Format::Installer | Format::Msi),
        Os::Macos => format == Format::Dmg,
        Os::Linux | Os::Freebsd => true,
    };
    if let Some(signer) = signer.as_ref().filter(|_| signed) {
        signer.sign(&workshop.file)?;
    }
    workshop.hand_over()?;
    Ok(Built { target, format, size: path.metadata()?.len(), path, unpacked })
}

/// What is needed to write one file.
struct Job<'a> {
    loaded: &'a Loaded,
    target: Platform,
    format: Format,
    level: Level,
    runtimes: &'a Runtimes,
    signer: Option<&'a Signer>,
    workshop: &'a Workshop,
}

impl Job<'_> {
    fn write(&self, compiled: Compiled, progress: &mut dyn FnMut(u64, u64)) -> Result<()> {
        let (target, file) = (self.target, self.workshop.file.as_path());
        let small = self.level == Level::Small;
        let needs = &self.loaded.project.requirements;
        match self.format {
            Format::Installer if target.os == Os::Macos => {
                let (_, tree) = self.macos_installer(compiled, progress)?;
                finish(packages::zip(create(file)?, &tree, &mut |_| {})?)
            }
            Format::Installer => {
                let mut runtime = self.runtimes.read(target)?;
                if target.os == Os::Windows {
                    runtime = windows::brand(&runtime, &compiled.manifest.app, compiled.icon.as_ref())?;
                }
                write_program(file, &runtime, compiled, self.level, self.signer, progress)
            }
            Format::Dmg => {
                let installer = || self.macos_installer(compiled.clone(), &mut |_, _| {});
                finish(packages::dmg::write(create(file)?, &compiled, installer, small, progress)?)
            }
            Format::Portable => finish(packages::portable::write(create(file)?, &compiled, small, progress)?),
            Format::Deb => packages::deb::write(file, &compiled, target, &needs.deb, small, progress),
            Format::Rpm => packages::rpm::write(file, &compiled, target, &needs.rpm, small, progress),
            Format::Pacman => {
                packages::pacman::write(file, &compiled, target, &needs.pacman, small, progress)
            }
            Format::Xbps => packages::xbps::write(file, &compiled, target, &needs.xbps, small, progress),
            Format::Eopkg => {
                packages::pisi::write(file, &compiled, target, self.format, &needs.eopkg, small, progress)
            }
            Format::Pisi => {
                packages::pisi::write(file, &compiled, target, self.format, &needs.pisi, small, progress)
            }
            Format::Gpkg => packages::gpkg::write(file, &compiled, target, &needs.gpkg, small, progress),
            Format::Slackware => {
                packages::slackware::write(file, &compiled, &needs.slackware, small, progress)
            }
            Format::Apk => packages::apk::write(file, &compiled, target, &needs.apk, small, progress),
            Format::Pkg => packages::pkg::write(file, &compiled, target, &needs.pkg, small, progress),
            Format::Msi => packages::msi::write(file, &compiled, target, small, progress),
        }
    }

    /// An application with its name.
    fn macos_installer(
        &self,
        compiled: Compiled,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(String, Tree)> {
        let runtime = self.runtimes.read(self.target)?;
        let (app, icon) = (compiled.manifest.app.clone(), compiled.icon.clone());
        let package = write_package(Vec::new(), compiled, self.level, &|_| Ok(None), progress)?;
        let (name, tree) = macos::bundle(runtime, package, &app, icon.as_ref())?;
        let tree = match self.signer {
            Some(signer) => signer.sign_application(&name, tree, &self.workshop.folder)?,
            None => tree,
        };
        Ok((name, tree))
    }
}

/// A folder next to the result. An unfinished file must never look like a finished one, nor get into the way of
/// another build. Whatever happens, the folder disappears at the end.
struct Workshop {
    folder: PathBuf,
    /// The file that is being built; its name is the final one already.
    file: PathBuf,
}

/// Beginning of the names of these folders.
const WORKSHOP: &str = ".unfinished-";

impl Workshop {
    fn new(result: &Path) -> Result<Workshop> {
        let name = result.file_name().context("the file has no name")?;
        let place = result.parent().context("a file is always in a folder")?;
        clear_workshops(place);
        let folder = place.join(format!("{WORKSHOP}{}", std::process::id()));
        let message = || say!("cannot create {}", folder.display());
        if folder.exists() {
            fs::remove_dir_all(&folder).explain(message)?;
        }
        fs::create_dir_all(&folder).explain(message)?;
        Ok(Workshop { file: folder.join(name), folder })
    }

    /// Moves everything to its final place. The program for signing may have created further files, such as a
    /// separate signature.
    fn hand_over(self) -> Result<()> {
        let place = self.folder.parent().context("a file is always in a folder")?;
        for entry in fs::read_dir(&self.folder)? {
            let from = entry?.path();
            let to = place.join(from.file_name().unwrap_or_default());
            fs::rename(&from, &to).explain(|| say!("cannot write {}", to.display()))?;
        }
        Ok(())
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Removes what builds have left behind that were stopped long ago.
fn clear_workshops(folder: &Path) {
    let day = Duration::from_secs(24 * 60 * 60);
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(WORKSHOP);
        let changed = entry.metadata().and_then(|m| m.modified());
        if ours && changed.is_ok_and(|time| time.elapsed().is_ok_and(|age| age > day)) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Everywhere but on macOS: one file that consists of runtime and package.
fn write_program(
    path: &Path,
    runtime: &[u8],
    compiled: Compiled,
    level: Level,
    signer: Option<&Signer>,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let windows = compiled.manifest.platform.is_some_and(|p| p.os == Os::Windows);
    let folder = path.parent().context("a file is always in a folder")?;
    let sign = |looks: &[u8]| match signer.filter(|_| windows) {
        Some(signer) => signer.sign_program(&[runtime, looks].concat(), folder).map(Some),
        None => Ok(None),
    };
    let mut out = create(path)?;
    out.write_all(runtime)?;
    finish(write_package(out, compiled, level, &sign, progress)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, PermissionsExt::from_mode(0o755))?;
    }
    Ok(())
}

pub(crate) fn create(path: &Path) -> Result<BufWriter<File>> {
    let file = File::create(path).explain(|| say!("cannot write {}", path.display()))?;
    Ok(BufWriter::new(file))
}

pub(crate) fn finish(out: BufWriter<File>) -> Result<()> {
    let file = out.into_inner().map_err(|e| e.into_error()).explain(|| say!("cannot write the installer"))?;
    file.sync_all().explain(|| say!("cannot write the installer"))
}

/// Returns the signature for the uninstaller, whose package it gets.
type Sign<'a> = dyn Fn(&[u8]) -> Result<Option<Vec<u8>>> + 'a;

/// Compresses all files.
fn write_package<W: Write>(
    out: W,
    compiled: Compiled,
    level: Level,
    sign: &Sign,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<W> {
    let Compiled { mut manifest, icon, banner, groups, software, .. } = compiled;
    manifest.texts = lang::complete(&manifest.languages, &manifest.texts);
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
    if let Some(signature) = sign(&uninstaller)? {
        let source = Source { name: "signature".into(), content: Content::Bytes(signature) };
        manifest.uninstaller_signature = writer.add_group(&[source], &mut |_| {})?.pop();
    }
    let notices = Source { name: "notices".into(), content: Content::Bytes(NOTICES.into()) };
    manifest.notices = writer.add_group(&[notices], &mut |_| {})?.pop();
    sources.push(Source { name: "uninstaller".into(), content: Content::Bytes(uninstaller) });
    // The desktops of Linux and FreeBSD want the icon as a file of its own.
    let desktops = [Os::Linux, Os::Freebsd];
    let icon_file = icon.filter(|_| manifest.platform.is_some_and(|p| desktops.contains(&p.os)));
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
        updates: manifest.updates.clone(),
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
    let folder = loaded.output();
    if let Some(name) = packages::file_name(compiled, target, format) {
        return Ok(folder.join(name));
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
        (Format::Msi, _) => "msi",
        (Format::Portable, Os::Linux | Os::Freebsd) => "tar.gz",
        (Format::Portable, _) | (_, Os::Macos) => "zip",
        (_, Os::Windows) => "exe",
        (_, Os::Linux | Os::Freebsd) => "run",
    };
    Ok(folder.join(format!("{name}.{ending}")))
}
